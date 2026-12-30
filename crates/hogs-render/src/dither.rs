//! The colours of the PlayStation: 32 steps of red, green and blue, and a pattern of 4 x 4 points that hides the steps.

use retro_wgpu::{wgpu, Gpu, PostPass, TARGET_FORMAT};

const PROGRAM: &str = r#"
@group(0) @binding(0) var picture: texture_2d<f32>;

@vertex
fn corner(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0, 0.0, 1.0);
}

const PATTERN = array<f32, 16>(-4.0, 0.0, -3.0, 1.0, 2.0, -2.0, 3.0, -1.0, -3.0, 1.0, -4.0, 0.0, 3.0, -1.0, 2.0, -2.0);

@fragment
fn paint(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let place = vec2<u32>(at.xy);
    var pattern = PATTERN;
    let more = pattern[(place.y & 3u) * 4u + (place.x & 3u)];
    let colour = floor(textureLoad(picture, vec2<i32>(place), 0).rgb * 255.0 + 0.5);
    let step = floor(clamp(colour + more, vec3<f32>(0.0), vec3<f32>(255.0)) / 8.0);
    return vec4<f32>((step * 8.0 + floor(step / 4.0)) / 255.0, 1.0);
}
"#;

pub struct Dither {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
}

impl Dither {
    pub fn new(gpu: &Gpu) -> Dither {
        const LABEL: Option<&str> = Some("dither");
        let device = &gpu.device;
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: LABEL,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: LABEL, source: wgpu::ShaderSource::Wgsl(PROGRAM.into()) });
        let whole = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: LABEL, bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: LABEL,
            layout: Some(&whole),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("corner"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("paint"),
                compilation_options: Default::default(),
                targets: &[Some(TARGET_FORMAT.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Dither { layout, pipeline }
    }
}

impl PostPass for Dither {
    fn name(&self) -> &str {
        "dither"
    }

    fn run(&mut self, gpu: &Gpu, commands: &mut wgpu::CommandEncoder, input: &wgpu::Texture, output: &wgpu::TextureView) {
        let picture = input.create_view(&Default::default());
        let bound = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&picture) }],
        });
        let mut pass = commands.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: output,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bound, &[]);
        pass.draw(0..3, 0..1);
    }
}
