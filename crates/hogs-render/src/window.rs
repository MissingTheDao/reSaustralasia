//! What is drawn into a window. A picture that cannot be had just now (a window that was put away, a locked screen, a monitor that is off) is
//! no fault: it is left out, and the next one is tried again, with a surface made anew if it has to be.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use retro_wgpu::present::WindowHandles;
use retro_wgpu::readback::{readback_finish, readback_start};
use retro_wgpu::wgpu::{self, rwh, CurrentSurfaceTexture as Answer};
use retro_wgpu::{Backend, Gpu, GpuOptions, Image, Renderer};

use crate::hud::art::LONGEST_SHEET;

/// Why there is no picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loss {
    /// None came in time.
    Late,
    /// The window cannot be seen.
    Covered,
    /// The surface no longer fits the window.
    Outdated,
    /// The surface is gone.
    Gone,
    /// The card refused.
    Refused,
    /// The window has no size.
    Nothing,
}

impl Loss {
    pub const ALL: [(&'static str, Loss); 6] =
        [("late", Loss::Late), ("covered", Loss::Covered), ("outdated", Loss::Outdated), ("gone", Loss::Gone), ("refused", Loss::Refused), ("nothing", Loss::Nothing)];

    fn cure(self) -> Cure {
        match self {
            Loss::Late | Loss::Covered | Loss::Nothing => Cure::Wait,
            Loss::Outdated | Loss::Refused => Cure::Fit,
            Loss::Gone => Cure::MakeAnew,
        }
    }
}

/// What helps against it, before the same picture is tried once more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cure {
    Wait,
    /// The surface is told again how large it is.
    Fit,
    MakeAnew,
}

/// Since when no picture could be shown.
#[derive(Debug, Clone, Copy)]
pub struct Dark {
    pub since: Instant,
    pub loss: Loss,
    /// When the surface was made anew last.
    made: Instant,
}

/// The display for the graphics library, which asks for something that can be sent.
#[derive(Debug)]
struct Display(rwh::RawDisplayHandle);
// SAFETY: only an address; whoever opens the window keeps the display alive longer.
unsafe impl Send for Display {}
unsafe impl Sync for Display {}
impl rwh::HasDisplayHandle for Display {
    fn display_handle(&self) -> Result<rwh::DisplayHandle<'_>, rwh::HandleError> {
        // SAFETY: as above.
        Ok(unsafe { rwh::DisplayHandle::borrow_raw(self.0) })
    }
}

/// What the card or its driver has refused. The library tells it in between; the picture it happened in is lost as a whole.
#[derive(Default)]
struct Faults {
    count: AtomicU64,
    /// The first one, until somebody has asked for it.
    first: Mutex<Option<String>>,
}

impl Faults {
    fn add(&self, fault: &str) {
        if self.count.fetch_add(1, Ordering::Relaxed) == 0 {
            if let Ok(mut first) = self.first.lock() {
                *first = Some(fault.split_whitespace().collect::<Vec<_>>().join(" "));
            }
        }
    }

    fn count(&self) -> u64 {
        self.count.load(Ordering::Relaxed)
    }

    fn take(&self) -> Option<String> {
        self.first.lock().ok()?.take()
    }
}

pub struct WindowTarget {
    pub gpu: Gpu,
    handles: WindowHandles,
    /// Nothing while a new one could not be made.
    surface: Option<wgpu::Surface<'static>>,
    config: wgpu::SurfaceConfiguration,
    has_size: bool,
    dark: Option<Dark>,
    /// The card itself is gone, and everything on it.
    is_card_gone: Arc<AtomicBool>,
    faults: Arc<Faults>,
    /// For tests: this instead of pictures, until then.
    pretended: Option<(Loss, Instant)>,
}

/// # Safety
/// The window has to live longer than the surface.
unsafe fn surface(instance: &wgpu::Instance, handles: WindowHandles) -> Result<wgpu::Surface<'static>, String> {
    let target = wgpu::SurfaceTargetUnsafe::RawHandle { raw_display_handle: Some(handles.display), raw_window_handle: handles.window };
    unsafe { instance.create_surface_unsafe(target) }.map_err(|e| e.to_string())
}

/// With OpenGL a picture always waits for the screen on Linux, unless the driver is told otherwise before it is loaded. What the player has set counts.
fn do_not_wait_in_the_driver() {
    for (name, value) in [("vblank_mode", "0"), ("__GL_SYNC_TO_VBLANK", "0")] {
        if cfg!(unix) && std::env::var_os(name).is_none() {
            // SAFETY: no other thread runs yet, as `Screen::open` demands.
            unsafe { std::env::set_var(name, value) };
        }
    }
}

fn mode(waits: bool) -> wgpu::PresentMode {
    if waits { wgpu::PresentMode::AutoVsync } else { wgpu::PresentMode::AutoNoVsync }
}

/// Whether a card on which no picture has more points to a side than this can hold the sheets of the game. It is asked before anything is shown, for it
/// would refuse them one by one in the middle of the game otherwise.
fn has_room(longest: u32) -> Result<(), String> {
    if longest >= LONGEST_SHEET {
        return Ok(());
    }
    Err(format!("this graphics card is too old: it takes pictures of up to {longest} points to a side, and the game needs {LONGEST_SHEET}"))
}

impl WindowTarget {
    /// Nothing is shown before [`WindowTarget::begin`].
    ///
    /// # Safety
    /// The window has to live longer than this, and no other thread may run yet.
    pub unsafe fn open(backend: Backend, handles: WindowHandles, size: (u32, u32), waits: bool, options: &GpuOptions) -> Result<WindowTarget, String> {
        let failed = |e: String| format!("{backend:?}: {e}");
        if backend == Backend::Gl && !waits {
            do_not_wait_in_the_driver();
        }
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: backend.wgpu(),
            display: Some(Box::new(Display(handles.display))),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        // SAFETY: the caller keeps the window.
        let surface = unsafe { surface(&instance, handles) }.map_err(failed)?;
        let gpu = Gpu::create(instance, backend, Some(&surface), options)?;
        has_room(gpu.device.limits().max_texture_dimension_2d).map_err(failed)?;
        let mut config = surface.get_default_config(&gpu.adapter, size.0.max(1), size.1.max(1)).ok_or_else(|| failed("this card cannot draw into the window".into()))?;
        // The game reckons with colours as the screen shows them.
        let formats = surface.get_capabilities(&gpu.adapter).formats;
        let wanted = [wgpu::TextureFormat::Bgra8Unorm, wgpu::TextureFormat::Rgba8Unorm].into_iter().find(|format| formats.contains(format));
        if let Some(format) = wanted.or_else(|| formats.iter().copied().find(|format| !format.is_srgb())) {
            config.format = format;
        }
        config.present_mode = mode(waits);
        let faults = Arc::new(Faults::default());
        let hear = faults.clone();
        gpu.device.on_uncaptured_error(Arc::new(move |fault: wgpu::Error| hear.add(&fault.to_string())));
        let is_card_gone = Arc::new(AtomicBool::new(false));
        let tell = is_card_gone.clone();
        gpu.device.set_device_lost_callback(move |reason, _| {
            if reason != wgpu::DeviceLostReason::Destroyed {
                tell.store(true, Ordering::Relaxed);
            }
        });
        Ok(WindowTarget { gpu, handles, surface: Some(surface), config, has_size: size.0 > 0 && size.1 > 0, dark: None, is_card_gone, faults, pretended: None })
    }

    /// Whether what was drawn can be drawn at all. Nobody sees it. A driver may lack something that comes to light only here: that of Wine for
    /// Direct3D 12 cannot translate every program for the card.
    pub fn try_out(&mut self, renderer: &mut Renderer) -> Result<(), String> {
        let nowhere = self.nowhere();
        self.draw(renderer, Some(&nowhere), false)?;
        self.faults.take().map_or(Ok(()), |fault| Err(format!("{:?}: {fault}", self.gpu.backend)))
    }

    pub fn begin(&mut self) {
        self.fit();
    }

    /// The first thing that was refused, once.
    pub fn take_fault(&self) -> Option<String> {
        self.faults.take()
    }

    /// Somewhere to draw where nobody looks.
    fn nowhere(&self) -> wgpu::Texture {
        self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("a picture nobody sees"),
            size: wgpu::Extent3d { width: self.config.width, height: self.config.height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
    }

    /// Brings everything to the card, and draws if there is something to draw into. With `keep` the picture comes back.
    fn draw(&self, renderer: &mut Renderer, into: Option<&wgpu::Texture>, keep: bool) -> Result<Option<Image>, String> {
        let before = self.faults.count();
        let mut commands = self.gpu.device.create_command_encoder(&Default::default());
        if let Some(texture) = into {
            renderer.encode(&self.gpu, &mut commands, &texture.create_view(&Default::default()), (texture.width(), texture.height()));
        }
        let back = if keep { renderer.final_image().map(|image| readback_start(&self.gpu, &mut commands, image)) } else { None };
        renderer.end_frame();
        // Without a picture, too: what waits to be brought to the card would pile up otherwise.
        self.gpu.queue.submit([commands.finish()]);
        if self.faults.count() != before {
            // It was refused as a whole, with all that waited.
            self.gpu.queue.submit([]);
        }
        back.map(|back| readback_finish(&self.gpu, back)).transpose()
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    pub fn dark(&self) -> Option<Dark> {
        self.dark
    }

    pub fn pretend(&mut self, loss: Loss, lasts: Duration) {
        self.pretended = Some((loss, Instant::now() + lasts));
    }

    pub fn wait_for_screen(&mut self, on: bool) {
        if self.config.present_mode != mode(on) {
            self.config.present_mode = mode(on);
            self.fit();
        }
    }

    /// Without a size the old one stays, and there are no pictures.
    pub fn resize(&mut self, (width, height): (u32, u32)) {
        self.has_size = width > 0 && height > 0;
        if self.has_size {
            (self.config.width, self.config.height) = (width, height);
            self.fit();
        }
    }

    fn fit(&mut self) {
        if let Some(surface) = &self.surface {
            surface.configure(&self.gpu.device, &self.config);
        }
    }

    fn make_anew(&mut self) {
        // The old one has to go first: a window has only one.
        self.surface = None;
        // SAFETY: the window lives longer, as `open` demands.
        let new = unsafe { surface(&self.gpu.instance, self.handles) }.ok();
        self.surface = new.filter(|new| new.get_capabilities(&self.gpu.adapter).formats.contains(&self.config.format));
        self.fit();
    }

    fn ask(&mut self) -> Result<wgpu::SurfaceTexture, Loss> {
        if !self.has_size {
            return Err(Loss::Nothing);
        }
        if let Some((loss, until)) = self.pretended {
            if Instant::now() < until {
                return Err(loss);
            }
            self.pretended = None;
        }
        match self.surface.as_ref().map(|surface| surface.get_current_texture()) {
            Some(Answer::Success(picture) | Answer::Suboptimal(picture)) => Ok(picture),
            Some(Answer::Timeout) => Err(Loss::Late),
            Some(Answer::Occluded) => Err(Loss::Covered),
            Some(Answer::Outdated) => Err(Loss::Outdated),
            Some(Answer::Validation) => Err(Loss::Refused),
            Some(Answer::Lost) | None => Err(Loss::Gone),
        }
    }

    /// Somewhere to draw. Nothing if that cannot be had now.
    fn picture(&mut self) -> Option<wgpu::SurfaceTexture> {
        /// If nothing else helps a new surface is made so often, too.
        const PATIENCE: Duration = Duration::from_secs(1);
        let first = self.ask();
        let found = match first {
            Err(loss) => {
                let now = Instant::now();
                let is_overdue = self.dark.is_some_and(|dark| now - dark.made >= PATIENCE);
                let cure = if is_overdue && loss != Loss::Nothing { Cure::MakeAnew } else { loss.cure() };
                // One that is gone is not made anew for every picture that is missing.
                let cure = if cure == Cure::MakeAnew && self.dark.is_some() && !is_overdue { Cure::Wait } else { cure };
                let made = if cure == Cure::MakeAnew { now } else { self.dark.map_or(now, |dark| dark.made) };
                self.dark = Some(Dark { since: self.dark.map_or(now, |dark| dark.since), loss, made });
                match cure {
                    Cure::Wait => Err(loss),
                    Cure::Fit => {
                        self.fit();
                        self.ask()
                    }
                    Cure::MakeAnew => {
                        self.make_anew();
                        self.ask()
                    }
                }
            }
            found => found,
        };
        if found.is_ok() {
            self.dark = None;
        }
        found.ok()
    }

    /// Shows what was drawn, or leaves it out if there is no picture to be had; [`WindowTarget::dark`] says so then. With `keep` it comes back either way.
    pub fn show(&mut self, renderer: &mut Renderer, keep: bool) -> Result<Option<Image>, String> {
        /// So long the program waits where otherwise the screen would make it wait.
        const REST: Duration = Duration::from_millis(20);
        if self.is_card_gone.load(Ordering::Relaxed) {
            return Err("the graphics card was taken away from the game, perhaps because its driver was started anew".into());
        }
        let picture = self.picture();
        let nowhere = (picture.is_none() && keep).then(|| self.nowhere());
        let image = self.draw(renderer, picture.as_ref().map(|picture| &picture.texture).or(nowhere.as_ref()), keep)?;
        match picture {
            Some(picture) => self.gpu.queue.present(picture),
            None => std::thread::sleep(REST),
        }
        Ok(image)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_without_room_for_the_sheets_is_told_apart() {
        assert_eq!((has_room(8192), has_room(16384)), (Ok(()), Ok(())));
        let words = has_room(4096).unwrap_err();
        assert!(words.contains("4096") && words.contains("8192"), "{words}");
    }

    #[test]
    fn every_loss_has_its_cure() {
        let cures = Loss::ALL.map(|(_, loss)| loss.cure());
        assert_eq!(cures, [Cure::Wait, Cure::Wait, Cure::Fit, Cure::MakeAnew, Cure::Fit, Cure::Wait]);
    }
}
