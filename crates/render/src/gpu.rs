use std::sync::{Arc, Mutex};

use bytemuck::{Pod, Zeroable};
use egui_wgpu::wgpu::{self, util::DeviceExt};

use crate::scene::{FillVert, Pt, Seg, Updates};
use crate::style::LAYERS;

const SHADER: &str = r#"
struct View {
    center: vec2<f32>,
    mpp: f32,       // meters per physical pixel
    ppp: f32,       // physical pixels per point
    viewport: vec2<f32>,
    show_vertices: f32,
    point_scale: f32, // 0 hides points (zoomed far out)
    alpha: f32,       // whole-layer opacity (inactive layers are dimmed)
    layers: u32,      // draw layers shown, a bit each (read on the CPU side)
    _p1: f32,
    _p2: f32,
};
@group(0) @binding(0) var<uniform> view: View;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) d: f32,
    @location(2) hw: f32,
    // Distance along the line and dash/gap, in physical pixels.
    @location(3) along: f32,
    @location(4) dash: vec4<f32>,
};

fn to_px(p: vec2<f32>) -> vec2<f32> {
    return (p - view.center) / view.mpp;
}

fn ndc(px: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(px / (view.viewport * 0.5), 0.0, 1.0);
}

@vertex
fn vs_seg(@builtin(vertex_index) vi: u32,
          @location(0) ab: vec4<f32>,
          @location(1) color: vec4<f32>,
          @location(2) width: f32,
          @location(3) dash: vec4<f32>,
          @location(4) start: f32,
          @location(5) offset: f32) -> VOut {
    var a = to_px(ab.xy);
    var b = to_px(ab.zw);
    var dir = b - a;
    let len = length(dir);
    if (len < 1e-4) { dir = vec2<f32>(1.0, 0.0); } else { dir = dir / len; }
    let nrm = vec2<f32>(-dir.y, dir.x);
    // A line to one side (left of the way's direction when positive).
    a = a + nrm * offset * view.ppp;
    b = b + nrm * offset * view.ppp;
    let hw = max(width * view.ppp * 0.5, 0.5);
    let fringe = hw + 1.0;
    var ends = array<f32, 6>(0.0, 0.0, 1.0, 0.0, 1.0, 1.0);
    var sides = array<f32, 6>(-1.0, 1.0, 1.0, -1.0, 1.0, -1.0);
    let e = ends[vi];
    let s = sides[vi];
    // Square caps of half the line width hide gaps at joints; lines to
    // one side (bands, side casings) end square, not past the corner.
    var cap = hw;
    if (abs(offset) > 0.0) { cap = 0.0; }
    let base = mix(a, b, e) + dir * (e * 2.0 - 1.0) * cap;
    var out: VOut;
    out.pos = ndc(base + nrm * s * fringe);
    out.color = vec4<f32>(color.rgb * color.a, color.a) * view.alpha;
    out.d = s * fringe;
    out.hw = hw;
    out.along = start / view.mpp + e * len + (e * 2.0 - 1.0) * cap;
    out.dash = dash * view.ppp;
    return out;
}

struct PtOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) stroke: vec4<f32>,
    // Where in the marker, in physical pixels from its center.
    @location(2) local: vec2<f32>,
    // Shape (0 square, 1 circle, n sides), half size and stroke, in pixels.
    @location(3) info: vec3<f32>,
};

@vertex
fn vs_pt(@builtin(vertex_index) vi: u32,
         @location(0) p: vec2<f32>,
         @location(1) color: vec4<f32>,
         @location(2) size: f32,
         @location(3) stroke: vec4<f32>,
         @location(4) stroke_w: f32,
         @location(5) shape: f32) -> PtOut {
    var xs = array<f32, 6>(-1.0, 1.0, 1.0, -1.0, 1.0, -1.0);
    var ys = array<f32, 6>(-1.0, -1.0, 1.0, -1.0, 1.0, 1.0);
    let h = size * view.ppp * 0.5 * view.point_scale;
    let sw = stroke_w * view.ppp * view.point_scale;
    // Half the outline outside, and a pixel for the soft edge.
    let q = vec2<f32>(xs[vi], ys[vi]) * (h + sw * 0.5 + 1.0);
    var out: PtOut;
    out.pos = ndc(to_px(p) + q);
    out.color = vec4<f32>(color.rgb * color.a, color.a) * view.alpha;
    out.stroke = vec4<f32>(stroke.rgb * stroke.a, stroke.a) * view.alpha;
    out.local = q;
    out.info = vec3<f32>(shape, h, sw);
    return out;
}

@fragment
fn fs_pt(in: PtOut) -> @location(0) vec4<f32> {
    let p = in.local;
    let h = in.info.y;
    let n = in.info.x;
    // Signed distance to the outline (negative inside), in pixels.
    var d: f32;
    if (n < 0.5) {
        d = max(abs(p.x), abs(p.y)) - h;
    } else if (n < 1.5) {
        d = length(p) - h;
    } else {
        // A regular polygon with a corner up.
        let an = 3.14159265 / n;
        let a = atan2(p.x, -p.y);
        let m = a - floor(a / (2.0 * an) + 0.5) * 2.0 * an;
        d = length(p) * cos(m) - h * cos(an);
    }
    // The outline is centered on the shape's edge.
    let sw = in.info.z;
    let cover = clamp(0.5 - (d - sw * 0.5), 0.0, 1.0);
    var c = in.color;
    if (sw > 0.0) {
        c = mix(in.color, in.stroke, clamp(d + sw * 0.5 + 0.5, 0.0, 1.0));
    }
    return c * cover;
}

@vertex
fn vs_fill(@location(0) p: vec2<f32>, @location(1) color: vec4<f32>) -> VOut {
    var out: VOut;
    out.pos = ndc(to_px(p));
    out.color = vec4<f32>(color.rgb * color.a, color.a) * view.alpha;
    out.d = 0.0;
    out.hw = 1.0;
    out.along = 0.0;
    out.dash = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    return out;
}

@fragment
fn fs(in: VOut) -> @location(0) vec4<f32> {
    // dash, gap, dash, gap: draw only inside a dash.
    let period = in.dash.x + in.dash.y + in.dash.z + in.dash.w;
    if (period > 0.0) {
        let m = in.along - floor(in.along / period) * period;
        let first = m < in.dash.x;
        let second = m >= in.dash.x + in.dash.y && m < in.dash.x + in.dash.y + in.dash.z;
        if (!first && !second) { discard; }
    }
    let a = clamp(in.hw - abs(in.d) + 0.5, 0.0, 1.0);
    return in.color * a;
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct ViewUniform {
    pub center: [f32; 2],
    pub mpp: f32,
    pub ppp: f32,
    pub viewport: [f32; 2],
    pub show_vertices: f32,
    pub point_scale: f32,
    pub alpha: f32,
    pub layers: u32,
    pub _pad: [f32; 2],
}

struct GpuSegs {
    buf: Option<wgpu::Buffer>,
    layers: [(u32, u32); LAYERS],
    fill_vbuf: Option<wgpu::Buffer>,
    fill_ibuf: Option<wgpu::Buffer>,
    fill_layers: [(u32, u32); LAYERS],
    bbox: [f32; 4],
    origin: [f64; 2],
    frame: usize,
}

struct GpuPts {
    buf: Option<wgpu::Buffer>,
    n_points: u32,
    n_total: u32,
    bbox: [f32; 4],
    origin: [f64; 2],
    frame: usize,
}

struct Frame {
    origin: [f64; 2],
    center: [f32; 2],
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

pub(crate) fn center_in(center: [f32; 2], scene: [f64; 2], chunk: [f64; 2]) -> [f32; 2] {
    [(center[0] as f64 + (scene[0] - chunk[0])) as f32, (center[1] as f64 + (scene[1] - chunk[1])) as f32]
}

pub(crate) struct Kit {
    module: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    pub bgl: wgpu::BindGroupLayout,
}

impl Kit {
    pub fn new(device: &wgpu::Device, name: &str, wgsl: &str) -> Kit {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(name), source: wgpu::ShaderSource::Wgsl(wgsl.into()) });
        let bgl = uniform_layout(device, name);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(name), bind_group_layouts: &[Some(&bgl)], ..Default::default() });
        Kit { module, layout, bgl }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn pipeline(&self, device: &wgpu::Device, format: wgpu::TextureFormat, vs: &str, fs: &str, stride: usize, attrs: &[wgpu::VertexAttribute], step: wgpu::VertexStepMode) -> wgpu::RenderPipeline {
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(vs),
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module: &self.module,
                entry_point: Some(vs),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: stride as u64, step_mode: step, attributes: attrs })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &self.module,
                entry_point: Some(fs),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING), write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }
}

pub fn uniform_layout(device: &wgpu::Device, name: &str) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(name),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }],
    })
}

pub fn buffer(device: &wgpu::Device, label: &str, bytes: &[u8], usage: wgpu::BufferUsages) -> Option<wgpu::Buffer> {
    (!bytes.is_empty()).then(|| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: bytes, usage }))
}

pub fn uniform(device: &wgpu::Device, bgl: &wgpu::BindGroupLayout, label: &str, size: usize) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(label), layout: bgl, entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }] });
    (buffer, group)
}

pub struct MapGpu {
    seg_pipeline: wgpu::RenderPipeline,
    pt_pipeline: wgpu::RenderPipeline,
    fill_pipeline: wgpu::RenderPipeline,
    bgl: wgpu::BindGroupLayout,
    layers: std::collections::HashMap<u64, LayerGpu>,
}

struct LayerGpu {
    origin: [f64; 2],
    frames: Vec<Frame>,
    segs: Vec<GpuSegs>,
    pts: Vec<GpuPts>,
}

impl MapGpu {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let kit = Kit::new(device, "mapache map", SHADER);
        let seg_attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Unorm8x4, 2 => Float32, 3 => Float32x4, 4 => Float32, 5 => Float32];
        let pt_attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Unorm8x4, 2 => Float32, 3 => Unorm8x4, 4 => Float32, 5 => Float32];
        let fill_attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Unorm8x4];
        let inst = wgpu::VertexStepMode::Instance;
        let seg_pipeline = kit.pipeline(device, format, "vs_seg", "fs", std::mem::size_of::<Seg>(), &seg_attrs, inst);
        let pt_pipeline = kit.pipeline(device, format, "vs_pt", "fs_pt", std::mem::size_of::<Pt>(), &pt_attrs, inst);
        let fill_pipeline = kit.pipeline(device, format, "vs_fill", "fs", std::mem::size_of::<FillVert>(), &fill_attrs, wgpu::VertexStepMode::Vertex);
        MapGpu { seg_pipeline, pt_pipeline, fill_pipeline, bgl: kit.bgl, layers: Default::default() }
    }

    fn layer(&mut self, uid: u64) -> &mut LayerGpu {
        self.layers.entry(uid).or_insert_with(|| LayerGpu { origin: [0.0; 2], frames: Vec::new(), segs: Vec::new(), pts: Vec::new() })
    }
}

impl LayerGpu {
    fn sync_frames(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, bgl: &wgpu::BindGroupLayout, view: &ViewUniform) {
        let mut origins: Vec<[f64; 2]> = Vec::new();
        for o in self.segs.iter().map(|c| c.origin).chain(self.pts.iter().map(|c| c.origin)) {
            if !origins.contains(&o) {
                origins.push(o);
            }
        }
        self.frames.retain(|f| origins.contains(&f.origin));
        for o in origins {
            if !self.frames.iter().any(|f| f.origin == o) {
                let (uniform, bind_group) = uniform(device, bgl, "mapache view", std::mem::size_of::<ViewUniform>());
                self.frames.push(Frame { origin: o, center: [0.0; 2], uniform, bind_group });
            }
        }
        for f in &mut self.frames {
            f.center = center_in(view.center, self.origin, f.origin);
            let v = ViewUniform { center: f.center, ..*view };
            queue.write_buffer(&f.uniform, 0, bytemuck::bytes_of(&v));
        }
        let frame = |o: [f64; 2], frames: &[Frame]| frames.iter().position(|f| f.origin == o).unwrap_or(0);
        for c in &mut self.segs {
            c.frame = frame(c.origin, &self.frames);
        }
        for c in &mut self.pts {
            c.frame = frame(c.origin, &self.frames);
        }
    }

    fn apply(&mut self, device: &wgpu::Device, u: Updates) {
        if u.reset {
            self.segs.clear();
            self.pts.clear();
        }
        if let Some(o) = u.origin {
            self.origin = o;
        }
        let make_as = |label: &str, bytes: &[u8], usage: wgpu::BufferUsages| buffer(device, label, bytes, usage);
        let make = |label: &str, bytes: &[u8]| make_as(label, bytes, wgpu::BufferUsages::VERTEX);
        for (i, c) in u.segs {
            if self.segs.len() <= i {
                self.segs.resize_with(i + 1, || GpuSegs {
                    buf: None,
                    layers: [(0, 0); LAYERS],
                    fill_vbuf: None,
                    fill_ibuf: None,
                    fill_layers: [(0, 0); LAYERS],
                    bbox: [0.0; 4],
                    origin: [0.0; 2],
                    frame: 0,
                });
            }
            self.segs[i] = GpuSegs {
                buf: make("segs", bytemuck::cast_slice(&c.segs)),
                layers: c.layers,
                fill_vbuf: make("fill verts", bytemuck::cast_slice(&c.fill_verts)),
                fill_ibuf: make_as("fill idx", bytemuck::cast_slice(&c.fill_idx), wgpu::BufferUsages::INDEX),
                fill_layers: c.fill_layers,
                bbox: c.bbox,
                origin: c.origin,
                frame: 0,
            };
        }
        for (i, c) in u.pts {
            if self.pts.len() <= i {
                self.pts.resize_with(i + 1, || GpuPts { buf: None, n_points: 0, n_total: 0, bbox: [0.0; 4], origin: [0.0; 2], frame: 0 });
            }
            self.pts[i] = GpuPts {
                buf: make("pts", bytemuck::cast_slice(&c.pts)),
                n_points: c.n_points,
                n_total: c.pts.len() as u32,
                bbox: c.bbox,
                origin: c.origin,
                frame: 0,
            };
        }
    }
}

pub type UpdateQueue = Arc<Mutex<Vec<(u64, Updates)>>>;

pub struct LayerDraw {
    pub uid: u64,
    pub view: ViewUniform,
}

pub struct MapPaint {
    pub draws: Vec<LayerDraw>,
    pub live: Vec<u64>,
    pub updates: UpdateQueue,
    pub format: wgpu::TextureFormat,
}

impl egui_wgpu::CallbackTrait for MapPaint {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        res: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if res.get::<MapGpu>().is_none() {
            res.insert(MapGpu::new(device, self.format));
        }
        let gpu: &mut MapGpu = res.get_mut().unwrap();
        let pending = std::mem::take(&mut *self.updates.lock().unwrap());
        for (uid, u) in pending {
            let t = std::time::Instant::now();
            let n = u.segs.len() + u.pts.len();
            gpu.layer(uid).apply(device, u);
            if std::env::var_os("MAPACHE_TIMING").is_some() {
                eprintln!("  gpu upload {n} chunks {:?}", t.elapsed());
            }
        }
        gpu.layers.retain(|uid, _| self.live.contains(uid));
        let MapGpu { bgl, layers, .. } = gpu;
        for d in &self.draws {
            if let Some(l) = layers.get_mut(&d.uid) {
                l.sync_frames(device, queue, bgl, &d.view);
            }
        }
        Vec::new()
    }

    fn paint(&self, _info: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, res: &egui_wgpu::CallbackResources) {
        let Some(gpu) = res.get::<MapGpu>() else { return };
        for d in &self.draws {
            if let Some(layer) = gpu.layers.get(&d.uid) {
                draw_layer(gpu, layer, &d.view, pass);
            }
        }
    }
}

fn draw_layer(gpu: &MapGpu, layer: &LayerGpu, v: &ViewUniform, pass: &mut wgpu::RenderPass<'static>) {
    let Some(first) = layer.frames.first() else { return };
    let (hw, hh) = (v.viewport[0] * 0.5 * v.mpp * 1.05, v.viewport[1] * 0.5 * v.mpp * 1.05);
    let visible = |b: &[f32; 4], frame: usize| {
        let c = layer.frames.get(frame).unwrap_or(first).center;
        b[0] <= c[0] + hw && b[2] >= c[0] - hw && b[1] <= c[1] + hh && b[3] >= c[1] - hh
    };
    let mut bound = usize::MAX;
    let mut bind = |frame: usize, pass: &mut wgpu::RenderPass<'static>| {
        if frame != bound {
            pass.set_bind_group(0, &layer.frames.get(frame).unwrap_or(first).bind_group, &[]);
            bound = frame;
        }
    };
    for l in (0..LAYERS).filter(|l| v.layers & (1 << l) != 0) {
        pass.set_pipeline(&gpu.fill_pipeline);
        for c in layer.segs.iter().filter(|c| visible(&c.bbox, c.frame)) {
            let (s, e) = c.fill_layers[l];
            if let (Some(vb), Some(ib), true) = (&c.fill_vbuf, &c.fill_ibuf, e > s) {
                bind(c.frame, pass);
                pass.set_vertex_buffer(0, vb.slice(..));
                pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(s..e, 0, 0..1);
            }
        }
        pass.set_pipeline(&gpu.seg_pipeline);
        for c in layer.segs.iter().filter(|c| visible(&c.bbox, c.frame)) {
            let (s, e) = c.layers[l];
            if let (Some(buf), true) = (&c.buf, e > s) {
                bind(c.frame, pass);
                pass.set_vertex_buffer(0, buf.slice(..));
                pass.draw(0..6, s..e);
            }
        }
    }
    if v.point_scale <= 0.0 {
        return;
    }
    pass.set_pipeline(&gpu.pt_pipeline);
    for c in layer.pts.iter().filter(|c| visible(&c.bbox, c.frame)) {
        let Some(buf) = &c.buf else { continue };
        let n = if v.show_vertices > 0.5 { c.n_total } else { c.n_points };
        if n > 0 {
            bind(c.frame, pass);
            pass.set_vertex_buffer(0, buf.slice(..));
            pass.draw(0..6, 0..n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chunk_built_around_another_origin_is_drawn_in_place() {
        let (old, scene) = ([-400_000.0, 4_900_000.0], [2_600_000.0, 4_900_000.0]);
        let point_old = [3_000_123.456f64, 1.5];
        let center_scene = [(point_old[0] + old[0] - scene[0]) as f32, (point_old[1] + old[1] - scene[1]) as f32];
        let c = center_in(center_scene, scene, old);
        assert!((c[0] as f64 - point_old[0]).abs() < 0.25 && (c[1] as f64 - point_old[1]).abs() < 1e-3, "{c:?}");
        assert_eq!(center_in([1.0, 2.0], scene, scene), [1.0, 2.0]);
    }
}
