//! A software-rendered libretro frontend. Cores are loaded from local installations.
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::ptr;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use eframe::egui::{self, Color32, Key, Rect, TextureHandle, TextureOptions, Ui, vec2};

use crate::retro_io::GameIo;

const JOYPAD: u32 = 1;
const JOYPAD_MASK: u32 = 256;
const SAVE_RAM: u32 = 0;

#[derive(Default)]
#[repr(C)]
struct SystemInfo {
    name: *const c_char,
    version: *const c_char,
    extensions: *const c_char,
    need_fullpath: bool,
    block_extract: bool,
}

#[repr(C)]
struct GameInfo {
    path: *const c_char,
    data: *const c_void,
    size: usize,
    meta: *const c_char,
}

#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Geometry {
    width: u32,
    height: u32,
    max_width: u32,
    max_height: u32,
    aspect: f32,
}

#[derive(Default)]
#[repr(C)]
struct Timing {
    fps: f64,
    sample_rate: f64,
}

#[derive(Default)]
#[repr(C)]
struct AvInfo {
    geometry: Geometry,
    timing: Timing,
}

#[repr(C)]
struct Variable {
    key: *const c_char,
    value: *const c_char,
}

type Environment = extern "C" fn(u32, *mut c_void) -> bool;
type Video = extern "C" fn(*const c_void, u32, u32, usize);
type Audio = extern "C" fn(i16, i16);
type AudioBatch = extern "C" fn(*const i16, usize) -> usize;
type Poll = extern "C" fn();
type Input = extern "C" fn(u32, u32, u32, u32) -> i16;

struct Core {
    _library: libloading::Library,
    api_version: unsafe extern "C" fn() -> u32,
    init: unsafe extern "C" fn(),
    deinit: unsafe extern "C" fn(),
    set_environment: unsafe extern "C" fn(Environment),
    set_video: unsafe extern "C" fn(Video),
    set_audio: unsafe extern "C" fn(Audio),
    set_audio_batch: unsafe extern "C" fn(AudioBatch),
    set_poll: unsafe extern "C" fn(Poll),
    set_input: unsafe extern "C" fn(Input),
    set_controller: unsafe extern "C" fn(u32, u32),
    system_info: unsafe extern "C" fn(*mut SystemInfo),
    av_info: unsafe extern "C" fn(*mut AvInfo),
    load: unsafe extern "C" fn(*const GameInfo) -> bool,
    unload: unsafe extern "C" fn(),
    run: unsafe extern "C" fn(),
    memory_data: unsafe extern "C" fn(u32) -> *mut u8,
    memory_size: unsafe extern "C" fn(u32) -> usize,
}

impl Core {
    fn open(path: &Path) -> Result<Self> {
        let library = unsafe { libloading::Library::new(path) }
            .with_context(|| format!("Could not load libretro core {}", path.display()))?;
        macro_rules! symbol {
            ($name:literal) => {
                unsafe { *library.get(concat!("retro_", $name, "\0").as_bytes())? }
            };
        }
        Ok(Self {
            api_version: symbol!("api_version"),
            init: symbol!("init"),
            deinit: symbol!("deinit"),
            set_environment: symbol!("set_environment"),
            set_video: symbol!("set_video_refresh"),
            set_audio: symbol!("set_audio_sample"),
            set_audio_batch: symbol!("set_audio_sample_batch"),
            set_poll: symbol!("set_input_poll"),
            set_input: symbol!("set_input_state"),
            set_controller: symbol!("set_controller_port_device"),
            system_info: symbol!("get_system_info"),
            av_info: symbol!("get_system_av_info"),
            load: symbol!("load_game"),
            unload: symbol!("unload_game"),
            run: symbol!("run"),
            memory_data: symbol!("get_memory_data"),
            memory_size: symbol!("get_memory_size"),
            _library: library,
        })
    }
}

pub fn find_core(file: &str) -> Result<PathBuf> {
    let extension = Path::new(file)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let cores: &[&str] = match extension.as_str() {
        "gb" | "gbc" => &["mgba", "gambatte", "sameboy"],
        "gba" => &["mgba", "vbam"],
        "nes" | "fds" => &["mesen", "nestopia", "fceumm"],
        "sfc" | "smc" => &["snes9x", "bsnes", "snes9x2010"],
        "md" | "gen" | "smd" | "sms" | "gg" => &["genesis_plus_gx", "picodrive"],
        "lnx" => &["handy", "mednafen_lynx"],
        "ngp" | "ngc" => &["mednafen_ngp"],
        "ws" | "wsc" => &["mednafen_wswan"],
        "vb" => &["mednafen_vb"],
        "nds" => &["melonds", "desmume"],
        "a26" => &["stella", "stella2014"],
        "a78" => &["prosystem"],
        "chf" => &["freechaf"],
        "int" => &["freeintv"],
        "col" => &["gearcoleco"],
        "vec" => &["vecx"],
        "j64" => &["virtualjaguar"],
        "pbp" => &["pcsx_rearmed"],
        _ => bail!("Native libretro playback is unavailable for .{extension} games."),
    };
    let mut directories = Vec::new();
    directories.extend(
        std::env::var_os("STILLA_LIBRETRO_CORES")
            .iter()
            .flat_map(std::env::split_paths),
    );
    if let Some(config) = super::config_dir().and_then(|dir| dir.parent().map(Path::to_path_buf)) {
        directories.push(config.join("retroarch/cores"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        directories.push(
            PathBuf::from(home).join(".var/app/org.libretro.RetroArch/config/retroarch/cores"),
        );
    }
    directories.extend(
        [
            "/usr/local/lib/libretro",
            "/usr/lib/libretro",
            "/usr/lib64/libretro",
            "/usr/lib/aarch64-linux-gnu/libretro",
            "/usr/lib/arm-linux-gnueabihf/libretro",
            "/usr/lib/x86_64-linux-gnu/libretro",
        ]
        .into_iter()
        .map(PathBuf::from),
    );
    for directory in directories.into_iter().filter(|path| path.is_absolute()) {
        for core in cores {
            let path = directory.join(format!("{core}_libretro.so"));
            if path.is_file() {
                return Ok(path);
            }
        }
    }
    bail!(
        "Install a local libretro core for .{extension} games ({}) or set STILLA_LIBRETRO_CORES to its directory.",
        cores.join(", ")
    );
}

#[derive(Default)]
enum PixelFormat {
    #[default]
    Rgb1555,
    Xrgb8888,
    Rgb565,
}

struct Frontend {
    system_dir: CString,
    save_dir: CString,
    path: CString,
    options: HashMap<Vec<u8>, CString>,
    geometry: Geometry,
    format: PixelFormat,
    size: [usize; 2],
    pixels: Vec<Color32>,
    dirty: bool,
    audio: Vec<i16>,
    buttons: u16,
    shutdown: bool,
    hardware_requested: bool,
}

thread_local! {
    // libretro's software video, audio and input callbacks run synchronously
    // on the emulation thread, without a userdata parameter.
    static FRONTEND: RefCell<Option<Frontend>> = const { RefCell::new(None) };
}

extern "C" fn environment(command: u32, data: *mut c_void) -> bool {
    const EXPERIMENTAL: u32 = 0x10000;
    FRONTEND.with_borrow_mut(|state| {
        let Some(state) = state else { return false };
        match command & !EXPERIMENTAL {
            7 => {
                state.shutdown = true;
                return true;
            } // SHUTDOWN
            14 => {
                state.hardware_requested = true;
                return false;
            } // SET_HW_RENDER
            51 => return true, // GET_INPUT_BITMASKS
            _ if data.is_null() => return false,
            _ => {}
        }
        // The command identifies the libretro ABI type of the pointed-to value.
        unsafe {
            match command & !EXPERIMENTAL {
                2 | 17 | 49 => *data.cast::<bool>() = false, // overscan, variable update, fast-forward
                3 => *data.cast::<bool>() = true,            // GET_CAN_DUPE
                9 => *data.cast::<*const c_char>() = state.system_dir.as_ptr(),
                10 => {
                    state.format = match *data.cast::<u32>() {
                        0 => PixelFormat::Rgb1555,
                        1 => PixelFormat::Xrgb8888,
                        2 => PixelFormat::Rgb565,
                        _ => return false,
                    };
                }
                15 => {
                    let variable = &mut *data.cast::<Variable>();
                    if variable.key.is_null() {
                        return false;
                    }
                    variable.value = state
                        .options
                        .get(CStr::from_ptr(variable.key).to_bytes())
                        .map_or(ptr::null(), |value| value.as_ptr());
                    return !variable.value.is_null();
                }
                16 => {
                    let mut variable = data.cast::<Variable>();
                    while !(*variable).key.is_null() {
                        let key = CStr::from_ptr((*variable).key);
                        if !(*variable).value.is_null()
                            && let Ok(definition) = CStr::from_ptr((*variable).value).to_str()
                            && let Some((_, values)) = definition.split_once(';')
                            && let Some(default) = values.trim().split('|').next()
                            && let Ok(value) = CString::new(default)
                        {
                            state.options.insert(key.to_bytes().to_vec(), value);
                        }
                        variable = variable.add(1);
                    }
                }
                18 => {} // SET_SUPPORT_NO_GAME
                19 => *data.cast::<*const c_char>() = state.path.as_ptr(),
                24 => *data.cast::<u64>() = 1 << JOYPAD,
                31 => *data.cast::<*const c_char>() = state.save_dir.as_ptr(),
                37 => state.geometry = *data.cast::<Geometry>(),
                52 => *data.cast::<u32>() = 0, // Use legacy core option definitions.
                _ => return false,
            }
        }
        true
    })
}

extern "C" fn video(data: *const c_void, width: u32, height: u32, pitch: usize) {
    if data.is_null()
        || data.addr() == usize::MAX
        || !(1..=4096).contains(&width)
        || !(1..=4096).contains(&height)
    {
        return;
    }
    FRONTEND.with_borrow_mut(|state| {
        let Some(state) = state else { return };
        let [width, height] = [width as usize, height as usize];
        let bytes = if matches!(state.format, PixelFormat::Xrgb8888) {
            4
        } else {
            2
        };
        if pitch < width * bytes
            || pitch
                .checked_mul(height)
                .is_none_or(|size| size > isize::MAX as usize)
        {
            return;
        }
        state.size = [width, height];
        state.dirty = true;
        state.pixels.clear();
        state.pixels.reserve(width * height);
        let scale5 = |v: u16| ((v << 3) | (v >> 2)) as u8;
        for row in 0..height {
            // The core owns each row until this callback returns.
            let row = unsafe {
                std::slice::from_raw_parts(data.cast::<u8>().add(row * pitch), width * bytes)
            };
            match state.format {
                PixelFormat::Xrgb8888 => {
                    state
                        .pixels
                        .extend(row.as_chunks::<4>().0.iter().map(|&px| {
                            let v = u32::from_ne_bytes(px);
                            Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
                        }));
                }
                PixelFormat::Rgb565 | PixelFormat::Rgb1555 => {
                    let rgb565 = matches!(state.format, PixelFormat::Rgb565);
                    state
                        .pixels
                        .extend(row.as_chunks::<2>().0.iter().map(|&px| {
                            let v = u16::from_ne_bytes(px);
                            let red = scale5(v >> if rgb565 { 11 } else { 10 } & 31);
                            let green = if rgb565 {
                                let g = (v >> 5) & 63;
                                ((g << 2) | (g >> 4)) as u8
                            } else {
                                scale5((v >> 5) & 31)
                            };
                            Color32::from_rgb(red, green, scale5(v & 31))
                        }));
                }
            }
        }
    });
}

extern "C" fn audio(left: i16, right: i16) {
    FRONTEND.with_borrow_mut(|state| {
        if let Some(state) = state {
            state.audio.extend_from_slice(&[left, right]);
        }
    });
}

extern "C" fn audio_batch(data: *const i16, frames: usize) -> usize {
    if !data.is_null() && frames <= 65_536 {
        FRONTEND.with_borrow_mut(|state| {
            if let Some(state) = state {
                state
                    .audio
                    .extend_from_slice(unsafe { std::slice::from_raw_parts(data, frames * 2) });
            }
        });
    }
    frames
}

extern "C" fn poll() {}

extern "C" fn input(port: u32, device: u32, index: u32, id: u32) -> i16 {
    if port != 0 || device != JOYPAD || index != 0 {
        return 0;
    }
    let buttons = FRONTEND.with_borrow(|state| state.as_ref().map_or(0, |state| state.buttons));
    match id {
        JOYPAD_MASK => buttons as i16,
        0..=15 => i16::from(buttons & (1 << id) != 0),
        _ => 0,
    }
}

pub struct Rom {
    pub _directory: tempfile::TempDir,
    pub path: PathBuf,
    pub save_dir: PathBuf,
}

pub struct Game {
    core: Core,
    rom: Rom,
    // Cores may retain the content pointers until retro_unload_game.
    content_path: CString,
    content: Vec<u8>,
    loaded: bool,
    io: Option<GameIo>,
    texture: Option<TextureHandle>,
    interval: Duration,
    next_frame: Instant,
    opened: Instant,
    controls_until: Instant,
    title: String,
    pub was_fullscreen: bool,
}

impl Game {
    pub fn open(ctx: &egui::Context, core_path: &Path, rom: Rom, title: String) -> Result<Self> {
        let core = Core::open(core_path)?;
        ensure!(
            unsafe { (core.api_version)() } == 1,
            "This libretro core uses an unsupported API version."
        );
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&rom.save_dir)?;
        let system_dir = std::env::var_os("STILLA_LIBRETRO_SYSTEM")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| {
                super::config_dir()
                    .and_then(|dir| dir.parent().map(|dir| dir.join("retroarch/system")))
            })
            .context("Could not locate a libretro system directory")?;
        let content_path = path_string(&rom.path)?;
        let state = Frontend {
            system_dir: path_string(&system_dir)?,
            save_dir: path_string(&rom.save_dir)?,
            path: path_string(core_path)?,
            options: HashMap::new(),
            geometry: Geometry::default(),
            format: PixelFormat::default(),
            size: [0; 2],
            pixels: Vec::new(),
            dirty: false,
            audio: Vec::new(),
            buttons: 0,
            shutdown: false,
            hardware_requested: false,
        };
        ensure!(
            FRONTEND.with_borrow(|slot| slot.is_none()),
            "A libretro game is already open."
        );
        FRONTEND.set(Some(state));
        unsafe {
            (core.set_environment)(environment);
            (core.set_video)(video);
            (core.set_audio)(audio);
            (core.set_audio_batch)(audio_batch);
            (core.set_poll)(poll);
            (core.set_input)(input);
            (core.init)();
        }
        let now = Instant::now();
        let mut game = Self {
            core,
            rom,
            content_path,
            content: Vec::new(),
            loaded: false,
            io: None,
            texture: None,
            interval: Duration::ZERO,
            next_frame: now,
            opened: now,
            controls_until: now + Duration::from_secs(4),
            title,
            was_fullscreen: ctx.input(|input| input.viewport().fullscreen.unwrap_or(false)),
        };
        let mut system = SystemInfo::default();
        unsafe { (game.core.system_info)(&mut system) };
        if !system.need_fullpath {
            game.content = std::fs::read(&game.rom.path)?;
        }
        let info = GameInfo {
            path: game.content_path.as_ptr(),
            data: if system.need_fullpath {
                ptr::null()
            } else {
                game.content.as_ptr().cast()
            },
            size: game.content.len(),
            meta: ptr::null(),
        };
        game.loaded = unsafe { (game.core.load)(&info) };
        let hardware = FRONTEND
            .with_borrow(|state| state.as_ref().is_some_and(|state| state.hardware_requested));
        ensure!(
            game.loaded || !hardware,
            "This libretro core needs hardware rendering. Install a software-rendering core for this system."
        );
        ensure!(game.loaded, "The libretro core could not open this game.");
        unsafe { (game.core.set_controller)(0, JOYPAD) };
        let mut av = AvInfo::default();
        unsafe { (game.core.av_info)(&mut av) };
        ensure!(
            (1.0..=240.0).contains(&av.timing.fps),
            "The libretro core reported an invalid frame rate."
        );
        FRONTEND.with_borrow_mut(|state| {
            if let Some(state) = state {
                state.geometry = av.geometry;
            }
        });
        game.interval = Duration::from_secs_f64(1.0 / av.timing.fps);
        let rate = if (8_000.0..=192_000.0).contains(&av.timing.sample_rate) {
            av.timing.sample_rate.round() as u32
        } else {
            0
        };
        game.io = GameIo::open(rate).ok();
        game.restore_save()?;
        game.next_frame = Instant::now();
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        Ok(game)
    }

    fn restore_save(&self) -> Result<()> {
        let size = unsafe { (self.core.memory_size)(SAVE_RAM) };
        let data = unsafe { (self.core.memory_data)(SAVE_RAM) };
        let save = self.rom.save_dir.join("cartridge.srm");
        if size > 0 && !data.is_null() && save.is_file() {
            let file_size = std::fs::metadata(&save)?.len();
            ensure!(
                file_size == size as u64,
                "The local cartridge save is incompatible with this core."
            );
            let bytes = std::fs::read(save)?;
            ensure!(
                bytes.len() == size,
                "The local cartridge save changed while opening the game."
            );
            unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), data, size) };
        }
        Ok(())
    }

    pub fn save(&self) -> Result<()> {
        let size = unsafe { (self.core.memory_size)(SAVE_RAM) };
        let data = unsafe { (self.core.memory_data)(SAVE_RAM) };
        if size != 0 && !data.is_null() {
            let bytes = unsafe { std::slice::from_raw_parts(data, size) };
            crate::write_config(&self.rom.save_dir.join("cartridge.srm"), bytes)?;
        }
        Ok(())
    }

    pub fn show(&mut self, ui: &mut Ui) -> bool {
        let (focused, escape, moved, mut buttons) = ui.input(|input| {
            let mut buttons = 0;
            for (id, key) in [
                Key::Z,
                Key::A,
                Key::Backspace,
                Key::Enter,
                Key::ArrowUp,
                Key::ArrowDown,
                Key::ArrowLeft,
                Key::ArrowRight,
                Key::X,
                Key::S,
                Key::Q,
                Key::W,
                Key::E,
                Key::R,
            ]
            .into_iter()
            .enumerate()
            {
                if input.key_down(key) {
                    buttons |= 1 << id;
                }
            }
            (
                input.focused,
                input.key_pressed(Key::Escape),
                input.pointer.delta() != egui::Vec2::ZERO,
                buttons,
            )
        });
        let now = Instant::now();
        if moved {
            self.controls_until = now + Duration::from_secs(3);
        }
        if focused {
            let (controller, exit) = self.io.as_mut().map_or((0, false), GameIo::input);
            if escape || exit {
                return true;
            }
            buttons |= controller;
            FRONTEND.with_borrow_mut(|state| {
                if let Some(state) = state {
                    state.buttons = buttons;
                }
            });
            for _ in 0..4 {
                if self.next_frame > now {
                    break;
                }
                unsafe { (self.core.run)() };
                self.next_frame += self.interval;
            }
            if self.next_frame <= now {
                self.next_frame = now + self.interval;
            }
        } else {
            self.next_frame = now;
            if let Some(io) = &self.io {
                io.clear_audio();
            }
        }

        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
        let mut aspect = 0.0;
        let shutdown = FRONTEND.with_borrow_mut(|state| {
            let Some(state) = state else { return true };
            if let Some(io) = &self.io {
                io.audio(&state.audio);
            }
            state.audio.clear();
            if state.dirty {
                let image = egui::ColorImage::new(state.size, state.pixels.clone());
                if let Some(texture) = &mut self.texture {
                    texture.set(image, TextureOptions::NEAREST);
                } else {
                    self.texture = Some(ui.ctx().load_texture(
                        "libretro frame",
                        image,
                        TextureOptions::NEAREST,
                    ));
                }
                state.dirty = false;
            }
            aspect = state.geometry.aspect;
            state.shutdown
        });
        if shutdown {
            return true;
        }
        if let Some(texture) = &self.texture {
            if !aspect.is_finite() || aspect <= 0.0 {
                let size = texture.size_vec2();
                aspect = size.x / size.y;
            }
            let width = rect.width().min(rect.height() * aspect);
            let image = Rect::from_center_size(rect.center(), vec2(width, width / aspect));
            ui.painter().image(
                texture.id(),
                image,
                Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        if now < self.controls_until {
            let mut exit = false;
            egui::Area::new(egui::Id::unique("game-controls"))
                .fixed_pos(rect.left_top() + vec2(18.0, 18.0))
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(Color32::from_black_alpha(216))
                        .corner_radius(9)
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if ui.button("Exit game (Esc)").clicked() {
                                    exit = true;
                                }
                                ui.label(&self.title);
                            });
                            if now - self.opened < Duration::from_secs(4) {
                                ui.label("Arrow keys · Z / X · Enter to start");
                                if !self.io.as_ref().is_some_and(GameIo::has_audio) {
                                    ui.label("Game audio is unavailable");
                                }
                            }
                        });
                });
            if exit {
                return true;
            }
            ui.ctx().request_repaint_after(self.controls_until - now);
        } else if focused {
            ui.ctx().set_cursor_icon(egui::CursorIcon::None);
        }
        if focused {
            ui.ctx()
                .request_repaint_after(self.next_frame.saturating_duration_since(Instant::now()));
        }
        false
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        unsafe {
            if self.loaded {
                (self.core.unload)();
            }
            (self.core.deinit)();
        }
        FRONTEND.set(None);
    }
}

fn path_string(path: &Path) -> Result<CString> {
    Ok(CString::new(path.as_os_str().as_encoded_bytes())?)
}
