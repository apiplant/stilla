//! SDL2 is loaded only for game audio and controllers. egui owns the window.
use std::ffi::{c_char, c_int, c_void};
use std::ptr;

use anyhow::Result;

type Controller = *mut c_void;

#[repr(C)]
struct AudioSpec {
    frequency: c_int,
    format: u16,
    channels: u8,
    silence: u8,
    samples: u16,
    padding: u16,
    size: u32,
    callback: Option<unsafe extern "C" fn(*mut c_void, *mut u8, c_int)>,
    userdata: *mut c_void,
}

struct Api {
    _library: libloading::Library,
    init: unsafe extern "C" fn(u32) -> c_int,
    quit: unsafe extern "C" fn(u32),
    hint: unsafe extern "C" fn(*const c_char, *const c_char) -> c_int,
    open_audio:
        unsafe extern "C" fn(*const c_char, c_int, *const AudioSpec, *mut AudioSpec, c_int) -> u32,
    close_audio: unsafe extern "C" fn(u32),
    pause_audio: unsafe extern "C" fn(u32, c_int),
    queue_audio: unsafe extern "C" fn(u32, *const c_void, u32) -> c_int,
    queued_audio: unsafe extern "C" fn(u32) -> u32,
    clear_audio: unsafe extern "C" fn(u32),
    poll_event: unsafe extern "C" fn(*mut c_void) -> c_int,
    count: unsafe extern "C" fn() -> c_int,
    is_controller: unsafe extern "C" fn(c_int) -> c_int,
    open_controller: unsafe extern "C" fn(c_int) -> Controller,
    close_controller: unsafe extern "C" fn(Controller),
    attached: unsafe extern "C" fn(Controller) -> c_int,
    button: unsafe extern "C" fn(Controller, c_int) -> u8,
    axis: unsafe extern "C" fn(Controller, c_int) -> i16,
}

impl Api {
    fn load() -> Result<Self> {
        let library = unsafe { libloading::Library::new("libSDL2-2.0.so.0") }?;
        macro_rules! symbol {
            ($name:literal) => {
                unsafe { *library.get(concat!("SDL_", $name, "\0").as_bytes())? }
            };
        }
        Ok(Self {
            init: symbol!("InitSubSystem"),
            quit: symbol!("QuitSubSystem"),
            hint: symbol!("SetHint"),
            open_audio: symbol!("OpenAudioDevice"),
            close_audio: symbol!("CloseAudioDevice"),
            pause_audio: symbol!("PauseAudioDevice"),
            queue_audio: symbol!("QueueAudio"),
            queued_audio: symbol!("GetQueuedAudioSize"),
            clear_audio: symbol!("ClearQueuedAudio"),
            poll_event: symbol!("PollEvent"),
            count: symbol!("NumJoysticks"),
            is_controller: symbol!("IsGameController"),
            open_controller: symbol!("GameControllerOpen"),
            close_controller: symbol!("GameControllerClose"),
            attached: symbol!("GameControllerGetAttached"),
            button: symbol!("GameControllerGetButton"),
            axis: symbol!("GameControllerGetAxis"),
            _library: library,
        })
    }
}

const AUDIO: u32 = 0x10;
const CONTROLLER: u32 = 0x2000;
const AUDIO_S16_NATIVE: u16 = if cfg!(target_endian = "little") {
    0x8010
} else {
    0x9010
};

pub struct GameIo {
    api: Api,
    subsystems: u32,
    audio: u32,
    audio_limit: u32,
    controller: Controller,
}

impl GameIo {
    pub fn open(rate: u32) -> Result<Self> {
        let api = Api::load()?;
        let mut io = Self {
            api,
            subsystems: 0,
            audio: 0,
            audio_limit: rate * 4 / 8,
            controller: ptr::null_mut(),
        };
        unsafe {
            (io.api.hint)(
                c"SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS".as_ptr(),
                c"1".as_ptr(),
            );
            if (io.api.init)(CONTROLLER) == 0 {
                io.subsystems |= CONTROLLER;
            }
            if rate != 0 && (io.api.init)(AUDIO) == 0 {
                io.subsystems |= AUDIO;
                let desired = AudioSpec {
                    frequency: rate as c_int,
                    format: AUDIO_S16_NATIVE,
                    channels: 2,
                    silence: 0,
                    samples: 512,
                    padding: 0,
                    size: 0,
                    callback: None,
                    userdata: ptr::null_mut(),
                };
                io.audio = (io.api.open_audio)(ptr::null(), 0, &desired, ptr::null_mut(), 0);
                if io.audio != 0 {
                    (io.api.pause_audio)(io.audio, 0);
                }
            }
        }
        Ok(io)
    }

    pub fn has_audio(&self) -> bool {
        self.audio != 0
    }

    pub fn audio(&self, samples: &[i16]) {
        if self.has_audio() && !samples.is_empty() {
            unsafe {
                if (self.api.queued_audio)(self.audio) > self.audio_limit {
                    (self.api.clear_audio)(self.audio);
                }
                (self.api.queue_audio)(
                    self.audio,
                    samples.as_ptr().cast(),
                    std::mem::size_of_val(samples) as u32,
                );
            }
        }
    }

    pub fn clear_audio(&self) {
        if self.has_audio() {
            unsafe { (self.api.clear_audio)(self.audio) };
        }
    }

    pub fn input(&mut self) -> (u16, bool) {
        if self.subsystems & CONTROLLER == 0 {
            return (0, false);
        }
        unsafe {
            // The SDL2 event union fits in this aligned buffer on Linux.
            let mut event = [0_u64; 16];
            while (self.api.poll_event)(event.as_mut_ptr().cast()) != 0 {}
            if !self.controller.is_null() && (self.api.attached)(self.controller) == 0 {
                (self.api.close_controller)(self.controller);
                self.controller = ptr::null_mut();
            }
            if self.controller.is_null() {
                for index in 0..(self.api.count)() {
                    if (self.api.is_controller)(index) != 0 {
                        self.controller = (self.api.open_controller)(index);
                        if !self.controller.is_null() {
                            break;
                        }
                    }
                }
            }
            if self.controller.is_null() {
                return (0, false);
            }
            // Retropad uses the physical button positions, including on Xbox-layout pads.
            let button = |id| (self.api.button)(self.controller, id) != 0;
            let axis = |id| (self.api.axis)(self.controller, id);
            let mut mask = 0;
            for (retro, sdl) in [0, 2, 4, 6, 11, 12, 13, 14, 1, 3, 9, 10]
                .into_iter()
                .enumerate()
            {
                if button(sdl) {
                    mask |= 1 << retro;
                }
            }
            for (retro, active) in [
                (4, axis(1) < -16_000),
                (5, axis(1) > 16_000),
                (6, axis(0) < -16_000),
                (7, axis(0) > 16_000),
                (12, axis(4) > 16_000),
                (13, axis(5) > 16_000),
                (14, button(7)),
                (15, button(8)),
            ] {
                if active {
                    mask |= 1 << retro;
                }
            }
            (mask, button(5) || (button(4) && button(6)))
        }
    }
}

impl Drop for GameIo {
    fn drop(&mut self) {
        unsafe {
            if !self.controller.is_null() {
                (self.api.close_controller)(self.controller);
            }
            if self.has_audio() {
                (self.api.close_audio)(self.audio);
            }
            (self.api.quit)(self.subsystems);
        }
    }
}
