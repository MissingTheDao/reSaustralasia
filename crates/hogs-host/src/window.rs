//! The window. The only place that talks to SDL.

use crate::choices::Language;
use crate::mouse::Mouse;
use crate::shape::Shape;
use hogs_render::present::WindowHandles;
use sdl3_sys::everything::*;
use std::ffi::{c_char, c_void, CStr, CString};
use std::num::NonZeroIsize;
use std::path::PathBuf;
use std::ptr::{null, null_mut, NonNull};
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};

pub struct Window {
    window: *mut SDL_Window,
    /// Its size while it is an ordinary one.
    size: (u32, u32),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Events {
    pub close: bool,
    pub resized: bool,
    /// A file or a folder that was dropped onto the window.
    pub dropped: Option<PathBuf>,
    /// Where it is, in pixels of the window. Without anything new that is wrong.
    pub mouse: Mouse,
    /// The window has come to the front, or gone.
    pub focus: Option<bool>,
}

fn failed(what: &str) -> String {
    // SAFETY: SDL gives a text that is valid until the next call.
    format!("{what}: {}", unsafe { CStr::from_ptr(SDL_GetError()) }.to_string_lossy())
}

/// The window that is open, for a fault that has to be told in front of it.
static OPEN: AtomicPtr<SDL_Window> = AtomicPtr::new(null_mut());

/// Shows the player what is wrong, and waits until it was read. Without a display nothing happens.
pub fn show_trouble(what: &str) {
    let Ok(words) = CString::new(what) else { return };
    // SAFETY: both texts live long enough. The window is there as long as it stands in `OPEN`, and is touched only by its own thread; every other
    // one shows the box without it.
    unsafe {
        let window = if SDL_IsMainThread() { OPEN.load(Ordering::Relaxed) } else { null_mut() };
        if !window.is_null() {
            // Whatever fills the screen would cover the box, and the game would seem to hang.
            SDL_SetWindowFullscreen(window, false);
        }
        SDL_ShowSimpleMessageBox(SDL_MESSAGEBOX_ERROR, c"reSaustralasia".as_ptr(), words.as_ptr(), window);
    }
}

impl Window {
    /// The same in front of the game's own window, which goes on afterwards.
    pub fn tell(&self, what: &str) {
        let Ok(words) = CString::new(what) else { return };
        // SAFETY: both texts live long enough, and the window is open.
        unsafe { SDL_ShowSimpleMessageBox(SDL_MESSAGEBOX_WARNING, c"reSaustralasia".as_ptr(), words.as_ptr(), self.window) };
    }
}

/// The language of the player's system, as far as it is one of ours. English for all others.
pub fn language_of_system() -> Language {
    let mut count = 0;
    // SAFETY: SDL gives a list of so many languages, or null; it is given back once.
    unsafe {
        let languages = SDL_GetPreferredLocales(&mut count);
        let first = if languages.is_null() || count == 0 { Vec::new() } else { CStr::from_ptr((**languages).language).to_bytes().to_vec() };
        SDL_free(languages.cast());
        Language::of_code(&first)
    }
}

/// SDL calls this exactly once for every question, on any thread.
unsafe extern "C" fn folder_chosen(tell: *mut c_void, folders: *const *const c_char, _: i32) {
    // SAFETY: it was made by `ask_for_folder` for this one call. The list ends with null, and is null itself if something went wrong.
    unsafe {
        let tell = Box::from_raw(tell.cast::<Sender<Option<PathBuf>>>());
        let folder = if folders.is_null() || (*folders).is_null() { None } else { Some(path_of(*folders)) };
        // Nobody listens any more if the window has been closed.
        let _ = tell.send(folder);
    }
}

/// # Safety
/// A text of SDL's that is valid now.
unsafe fn path_of(text: *const c_char) -> PathBuf {
    PathBuf::from(unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned())
}

impl Window {
    /// Only on the main thread, and one at a time.
    pub fn open(shape: Shape) -> Result<Self, String> {
        // SAFETY: plain calls into SDL from the main thread; the results are checked.
        unsafe {
            if !SDL_Init(SDL_INIT_VIDEO) {
                return Err(failed("no display"));
            }
            let mut flags = SDL_WINDOW_RESIZABLE | SDL_WINDOW_HIGH_PIXEL_DENSITY;
            if shape.is_borderless {
                flags |= SDL_WINDOW_FULLSCREEN;
            }
            if shape.is_maximised {
                flags |= SDL_WINDOW_MAXIMIZED;
            }
            let size = shape.size;
            let window = SDL_CreateWindow(c"reSaustralasia".as_ptr(), size.0 as i32, size.1 as i32, flags);
            if window.is_null() {
                let error = failed("no window");
                SDL_Quit();
                return Err(error);
            }
            SDL_SyncWindow(window);
            OPEN.store(window, Ordering::Relaxed);
            Ok(Window { window, size })
        }
    }

    /// What the renderer needs to draw into the window. Good as long as the window lives.
    pub fn handles(&self) -> Result<WindowHandles, String> {
        // SAFETY: the window lives; SDL answers with null or 0 for what it does not have.
        unsafe {
            let properties = SDL_GetWindowProperties(self.window);
            let pointer = |name: *const c_char| -> Option<NonNull<c_void>> { NonNull::new(SDL_GetPointerProperty(properties, name, null_mut())) };
            let number = |name: *const c_char| SDL_GetNumberProperty(properties, name, 0);
            let kind = CStr::from_ptr(SDL_GetCurrentVideoDriver()).to_string_lossy();
            let handles = match &*kind {
                "wayland" => pointer(SDL_PROP_WINDOW_WAYLAND_DISPLAY_POINTER)
                    .zip(pointer(SDL_PROP_WINDOW_WAYLAND_SURFACE_POINTER))
                    .map(|(display, surface)| WindowHandles::wayland(display, surface)),
                "x11" => pointer(SDL_PROP_WINDOW_X11_DISPLAY_POINTER).map(|display| {
                    WindowHandles::xlib(Some(display), number(SDL_PROP_WINDOW_X11_SCREEN_NUMBER) as i32, number(SDL_PROP_WINDOW_X11_WINDOW_NUMBER) as u64)
                }),
                "windows" => {
                    let address = |name| pointer(name).and_then(|p| NonZeroIsize::new(p.as_ptr() as isize));
                    address(SDL_PROP_WINDOW_WIN32_HWND_POINTER).map(|window| WindowHandles::win32(window, address(SDL_PROP_WINDOW_WIN32_INSTANCE_POINTER)))
                }
                _ => None,
            };
            handles.ok_or_else(|| format!("nothing can be drawn into a window of the kind \"{kind}\""))
        }
    }

    /// In pixels. A window that was put away may have none.
    pub fn size(&self) -> (u32, u32) {
        let (mut width, mut height) = (0, 0);
        // SAFETY: the window lives.
        unsafe { SDL_GetWindowSizeInPixels(self.window, &mut width, &mut height) };
        (width.max(0) as u32, height.max(0) as u32)
    }

    /// Whether it is in front, so that keys and pads are meant for it.
    pub fn is_active(&self) -> bool {
        self.is(SDL_WINDOW_INPUT_FOCUS)
    }

    fn is(&self, flag: SDL_WindowFlags) -> bool {
        // SAFETY: the window lives.
        unsafe { SDL_GetWindowFlags(self.window) & flag != 0 }
    }

    pub fn shape(&self) -> Shape {
        Shape { size: self.size, is_borderless: self.is(SDL_WINDOW_FULLSCREEN), is_maximised: self.is(SDL_WINDOW_MAXIMIZED) }
    }

    /// Fills the screen, or no longer does.
    pub fn set_borderless(&mut self, on: bool) {
        if on != self.is(SDL_WINDOW_FULLSCREEN) {
            // SAFETY: the window lives. If the system refuses, everything stays as it is.
            unsafe { SDL_SetWindowFullscreen(self.window, on) };
        }
    }

    /// What Alt and Enter do.
    pub fn turn_borderless(&mut self) {
        self.set_borderless(!self.is(SDL_WINDOW_FULLSCREEN));
    }

    pub fn put_away(&self) {
        // SAFETY: the window lives.
        unsafe { SDL_MinimizeWindow(self.window) };
    }

    pub fn bring_back(&self) {
        // SAFETY: the window lives.
        unsafe {
            SDL_RestoreWindow(self.window);
            SDL_RaiseWindow(self.window);
        }
    }

    /// Opens the system's question for a folder. The answer is none if the player wants none; it comes only while events are asked for.
    pub fn ask_for_folder(&self) -> Receiver<Option<PathBuf>> {
        let (tell, answer) = channel::<Option<PathBuf>>();
        // SAFETY: the window lives, and `folder_chosen` takes the box back.
        unsafe { SDL_ShowOpenFolderDialog(Some(folder_chosen), Box::into_raw(Box::new(tell)).cast(), self.window, null(), false) };
        answer
    }

    /// The same for a program that installs something.
    pub fn ask_for_program(&self) -> Receiver<Option<PathBuf>> {
        static PROGRAMS: Filters = Filters([SDL_DialogFileFilter { name: c"GOG".as_ptr(), pattern: c"exe".as_ptr() }]);
        let (tell, answer) = channel::<Option<PathBuf>>();
        // SAFETY: as above. The list of what is shown lives for ever.
        unsafe { SDL_ShowOpenFileDialog(Some(folder_chosen), Box::into_raw(Box::new(tell)).cast(), self.window, PROGRAMS.0.as_ptr(), 1, null(), false) };
        answer
    }

    fn keep_size(&mut self) {
        if self.is(SDL_WINDOW_FULLSCREEN | SDL_WINDOW_MAXIMIZED | SDL_WINDOW_MINIMIZED) {
            return;
        }
        let (mut width, mut height) = (0, 0);
        // SAFETY: the window lives.
        if unsafe { SDL_GetWindowSize(self.window, &mut width, &mut height) } && width > 0 && height > 0 {
            self.size = (width as u32, height as u32);
        }
    }

    /// Pixels for each unit in which the system says where the mouse is.
    fn density(&self) -> f32 {
        // SAFETY: the window lives. 0 is an error.
        let density = unsafe { SDL_GetWindowPixelDensity(self.window) };
        if density > 0.0 { density } else { 1.0 }
    }

    pub fn show_pointer(&self, on: bool) {
        // SAFETY: a plain call on the main thread.
        unsafe {
            if on != SDL_CursorVisible() {
                if on { SDL_ShowCursor() } else { SDL_HideCursor() };
            }
        }
    }

    /// Everything that has happened since the last question. Alt and Enter are done here.
    pub fn events(&mut self) -> Events {
        let mut events = Events::default();
        let mut event = SDL_Event::default();
        // SAFETY: SDL fills the event in; its kind is part of every event.
        while unsafe { SDL_PollEvent(&mut event) } {
            match unsafe { event.r#type } {
                kind if kind == SDL_EVENT_QUIT.0 || kind == SDL_EVENT_WINDOW_CLOSE_REQUESTED.0 => events.close = true,
                kind if kind == SDL_EVENT_WINDOW_PIXEL_SIZE_CHANGED.0 => events.resized = true,
                kind if kind == SDL_EVENT_WINDOW_RESIZED.0 => self.keep_size(),
                kind if kind == SDL_EVENT_KEY_DOWN.0 => {
                    // SAFETY: this kind of event has a key.
                    let key = unsafe { event.key };
                    if key.scancode == SDL_SCANCODE_RETURN && key.r#mod & SDL_KMOD_ALT != SDL_KMOD_NONE && !key.repeat {
                        self.turn_borderless();
                    }
                }
                kind if kind == SDL_EVENT_WINDOW_FOCUS_GAINED.0 => events.focus = Some(true),
                kind if kind == SDL_EVENT_WINDOW_FOCUS_LOST.0 => events.focus = Some(false),
                kind if kind == SDL_EVENT_MOUSE_MOTION.0 => {
                    // SAFETY: this kind of event has a place.
                    let motion = unsafe { event.motion };
                    (events.mouse.at, events.mouse.has_moved) = ([motion.x, motion.y].map(|v| v * self.density()), true);
                }
                kind if kind == SDL_EVENT_MOUSE_BUTTON_DOWN.0 => {
                    // SAFETY: this kind of event has a button and a place.
                    let button = unsafe { event.button };
                    (events.mouse.at, events.mouse.has_moved) = ([button.x, button.y].map(|v| v * self.density()), true);
                    events.mouse.chose |= i32::from(button.button) == SDL_BUTTON_LEFT;
                    events.mouse.refused |= i32::from(button.button) == SDL_BUTTON_RIGHT;
                }
                kind if kind == SDL_EVENT_MOUSE_WHEEL.0 => {
                    // SAFETY: this kind of event has a way.
                    events.mouse.wheel += unsafe { event.wheel.y }.signum() as i32;
                }
                kind if kind == SDL_EVENT_DROP_FILE.0 => {
                    // SAFETY: this kind of event has a path, or null.
                    unsafe {
                        if !event.drop.data.is_null() {
                            events.dropped = Some(path_of(event.drop.data));
                        }
                    }
                }
                _ => {}
            }
        }
        events
    }
}

/// Only texts that never change.
struct Filters([SDL_DialogFileFilter; 1]);
// SAFETY: nobody writes to them.
unsafe impl Sync for Filters {}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: nobody has the window any more; `Screen` is dropped before it.
        unsafe {
            OPEN.store(null_mut(), Ordering::Relaxed);
            SDL_DestroyWindow(self.window);
            SDL_Quit();
        }
    }
}
