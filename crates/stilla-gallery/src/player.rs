//! Thin bindings to libmpv's versioned client and OpenGL render APIs.
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::{self, NonNull};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail};
use eframe::{egui, egui_glow, glow::HasContext};

type Handle = *mut c_void;
pub type GlProc = Arc<dyn Fn(&CStr) -> *const c_void + Send + Sync>;

// Values from libmpv's public client.h and render.h for ABI 2.
const RENDER_API_TYPE: c_int = 1;
const RENDER_OPENGL_INIT: c_int = 2;
const RENDER_OPENGL_FBO: c_int = 3;
const RENDER_FLIP_Y: c_int = 4;
const RENDER_X11_DISPLAY: c_int = 8;
const RENDER_WAYLAND_DISPLAY: c_int = 9;
const RENDER_BLOCK_FOR_TARGET: c_int = 12;
const FORMAT_STRING: c_int = 1;
const FORMAT_INT64: c_int = 4;
const FORMAT_NODE: c_int = 6;
const FORMAT_NODE_ARRAY: c_int = 7;
const FORMAT_NODE_MAP: c_int = 8;
const FORMAT_FLAG: c_int = 3;
const FORMAT_DOUBLE: c_int = 5;
const EVENT_NONE: c_int = 0;
const EVENT_END_FILE: c_int = 7;
const EVENT_FILE_LOADED: c_int = 8;
const EVENT_PROPERTY_CHANGE: c_int = 22;

pub struct Display {
    pub load_gl: GlProc,
    native: Option<Param>,
}

impl Display {
    pub fn new(load_gl: GlProc, native: Option<raw_window_handle::RawDisplayHandle>) -> Self {
        use raw_window_handle::RawDisplayHandle;
        let native = match native {
            Some(RawDisplayHandle::Xlib(handle)) => handle.display.map(|display| Param {
                kind: RENDER_X11_DISPLAY,
                value: display.as_ptr(),
            }),
            Some(RawDisplayHandle::Wayland(handle)) => Some(Param {
                kind: RENDER_WAYLAND_DISPLAY,
                value: handle.display.as_ptr(),
            }),
            _ => None,
        };
        Self { load_gl, native }
    }
}

#[derive(Clone, Copy)]
#[repr(C)]
struct Param {
    kind: c_int,
    value: Handle,
}

impl Param {
    fn new<T>(kind: c_int, value: &mut T) -> Self {
        Self {
            kind,
            value: (value as *mut T).cast(),
        }
    }

    fn end() -> Self {
        Self {
            kind: 0,
            value: ptr::null_mut(),
        }
    }
}

#[repr(C)]
struct GlInit {
    get_proc: unsafe extern "C" fn(Handle, *const c_char) -> Handle,
    context: Handle,
}

#[repr(C)]
struct Framebuffer {
    fbo: c_int,
    width: c_int,
    height: c_int,
    format: c_int,
}

#[repr(C)]
struct Event {
    id: c_int,
    error: c_int,
    userdata: u64,
    data: Handle,
}

#[repr(C)]
struct Property {
    name: *const c_char,
    format: c_int,
    data: Handle,
}

#[repr(C)]
union NodeValue {
    string: *const c_char,
    flag: c_int,
    integer: i64,
    list: *const NodeList,
}

#[repr(C)]
struct Node {
    value: NodeValue,
    format: c_int,
}

#[repr(C)]
struct NodeList {
    length: c_int,
    values: *const Node,
    keys: *const *const c_char,
}

#[derive(Default)]
pub struct Track {
    pub id: i64,
    pub kind: String,
    pub title: String,
    pub language: String,
    pub codec: String,
    pub channels: i64,
    pub default: bool,
    pub forced: bool,
    pub external: Option<String>,
}

// Property event nodes belong to libmpv until the next wait call. Copy only
// the track fields used by the controls while their values are still valid.
unsafe fn read_tracks(node: &Node) -> Vec<Track> {
    let mut tracks = Vec::new();
    if node.format != FORMAT_NODE_ARRAY {
        return tracks;
    }
    let list = unsafe { &*node.value.list };
    for index in 0..list.length as usize {
        let node = unsafe { &*list.values.add(index) };
        if node.format != FORMAT_NODE_MAP {
            continue;
        }
        let entries = unsafe { &*node.value.list };
        let mut track = Track::default();
        for entry in 0..entries.length as usize {
            let key = unsafe { CStr::from_ptr(*entries.keys.add(entry)) }.to_bytes();
            let value = unsafe { &*entries.values.add(entry) };
            match value.format {
                FORMAT_INT64 => match key {
                    b"id" => track.id = unsafe { value.value.integer },
                    b"demux-channel-count" => track.channels = unsafe { value.value.integer },
                    _ => {}
                },
                FORMAT_FLAG => match key {
                    b"default" => track.default = unsafe { value.value.flag != 0 },
                    b"forced" => track.forced = unsafe { value.value.flag != 0 },
                    _ => {}
                },
                FORMAT_STRING => {
                    let string = || {
                        unsafe { CStr::from_ptr(value.value.string) }
                            .to_string_lossy()
                            .into_owned()
                    };
                    match key {
                        b"type" => track.kind = string(),
                        b"title" => track.title = string(),
                        b"lang" => track.language = string(),
                        b"codec" => track.codec = string(),
                        b"external-filename" => track.external = Some(string()),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        if matches!(track.kind.as_str(), "audio" | "sub") {
            tracks.push(track);
        }
    }
    tracks
}

type Callback = Option<unsafe extern "C" fn(Handle)>;

struct Api {
    create: unsafe extern "C" fn() -> Handle,
    option: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    init: unsafe extern "C" fn(Handle) -> c_int,
    destroy: unsafe extern "C" fn(Handle),
    wakeup: unsafe extern "C" fn(Handle, Callback, Handle),
    wait: unsafe extern "C" fn(Handle, f64) -> *const Event,
    observe: unsafe extern "C" fn(Handle, u64, *const c_char, c_int) -> c_int,
    command: unsafe extern "C" fn(Handle, u64, *const *const c_char) -> c_int,
    error: unsafe extern "C" fn(c_int) -> *const c_char,
    render_create: unsafe extern "C" fn(*mut Handle, Handle, *mut Param) -> c_int,
    render_callback: unsafe extern "C" fn(Handle, Callback, Handle),
    render: unsafe extern "C" fn(Handle, *mut Param) -> c_int,
    render_free: unsafe extern "C" fn(Handle),
    _library: libloading::Library,
}

impl Api {
    fn load() -> Result<Self> {
        // The major soname pins the client/render ABI used by these bindings.
        let library = unsafe { libloading::Library::new("libmpv.so.2") }
            .context("Install libmpv (libmpv2 on Debian or Raspberry Pi OS) to play media")?;
        macro_rules! load {
            ($name:literal) => {
                unsafe { *library.get(concat!("mpv_", $name, "\0").as_bytes())? }
            };
        }
        Ok(Self {
            create: load!("create"),
            option: load!("set_option_string"),
            init: load!("initialize"),
            destroy: load!("terminate_destroy"),
            wakeup: load!("set_wakeup_callback"),
            wait: load!("wait_event"),
            observe: load!("observe_property"),
            command: load!("command_async"),
            error: load!("error_string"),
            render_create: load!("render_context_create"),
            render_callback: load!("render_context_set_update_callback"),
            render: load!("render_context_render"),
            render_free: load!("render_context_free"),
            _library: library,
        })
    }

    fn check(&self, result: c_int) -> Result<()> {
        if result < 0 {
            let description = unsafe { CStr::from_ptr((self.error)(result)) };
            bail!("Playback: {}", description.to_string_lossy());
        }
        Ok(())
    }
}

pub struct Player {
    state: Arc<Mutex<Option<Engine>>>,
    pub position: f64,
    pub duration: Option<f64>,
    pub paused: bool,
    pub looping: bool,
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
    pub subtitle_delay: f64,
    pub subtitle_size: f64,
    pub audio_id: Option<i64>,
    pub subtitle_id: Option<i64>,
    pub tracks: Vec<Track>,
    pub loading: bool,
    pub ended: bool,
    subtitles: Vec<reqwest::Url>,
}

struct Engine {
    api: Api,
    client: NonNull<c_void>,
    render: NonNull<c_void>,
    _context: Box<egui::Context>,
    _gl: Box<GlProc>,
}

// The client API is thread-safe. The renderer is accessed and destroyed only
// on eframe's Glow thread with its GL context current. The mutex permits the
// paint callback to own a reference without lending anything from the UI.
unsafe impl Send for Engine {}

unsafe extern "C" fn repaint(context: Handle) {
    // The callbacks are unregistered before the boxed Context is dropped.
    let context = unsafe { &*context.cast::<egui::Context>() };
    context.request_repaint();
}

unsafe extern "C" fn get_proc(context: Handle, name: *const c_char) -> Handle {
    let loader = unsafe { &*context.cast::<GlProc>() };
    loader(unsafe { CStr::from_ptr(name) }).cast_mut()
}

impl Engine {
    fn open(
        ctx: &egui::Context,
        display: &Display,
        stream: &super::server::Stream,
        start: f64,
        volume: f64,
    ) -> Result<Self> {
        let gl = Box::new(display.load_gl.clone());
        let api = Api::load()?;
        let client =
            NonNull::new(unsafe { (api.create)() }).context("Could not create a player")?;
        let handle = client.as_ptr();
        let volume = volume.clamp(0.0, 100.0).to_string();
        let initialize = || -> Result<NonNull<c_void>> {
            for (name, value) in [
                (c"vo", "libmpv"),
                (c"hwdec", "auto-safe"),
                (c"terminal", "no"),
                (c"config", "no"),
                (c"autoload-files", "no"),
                (c"load-scripts", "no"),
                (c"osc", "no"),
                (c"audio-display", "no"),
                (c"sid", "no"),
                (c"http-header-fields", stream.authorization.as_str()),
                (c"image-display-duration", "inf"),
                (c"volume", volume.as_str()),
            ] {
                let value = CString::new(value)?;
                api.check(unsafe { (api.option)(handle, name.as_ptr(), value.as_ptr()) })?;
            }
            if start.is_finite() && start > 0.0 {
                let start = CString::new(start.to_string())?;
                api.check(unsafe { (api.option)(handle, c"start".as_ptr(), start.as_ptr()) })?;
            }
            api.check(unsafe { (api.init)(handle) })?;
            let mut init = GlInit {
                get_proc,
                context: ptr::from_ref(gl.as_ref()).cast_mut().cast(),
            };
            let mut params = vec![
                Param {
                    kind: RENDER_API_TYPE,
                    value: c"opengl".as_ptr().cast_mut().cast(),
                },
                Param::new(RENDER_OPENGL_INIT, &mut init),
            ];
            if let Some(native) = display.native {
                params.push(native);
            }
            params.push(Param::end());
            let mut render = ptr::null_mut();
            api.check(unsafe { (api.render_create)(&mut render, handle, params.as_mut_ptr()) })?;
            NonNull::new(render).context("Could not initialize the OpenGL video renderer")
        };
        let render = match initialize() {
            Ok(render) => render,
            Err(error) => {
                unsafe { (api.destroy)(handle) };
                return Err(error);
            }
        };
        let mut context = Box::new(ctx.clone());
        let native_context = ptr::from_mut(context.as_mut()).cast();
        unsafe {
            (api.wakeup)(handle, Some(repaint), native_context);
            (api.render_callback)(render.as_ptr(), Some(repaint), native_context);
            for (id, property, format) in [
                (1, c"time-pos", FORMAT_DOUBLE),
                (2, c"duration", FORMAT_DOUBLE),
                (3, c"pause", FORMAT_FLAG),
                (4, c"volume", FORMAT_DOUBLE),
                (5, c"mute", FORMAT_FLAG),
                (6, c"track-list", FORMAT_NODE),
                (7, c"current-tracks/audio/id", FORMAT_INT64),
                (8, c"current-tracks/sub/id", FORMAT_INT64),
                (9, c"speed", FORMAT_DOUBLE),
                (10, c"sub-delay", FORMAT_DOUBLE),
                (11, c"sub-scale", FORMAT_DOUBLE),
                (12, c"loop-file", FORMAT_STRING),
            ] {
                (api.observe)(handle, id, property.as_ptr(), format);
            }
        }
        let engine = Self {
            api,
            client,
            render,
            _context: context,
            _gl: gl,
        };
        engine.command(&["loadfile", stream.url.as_str()])?;
        Ok(engine)
    }

    fn command(&self, args: &[&str]) -> Result<()> {
        let strings = args
            .iter()
            .map(|s| CString::new(*s))
            .collect::<Result<Vec<_>, _>>()?;
        let mut args: Vec<_> = strings.iter().map(|s| s.as_ptr()).collect();
        args.push(ptr::null());
        self.api
            .check(unsafe { (self.api.command)(self.client.as_ptr(), 0, args.as_ptr()) })
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            (self.api.render_callback)(self.render.as_ptr(), None, ptr::null_mut());
            (self.api.wakeup)(self.client.as_ptr(), None, ptr::null_mut());
            (self.api.render_free)(self.render.as_ptr());
            (self.api.destroy)(self.client.as_ptr());
        }
    }
}

impl Player {
    pub fn open(
        ctx: &egui::Context,
        display: &Display,
        stream: super::server::Stream,
        position: f64,
        volume: f64,
    ) -> Result<Self> {
        Ok(Self {
            state: Arc::new(Mutex::new(Some(Engine::open(
                ctx, display, &stream, position, volume,
            )?))),
            position,
            duration: None,
            paused: false,
            looping: false,
            volume: volume.clamp(0.0, 100.0),
            muted: false,
            speed: 1.0,
            subtitle_delay: 0.0,
            subtitle_size: 1.0,
            audio_id: None,
            subtitle_id: None,
            tracks: Vec::new(),
            loading: true,
            ended: false,
            subtitles: stream.subtitles,
        })
    }

    pub fn paint(&self, painter: &egui::Painter, rect: egui::Rect) {
        let state = self.state.clone();
        painter.add(egui::PaintCallback {
            rect,
            callback: Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
                let engine = state.lock().unwrap();
                if let Some(engine) = engine.as_ref() {
                    let [width, height] = info.screen_size_px;
                    let mut framebuffer = Framebuffer {
                        fbo: 0,
                        width: width as c_int,
                        height: height as c_int,
                        format: 0,
                    };
                    let mut flip = 1;
                    let mut no_block = 0; // eframe owns swap timing.
                    let mut params = [
                        Param::new(RENDER_OPENGL_FBO, &mut framebuffer),
                        Param::new(RENDER_FLIP_Y, &mut flip),
                        Param::new(RENDER_BLOCK_FOR_TARGET, &mut no_block),
                        Param::end(),
                    ];
                    unsafe {
                        painter.gl().disable(eframe::glow::SCISSOR_TEST);
                        (engine.api.render)(engine.render.as_ptr(), params.as_mut_ptr());
                    }
                }
            })),
        });
    }

    pub fn poll(&mut self) -> Result<()> {
        let state = self.state.lock().unwrap();
        let Some(engine) = state.as_ref() else {
            return Ok(());
        };
        loop {
            let event = unsafe { &*(engine.api.wait)(engine.client.as_ptr(), 0.0) };
            match event.id {
                EVENT_NONE => return Ok(()),
                EVENT_END_FILE if !event.data.is_null() => {
                    // The first two fields of mpv_event_end_file are reason and error.
                    let reason = unsafe { *event.data.cast::<c_int>() };
                    let error = unsafe { *event.data.cast::<c_int>().add(1) };
                    engine.api.check(error)?;
                    self.ended = true;
                    if reason == 0 {
                        self.position = self.duration.unwrap_or(self.position);
                    }
                }
                EVENT_FILE_LOADED => {
                    self.loading = false;
                    for subtitle in self.subtitles.drain(..) {
                        let _ = engine.command(&["sub-add", subtitle.as_str(), "auto"]);
                    }
                }
                EVENT_PROPERTY_CHANGE if !event.data.is_null() => {
                    let property = unsafe { &*event.data.cast::<Property>() };
                    if property.data.is_null() {
                        match event.userdata {
                            7 => self.audio_id = None,
                            8 => self.subtitle_id = None,
                            _ => {}
                        }
                        continue;
                    }
                    match (event.userdata, property.format) {
                        (1, FORMAT_DOUBLE) => {
                            self.position = unsafe { *property.data.cast::<f64>() }
                        }
                        (2, FORMAT_DOUBLE) => {
                            self.duration = Some(unsafe { *property.data.cast::<f64>() })
                        }
                        (3, FORMAT_FLAG) => {
                            self.paused = unsafe { *property.data.cast::<c_int>() != 0 }
                        }
                        (4, FORMAT_DOUBLE) => self.volume = unsafe { *property.data.cast::<f64>() },
                        (5, FORMAT_FLAG) => {
                            self.muted = unsafe { *property.data.cast::<c_int>() != 0 }
                        }
                        (6, FORMAT_NODE) => {
                            self.tracks = unsafe { read_tracks(&*property.data.cast::<Node>()) }
                        }
                        (7, FORMAT_INT64) => {
                            self.audio_id = Some(unsafe { *property.data.cast::<i64>() })
                        }
                        (8, FORMAT_INT64) => {
                            self.subtitle_id = Some(unsafe { *property.data.cast::<i64>() })
                        }
                        (9, FORMAT_DOUBLE) => self.speed = unsafe { *property.data.cast::<f64>() },
                        (10, FORMAT_DOUBLE) => {
                            self.subtitle_delay = unsafe { *property.data.cast::<f64>() }
                        }
                        (11, FORMAT_DOUBLE) => {
                            self.subtitle_size = unsafe { *property.data.cast::<f64>() }
                        }
                        (12, FORMAT_STRING) => {
                            self.looping = unsafe {
                                CStr::from_ptr(*property.data.cast::<*const c_char>()) == c"inf"
                            };
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    pub fn command(&self, args: &[&str]) {
        if let Some(engine) = self.state.lock().unwrap().as_ref() {
            let _ = engine.command(args);
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // Paint callbacks can still hold references to the slot after this frame.
        self.state.lock().unwrap().take();
    }
}
