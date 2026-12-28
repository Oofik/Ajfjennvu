//! Android touch HUD: translucent circular controls inspired by mobile action-game layouts.
//! This is an overlay only; it deliberately does not change the game's attack or skill logic.

use std::mem::size_of;

use bytemuck::{Pod, Zeroable};
use cw_render::gpu::overlay::{OverlayPass, OverlayTarget};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    position: [f32; 2],
    color: [f32; 4],
}

#[derive(Default)]
pub struct MobileHudOverlay {
    visible: bool,
    stick: [i32; 2],
    cached_size: Option<(u32, u32)>,
    cached_stick: [i32; 2],
    vertices: Vec<Vertex>,
    buffer: Option<wgpu::Buffer>,
    buffer_capacity: u64,
    pipeline: Option<wgpu::RenderPipeline>,
    pipeline_format: Option<wgpu::TextureFormat>,
}

impl MobileHudOverlay {
    pub fn set_state(&mut self, visible: bool, stick: [i32; 2]) {
        self.visible = visible;
        self.stick = [stick[0].clamp(-32767, 32767), stick[1].clamp(-32767, 32767)];
    }

    fn ensure_pipeline(&mut self, device: &wgpu::Device, format: wgpu::TextureFormat) {
        if self.pipeline.is_some() && self.pipeline_format == Some(format) {
            return;
        }

        const SHADER: &str = r#"
struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) color: vec4<f32>,
};
struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
};
@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.position = vec4<f32>(input.position, 0.0, 1.0);
    output.color = input.color;
    return output;
}
@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return input.color;
}
"#;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mobile touch HUD"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mobile touch HUD layout"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        const ATTRIBUTES: [wgpu::VertexAttribute; 2] = [
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 8,
                shader_location: 1,
            },
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("mobile touch HUD"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &ATTRIBUTES,
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        self.pipeline = Some(pipeline);
        self.pipeline_format = Some(format);
    }

    fn rebuild(&mut self, width: u32, height: u32) {
        let w = width as f32;
        let h = height as f32;
        let mut mesh = MeshBuilder {
            width: w,
            height: h,
            vertices: Vec::with_capacity(900),
        };

        // Bottom-left virtual joystick.
        let joy_x = w * 0.15;
        let joy_y = h * 0.805;
        let joy_r = (h * 0.112).clamp(58.0, 124.0);
        mesh.button(joy_x, joy_y, joy_r);
        let stick_x = self.stick[0] as f32 / 32767.0;
        let stick_y = self.stick[1] as f32 / 32767.0;
        let knob_x = joy_x + stick_x * joy_r * 0.40;
        let knob_y = joy_y - stick_y * joy_r * 0.40;
        mesh.disc(knob_x, knob_y, joy_r * 0.34, [0.26, 0.18, 0.12, 0.76], 32);
        mesh.ring(knob_x, knob_y, joy_r * 0.34, 2.2, [0.96, 0.70, 0.43, 0.92], 32);
        mesh.disc(knob_x, knob_y, joy_r * 0.075, [1.0, 0.83, 0.62, 0.72], 20);

        // Large right-side claw button, with a compact row of auxiliary action circles
        // to its left. This follows the thumb-zone composition of The Wolf's mobile HUD.
        let attack_x = w * 0.895;
        let attack_y = h * 0.805;
        let attack_r = (h * 0.096).clamp(50.0, 106.0);
        mesh.button(attack_x, attack_y, attack_r);
        for i in 0..3 {
            let offset = i as f32 - 1.0;
            let x = attack_x + offset * attack_r * 0.27;
            mesh.line(
                [x - attack_r * 0.13, attack_y + attack_r * 0.28],
                [x + attack_r * 0.10, attack_y - attack_r * 0.29],
                attack_r * 0.075,
                [1.0, 0.78, 0.56, 0.96],
            );
        }

        let small_r = (h * 0.048).clamp(28.0, 54.0);
        let skill_x = w * 0.635;
        let skill_y = h * 0.835;
        mesh.button(skill_x, skill_y, small_r);
        mesh.line(
            [skill_x - small_r * 0.20, skill_y + small_r * 0.30],
            [skill_x + small_r * 0.12, skill_y - small_r * 0.05],
            small_r * 0.12,
            [0.96, 0.73, 0.49, 0.94],
        );
        mesh.line(
            [skill_x + small_r * 0.12, skill_y - small_r * 0.05],
            [skill_x - small_r * 0.02, skill_y - small_r * 0.02],
            small_r * 0.12,
            [0.96, 0.73, 0.49, 0.94],
        );

        let utility_x = w * 0.725;
        let utility_y = h * 0.835;
        mesh.button(utility_x, utility_y, small_r);
        mesh.paw(utility_x, utility_y, small_r);

        let guard_x = w * 0.815;
        let guard_y = h * 0.835;
        mesh.button(guard_x, guard_y, small_r);
        mesh.shield(guard_x, guard_y, small_r);

        self.vertices = mesh.vertices;
        self.cached_size = Some((width, height));
        self.cached_stick = self.stick;
    }
}

struct MeshBuilder {
    width: f32,
    height: f32,
    vertices: Vec<Vertex>,
}

impl MeshBuilder {
    fn vertex(&mut self, x: f32, y: f32, color: [f32; 4]) {
        self.vertices.push(Vertex {
            position: [
                (x / self.width) * 2.0 - 1.0,
                1.0 - (y / self.height) * 2.0,
            ],
            color,
        });
    }

    fn triangle(&mut self, a: [f32; 2], b: [f32; 2], c: [f32; 2], color: [f32; 4]) {
        self.vertex(a[0], a[1], color);
        self.vertex(b[0], b[1], color);
        self.vertex(c[0], c[1], color);
    }

    fn disc(&mut self, cx: f32, cy: f32, radius: f32, color: [f32; 4], segments: usize) {
        for i in 0..segments {
            let a = std::f32::consts::TAU * i as f32 / segments as f32;
            let b = std::f32::consts::TAU * (i + 1) as f32 / segments as f32;
            self.triangle(
                [cx, cy],
                [cx + a.cos() * radius, cy + a.sin() * radius],
                [cx + b.cos() * radius, cy + b.sin() * radius],
                color,
            );
        }
    }

    fn ring(&mut self, cx: f32, cy: f32, radius: f32, thickness: f32, color: [f32; 4], segments: usize) {
        let inner = (radius - thickness).max(0.0);
        for i in 0..segments {
            let a = std::f32::consts::TAU * i as f32 / segments as f32;
            let b = std::f32::consts::TAU * (i + 1) as f32 / segments as f32;
            let p = |r: f32, t: f32| [cx + t.cos() * r, cy + t.sin() * r];
            let a0 = p(radius, a);
            let a1 = p(radius, b);
            let b0 = p(inner, a);
            let b1 = p(inner, b);
            self.triangle(a0, a1, b0, color);
            self.triangle(a1, b1, b0, color);
        }
    }

    fn line(&mut self, a: [f32; 2], b: [f32; 2], thickness: f32, color: [f32; 4]) {
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let length = (dx * dx + dy * dy).sqrt().max(0.001);
        let nx = -dy / length * thickness * 0.5;
        let ny = dx / length * thickness * 0.5;
        let a0 = [a[0] + nx, a[1] + ny];
        let a1 = [a[0] - nx, a[1] - ny];
        let b0 = [b[0] + nx, b[1] + ny];
        let b1 = [b[0] - nx, b[1] - ny];
        self.triangle(a0, b0, b1, color);
        self.triangle(a0, b1, a1, color);
    }

    fn button(&mut self, cx: f32, cy: f32, radius: f32) {
        self.disc(cx, cy, radius, [0.025, 0.020, 0.017, 0.60], 48);
        self.ring(cx, cy, radius, (radius * 0.045).max(2.0), [0.93, 0.65, 0.40, 0.93], 48);
        self.ring(cx, cy, radius * 0.82, (radius * 0.014).max(1.0), [0.76, 0.54, 0.37, 0.44], 48);
    }

    fn paw(&mut self, cx: f32, cy: f32, radius: f32) {
        let color = [0.98, 0.76, 0.55, 0.94];
        let toe = radius * 0.12;
        for (x, y) in [(-0.25, -0.18), (0.0, -0.30), (0.25, -0.18)] {
            self.disc(cx + x * radius, cy + y * radius, toe, color, 18);
        }
        self.disc(cx, cy + radius * 0.16, radius * 0.23, color, 24);
    }

    fn shield(&mut self, cx: f32, cy: f32, radius: f32) {
        let color = [0.98, 0.76, 0.55, 0.94];
        let top = [cx, cy - radius * 0.42];
        let upper_left = [cx - radius * 0.30, cy - radius * 0.27];
        let upper_right = [cx + radius * 0.30, cy - radius * 0.27];
        let lower_left = [cx - radius * 0.23, cy + radius * 0.20];
        let lower_right = [cx + radius * 0.23, cy + radius * 0.20];
        let bottom = [cx, cy + radius * 0.43];
        let thickness = (radius * 0.10).max(2.0);
        self.line(top, upper_left, thickness, color);
        self.line(top, upper_right, thickness, color);
        self.line(upper_left, lower_left, thickness, color);
        self.line(upper_right, lower_right, thickness, color);
        self.line(lower_left, bottom, thickness, color);
        self.line(lower_right, bottom, thickness, color);
    }
}

impl OverlayPass for MobileHudOverlay {
    fn encode(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &OverlayTarget<'_>,
    ) -> Vec<wgpu::CommandBuffer> {
        if !self.visible || target.width == 0 || target.height == 0 {
            return Vec::new();
        }

        self.ensure_pipeline(device, target.format);
        if self.cached_size != Some((target.width, target.height)) || self.cached_stick != self.stick {
            self.rebuild(target.width, target.height);
        }
        if self.vertices.is_empty() {
            return Vec::new();
        }

        let bytes = bytemuck::cast_slice(&self.vertices);
        let needed = bytes.len() as u64;
        if self.buffer.is_none() || self.buffer_capacity < needed {
            let capacity = needed.next_power_of_two().max(4096);
            self.buffer = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("mobile HUD vertices"),
                size: capacity,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
            self.buffer_capacity = capacity;
        }
        let buffer = self.buffer.as_ref().expect("buffer was allocated");
        queue.write_buffer(buffer, 0, bytes);

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("mobile touch HUD"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(self.pipeline.as_ref().expect("pipeline was created"));
        pass.set_vertex_buffer(0, buffer.slice(..));
        pass.draw(0..self.vertices.len() as u32, 0..1);
        Vec::new()
    }
}
