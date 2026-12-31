//! Android touch HUD: translucent control rings with the original game icons supplied by the GUI.
//! Touch hit regions are shared with the event handler so the rendered buttons and input agree.

use std::mem::size_of;

use bytemuck::{Pod, Zeroable};
use cw_render::gpu::overlay::{OverlayPass, OverlayTarget};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    position: [f32; 2],
    color: [f32; 4],
}

/// A touch target in the mobile combat cluster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchButton {
    Attack,
    Menu,
    Map,
    Inventory,
    Crafting,
    /// Right mouse button (M2), shown as combat button 1.
    SecondaryAttack,
    /// The potion hotkey.
    Potion,
    /// Contextual world interaction (E).
    Pick,
    /// Jump (Space).
    Jump,
    /// Spell hotkeys 1..3, displayed as combat buttons 2..4.
    Spell1,
    Spell2,
    Spell3,
}

#[derive(Clone, Copy)]
struct ControlLayout {
    stick: [f32; 2],
    stick_radius: f32,
    attack: [f32; 2],
    attack_radius: f32,
    menu: [f32; 2],
    map: [f32; 2],
    inventory: [f32; 2],
    crafting: [f32; 2],
    utility_radius: f32,
    actions: [[f32; 2]; 7],
    action_radius: f32,
}

fn control_layout(width: f32, height: f32) -> ControlLayout {
    let w = width.max(1.0);
    let h = height.max(1.0);
    let landscape = w >= h;

    // The landscape geometry is scaled from the supplied 1536x864 HUD reference.
    // Using height-based units preserves the same control proportions on wider phones.
    let attack_radius = if landscape { h * 0.122 } else { w * 0.09 };
    let action_radius = if landscape { h * 0.050 } else { w * 0.050 };
    let attack_margin = attack_radius * 1.10;
    let attack = if landscape {
        [
            (w - h * 0.169).clamp(attack_margin, w - attack_margin),
            (h * 0.664).clamp(attack_margin, h - attack_margin),
        ]
    } else {
        [
            (w * 0.78).clamp(attack_margin, w - attack_margin),
            (h * 0.76).clamp(attack_margin, h - attack_margin),
        ]
    };

    // Fixed order from the reference, starting at the bottom of the arc:
    // 1=M2, 2=spell 1, 3=spell 2, 4=spell 3, Potion, Pick, Jump.
    let offsets: [[f32; 2]; 7] = if landscape {
        [
            [-0.046,  0.229],
            [-0.166,  0.166],
            [-0.229,  0.057],
            [-0.235, -0.065],
            [-0.176, -0.167],
            [-0.069, -0.242],
            [ 0.061, -0.269],
        ].map(|[x, y]| [x * h, y * h])
    } else {
        [240.0f32, 210.0, 180.0, 150.0, 120.0, 90.0, 60.0].map(|degrees| {
            let angle = degrees.to_radians();
            let radius = action_radius * 4.15;
            [angle.cos() * radius, angle.sin() * radius]
        })
    };
    let action_margin = action_radius * 1.10;
    let actions = offsets.map(|[x, y]| [
        (attack[0] + x).clamp(action_margin, w - action_margin),
        (attack[1] + y).clamp(action_margin, h - action_margin),
    ]);

    // Four native shortcuts in the same centered top row as the reference screenshot.
    let utility_radius = if landscape { h * 0.040 } else { w * 0.040 };
    let utility_centers = [
        -4.35 * utility_radius,
        -1.45 * utility_radius,
         1.45 * utility_radius,
         4.35 * utility_radius,
    ].map(|offset| [
        (w * 0.5 + offset).clamp(utility_radius, w - utility_radius),
        (h * 0.063).clamp(utility_radius, h - utility_radius),
    ]);

    let (stick, stick_radius) = if landscape {
        ([h * 0.223, h * 0.729], h * 0.166)
    } else {
        ([w * 0.15, h * 0.805], (w * 0.115).min(h * 0.07).max(1.0))
    };

    ControlLayout {
        stick,
        stick_radius,
        attack,
        attack_radius,
        menu: utility_centers[0],
        map: utility_centers[1],
        inventory: utility_centers[2],
        crafting: utility_centers[3],
        utility_radius,
        actions,
        action_radius,
    }
}

/// Map a viewport-pixel touch to the same circles that the overlay draws.
pub fn touch_button_at(x: f64, y: f64, width: f64, height: f64, _pickup_visible: bool) -> Option<TouchButton> {
    let l = control_layout(width as f32, height as f32);
    let near = |center: [f32; 2], radius: f32| {
        let dx = x as f32 - center[0];
        let dy = y as f32 - center[1];
        dx * dx + dy * dy <= radius * radius
    };
    if near(l.menu, l.utility_radius) {
        return Some(TouchButton::Menu);
    }
    if near(l.map, l.utility_radius) {
        return Some(TouchButton::Map);
    }
    if near(l.inventory, l.utility_radius) {
        return Some(TouchButton::Inventory);
    }
    if near(l.crafting, l.utility_radius) {
        return Some(TouchButton::Crafting);
    }
    for (index, center) in l.actions.iter().enumerate() {
        if near(*center, l.action_radius) {
            return Some(match index {
                0 => TouchButton::SecondaryAttack,
                1 => TouchButton::Spell1,
                2 => TouchButton::Spell2,
                3 => TouchButton::Spell3,
                4 => TouchButton::Potion,
                5 => TouchButton::Pick,
                _ => TouchButton::Jump,
            });
        }
    }
    near(l.attack, l.attack_radius).then_some(TouchButton::Attack)
}

#[derive(Default)]
pub struct MobileHudOverlay {
    visible: bool,
    stick: [i32; 2],
    cached_size: Option<(u32, u32)>,
    cached_stick: [i32; 2],
    /// Vertex range for the joystick knob, which moves without rebuilding the static HUD.
    knob_vertices: (usize, usize),
    /// Retained vertex geometry for the full mobile overlay.
    vertices: Vec<Vertex>,
    buffer: Option<wgpu::Buffer>,
    buffer_capacity: u64,
    /// Static HUD geometry or buffer allocation changed since the last full upload.
    buffer_dirty: bool,
    /// Only the joystick knob's vertex range changed since the last partial upload.
    knob_dirty: bool,
    pipeline: Option<wgpu::RenderPipeline>,
    pipeline_format: Option<wgpu::TextureFormat>,
}

impl MobileHudOverlay {
    pub fn set_state(&mut self, visible: bool, stick: [i32; 2], _pickup_visible: bool) {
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
        let l = control_layout(w, h);
        let mut vertices = std::mem::take(&mut self.vertices);
        vertices.clear();
        let mut mesh = MeshBuilder {
            width: w.max(1.0),
            height: h.max(1.0),
            vertices,
        };

        // Left virtual joystick: white, translucent outer glass and a softly outlined knob.
        // The knob is the only geometry moved by touch; its alpha leaves the world visible.
        mesh.disc(l.stick[0], l.stick[1], l.stick_radius, [1.0, 1.0, 1.0, 0.075], 64);
        mesh.ring(l.stick[0], l.stick[1], l.stick_radius, (l.stick_radius * 0.035).max(1.5), [1.0, 1.0, 1.0, 0.50], 64);
        let knob_start = mesh.vertices.len();
        mesh.disc(l.stick[0], l.stick[1], l.stick_radius * 0.34, [1.0, 1.0, 1.0, 0.16], 32);
        mesh.ring(l.stick[0], l.stick[1], l.stick_radius * 0.34, 2.2, [1.0, 1.0, 1.0, 0.72], 32);
        mesh.disc(l.stick[0], l.stick[1], l.stick_radius * 0.075, [1.0, 1.0, 1.0, 0.40], 20);
        self.knob_vertices = (knob_start, mesh.vertices.len());

        // Native UI shortcuts, centered across the top exactly as in the reference.
        mesh.button(l.menu[0], l.menu[1], l.utility_radius, "ESC");
        mesh.button(l.map[0], l.map[1], l.utility_radius, "M");
        mesh.button(l.inventory[0], l.inventory[1], l.utility_radius, "INV");
        mesh.button(l.crafting[0], l.crafting[1], l.utility_radius, "CRAFT");

        // Right-side combat layout: Attack plus seven persistent controls in reference order.
        mesh.button(l.attack[0], l.attack[1], l.attack_radius, "ATTACK");
        for (center, label) in l.actions.into_iter().zip(["1", "2", "3", "4", "Q", "PICK", "JUMP"]) {
            mesh.button(center[0], center[1], l.action_radius, label);
        }

        self.vertices = mesh.vertices;
        self.cached_size = Some((width, height));
        self.cached_stick = [0; 2];
        self.buffer_dirty = true;
        self.knob_dirty = false;
    }

    /// Move only the already-built joystick knob. The old code recalculated every circle and
    /// rebuilt all seven action-button backplates on every joystick motion event.
    fn update_knob(&mut self, stick: [i32; 2]) {
        let Some((width, height)) = self.cached_size else { return };
        let l = control_layout(width as f32, height as f32);
        let dx = (stick[0] - self.cached_stick[0]) as f32 / 32767.0 * l.stick_radius * 0.40;
        let dy = -((stick[1] - self.cached_stick[1]) as f32 / 32767.0) * l.stick_radius * 0.40;
        let shift = [2.0 * dx / width.max(1) as f32, -2.0 * dy / height.max(1) as f32];
        let (start, end) = self.knob_vertices;
        for vertex in self.vertices.get_mut(start..end).into_iter().flatten() {
            vertex.position[0] += shift[0];
            vertex.position[1] += shift[1];
        }
        self.cached_stick = stick;
        self.knob_dirty = true;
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

    fn rect(&mut self, x: f32, y: f32, width: f32, height: f32, color: [f32; 4]) {
        let a = [x, y];
        let b = [x + width, y];
        let c = [x + width, y + height];
        let d = [x, y + height];
        self.triangle(a, b, c, color);
        self.triangle(a, c, d, color);
    }

    fn glyph_rows(ch: char) -> [u8; 7] {
        match ch {
            'M' => [17, 27, 21, 21, 17, 17, 17],
            'P' => [30, 17, 17, 30, 16, 16, 16],
            'I' => [14, 4, 4, 4, 4, 4, 14],
            'K' => [17, 18, 20, 24, 20, 18, 17],
            'J' => [7, 2, 2, 2, 18, 18, 12],
            'Q' => [14, 17, 17, 17, 21, 18, 13],
            'S' => [15, 16, 16, 14, 1, 1, 30],
            'T' => [31, 4, 4, 4, 4, 4, 4],
            'U' => [17, 17, 17, 17, 17, 17, 14],
            'C' => [14, 17, 16, 16, 16, 17, 14],
            'D' => [30, 17, 17, 17, 17, 17, 30],
            'X' => [17, 17, 10, 4, 10, 17, 17],
            'E' => [31, 16, 16, 30, 16, 16, 31],
            'A' => [14, 17, 17, 31, 17, 17, 17],
            'B' => [30, 17, 17, 30, 17, 17, 30],
            'F' => [31, 16, 16, 30, 16, 16, 16],
            'G' => [14, 17, 16, 23, 17, 17, 15],
            'L' => [16, 16, 16, 16, 16, 16, 31],
            'N' => [17, 25, 25, 21, 19, 19, 17],
            'R' => [30, 17, 17, 30, 20, 18, 17],
            'V' => [17, 17, 17, 17, 17, 10, 4],
            '0' => [14, 17, 19, 21, 25, 17, 14],
            '1' => [4, 12, 4, 4, 4, 4, 14],
            '2' => [14, 17, 1, 2, 4, 8, 31],
            '3' => [30, 1, 1, 14, 1, 1, 30],
            '4' => [2, 6, 10, 18, 31, 2, 2],
            '5' => [31, 16, 16, 30, 1, 1, 30],
            '6' => [6, 8, 16, 30, 17, 17, 14],
            '7' => [31, 1, 2, 4, 8, 8, 8],
            '8' => [14, 17, 17, 14, 17, 17, 14],
            '9' => [14, 17, 17, 15, 1, 2, 12],
            ':' => [0, 4, 4, 0, 4, 4, 0],
            '/' => [1, 2, 2, 4, 8, 8, 16],
            _ => [0; 7],
        }
    }

    fn pixel_text(&mut self, cx: f32, cy: f32, radius: f32, text: &str) {
        let chars: Vec<char> = text.chars().collect();
        if chars.is_empty() {
            return;
        }
        let units = chars.len() * 5 + chars.len().saturating_sub(1);
        let scale = (radius * 1.60 / units as f32).min(radius * 0.10).max(1.0);
        let text_width = units as f32 * scale;
        let text_height = 7.0 * scale;
        let left = cx - text_width * 0.5;
        let top = cy - text_height * 0.5;
        let shadow = [0.0, 0.0, 0.0, 0.52];
        let white = [1.0, 1.0, 1.0, 0.97];

        for (index, ch) in chars.into_iter().enumerate() {
            let rows = Self::glyph_rows(ch);
            for (row, bits) in rows.into_iter().enumerate() {
                for col in 0..5 {
                    if bits & (1 << (4 - col)) == 0 {
                        continue;
                    }
                    let x = left + (index * 6 + col) as f32 * scale;
                    let y = top + row as f32 * scale;
                    let pixel = scale * 0.84;
                    self.rect(x + 0.8, y + 1.0, pixel, pixel, shadow);
                    self.rect(x, y, pixel, pixel, white);
                }
            }
        }
    }

    fn button(&mut self, cx: f32, cy: f32, radius: f32, label: &str) {
        self.disc(cx, cy, radius, [1.0, 1.0, 1.0, 0.085], 48);
        self.ring(cx, cy, radius, (radius * 0.045).max(2.0), [1.0, 1.0, 1.0, 0.70], 48);
        self.ring(cx, cy, radius * 0.82, (radius * 0.014).max(1.0), [1.0, 1.0, 1.0, 0.30], 48);
        self.pixel_text(cx, cy, radius, label);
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
        if self.cached_size != Some((target.width, target.height)) {
            self.rebuild(target.width, target.height);
        }
        if self.cached_stick != self.stick {
            self.update_knob(self.stick);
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
            self.buffer_dirty = true;
            self.knob_dirty = false;
        }
        let buffer = self.buffer.as_ref().expect("buffer was allocated");
        if self.buffer_dirty {
            queue.write_buffer(buffer, 0, bytes);
            self.buffer_dirty = false;
            self.knob_dirty = false;
        } else if self.knob_dirty {
            // Stick movement changes only this small range; leave the static circles and
            // button backplates resident on the GPU instead of retransferring the whole HUD.
            let (start, end) = self.knob_vertices;
            if let Some(knob) = self.vertices.get(start..end) {
                let offset = (start * size_of::<Vertex>()) as u64;
                queue.write_buffer(buffer, offset, bytemuck::cast_slice(knob));
            }
            self.knob_dirty = false;
        }
        let buffer = self.buffer.as_ref().expect("buffer was allocated");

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

#[cfg(test)]
mod tests {
    use super::{control_layout, touch_button_at, TouchButton};

    #[test]
    fn reference_landscape_layout_matches_the_supplied_hud() {
        let l = control_layout(1536.0, 864.0);
        let close = |a: f32, b: f32| (a - b).abs() < 1.0;
        assert!(close(l.attack[0], 1390.0));
        assert!(close(l.attack[1], 574.0));
        assert!(close(l.attack_radius, 105.4));
        let expected = [
            [1350.2, 772.1], // 1: M2
            [1246.6, 717.4], // 2: spell 1
            [1192.2, 623.2], // 3: spell 2
            [1186.9, 517.8], // 4: spell 3
            [1238.0, 429.6], // Potion
            [1330.3, 364.9], // Pick
            [1442.7, 341.6], // Jump
        ];
        for (actual, expected) in l.actions.iter().zip(expected) {
            assert!(close(actual[0], expected[0]), "x: {actual:?} != {expected:?}");
            assert!(close(actual[1], expected[1]), "y: {actual:?} != {expected:?}");
        }
        assert!(close(l.stick[0], 192.7));
        assert!(close(l.stick[1], 629.9));
        assert!(close(l.stick_radius, 143.4));
    }

    #[test]
    fn top_shortcuts_match_reference_order_and_are_hit_tested() {
        for (width, height) in [(1536.0, 864.0), (2340.0, 1080.0), (1800.0, 800.0)] {
            let l = control_layout(width, height);
            let hit = |p: [f32; 2]| touch_button_at(p[0] as f64, p[1] as f64, width as f64, height as f64, false);
            assert_eq!(hit(l.menu), Some(TouchButton::Menu));
            assert_eq!(hit(l.map), Some(TouchButton::Map));
            assert_eq!(hit(l.inventory), Some(TouchButton::Inventory));
            assert_eq!(hit(l.crafting), Some(TouchButton::Crafting));
            for pair in [l.menu, l.map, l.inventory, l.crafting].windows(2) {
                let dx = pair[1][0] - pair[0][0];
                assert!(dx > l.utility_radius * 2.0);
            }
        }
    }

    #[test]
    fn combat_buttons_map_to_the_requested_inputs_and_order() {
        for (width, height) in [(1536.0, 864.0), (2340.0, 1080.0), (1080.0, 2340.0)] {
            let l = control_layout(width, height);
            let hit = |p: [f32; 2]| touch_button_at(p[0] as f64, p[1] as f64, width as f64, height as f64, false);
            assert_eq!(hit(l.attack), Some(TouchButton::Attack));
            assert_eq!(
                l.actions.map(hit),
                [
                    Some(TouchButton::SecondaryAttack),
                    Some(TouchButton::Spell1),
                    Some(TouchButton::Spell2),
                    Some(TouchButton::Spell3),
                    Some(TouchButton::Potion),
                    Some(TouchButton::Pick),
                    Some(TouchButton::Jump),
                ]
            );
        }
    }

    #[test]
    fn pick_is_a_persistent_button_even_without_an_aimed_item() {
        let l = control_layout(1536.0, 864.0);
        let p = l.actions[5];
        assert_eq!(
            touch_button_at(p[0] as f64, p[1] as f64, 1536.0, 864.0, false),
            Some(TouchButton::Pick)
        );
        assert_eq!(
            touch_button_at(p[0] as f64, p[1] as f64, 1536.0, 864.0, true),
            Some(TouchButton::Pick)
        );
    }

    #[test]
    fn combat_touch_targets_are_separate_and_inside_the_viewport() {
        for (width, height) in [(1536.0, 864.0), (2340.0, 1080.0), (1800.0, 800.0), (1080.0, 2340.0)] {
            let l = control_layout(width, height);
            let mut buttons = vec![(l.attack, l.attack_radius)];
            buttons.extend(l.actions.iter().copied().map(|p| (p, l.action_radius)));
            for (center, radius) in &buttons {
                assert!(center[0] - radius >= 0.0 && center[0] + radius <= width);
                assert!(center[1] - radius >= 0.0 && center[1] + radius <= height);
            }
            for i in 0..buttons.len() {
                for j in i + 1..buttons.len() {
                    let dx = buttons[i].0[0] - buttons[j].0[0];
                    let dy = buttons[i].0[1] - buttons[j].0[1];
                    let distance = (dx * dx + dy * dy).sqrt();
                    assert!(
                        distance >= buttons[i].1 + buttons[j].1 - 0.01,
                        "overlap between combat targets {i} and {j} at {width}x{height}"
                    );
                }
            }
        }
    }

    #[test]
    fn landscape_layout_scales_with_the_physical_viewport() {
        let physical = control_layout(2340.0, 1080.0);
        let scale = 2340.0 / 1560.0;
        let logical = control_layout(1560.0, 1080.0 / scale);
        let close = |a: f32, b: f32| (a - b).abs() < 0.01;
        assert!(close(physical.attack[0] / scale, logical.attack[0]));
        assert!(close(physical.attack[1] / scale, logical.attack[1]));
        assert!(close(physical.attack_radius / scale, logical.attack_radius));
        for (a, b) in physical.actions.iter().zip(logical.actions.iter()) {
            assert!(close(a[0] / scale, b[0]));
            assert!(close(a[1] / scale, b[1]));
        }
    }
}
