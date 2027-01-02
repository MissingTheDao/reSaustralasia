//! Draws what the game wants to show.

#![allow(clippy::precedence)]

pub mod dither;
pub mod hud;
pub mod pages;
pub mod scene;
pub mod window;

use dither::Dither;

/// For whoever draws something of its own between two pages.
pub use retro_wgpu::{Gpu as Card, Renderer as Drawer};
use retro_wgpu::post::output_rect;
use retro_wgpu::present::WindowHandles;
use retro_wgpu::readback::{readback_finish, readback_start};
use retro_wgpu::{
    wgpu, AttrFormat, Backend, Draw, DrawParams, Gpu, GpuOptions, Indices, LayoutId, OutputSettings, PostPass, RenderState, Renderer, Sampler, ScaleFilter, ScaleMode,
    SceneSettings, Semantic, TexFormat, TextureId, Topology, VertexLayout, VertexWriter, Vertices, View,
};
pub use retro_wgpu::{present, Image};
use window::{Dark, Loss, WindowTarget};

pub struct Screen {
    target: Target,
    pub renderer: Renderer,
    layout: LayoutId,
    still: Option<Still>,
    /// What hangs behind the pages, for [`Around::Backdrop`].
    backdrop: Option<Still>,
    /// See [`Screen::keep_shape`].
    keeps_shape: bool,
    /// See [`Screen::smooth_edges`] and [`Screen::make_coarse`].
    is_smooth: bool,
    is_coarse: bool,
    /// What the renderer was told last: its size and how many places a point looks at.
    told: (Option<(u32, u32)>, u32),
    /// The better ways to draw that did not work here, and why.
    pub passed_over: Vec<String>,
}

/// Where the pictures go. There is only one of it.
#[allow(clippy::large_enum_variant)]
enum Target {
    Window(WindowTarget),
    /// Nowhere: for tests and pictures in a file.
    Hidden { gpu: Gpu, picture: wgpu::Texture, size: (u32, u32) },
}

struct Still {
    texture: TextureId,
    size: (u32, u32),
    is_smooth: bool,
    around: Around,
}

/// What a window shows beside a still picture that does not fill it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Around {
    #[default]
    Black,
    /// The colour of its upper left corner, as if it went on.
    Corner([u8; 3]),
    /// See [`Screen::set_backdrop`].
    Backdrop,
}

const OPTIONS: GpuOptions = GpuOptions {
    label: "reSaustralasia",
    power: wgpu::PowerPreference::HighPerformance,
    bc_textures: true,
    adapter_format_features: true,
    log_errors: true,
    instance_storage: false,
};

fn no_card(errors: &[String]) -> String {
    format!("no graphics card can be used: {}", errors.join("; "))
}

impl Screen {
    /// `wait_for_screen`: show pictures in step with the screen.
    ///
    /// # Safety
    /// The window has to live longer than the `Screen`, and no other thread may run yet.
    pub unsafe fn open(window: WindowHandles, size: (u32, u32), wait_for_screen: bool) -> Result<Self, String> {
        let mut errors = Vec::new();
        for backend in Backend::available() {
            match unsafe { WindowTarget::open(backend, window, size, wait_for_screen, &OPTIONS) } {
                Ok(window) => match Self::on(Target::Window(window)).and_then(Self::tried) {
                    Ok(screen) => return Ok(Screen { passed_over: errors, ..screen }),
                    Err(e) => errors.push(e),
                },
                Err(e) => errors.push(e),
            }
        }
        Err(no_card(&errors))
    }

    /// Only a way to draw that has drawn something counts.
    fn tried(mut self) -> Result<Self, String> {
        const SIDE: u32 = 4;
        self.set_still((SIDE, SIDE), &[[255; 3]; (SIDE * SIDE) as usize])?;
        for is_smooth in [true, false] {
            self.smooth_edges(is_smooth);
            self.draw_still();
            if let Target::Window(window) = &mut self.target {
                window.try_out(&mut self.renderer)?;
            }
        }
        if let Some(still) = self.still.take() {
            self.renderer.destroy_texture(still.texture);
        }
        if let Target::Window(window) = &mut self.target {
            window.begin();
        }
        Ok(self)
    }

    /// The first thing that the card has refused, once: something is missing in the picture then, or all of it.
    pub fn take_fault(&self) -> Option<String> {
        if let Target::Window(window) = &self.target { window.take_fault() } else { None }
    }

    /// Draws like a window of this size, and nobody sees it.
    pub fn hidden(size: (u32, u32)) -> Result<Self, String> {
        let mut errors = Vec::new();
        for backend in Backend::available() {
            match Gpu::headless_with(backend, &OPTIONS) {
                Ok(gpu) => {
                    let picture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some("hidden picture"),
                        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: HIDDEN_FORMAT,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                        view_formats: &[],
                    });
                    return Self::on(Target::Hidden { gpu, picture, size });
                }
                Err(e) => errors.push(e),
            }
        }
        Err(no_card(&errors))
    }

    fn on(target: Target) -> Result<Self, String> {
        let (gpu, format) = match &target {
            Target::Window(window) => (&window.gpu, window.format()),
            Target::Hidden { gpu, .. } => (gpu, HIDDEN_FORMAT),
        };
        let mut renderer = Renderer::new(gpu, format, SceneSettings::default());
        let corners = VertexLayout::packed(&[(Semantic::PositionT, AttrFormat::F32x4), (Semantic::TexCoord(0), AttrFormat::F32x2)]);
        let layout = renderer.create_layout(gpu, corners)?;
        Ok(Screen { target, renderer, layout, still: None, backdrop: None, keeps_shape: false, is_smooth: false, is_coarse: false, told: (None, 1), passed_over: Vec::new() })
    }

    /// The graphics card: whether it has memory of its own, and the numbers of its maker and its kind.
    pub fn kind_of_card(&mut self) -> (bool, [u32; 2]) {
        let info = &self.parts().0.info;
        (info.device_type == wgpu::DeviceType::DiscreteGpu, [info.vendor, info.device])
    }

    /// The card, and what draws with it. Both are needed at the same time.
    pub fn parts(&mut self) -> (&Gpu, &mut Renderer) {
        let gpu = match &self.target {
            Target::Window(window) => &window.gpu,
            Target::Hidden { gpu, .. } => gpu,
        };
        (gpu, &mut self.renderer)
    }

    /// The graphics card and the way it is spoken to.
    pub fn card(&mut self) -> String {
        let (gpu, _) = self.parts();
        format!("{} ({:?})", gpu.info.name, gpu.backend)
    }

    /// What everything is drawn for, in pixels.
    pub fn size(&self) -> (u32, u32) {
        if self.keeps_shape { in_shape(self.whole_size()) } else { self.whole_size() }
    }

    fn whole_size(&self) -> (u32, u32) {
        match &self.target {
            Target::Window(window) => window.size(),
            Target::Hidden { size, .. } => *size,
        }
    }

    /// The picture keeps the shape of the original's screen, with black beside or above it.
    pub fn keep_shape(&mut self, on: bool) {
        self.keeps_shape = on;
        self.fit();
    }

    /// Where a pixel of the window is in the picture, which has black beside it if it keeps its shape.
    pub fn in_picture(&self, at: [f32; 2]) -> [f32; 2] {
        if !self.keeps_shape {
            return at;
        }
        let size = self.size();
        let [x, y, width, height] = place(size, self.whole_size());
        [(at[0] - x) * size.0 as f32 / width, (at[1] - y) * size.1 as f32 / height]
    }

    /// Whether pictures are shown in step with the screen.
    pub fn wait_for_screen(&mut self, on: bool) {
        if let Target::Window(window) = &mut self.target {
            window.wait_for_screen(on);
        }
    }

    /// The edges of what is drawn no longer go in steps: each point looks at four places, if the card can do that.
    pub fn smooth_edges(&mut self, on: bool) {
        self.is_smooth = on;
        self.fit();
    }

    /// Few and large points and few colours, as on the PlayStation. What comes after [`Screen::begin_overlay`] stays as sharp as ever.
    pub fn make_coarse(&mut self, on: bool) {
        if self.is_coarse == on {
            return;
        }
        self.is_coarse = on;
        let (gpu, renderer) = self.parts();
        let passes: Vec<Box<dyn PostPass>> = if on { vec![Box::new(Dither::new(gpu))] } else { Vec::new() };
        renderer.set_post_chain(passes);
        self.fit();
    }

    /// What is drawn from now on lies over the finished picture, as sharp as the window.
    pub fn begin_overlay(&mut self) {
        self.renderer.begin_overlay();
        if self.keeps_shape {
            let [x, y, width, height] = place(self.size(), self.whole_size());
            self.renderer.set_viewport(Some([x, y, width, height, 0.0, 1.0]));
        }
    }

    /// Brings what the renderer is told in line with the window and with what is wanted.
    fn fit(&mut self) {
        let size = self.size();
        let usual = OutputSettings { mode: if self.keeps_shape { ScaleMode::Fit } else { ScaleMode::Stretch }, ..OutputSettings::default() };
        let aspect = size.0 as f32 / size.1 as f32;
        let (internal_size, output) = match () {
            _ if self.is_coarse => (Some(coarse(aspect)), OutputSettings { filter: ScaleFilter::SharpBilinear, display_aspect: Some(aspect), ..usual }),
            _ => (self.keeps_shape.then_some(size), usual),
        };
        self.renderer.output = output;
        let settings = SceneSettings { internal_size, msaa: if self.is_smooth && !self.is_coarse { 4 } else { 1 }, ..self.renderer.scene_settings() };
        if (settings.internal_size, settings.msaa) != self.told {
            self.told = (settings.internal_size, settings.msaa);
            // Something that is half drawn was meant for the old settings and is dropped.
            self.renderer.end_frame();
            let (gpu, renderer) = self.parts();
            renderer.set_scene(gpu, settings);
        }
    }

    /// A hidden picture keeps its size.
    pub fn resize(&mut self, size: (u32, u32)) {
        if let Target::Window(window) = &mut self.target {
            window.resize(size);
        }
        self.fit();
    }

    /// The picture to be shown from now on: red, green, blue, row by row from the top.
    pub fn set_still(&mut self, size: (u32, u32), pixels: &[[u8; 3]]) -> Result<(), String> {
        self.set_picture(size, pixels, false, Around::Black)
    }

    /// The same with points that blend into each other: for films, which have few of them.
    pub fn set_film(&mut self, size: (u32, u32), pixels: &[[u8; 3]]) -> Result<(), String> {
        self.set_picture(size, pixels, true, Around::Black)
    }

    /// The same for a page: with points that blend or not, and with what is beside it.
    pub fn set_page(&mut self, size: (u32, u32), pixels: &[[u8; 3]], is_smooth: bool, around: Around) -> Result<(), String> {
        self.set_picture(size, pixels, is_smooth, around)
    }

    /// A picture that fills the window behind pages, however wide it is.
    pub fn set_backdrop(&mut self, size: (u32, u32), pixels: &[[u8; 3]]) -> Result<(), String> {
        let new = self.uploaded(size, pixels, true, Around::Black)?;
        if let Some(old) = self.backdrop.replace(new) {
            self.renderer.destroy_texture(old.texture);
        }
        Ok(())
    }

    pub fn has_backdrop(&self) -> bool {
        self.backdrop.is_some()
    }

    fn set_picture(&mut self, size: (u32, u32), pixels: &[[u8; 3]], is_smooth: bool, around: Around) -> Result<(), String> {
        let new = self.uploaded(size, pixels, is_smooth, around)?;
        if let Some(old) = self.still.replace(new) {
            self.renderer.destroy_texture(old.texture);
        }
        Ok(())
    }

    fn uploaded(&mut self, size: (u32, u32), pixels: &[[u8; 3]], is_smooth: bool, around: Around) -> Result<Still, String> {
        if size.0 == 0 || pixels.len() != size.0 as usize * size.1 as usize {
            return Err(format!("{} pixels for a picture of {} x {}", pixels.len(), size.0, size.1));
        }
        let mut bytes = vec![255; pixels.len() * 4];
        for (to, from) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(pixels) {
            to[..3].copy_from_slice(from);
        }
        let (gpu, renderer) = self.parts();
        let texture = renderer.upload_texture(gpu, size.0, size.1, TexFormat::Rgba8, &[&bytes], None, false)?;
        Ok(Still { texture, size, is_smooth, around })
    }

    /// Draws the still picture, as large as fits in its own shape, with what belongs around it.
    pub fn draw_still(&mut self) {
        let (width, height) = self.size();
        let around = self.still.as_ref().map_or(Around::Black, |still| still.around);
        let [red, green, blue] = if let Around::Corner(colour) = around { colour.map(|part| f64::from(part) / 255.0) } else { [0.0; 3] };
        self.renderer.clear(Some([red, green, blue, 1.0]), Some(1.0), None);
        self.renderer.set_view(&View::screen(width as f32, height as f32));
        let Some(still) = &self.still else { return };
        let at = place(still.size, (width, height));
        let (texture, is_smooth) = (still.texture, still.is_smooth);
        if let Some(backdrop) = self.backdrop.as_ref().filter(|_| around == Around::Backdrop && at[0] > 0.0) {
            let (texture, size) = (backdrop.texture, [backdrop.size.0 as f32, backdrop.size.1 as f32]);
            let window = [width as f32, height as f32];
            let larger = (window[0] / size[0]).max(window[1] / size[1]);
            let sides = size.map(|side| side * larger);
            self.draw_picture(texture, true, [(window[0] - sides[0]) / 2.0, (window[1] - sides[1]) / 2.0, sides[0], sides[1]]);
        }
        self.draw_picture(texture, is_smooth, at);
    }

    fn draw_picture(&mut self, texture: TextureId, is_smooth: bool, [x, y, w, h]: [f32; 4]) {
        let mut corners = VertexWriter::new();
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            corners.f32s(&[x + u * w, y + v * h, 0.0, 1.0, u, v]);
        }
        let state = RenderState::overlay().with_texture(texture, if is_smooth { scene::textures::SAMPLER } else { Sampler::POINT_CLAMP });
        let layout = self.layout;
        let (gpu, renderer) = self.parts();
        renderer.draw(gpu, &Draw {
            layout,
            topology: Topology::TriangleFan,
            vertices: Vertices::Slice(&corners.bytes),
            indices: Indices::None,
            range: None,
            base_vertex: 0,
            state: &state,
            params: &DrawParams::default(),
            bones: None,
        });
    }

    /// Since when no picture could be shown, and why. A picture that is missing is no fault: see [`window`].
    pub fn dark(&self) -> Option<Dark> {
        if let Target::Window(window) = &self.target { window.dark() } else { None }
    }

    /// For tests: as if no picture could be had for so long.
    pub fn pretend(&mut self, loss: Loss, lasts: std::time::Duration) {
        if let Target::Window(window) = &mut self.target {
            window.pretend(loss, lasts);
        }
    }

    /// Shows what was drawn since the last picture, if it can be shown now. With `keep` it comes back, too, shown or not.
    pub fn show(&mut self, keep: bool) -> Result<Option<Image>, String> {
        self.renderer.set_viewport(None);
        match &mut self.target {
            Target::Window(window) => window.show(&mut self.renderer, keep),
            Target::Hidden { gpu, picture, size } => {
                let mut commands = gpu.device.create_command_encoder(&Default::default());
                let view = picture.create_view(&Default::default());
                self.renderer.encode(gpu, &mut commands, &view, *size);
                self.renderer.end_frame();
                let back = keep.then(|| readback_start(gpu, &mut commands, picture));
                gpu.queue.submit([commands.finish()]);
                back.map(|back| readback_finish(gpu, back)).transpose()
            }
        }
    }
}

const HIDDEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// How many points a battle has on the PlayStation, 512 x 256 on a screen of 4 to 3, and as large ones on a wider one.
fn coarse(aspect: f32) -> (u32, u32) {
    ((512.0 * aspect * 3.0 / 4.0).round().max(1.0) as u32, 256)
}

/// The largest screen of the original's shape that fits in.
fn in_shape((width, height): (u32, u32)) -> (u32, u32) {
    (width.min(height * 4 / 3).max(1), height.min(width * 3 / 4).max(1))
}

/// Where a picture lands in a window: left, top, width, height.
pub fn place(picture: (u32, u32), window: (u32, u32)) -> [f32; 4] {
    output_rect(picture, window, &OutputSettings { mode: ScaleMode::Fit, ..OutputSettings::default() })
}

#[cfg(test)]
mod tests {
    use super::{coarse, in_shape, place};

    #[test]
    fn the_originals_shape() {
        assert_eq!([4.0 / 3.0, 16.0 / 9.0].map(coarse), [(512, 256), (683, 256)]);
        assert_eq!([(1920, 1080), (640, 480), (1000, 900)].map(in_shape), [(1440, 1080), (640, 480), (1000, 750)]);
    }

    #[test]
    fn a_picture_keeps_its_shape() {
        assert_eq!(place((640, 480), (640, 480)), [0.0, 0.0, 640.0, 480.0]);
        assert_eq!(place((640, 480), (1920, 1080)), [240.0, 0.0, 1440.0, 1080.0]);
        assert_eq!(place((640, 480), (600, 900)), [0.0, 225.0, 600.0, 450.0]);
    }
}
