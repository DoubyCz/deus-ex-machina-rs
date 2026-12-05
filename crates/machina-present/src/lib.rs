//! GPU prezentace (krok D v `docs/architektura.md`): snimek sklada shader na grafice (Vulkan).
//!
//! Na GPU je pet textur: stranka (RGBA, alfa 0 = pruhledne), textura pozadi 256x256
//! v indexech palety, paleta pozadi 256x1, kurzor a prekryv (shell nebo dialog). CPU kazdy
//! snimek posle jen par cisel (desetinna poloha scrollu, jas, kurzor). Obraz je bit po bitu
//! stejny jako z CPU cesty (`Viewer::draw_scaled`). Kazda textura se nahrava jen pri zmene.
//!
//! Co je videt ([`Layer`]): stranka cisla; jen prekryv (shell); stranka pod prekryvem (MiniHelp
//! nad cislem: stranka zustava na grafice, dialog je prekryv s pruhlednym okolim).

use std::num::NonZeroU64;

/// Velikost parametru snimku v bajtech (`Params` v `shader.wgsl`).
const PARAMS_SIZE: u64 = 160;

/// Polohy posunu v pevne radove carce 1/256 bodu: spolecne s CPU cestami v jadre.
pub use machina_core::par94fx::{fixed, fixed_point};

/// Obdelnik obrazu v okne: x, y, sirka, vyska (pixely).
pub type Viewport = (u32, u32, u32, u32);

/// Co se sklada.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layer {
    /// Stranka + pozadi + kurzor, cele stmivane.
    Page,
    /// Jen prekryv (shell) + kurzor, bez stmivani.
    Overlay,
    /// Stranka + pozadi (stmivane), nad tim prekryv (dialog) a kurzor nestmivane.
    PageUnderOverlay,
}

/// Strankove prolinani (druhe pozadi), spolecny typ s jadrem.
pub use machina_core::par94fx::SweepFrame as Sweep;

/// Stav snimku stranky.
#[derive(Clone, Copy, Debug)]
pub struct PageFrame {
    /// Logicka obrazovka (sirka, vyska), u cisel 360x464.
    pub screen: (u32, u32),
    pub scroll: (f64, f64),
    /// Poloha textury pozadi (body stranky): stejna jako `scroll`, s paralaxou jina (pozadi
    /// jede pomaleji nez obsah).
    pub bg_scroll: (f64, f64),
    /// Kurzor v bodech obrazovky.
    pub cursor: Option<(i32, i32)>,
    /// Jas 0..=256 jako v CPU ceste.
    pub brightness: u32,
    /// Pruhlednost obsahu stranky 0..=256 (strankove prolinani), jinak 256.
    pub content_alpha: u32,
    /// Strankove prolinani, kdyz bezi.
    pub sweep: Option<Sweep>,
    /// Zvetseny obrazek (klik na obrazek), kdyz je.
    pub zoom: Option<machina_core::par94fx::ZoomFrame>,
}

impl Default for PageFrame {
    fn default() -> Self {
        Self { screen: (0, 0), scroll: (0.0, 0.0), bg_scroll: (0.0, 0.0), cursor: None, brightness: 256, content_alpha: 256, sweep: None, zoom: None }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Params {
    viewport: [f32; 4],
    scroll: [i32; 2],
    screen: [f32; 2],
    cursor: [f32; 2],
    brightness: f32,
    mode: u32,
    page_size: [u32; 2],
    cursor_size: [u32; 2],
    bg_scroll: [i32; 2],
    other_bg_scroll: [i32; 2],
    sweep: [i32; 4],
    content_alpha: i32,
    pad: [i32; 3],
    zoom_src: [i32; 4],
    zoom_dst: [i32; 4],
    zoom: [i32; 4],
}

impl Params {
    fn bytes(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(PARAMS_SIZE as usize);
        for v in &self.viewport {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for v in &self.scroll {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for v in self.screen.iter().chain(&self.cursor) {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&self.brightness.to_le_bytes());
        b.extend_from_slice(&self.mode.to_le_bytes());
        for v in self.page_size.iter().chain(&self.cursor_size) {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for v in self.bg_scroll.iter().chain(&self.other_bg_scroll) {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for v in self.sweep.iter().chain(std::iter::once(&self.content_alpha)).chain(&self.pad) {
            b.extend_from_slice(&v.to_le_bytes());
        }
        for v in self.zoom_src.iter().chain(&self.zoom_dst).chain(&self.zoom) {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b
    }
}

/// Pixely 0x??RRGGBB jako BGRA bajty; `opaque` = alfa vzdy 255 (paleta, hotovy snimek),
/// jinak alfa podle pixelu (stranka: 0 = pruhledne).
fn bgra(px: &[u32], opaque: bool) -> Vec<u8> {
    px.iter().flat_map(|&p| {
        let [b, g, r, a] = p.to_le_bytes();
        [b, g, r, if opaque { 255 } else { a }]
    }).collect()
}

/// Format plochy: 8bitovy bez sRGB prevodu, at hodnoty jdou na obrazovku jako z CPU cesty.
/// Pozor na `Rgba16Float` a dalsi siroke formaty: kompozitor je cte jako linearni svetlo
/// (barevny prostor `ExtendedSrgbLinear`) a obraz pak vypada vyrazne svetlejsi. RADV je nabizi
/// pred `Bgra8Unorm`, proto prvni "bez sRGB" nestaci.
#[must_use]
pub fn choose_format(formats: &[wgpu::TextureFormat]) -> wgpu::TextureFormat {
    use wgpu::TextureFormat as F;
    [F::Bgra8Unorm, F::Rgba8Unorm]
        .into_iter()
        .find(|f| formats.contains(f))
        // jinak sRGB varianta s rucnim prevodem by byla potreba; zatim aspon prvni nabidnuty
        .unwrap_or(formats[0])
}

struct Tex {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    size: (u32, u32),
}

pub struct Presenter {
    /// Plocha okna; `None` = jen vykreslovani mimo obrazovku (test shody s CPU).
    surface: Option<wgpu::Surface<'static>>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    params: wgpu::Buffer,
    page: Tex,
    bg: Tex,
    pal: Tex,
    cursor: Tex,
    overlay: Tex,
    bg2: Tex,
    pal2: Tex,
    bind: Option<wgpu::BindGroup>,
    max_dim: u32,
}

impl Presenter {
    /// Otevre Vulkan na okne. `None`, kdyz grafika neni (pak zustava CPU cesta).
    pub fn new(target: impl Into<wgpu::SurfaceTarget<'static>>, width: u32, height: u32) -> Option<Self> {
        let instance = Self::instance();
        let surface = instance.create_surface(target).ok()?;
        Self::build(&instance, Some(surface), width, height)
    }

    /// Bez okna: jen vykreslovani mimo obrazovku ([`Self::render_offscreen`]), pro test shody s CPU.
    pub fn headless() -> Option<Self> {
        Self::build(&Self::instance(), None, 1, 1)
    }

    fn instance() -> wgpu::Instance {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::VULKAN;
        wgpu::Instance::new(desc)
    }

    fn build(instance: &wgpu::Instance, surface: Option<wgpu::Surface<'static>>, width: u32, height: u32) -> Option<Self> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: surface.as_ref(),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .ok()?;
        let limits = adapter.limits();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("machina"),
            required_limits: limits.clone(),
            ..Default::default()
        }))
        .ok()?;
        // barvy bez gama prevodu (stejne hodnoty jako CPU cesta)
        let (format, alpha_mode) = match &surface {
            Some(sf) => {
                let caps = sf.get_capabilities(&adapter);
                if std::env::var_os("PARENISTE_GPU_DEBUG").is_some() {
                    eprintln!("gpu: {:?}, formaty plochy {:?}, vybran {:?}", adapter.get_info().name, caps.formats, choose_format(&caps.formats));
                }
                // neprusvitne okno: kompozitor nemusi michat s pozadim a pri cele obrazovce muze
                // snimek poslat rovnou na displej (direct scanout)
                let alpha = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) { wgpu::CompositeAlphaMode::Opaque } else { caps.alpha_modes[0] };
                if std::env::var_os("PARENISTE_GPU_DEBUG").is_some() {
                    eprintln!("gpu: alfa {:?} z {:?}", alpha, caps.alpha_modes);
                }
                (choose_format(&caps.formats), alpha)
            }
            None => (wgpu::TextureFormat::Bgra8Unorm, wgpu::CompositeAlphaMode::Opaque),
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: width.max(1),
            height: height.max(1),
            // FIFO = v rytmu monitoru, bez trhani
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 1,
            alpha_mode,
            view_formats: vec![],
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        if let Some(sf) = &surface {
            sf.configure(&device, &config);
        }

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("snimek"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let tex_entry = |binding, sample_type| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let float = wgpu::TextureSampleType::Float { filterable: false };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("snimek"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: NonZeroU64::new(PARAMS_SIZE),
                    },
                    count: None,
                },
                tex_entry(1, float),
                tex_entry(2, wgpu::TextureSampleType::Uint),
                tex_entry(3, float),
                tex_entry(4, float),
                tex_entry(5, float),
                tex_entry(6, wgpu::TextureSampleType::Uint),
                tex_entry(7, float),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("snimek"),
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("snimek"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("parametry"),
            size: PARAMS_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let rgba = wgpu::TextureFormat::Bgra8Unorm;
        let page = Self::make_tex(&device, (1, 1), rgba);
        let bg = Self::make_tex(&device, (256, 256), wgpu::TextureFormat::R8Uint);
        let pal = Self::make_tex(&device, (256, 1), rgba);
        let cursor = Self::make_tex(&device, (8, 16), rgba);
        let overlay = Self::make_tex(&device, (1, 1), rgba);
        let bg2 = Self::make_tex(&device, (256, 256), wgpu::TextureFormat::R8Uint);
        let pal2 = Self::make_tex(&device, (256, 1), rgba);
        Some(Self { surface, device, queue, config, pipeline, layout, params, page, bg, pal, cursor, overlay, bg2, pal2, bind: None, max_dim: limits.max_texture_dimension_2d })
    }

    fn make_tex(device: &wgpu::Device, size: (u32, u32), format: wgpu::TextureFormat) -> Tex {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: size.0.max(1), height: size.1.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Tex { texture, view, size }
    }

    fn upload(queue: &wgpu::Queue, tex: &Tex, data: &[u8], bytes_per_px: u32) {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &tex.texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(tex.size.0 * bytes_per_px), rows_per_image: Some(tex.size.1) },
            wgpu::Extent3d { width: tex.size.0, height: tex.size.1, depth_or_array_layers: 1 },
        );
    }

    /// Nejvetsi vyska stranky, kterou grafika unese jako jednu texturu.
    #[must_use]
    pub fn max_texture(&self) -> u32 {
        self.max_dim
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if (width, height) != (self.config.width, self.config.height) && width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            if let Some(sf) = &self.surface {
                sf.configure(&self.device, &self.config);
            }
        }
    }

    /// Nova stranka (pixely 0xFFRRGGBB, 0 = pruhledne). Vyssi nez limit grafiky se orizne.
    pub fn set_page(&mut self, px: &[u32], width: u32, height: u32) {
        let h = height.min(self.max_dim);
        if self.page.size != (width, h) {
            self.page = Self::make_tex(&self.device, (width, h), wgpu::TextureFormat::Bgra8Unorm);
            self.bind = None;
        }
        Self::upload(&self.queue, &self.page, &bgra(&px[..(width * h) as usize], false), 4);
    }

    /// Prekryv velikosti logicke obrazovky: shell (cely neprusvitny) nebo dialog
    /// (pixely 0xFFRRGGBB, alfa 0 = pruhledne, pod nim je stranka).
    pub fn set_overlay(&mut self, px: &[u32], width: u32, height: u32) {
        if self.overlay.size != (width, height) {
            self.overlay = Self::make_tex(&self.device, (width, height), wgpu::TextureFormat::Bgra8Unorm);
            self.bind = None;
        }
        Self::upload(&self.queue, &self.overlay, &bgra(px, false), 4);
    }

    /// Textura pozadi (256x256 indexu) a jeji paleta (0x??RRGGBB).
    pub fn set_background(&mut self, texture: &[u8], palette: &[u32; 256]) {
        Self::upload(&self.queue, &self.bg, &texture[..65536], 1);
        Self::upload(&self.queue, &self.pal, &bgra(palette, true), 4);
    }

    /// Druhe pozadi pro strankove prolinani (stranka, ktera odjizdi nebo prijizdi).
    pub fn set_other_background(&mut self, texture: &[u8], palette: &[u32; 256]) {
        Self::upload(&self.queue, &self.bg2, &texture[..65536], 1);
        Self::upload(&self.queue, &self.pal2, &bgra(palette, true), 4);
    }

    /// Kurzor `width` x `height` (alfa 0 = pruhledne): cisla 8x16, shell kurzor Machiny.
    pub fn set_cursor(&mut self, px: &[u32], width: u32, height: u32) {
        if self.cursor.size != (width, height) {
            self.cursor = Self::make_tex(&self.device, (width, height), wgpu::TextureFormat::Bgra8Unorm);
            self.bind = None;
        }
        Self::upload(&self.queue, &self.cursor, &bgra(px, false), 4);
    }

    fn bind_group(&mut self) -> &wgpu::BindGroup {
        let (device, layout) = (&self.device, &self.layout);
        let (params, page, bg, pal, cursor, overlay, bg2, pal2) = (&self.params, &self.page, &self.bg, &self.pal, &self.cursor, &self.overlay, &self.bg2, &self.pal2);
        self.bind.get_or_insert_with(|| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("snimek"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: params.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&page.view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&bg.view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&pal.view) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&cursor.view) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&overlay.view) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&bg2.view) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&pal2.view) },
                ],
            })
        })
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    fn write_params(&self, viewport: Viewport, layer: Layer, f: &PageFrame) {
        let p = Params {
            viewport: [viewport.0 as f32, viewport.1 as f32, viewport.2 as f32, viewport.3 as f32],
            scroll: [fixed(f.scroll.0), fixed(f.scroll.1)],
            screen: [f.screen.0 as f32, f.screen.1 as f32],
            cursor: f.cursor.map_or([-10000.0; 2], |(x, y)| [x as f32, y as f32]),
            brightness: f.brightness as f32,
            mode: match layer {
                Layer::Page => 0,
                Layer::Overlay => 1,
                Layer::PageUnderOverlay => 2,
            },
            page_size: [self.page.size.0, self.page.size.1],
            cursor_size: [self.cursor.size.0, self.cursor.size.1],
            bg_scroll: [fixed(f.bg_scroll.0), fixed(f.bg_scroll.1)],
            other_bg_scroll: f.sweep.map_or([0; 2], |s| [fixed(s.other_bg_scroll.0), fixed(s.other_bg_scroll.1)]),
            sweep: f.sweep.map_or([0; 4], |s| [s.other_weight.clamp(0, 256), s.blur.max(0), 0, 1]),
            content_alpha: f.content_alpha.min(256) as i32,
            pad: [0; 3],
            zoom_src: f.zoom.map_or([0; 4], |z| [z.src.0, z.src.1, z.src.2, z.src.3]),
            zoom_dst: f.zoom.map_or([0; 4], |z| [z.dst.0, z.dst.1, z.dst.2.max(1), z.dst.3.max(1)]),
            zoom: f.zoom.map_or([0; 4], |z| [z.dim, 1, 0, 0]),
        };
        self.queue.write_buffer(&self.params, 0, &p.bytes());
    }

    fn encode(&mut self, view: &wgpu::TextureView) -> wgpu::CommandEncoder {
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("snimek") });
        let bind = self.bind_group().clone();
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("snimek"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.draw(0..3, 0..1);
        }
        enc
    }

    /// Vykresli a preda snimek do okna. Vraci `false`, kdyz plocha neni k dispozici (okno se
    /// meni, snimek se preskoci).
    pub fn render(&mut self, viewport: Viewport, layer: Layer, frame_state: &PageFrame) -> bool {
        self.write_params(viewport, layer, frame_state);
        let Some(sf) = &self.surface else { return false };
        let frame = match sf.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            _ => {
                sf.configure(&self.device, &self.config);
                return false;
            }
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let enc = self.encode(&view);
        self.queue.submit([enc.finish()]);
        self.queue.present(frame);
        true
    }

    /// Vykresli snimek `width` x `height` mimo obrazovku a vrati pixely 0x00RRGGBB
    /// (stejny format jako CPU cesta), pro test shody GPU a CPU.
    pub fn render_offscreen(&mut self, width: u32, height: u32, viewport: Viewport, layer: Layer, frame_state: &PageFrame) -> Vec<u32> {
        self.write_params(viewport, layer, frame_state);
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("mimo obrazovku"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut enc = self.encode(&view);
        // radky bufferu zarovnane na 256 bajtu
        let row = (width * 4).div_ceil(256) * 256;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cteni"),
            size: u64::from(row * height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &target, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(height) } },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        let slice = buf.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        let Ok(data) = slice.get_mapped_range() else { return Vec::new() };
        let mut out = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            let r = &data[(y * row) as usize..][..(width * 4) as usize];
            out.extend(r.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes([c[0], c[1], c[2], 0])));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::TextureFormat as F;

    /// Formaty, ktere nabizi RADV na Radeonu 860M (Wayland): 16bitovy float pred 8bitovym.
    #[test]
    fn osmibitovy_format_ne_float() {
        let radv = [F::Bgra8UnormSrgb, F::Rgba8UnormSrgb, F::Rgba16Float, F::Rgba16Unorm, F::Rgb10a2Unorm, F::Bgra8Unorm, F::Rgba8Unorm];
        assert_eq!(choose_format(&radv), F::Bgra8Unorm);
        assert_eq!(choose_format(&[F::Rgba16Float, F::Rgba8Unorm]), F::Rgba8Unorm);
    }
}
