//! Draws a scene with one look. Per frame: warp the last trail image and add the look's trail
//! strokes, add the sharp strokes, blur the bright parts, then tonemap to the target.

use std::future::Future;
use std::ops::Range;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use wgpu::*;

use kabl_telemetry::LINE_POINTS;

use crate::fail;
use crate::lines::{Lines, LINES};
use crate::scene::{Scene, CELLS, HITS, RINGS, ROWS};

/// Segments of a stroke, and vertices of its triangle strip.
const SEGMENTS: u32 = 128;
const STROKE: u32 = 2 * (SEGMENTS + 1);
const HDR: TextureFormat = TextureFormat::Rgba16Float;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Lines,
    Lattice,
    Rings,
}

impl Look {
    /// Looks share the uniform block, the strokes, the core and the picture passes; each file
    /// adds `vs_trail` for the feedback image, how far that image moves (`DRIFT`), `vs_sharp`
    /// for the layer above it, and how much light the last pass adds (`FLASH`, `BLOOM`,
    /// `BACKGROUND`).
    fn wgsl(self) -> String {
        let look = match self {
            Look::Lines => include_str!("lines.wgsl"),
            Look::Lattice => include_str!("lattice.wgsl"),
            Look::Rings => include_str!("rings.wgsl"),
        };
        format!(
            "const ROWS = {ROWS}u; const CELLS = {CELLS}u; const HITS = {HITS}u; \
             const RINGS = {RINGS}u; const SEGMENTS = {SEGMENTS}u; const LINES = {LINES}u; \
             const POINTS = {LINE_POINTS}u;\n{SHARED}{look}"
        )
    }

    /// Fragment shader that ages the trail image.
    fn warp(self) -> &'static str {
        match self {
            Look::Lines => "fs_fade",
            Look::Lattice | Look::Rings => "fs_warp",
        }
    }

    /// Fragment shader that puts the trail image under the sharp layer.
    fn copy(self) -> &'static str {
        match self {
            Look::Lines => "fs_mark",
            Look::Lattice | Look::Rings => "fs_trail",
        }
    }

    /// Fragment shader and instances of the strokes that leave a trail.
    fn trail(self) -> (&'static str, u32) {
        match self {
            Look::Lines => ("fs_veil", LINES as u32),
            Look::Lattice => ("fs_stroke", 2 * HITS as u32 + RINGS as u32),
            Look::Rings => ("fs_stroke", RINGS as u32),
        }
    }

    /// Fragment shader, vertices and instances of the sharp layer.
    fn sharp(self) -> (&'static str, u32, u32) {
        match self {
            Look::Lines => ("fs_line", STROKE, LINES as u32),
            Look::Lattice => ("fs_cell", 4, (ROWS * CELLS) as u32),
            Look::Rings => ("fs_stroke", STROKE, RINGS as u32),
        }
    }
}

const SHARED: &str = r#"
struct Hit {
    /// Row, cell, age in seconds, pitch in semitones.
    at: vec4f,
    /// Row and cell of the hit it came with, 1 if there is one, 1 if this hit is alive.
    mate: vec4f,
}

struct Ring {
    /// Age, life, final radius in picture heights, alpha.
    shape: vec4f,
    /// Color; w is 1 for a gate of the music.
    color: vec4f,
}

/// Packed by `Scene::input`.
struct Scene {
    size: vec2f,
    frame: f32,
    rows: f32,
    /// Zoom, turn, twist and decay of the feedback for this frame.
    warp: vec4f,
    hue: f32,
    /// Frame time in units of 1/60 s.
    step: f32,
    punch: f32,
    flash: f32,
    spin: f32,
    /// Notes held, smoothed.
    hold: f32,
    env: f32,
    glow: f32,
    colors: array<vec4f, 4>,
    /// Playhead cell or -1, voices held.
    row: array<vec4f, ROWS>,
    heat: array<vec4f, ROWS * CELLS / 4>,
    hits: array<Hit, HITS>,
    rings: array<Ring, RINGS>,
}

@group(0) @binding(0) var<uniform> scene: Scene;
@group(0) @binding(1) var smooth_sampler: sampler;
@group(0) @binding(2) var image: texture_2d<f32>;
@group(0) @binding(3) var bloom: texture_2d<f32>;

const TAU = 6.2831853;

struct Stroke {
    @builtin(position) clip: vec4f,
    @location(0) at: vec2f,
    @location(1) color: vec3f,
}

const NOTHING = Stroke(vec4f(2.0, 2.0, 0.0, 1.0), vec2f(0.0), vec3f(0.0));

fn clip(p: vec2f) -> vec4f {
    return vec4f((p / scene.size * 2.0 - 1.0) * vec2f(1.0, -1.0), 0.0, 1.0);
}

fn core() -> vec2f {
    return scene.size * vec2f(0.5, 0.42);
}

/// Pixels per unit of a 1080 line picture.
fn unit() -> f32 {
    return scene.size.y / 1080.0;
}

fn along(v: u32) -> f32 {
    return f32(v / 2u) / f32(SEGMENTS);
}

fn side(v: u32) -> f32 {
    return f32(v % 2u) * 2.0 - 1.0;
}

fn circle(v: u32, radius: f32, width: f32, color: vec3f) -> Stroke {
    let angle = along(v) * TAU;
    let r = max(radius + side(v) * width, 0.0);
    return Stroke(clip(core() + r * vec2f(cos(angle), sin(angle))), vec2f(side(v), 0.0), color);
}

fn ring(v: u32, i: u32, width: f32, gain: f32) -> Stroke {
    let r = scene.rings[i];
    if r.shape.x < 0.0 || r.shape.w == 0.0 {
        return NOTHING;
    }
    let age = r.shape.x / r.shape.y;
    let radius = 2.0 + r.shape.z * scene.size.y * (1.0 - exp(-4.0 * age));
    let alpha = r.shape.w * (1.0 - age) * (1.0 - age) * gain;
    return circle(v, radius, width * unit(), r.color.rgb * alpha);
}

/// Two closed lines that turn against each other. The envelope and the beat widen them, held
/// notes bend them. Instances 0 and 1 are for the sharp layer, 2 and 3 leave a trail.
@vertex
fn vs_core(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> Stroke {
    let line = i % 2u;
    let turn = scene.spin * (1.0 - 2.0 * f32(line));
    let base = scene.size.y * (0.085 + 0.07 * scene.env) * (1.0 + 0.08 * scene.punch);
    let angle = along(v) * TAU;
    let bend = 0.015 + 0.035 * scene.hold + 0.05 * scene.env;
    let wave = sin(angle * f32(5u + 2u * line) + turn * 5.0) * cos(angle * 2.0 - turn * 3.0);
    var gain = 0.6 + 0.7 * scene.env;
    if i >= 2u {
        gain = (0.06 + 0.10 * scene.glow) * scene.step;
    }
    let color = mix(scene.colors[line].rgb, vec3f(1.0), 0.25) * gain;
    return circle(v, base * (1.0 + bend * wave), 3.0 * unit(), color);
}

@fragment
fn fs_stroke(s: Stroke) -> @location(0) vec4f {
    return vec4f(s.color * max(exp(-4.0 * dot(s.at, s.at)) - 0.018, 0.0), 1.0);
}

@vertex
fn vs_full(@builtin(vertex_index) v: u32) -> @builtin(position) vec4f {
    return vec4f(f32(v % 2u) * 4.0 - 1.0, f32(v / 2u) * 4.0 - 1.0, 0.0, 1.0);
}

/// The last trail image: zoomed, turned and twisted around the core, hue moved, darker.
@fragment
fn fs_warp(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let d = (at.xy - core()) / mix(1.0, scene.warp.x, DRIFT);
    let twist = scene.warp.z * length(d) / (length(scene.size) * 0.5);
    let angle = (scene.warp.y + twist) * DRIFT;
    let c = cos(angle);
    let s = sin(angle);
    let source = (core() + vec2f(d.x * c - d.y * s, d.x * s + d.y * c)) / scene.size;
    if any(source < vec2f(0.0)) || any(source > vec2f(1.0)) {
        return vec4f(0.0, 0.0, 0.0, 1.0);
    }
    let old = textureSampleLevel(image, smooth_sampler, source, 0.0).rgb;
    let grey = vec3f(0.57735027);
    let ch = cos(scene.hue);
    let turned = old * ch + cross(grey, old) * sin(scene.hue) + grey * dot(grey, old) * (1.0 - ch);
    return vec4f(clamp(turned * scene.warp.w, vec3f(0.0), vec3f(32.0)), 1.0);
}

/// The trail image as it is, under the sharp layer.
@fragment
fn fs_trail(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return textureLoad(image, vec2u(at.xy), 0);
}

/// The bright parts at a quarter of the size: four smooth samples cover the 4x4 pixels.
@fragment
fn fs_bright(@builtin(position) at: vec4f) -> @location(0) vec4f {
    var sum = vec3f(0.0);
    for (var i = 0u; i < 4u; i++) {
        let corner = vec2f(f32(i % 2u), f32(i / 2u)) * 2.0 - 1.0;
        let p = (at.xy * 4.0 + corner) / scene.size;
        sum += max(textureSampleLevel(image, smooth_sampler, p, 0.0).rgb - 0.25, vec3f(0.0));
    }
    return vec4f(sum / 4.0, 1.0);
}

fn blur(at: vec2f, direction: vec2f) -> vec4f {
    let size = vec2f(textureDimensions(image));
    var sum = vec3f(0.0);
    var weights = 0.0;
    for (var i = -10; i <= 10; i++) {
        let weight = exp(-f32(i * i) / 40.0);
        let p = (at + direction * f32(i)) / size;
        sum += textureSampleLevel(image, smooth_sampler, p, 0.0).rgb * weight;
        weights += weight;
    }
    return vec4f(sum / weights, 1.0);
}

@fragment
fn fs_blur_x(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return blur(at.xy, vec2f(1.0, 0.0));
}

@fragment
fn fs_blur_y(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return blur(at.xy, vec2f(0.0, 1.0));
}

/// Bloom, flash, vignette, tonemap, gamma and grain.
@fragment
fn fs_compose(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let p = at.xy / scene.size;
    let n = p - 0.5;
    let sharp = textureLoad(image, vec2u(at.xy), 0).rgb;
    let soft = textureSampleLevel(bloom, smooth_sampler, p, 0.0).rgb;
    let background = BACKGROUND * (1.0 - n.y);
    let vignette = 1.0 - 0.55 * (n.x * n.x * 1.2 + n.y * n.y * 1.6);
    let v = (sharp + BLOOM * soft + scene.flash * FLASH + background) * 1.15 * vignette;
    let tone = v * (2.51 * v + 0.03) / (v * (2.43 * v + 0.59) + 0.14);
    var h = u32(at.x) * 0x9E3779B1u ^ u32(at.y) * 0x85EBCA77u ^ u32(scene.frame) * 0xC2B2AE3Du;
    h = (h ^ (h >> 15u)) * 0x2C1B3C6Du;
    h ^= h >> 12u;
    let grain = (f32(h & 0xFFFFu) / 65535.0 - 0.5) * 0.018;
    let color = pow(clamp(tone, vec3f(0.0), vec3f(1.0)), vec3f(1.0 / 2.2)) + grain;
    return vec4f(color, 1.0);
}
"#;

pub fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(out) = future.as_mut().poll(&mut cx) {
            return out;
        }
        std::thread::yield_now();
    }
}

pub fn instance() -> Instance {
    Instance::new(InstanceDescriptor {
        backends: Backends::VULKAN,
        ..InstanceDescriptor::new_without_display_handle()
    })
}

pub struct Device {
    pub adapter: Adapter,
    pub device: wgpu::Device,
    queue: Queue,
}

impl Device {
    pub fn open(instance: &Instance, surface: Option<&Surface>) -> Result<Device, String> {
        let adapter = block_on(instance.request_adapter(&RequestAdapterOptions {
            power_preference: PowerPreference::HighPerformance,
            compatible_surface: surface,
            ..Default::default()
        }))
        .map_err(|e| format!("no Vulkan adapter: {e}"))?;
        let (device, queue) = block_on(adapter.request_device(&DeviceDescriptor {
            required_limits: Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }))
        .map_err(|e| format!("cannot open the Vulkan device: {e}"))?;
        let opened = Device {
            adapter,
            device,
            queue,
        };
        opened.on_lost(|message| fail(&message));
        Ok(opened)
    }

    /// Ends the program with the exit code of `end` once the GPU is lost; replaces the `end`
    /// before it. This is the only place that hears of every loss: wgpu drops the error of the
    /// call that failed, or panics after this callback if that call was a `poll`.
    fn on_lost(&self, end: impl Fn(String) -> u8 + Send + 'static) {
        self.device.set_device_lost_callback(move |_, message| {
            std::process::exit(end(format!("lost the GPU: {message}")).into())
        });
    }
}

pub struct Gpu {
    gpu: Device,
    /// The look asked for, or `Lines` and the one for a piece without a Shape.
    looks: Vec<Passes>,
    input: Buffer,
    lines: Buffer,
    lines_group: BindGroup,
    sampler: Sampler,
    layout: BindGroupLayout,
    images: Images,
    /// Which of the two trail images the last frame wrote.
    last: usize,
}

struct Passes {
    look: Look,
    warp: RenderPipeline,
    trail: RenderPipeline,
    core: RenderPipeline,
    copy: RenderPipeline,
    sharp: RenderPipeline,
    bright: RenderPipeline,
    blur_x: RenderPipeline,
    blur_y: RenderPipeline,
    compose: RenderPipeline,
}

struct Images {
    size: (u32, u32),
    trail: [TextureView; 2],
    hdr: TextureView,
    blur: [TextureView; 2],
    from_trail: [BindGroup; 2],
    from_hdr: BindGroup,
    from_blur: [BindGroup; 2],
    to_compose: BindGroup,
}

impl Images {
    fn new(
        device: &wgpu::Device,
        layout: &BindGroupLayout,
        input: &Buffer,
        sampler: &Sampler,
        size: (u32, u32),
    ) -> Images {
        let image = |divide: u32| {
            let texture = device.create_texture(&TextureDescriptor {
                label: None,
                size: extent((size.0.div_ceil(divide), size.1.div_ceil(divide))),
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: HDR,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            texture.create_view(&Default::default())
        };
        let group = |image: &TextureView, bloom: &TextureView| {
            let resources = [
                input.as_entire_binding(),
                BindingResource::Sampler(sampler),
                BindingResource::TextureView(image),
                BindingResource::TextureView(bloom),
            ];
            let entries: Vec<_> = (0..)
                .zip(resources)
                .map(|(binding, resource)| BindGroupEntry { binding, resource })
                .collect();
            device.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout,
                entries: &entries,
            })
        };
        let trail = [image(1), image(1)];
        let hdr = image(1);
        let blur = [image(4), image(4)];
        Images {
            size,
            from_trail: [group(&trail[0], &trail[0]), group(&trail[1], &trail[1])],
            from_hdr: group(&hdr, &hdr),
            from_blur: [group(&blur[0], &blur[0]), group(&blur[1], &blur[1])],
            to_compose: group(&hdr, &blur[0]),
            trail,
            hdr,
            blur,
        }
    }
}

fn extent(size: (u32, u32)) -> Extent3d {
    Extent3d {
        width: size.0,
        height: size.1,
        depth_or_array_layers: 1,
    }
}

impl Passes {
    fn new(
        device: &wgpu::Device,
        layout: &PipelineLayout,
        look: Look,
        format: TextureFormat,
    ) -> Passes {
        let module = device.create_shader_module(ShaderModuleDescriptor {
            label: None,
            source: ShaderSource::Wgsl(look.wgsl().into()),
        });
        let pipeline = |vertex: &str, fragment: &str, format: TextureFormat| {
            let full = vertex == "vs_full";
            let add = BlendComponent {
                src_factor: BlendFactor::One,
                dst_factor: BlendFactor::One,
                operation: BlendOperation::Add,
            };
            device.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(fragment),
                layout: Some(layout),
                vertex: VertexState {
                    module: &module,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: PrimitiveState {
                    topology: PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(FragmentState {
                    module: &module,
                    entry_point: Some(fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(ColorTargetState {
                        format,
                        blend: (!full).then_some(BlendState {
                            color: add,
                            alpha: add,
                        }),
                        write_mask: ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Passes {
            look,
            warp: pipeline("vs_full", look.warp(), HDR),
            trail: pipeline("vs_trail", look.trail().0, HDR),
            core: pipeline("vs_core", "fs_stroke", HDR),
            copy: pipeline("vs_full", look.copy(), HDR),
            sharp: pipeline("vs_sharp", look.sharp().0, HDR),
            bright: pipeline("vs_full", "fs_bright", HDR),
            blur_x: pipeline("vs_full", "fs_blur_x", HDR),
            blur_y: pipeline("vs_full", "fs_blur_y", HDR),
            compose: pipeline("vs_full", "fs_compose", format),
        }
    }
}

impl Gpu {
    /// Without a `look` the scene chooses.
    pub fn new(gpu: Device, look: Option<Look>, format: TextureFormat, size: (u32, u32)) -> Gpu {
        let device = &gpu.device;
        let texture = BindingType::Texture {
            sample_type: TextureSampleType::Float { filterable: true },
            view_dimension: TextureViewDimension::D2,
            multisampled: false,
        };
        let uniform = BindingType::Buffer {
            ty: BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let sampler = BindingType::Sampler(SamplerBindingType::Filtering);
        let entries: Vec<_> = (0..)
            .zip([uniform, sampler, texture, texture])
            .map(|(binding, ty)| BindGroupLayoutEntry {
                binding,
                visibility: ShaderStages::VERTEX_FRAGMENT,
                ty,
                count: None,
            })
            .collect();
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: None,
            entries: &entries,
        });
        let lines_layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: None,
            entries: &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::VERTEX_FRAGMENT,
                ty: BindingType::Buffer {
                    ty: BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout), Some(&lines_layout)],
            immediate_size: 0,
        });
        let buffer = |size: usize, usage| {
            device.create_buffer(&BufferDescriptor {
                label: None,
                size: size as u64,
                usage: usage | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let input = buffer(Scene::new().input(size).len(), BufferUsages::UNIFORM);
        let lines = buffer(Lines::new().input().len(), BufferUsages::STORAGE);
        let lines_group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &lines_layout,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: lines.as_entire_binding(),
            }],
        });
        let sampler = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let looks = look.map_or(vec![Look::Lines, Look::Lattice], |look| vec![look]);
        let passes = |look| Passes::new(device, &pipeline_layout, look, format);
        Gpu {
            looks: looks.into_iter().map(passes).collect(),
            images: Images::new(device, &layout, &input, &sampler, size),
            last: 0,
            input,
            lines,
            lines_group,
            sampler,
            layout,
            gpu,
        }
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.gpu.device
    }

    pub fn adapter_name(&self) -> String {
        self.gpu.adapter.get_info().name
    }

    pub fn resize(&mut self, size: (u32, u32)) {
        self.images = Images::new(
            &self.gpu.device,
            &self.layout,
            &self.input,
            &self.sampler,
            size,
        );
    }

    /// A target for drawing without a window.
    pub fn offscreen(&self) -> Texture {
        self.gpu.device.create_texture(&TextureDescriptor {
            label: None,
            size: extent(self.images.size),
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }

    pub fn draw(&mut self, scene: &Scene, target: &TextureView) {
        let images = &self.images;
        let queue = &self.gpu.queue;
        queue.write_buffer(&self.input, 0, &scene.input(images.size));
        queue.write_buffer(&self.lines, 0, &scene.lines.input());
        let wanted = self.looks.iter().find(|p| p.look == scene.look());
        let looks = wanted.unwrap_or(&self.looks[0]);
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        type Step<'a> = (&'a RenderPipeline, Range<u32>, Range<u32>);
        let mut pass = |to: &TextureView, from: &BindGroup, steps: &[Step]| {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: to,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Default::default(),
                })],
                ..Default::default()
            });
            pass.set_bind_group(0, from, &[]);
            pass.set_bind_group(1, &self.lines_group, &[]);
            for (pipeline, vertices, instances) in steps {
                pass.set_pipeline(pipeline);
                pass.draw(vertices.clone(), instances.clone());
            }
        };
        let old = self.last;
        let new = 1 - old;
        let (_, vertices, instances) = looks.look.sharp();
        // The core is no part of the lines.
        let core = |i: Range<u32>| if looks.look == Look::Lines { 0..0 } else { i };
        pass(
            &images.trail[new],
            &images.from_trail[old],
            &[
                (&looks.warp, 0..3, 0..1),
                (&looks.trail, 0..STROKE, 0..looks.look.trail().1),
                (&looks.core, 0..STROKE, core(2..4)),
            ],
        );
        pass(
            &images.hdr,
            &images.from_trail[new],
            &[
                (&looks.copy, 0..3, 0..1),
                (&looks.sharp, 0..vertices, 0..instances),
                (&looks.core, 0..STROKE, core(0..2)),
            ],
        );
        let [blur_0, blur_1] = &images.blur;
        pass(blur_0, &images.from_hdr, &[(&looks.bright, 0..3, 0..1)]);
        pass(blur_1, &images.from_blur[0], &[(&looks.blur_x, 0..3, 0..1)]);
        pass(blur_0, &images.from_blur[1], &[(&looks.blur_y, 0..3, 0..1)]);
        pass(target, &images.to_compose, &[(&looks.compose, 0..3, 0..1)]);
        self.last = new;
        queue.submit([encoder.finish()]);
    }

    pub fn on_lost(&self, end: impl Fn(String) -> u8 + Send + 'static) {
        self.gpu.on_lost(end);
    }

    /// Waits until the GPU has finished what was submitted.
    pub fn finish(&self) {
        let done = self.gpu.device.poll(PollType::wait_indefinitely());
        done.expect("there is no time limit");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{headless, open_input, parse, Player};
    use kabl_telemetry::{Kind, Record, Role};
    use std::process::Command;

    #[test]
    fn shaders_validate() {
        use wgpu::naga::valid::{Capabilities, ValidationFlags, Validator};
        for look in [Look::Lines, Look::Lattice, Look::Rings] {
            let source = look.wgsl();
            let module = naga::front::wgsl::parse_str(&source)
                .unwrap_or_else(|e| panic!("{look:?}: {}", e.emit_to_string(&source)));
            Validator::new(ValidationFlags::all(), Capabilities::empty())
                .validate(&module)
                .unwrap_or_else(|e| panic!("{look:?}: {}", e.emit_to_string(&source)));
            for name in [
                "vs_trail",
                "vs_sharp",
                look.warp(),
                look.copy(),
                look.trail().0,
                look.sharp().0,
            ] {
                assert!(module.entry_points.iter().any(|e| e.name == name));
            }
            // The blocks the shader declares are the ones that `input` packs.
            let declared = |name| {
                module.types.iter().find_map(|(_, t)| match t.inner {
                    naga::TypeInner::Struct { span, .. } if t.name.as_deref() == Some(name) => {
                        Some(span as usize)
                    }
                    _ => None,
                })
            };
            assert_eq!(declared("Scene"), Some(Scene::new().input((1, 1)).len()));
            if look == Look::Lines {
                assert_eq!(declared("Lines"), Some(Lines::new().input().len()));
            }
        }
    }

    fn device() -> Device {
        Device::open(&instance(), None).unwrap_or_else(|e| {
            panic!("{e}; install a Vulkan driver, for example the package mesa-vulkan-drivers")
        })
    }

    /// Set in the child that `ends_when_the_gpu_is_lost` starts.
    const CHILD: &str = "KABL_VISUAL_TEST_LOST";

    /// The child plays the real headless loop and loses its device in the third frame.
    #[test]
    fn ends_when_the_gpu_is_lost() {
        if std::env::var_os(CHILD).is_some() {
            let args = ["--synthetic", "--secs", "5"].map(String::from);
            let args = parse(args.into_iter()).unwrap();
            let format = TextureFormat::Rgba8Unorm;
            let mut gpu = Gpu::new(device(), args.look, format, (64, 40));
            let target = gpu.offscreen().create_view(&Default::default());
            let input = open_input(&args.input).unwrap();
            let player = Player::new(&args, input, "none".into(), 1.0 / 60.0);
            player.report_lost(&gpu);
            let mut frame = 0;
            let code = headless(player, |scene| {
                frame += 1;
                if frame == 3 {
                    gpu.device().destroy();
                }
                gpu.draw(scene, &target);
                gpu.finish();
                println!("frame {frame} counted");
            });
            std::process::exit(code.into());
        }
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "gpu::tests::ends_when_the_gpu_is_lost"])
            .arg("--nocapture")
            .env(CHILD, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{said}");
        let lines: Vec<_> = said.lines().filter(|l| l.contains("kabl-visual")).collect();
        assert!(
            matches!(lines[..], [line] if line.starts_with("kabl-visual: lost the GPU")),
            "{said}"
        );
        let counted = String::from_utf8_lossy(&out.stdout);
        assert!(counted.contains("frame 2 counted"), "{counted}");
        assert!(!counted.contains("frame 3 counted"), "{counted}");
        // The report of the two finished frames, which have one interval between them.
        assert!(
            counted.contains(", 1 samples\nmissed frames: "),
            "{counted}"
        );
    }

    const SIZE: (u32, u32) = (640, 400);

    /// Draws ten frames; with `hit`, a gate arrives before the last one.
    fn frames(look: Look, hit: bool) -> Vec<u8> {
        let mut gpu = Gpu::new(device(), Some(look), TextureFormat::Rgba8Unorm, SIZE);
        let target = gpu.offscreen();
        let view = target.create_view(&Default::default());
        let rec = |kind, index| Record {
            pos: 0,
            data: 0,
            value: 1.0,
            aux: 0.0,
            source: 0,
            index,
            kind,
            role: Role::Step,
            voice: 0,
            held: 1,
        };
        let mut scene = Scene::new();
        scene.apply(&rec(Kind::Table, 1).to_bytes());
        scene.apply(&rec(Kind::Source, 0).to_bytes());
        for frame in 0..10 {
            scene.advance(1.0 / 60.0);
            // A ring starts at the core with no size, so give the event three frames.
            if hit && frame == 7 {
                scene.apply(&rec(Kind::GateOn, 5).to_bytes());
            }
            gpu.draw(&scene, &view);
        }
        pixels(&gpu, &target)
    }

    fn pixels(gpu: &Gpu, target: &Texture) -> Vec<u8> {
        let row = SIZE.0 * 4;
        let copy = gpu.device().create_buffer(&BufferDescriptor {
            label: None,
            size: (row * SIZE.1) as u64,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = gpu.device().create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &copy,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            extent(SIZE),
        );
        gpu.gpu.queue.submit([encoder.finish()]);
        copy.map_async(MapMode::Read, .., |r| r.unwrap());
        gpu.finish();
        copy.get_mapped_range(..).to_vec()
    }

    #[test]
    fn looks_react() {
        for look in [Look::Lattice, Look::Rings] {
            let quiet = frames(look, false);
            assert!(quiet == frames(look, false), "{look:?} is not repeatable");
            let bright = |image: &[u8]| {
                let rgb = image.chunks(4).map(|p| *p[..3].iter().max().unwrap());
                rgb.filter(|&v| v > 100).count()
            };
            assert!(bright(&quiet) > 100, "{look:?} is black");
            let hit = frames(look, true);
            let changed = quiet.iter().zip(&hit).filter(|(a, b)| a.abs_diff(**b) > 20);
            assert!(changed.count() > 100, "{look:?} ignores the event");
        }
    }

    /// Each step of a resize empties the trail image.
    #[test]
    fn the_mark_stays_while_the_window_is_resized() {
        let mut gpu = Gpu::new(device(), None, TextureFormat::Rgba8Unorm, SIZE);
        let target = gpu.offscreen();
        let view = target.create_view(&Default::default());
        let mut scene = Scene::new();
        let mut draw = |frames, resize| {
            for _ in 0..frames {
                scene.advance(1.0 / 60.0);
                if resize {
                    gpu.resize(SIZE);
                }
                gpu.draw(&scene, &view);
            }
            // The middle row is the mark. Its mean, because the grain changes a pixel by more
            // than 2 levels from frame to frame.
            let row = 4 * SIZE.0 as usize;
            let image = pixels(&gpu, &target);
            let mark = image[200 * row..][..row].iter().step_by(4);
            mark.map(|&v| v as f32).sum::<f32>() / SIZE.0 as f32
        };
        let still = draw(60, false);
        assert!((30.0..200.0).contains(&still), "{still}");
        let resized = draw(5, true);
        assert!((resized - still).abs() <= 1.0, "{resized}, not {still}");
    }

    /// Three voices with a different wave each: the bright pixels are at their points.
    #[test]
    fn lines_are_drawn_at_their_points() {
        let mut gpu = Gpu::new(device(), None, TextureFormat::Rgba8Unorm, SIZE);
        let target = gpu.offscreen();
        let view = target.create_view(&Default::default());
        let rec = |kind, role, index| Record {
            pos: 0,
            data: 0,
            value: 3.0,
            aux: 0.0,
            source: 0,
            index,
            kind,
            role,
            voice: 0,
            held: 0,
        };
        let mut scene = Scene::new();
        let mut draw = |scene: &mut Scene| {
            scene.advance(1.0 / 60.0);
            scene.lines.arrange(1.0 / 60.0);
            gpu.draw(scene, &view);
            pixels(&gpu, &target)
        };
        scene.apply(&rec(Kind::Table, Role::None, 1).to_bytes());
        scene.apply(&rec(Kind::Source, Role::Line, 0).to_bytes());
        let brightness = |image: &[u8], x: usize, y: usize| image[4 * (y * SIZE.0 as usize + x)];
        let mut before = Vec::new();
        for _ in 0..30 {
            before = draw(&mut scene);
        }
        // Before any note there is a dim mark.
        let mark = brightness(&before, 320, 200);
        assert!((30..200).contains(&mark), "{mark}");

        let wave = |voice: usize, i: usize| {
            0.4 * (i as f32 * std::f32::consts::TAU * (voice + 1) as f32 / 128.0).sin()
        };
        for voice in 0..3 {
            let line = kabl_telemetry::Line {
                pos: 0,
                source: 0,
                voice: voice as u8,
                held: true,
                resting: false,
                sounding: true,
                strikes: 0,
                loudness: 7,
                pitch: voice as f32,
                points: std::array::from_fn(|i| wave(voice, i)),
            };
            for r in line.records() {
                scene.apply(&r.to_bytes());
            }
        }
        let image = draw(&mut scene);
        let height = SIZE.1 as f32;
        let unit = 0.46 * (1.0f32 / 3.0).powf(0.7) * height;
        for i in [0, 17, 32, 64, 99, 127] {
            // The pixel whose centre is nearest to the point.
            let x = i * SIZE.0 as usize / 128;
            for voice in 0..3 {
                let middle = (0.95 - 0.9 * (voice as f32 + 0.5) / 3.0) * height;
                let at = middle - wave(voice, i) * unit;
                let lane = (at as usize).saturating_sub(40)..(at as usize + 40).min(400);
                let peak = lane.max_by_key(|&y| brightness(&image, x, y)).unwrap();
                assert!(
                    (peak as f32 + 0.5 - at).abs() < 2.5,
                    "voice {voice}, point {i}: drawn at {peak}, is at {at}"
                );
                assert!(brightness(&image, x, peak) > 200);
            }
        }
    }
}
