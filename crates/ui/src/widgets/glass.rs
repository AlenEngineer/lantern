//! Liquid glass: rounded shapes that blur, bend and light what is behind
//! them, drawn with a custom wgpu shader.
//!
//! What the glass sees is one of two things:
//!
//! - [`Glass::screen`]: whatever the window has drawn under it this frame,
//!   copied as the glass is drawn. Only what is drawn in an earlier layer is
//!   under it: put the glass in a later child of a `stack!` than what it
//!   should show. It needs a window whose frame can be copied, which
//!   Lantern's patched `iced_wgpu` allows where the GPU does (see ADR 12
//!   in `ARCHITECTURE.md`); elsewhere the glass is its tint, solid.
//! - [`Glass::new`]: a [`Backdrop`] picture it is given, which the app also
//!   draws underneath, usually with an `image` widget over the same bounds.
//!   It is uploaded and blurred once, and its colours can be read on the CPU
//!   ([`Backdrop::average`]).
//!
//! Every shape in one [`Glass`] melts into its neighbours when they come
//! closer than [`Style::merge`]. Put text and controls on top with a later
//! child of a `stack!`.

use std::collections::HashMap;
use std::fmt;

use iced::advanced::image::Id;
use iced::mouse;
use iced::wgpu;
use iced::widget::image::Handle;
use iced::widget::shader::{self, Shader, Viewport};
use iced::widget::{Space, Stack};
use iced::{Color, Element, Length, Rectangle};

/// The most shapes one [`Glass`] draws; the rest are ignored.
pub const MAX_SHAPES: usize = 8;

/// How long an unused backdrop's textures stay on the GPU, in frames.
const BACKDROP_TTL: u64 = 120;

/// The picture behind the glass: an iced image already decoded to RGBA.
///
/// It is the same [`Handle`] the app draws under the glass, so cloning it
/// copies nothing. Each handle is uploaded and blurred once, the first time
/// glass is drawn over it, and kept on the GPU while glass keeps using it.
#[derive(Clone)]
pub struct Backdrop {
    handle: Handle,
    width: u32,
    height: u32,
}

impl Backdrop {
    /// A backdrop from `width * height * 4` bytes of sRGB RGBA, row by row.
    ///
    /// Returns `None` when the byte count doesn't match the size or the size
    /// is zero.
    pub fn from_rgba(width: u32, height: u32, pixels: Vec<u8>) -> Option<Self> {
        Self::from_handle(&Handle::from_rgba(width, height, pixels))
    }

    /// The backdrop of an image handle holding decoded pixels. A handle that
    /// is still a path or encoded bytes has none to give, and is `None`.
    pub fn from_handle(handle: &Handle) -> Option<Self> {
        let Handle::Rgba {
            width,
            height,
            pixels,
            ..
        } = handle
        else {
            return None;
        };
        let expected = u64::from(*width) * u64::from(*height) * 4;
        if *width == 0 || *height == 0 || pixels.len() as u64 != expected {
            return None;
        }
        Some(Self {
            handle: handle.clone(),
            width: *width,
            height: *height,
        })
    }

    /// The handle to draw the same picture with, under the glass.
    pub fn handle(&self) -> &Handle {
        &self.handle
    }

    /// The backdrop's size in pixels.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// The picture's average colour over `area`, given as a share of its
    /// width and height (0 to 1 each way), averaged as light adds up, from
    /// at most 16 × 16 of its pixels. `None` when `area` misses it.
    pub fn average(&self, area: Rectangle) -> Option<Color> {
        let left = area.x.max(0.0);
        let top = area.y.max(0.0);
        let right = (area.x + area.width).min(1.0);
        let bottom = (area.y + area.height).min(1.0);
        if right <= left || bottom <= top {
            return None;
        }
        const STEPS: u32 = 16;
        let pixels = self.pixels();
        let mut sum = [0.0_f32; 3];
        for row in 0..STEPS {
            for column in 0..STEPS {
                let u = left + (right - left) * (column as f32 + 0.5) / STEPS as f32;
                let v = top + (bottom - top) * (row as f32 + 0.5) / STEPS as f32;
                let x = ((u * self.width as f32) as u32).min(self.width - 1);
                let y = ((v * self.height as f32) as u32).min(self.height - 1);
                let at = ((y * self.width + x) * 4) as usize;
                let [r, g, b, _] =
                    Color::from_rgb8(pixels[at], pixels[at + 1], pixels[at + 2]).into_linear();
                sum[0] += r;
                sum[1] += g;
                sum[2] += b;
            }
        }
        let n = (STEPS * STEPS) as f32;
        let [r, g, b] = sum.map(|c| to_srgb(c / n));
        Some(Color::from_rgb(r, g, b))
    }

    /// The picture made at most `limit` pixels each way, a block of pixels
    /// averaged into one: a GPU can't hold a texture past its limit, and a
    /// panorama is often wider. `None` when it already fits.
    fn shrunk(&self, limit: u32) -> Option<(u32, u32, Vec<u8>)> {
        let most = self.width.max(self.height);
        if most <= limit {
            return None;
        }
        let block = most.div_ceil(limit.max(1));
        let (width, height) = (self.width / block, self.height / block);
        let (width, height) = (width.max(1), height.max(1));
        let pixels = self.pixels();
        let mut out = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0_u32; 4];
                let mut n = 0;
                for dy in 0..block {
                    for dx in 0..block {
                        let (px, py) = (x * block + dx, y * block + dy);
                        if px >= self.width || py >= self.height {
                            continue;
                        }
                        let at = ((py * self.width + px) * 4) as usize;
                        for (c, total) in sum.iter_mut().enumerate() {
                            *total += u32::from(pixels[at + c]);
                        }
                        n += 1;
                    }
                }
                out.extend(sum.map(|total| (total / n.max(1)) as u8));
            }
        }
        Some((width, height, out))
    }

    fn pixels(&self) -> &[u8] {
        match &self.handle {
            Handle::Rgba { pixels, .. } => pixels,
            Handle::Path(..) | Handle::Bytes(..) => &[],
        }
    }
}

impl fmt::Debug for Backdrop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Backdrop")
            .field("handle", &self.handle)
            .finish_non_exhaustive()
    }
}

/// One piece of glass: a rounded rectangle, in logical pixels relative to the
/// [`Glass`] widget's top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    /// Where the shape sits inside the widget.
    pub bounds: Rectangle,
    /// Its corner radius; half the shorter side makes a pill or a circle.
    pub radius: f32,
}

/// How the glass looks. Lengths are logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    /// A colour laid over the backdrop, and how much of it (its alpha).
    pub tint: Color,
    /// How far the rim pulls the backdrop in. Negative pushes it out.
    pub refraction: f32,
    /// How wide the curved rim is.
    pub bezel: f32,
    /// How much red and blue part at the rim, 0 to about 0.5.
    pub dispersion: f32,
    /// How much of the blurred backdrop shows, 0 (clear) to 1 (frosted).
    pub frost: f32,
    /// How many halvings the blur goes down, 1 to 6. Each one doubles it.
    pub blur: u32,
    /// How bright the rim light is, 0 to 1.
    pub highlight: f32,
    /// Where the light comes from, in radians: 0 is right, -π/2 is up.
    pub light_angle: f32,
    /// How dark the drop shadow is, 0 to 1.
    pub shadow: f32,
    /// How close two shapes come before they melt together.
    pub merge: f32,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            tint: Color::from_rgba(1.0, 1.0, 1.0, 0.08),
            refraction: 30.0,
            bezel: 24.0,
            dispersion: 0.12,
            frost: 0.75,
            blur: 3,
            highlight: 0.5,
            light_angle: -2.2,
            shadow: 0.5,
            merge: 28.0,
        }
    }
}

/// What a [`Glass`] sees through it.
#[derive(Debug, Clone)]
enum Source {
    /// A picture, drawn at `bounds` within the widget (else filling it),
    /// with `outside` past its edges.
    Picture {
        backdrop: Backdrop,
        bounds: Option<Rectangle>,
        outside: Option<Color>,
    },
    /// What the window has drawn under it this frame.
    Screen,
}

/// A [`shader::Program`] that draws glass shapes over what is behind them.
#[derive(Debug, Clone)]
pub struct Glass {
    source: Source,
    shapes: Vec<Shape>,
    /// One shape filling the widget, with this corner radius.
    filling: Option<f32>,
    style: Style,
}

impl Glass {
    /// Glass over `backdrop`, which by default fills the widget's bounds.
    pub fn new(backdrop: Backdrop) -> Self {
        Self::of(Source::Picture {
            backdrop,
            bounds: None,
            outside: None,
        })
    }

    /// Glass over whatever the window drew under it this frame.
    pub fn screen() -> Self {
        Self::of(Source::Screen)
    }

    fn of(source: Source) -> Self {
        Self {
            source,
            shapes: Vec::new(),
            filling: None,
            style: Style::default(),
        }
    }

    /// Adds a shape; past [`MAX_SHAPES`] it is ignored.
    #[must_use]
    pub fn shape(mut self, bounds: Rectangle, radius: f32) -> Self {
        self.shapes.push(Shape { bounds, radius });
        self
    }

    /// One shape that fills the widget, whatever size it is laid out at,
    /// with corners of `radius` (at most half its height): a pane behind
    /// something, as [`behind`] puts it.
    fn filling(mut self, radius: f32) -> Self {
        self.filling = Some(radius);
        self
    }

    /// Replaces the shapes.
    #[must_use]
    pub fn shapes(mut self, shapes: impl IntoIterator<Item = Shape>) -> Self {
        self.shapes = shapes.into_iter().collect();
        self
    }

    /// Sets the look.
    #[must_use]
    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// What shows past a backdrop's edges, such as the bars round a
    /// picture fit inside its box. Without it, the edge pixels stretch out.
    /// Glass over the screen has no edges, and ignores it.
    #[must_use]
    pub fn outside(mut self, color: Color) -> Self {
        if let Source::Picture { outside, .. } = &mut self.source {
            *outside = Some(color);
        }
        self
    }

    /// Where the backdrop is drawn, relative to the widget, when it doesn't
    /// fill the widget exactly. Glass over the screen ignores it.
    #[must_use]
    pub fn backdrop_bounds(mut self, bounds: Rectangle) -> Self {
        if let Source::Picture { bounds: at, .. } = &mut self.source {
            *at = Some(bounds);
        }
        self
    }
}

impl<Message> shader::Program<Message> for Glass {
    type State = ();
    type Primitive = Primitive;

    fn draw(&self, _state: &(), _cursor: mouse::Cursor, bounds: Rectangle) -> Primitive {
        let mut glass = self.clone();
        if let Some(radius) = self.filling {
            glass.shapes = vec![Shape {
                bounds: Rectangle::new(iced::Point::ORIGIN, bounds.size()),
                radius: radius.min(bounds.height / 2.0),
            }];
        }
        Primitive(glass)
    }
}

/// A [`Glass`] that fills the space it is given.
pub fn glass<Message>(glass: Glass) -> Shader<Message, Glass> {
    Shader::new(glass).width(Length::Fill).height(Length::Fill)
}

/// `content` on a pane of glass over the screen, its own size, with
/// corners of `radius` and the look of `style`. The glass is drawn in a
/// layer of its own after whatever was drawn before it, so it sees all of
/// that, and the content in a layer after the glass.
pub fn behind<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    radius: f32,
    style: Style,
) -> Element<'a, Message> {
    let glass = Glass::screen().filling(radius).style(style);
    // The stack draws its first child in the layer it is in and each
    // other in a new one; the empty first one puts the glass in its own.
    // Clipped, so those layers are as big as it is: a tooltip draws what
    // is in it with no bounds at all, and text in a boundless layer is
    // never drawn.
    Stack::new()
        .clip(true)
        .push(content)
        .push_under(Shader::new(glass).width(Length::Fill).height(Length::Fill))
        .push_under(Space::new())
        .into()
}

/// What [`Glass`] hands the renderer each frame.
#[derive(Debug)]
pub struct Primitive(Glass);

impl Primitive {
    /// The uniform block `Glass` in `glass.wgsl`, as 64 floats.
    fn uniforms(&self, bounds: &Rectangle, scale: f32, srgb_by_hand: bool) -> [f32; 64] {
        let glass = &self.0;
        let style = &glass.style;
        let mut u = [0.0_f32; 64];

        // Glass over the screen is told where its copy lies in `prepare`.
        if let Source::Picture { bounds: at, .. } = &glass.source {
            let backdrop = at.map_or(*bounds, |b| Rectangle {
                x: bounds.x + b.x,
                y: bounds.y + b.y,
                ..b
            });
            u[0..4].copy_from_slice(&physical(backdrop, scale));
        }

        let shapes = &glass.shapes[..glass.shapes.len().min(MAX_SHAPES)];
        for (i, shape) in shapes.iter().enumerate() {
            let rect = Rectangle {
                x: bounds.x + shape.bounds.x,
                y: bounds.y + shape.bounds.y,
                ..shape.bounds
            };
            u[4 + i * 4..8 + i * 4].copy_from_slice(&physical(rect, scale));
            u[36 + i] = shape.radius.max(0.0) * scale;
        }

        let tint = style.tint.into_linear();
        u[44..48].copy_from_slice(&tint);
        u[48] = style.refraction * scale;
        u[49] = style.bezel.max(1.0) * scale;
        u[50] = style.dispersion.clamp(0.0, 1.0);
        u[51] = style.frost.clamp(0.0, 1.0);
        u[52] = style.highlight.clamp(0.0, 1.0);
        u[53] = style.light_angle;
        u[54] = style.shadow.clamp(0.0, 1.0);
        u[55] = style.merge.max(0.0) * scale;
        u[56] = shapes.len() as f32;
        u[57] = scale;
        u[58] = if srgb_by_hand { 1.0 } else { 0.0 };
        // A copy of a frame that isn't sRGB holds encoded colour.
        u[59] = match glass.source {
            Source::Screen if srgb_by_hand => 1.0,
            _ => 0.0,
        };
        if let Source::Picture {
            outside: Some(outside),
            ..
        } = glass.source
        {
            let [r, g, b, _] = outside.into_linear();
            u[60..64].copy_from_slice(&[r, g, b, 1.0]);
        }
        u
    }

    fn key(&self) -> usize {
        // The renderer keeps each primitive in one place between `prepare`
        // and `draw`, so its address names it for the frame.
        std::ptr::from_ref(self) as usize
    }
}

/// A linear light value back to sRGB's curve.
fn to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn physical(rect: Rectangle, scale: f32) -> [f32; 4] {
    [
        rect.x * scale,
        rect.y * scale,
        rect.width * scale,
        rect.height * scale,
    ]
}

impl Primitive {
    /// The part of the frame, in whole physical pixels, that glass over the
    /// screen copies: its shapes, and around them as far as the rim bends
    /// and the blur reaches. `None` when that is off the frame.
    fn region(&self, bounds: &Rectangle, scale: f32, frame: (u32, u32)) -> Option<[u32; 4]> {
        let glass = &self.0;
        let shapes = &glass.shapes[..glass.shapes.len().min(MAX_SHAPES)];
        let (mut left, mut top) = (f32::INFINITY, f32::INFINITY);
        let (mut right, mut bottom) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
        for shape in shapes {
            left = left.min(bounds.x + shape.bounds.x);
            top = top.min(bounds.y + shape.bounds.y);
            right = right.max(bounds.x + shape.bounds.x + shape.bounds.width);
            bottom = bottom.max(bounds.y + shape.bounds.y + shape.bounds.height);
        }
        let style = &glass.style;
        let reach = style.refraction.abs() * (1.0 + style.dispersion.abs())
            + 2.0_f32.powi(style.blur.clamp(1, 6) as i32)
            + 2.0;
        let left = ((left - reach) * scale).floor().max(0.0);
        let top = ((top - reach) * scale).floor().max(0.0);
        let right = ((right + reach) * scale).ceil().min(frame.0 as f32);
        let bottom = ((bottom + reach) * scale).ceil().min(frame.1 as f32);
        (right > left && bottom > top).then_some([
            left as u32,
            top as u32,
            (right - left) as u32,
            (bottom - top) as u32,
        ])
    }
}

impl shader::Primitive for Primitive {
    type Pipeline = Pipeline;

    fn prepare(
        &self,
        pipeline: &mut Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let scale = viewport.scale_factor();
        let passes = self.0.style.blur.clamp(1, 6);
        let mut uniforms = self.uniforms(bounds, scale, pipeline.srgb_by_hand);
        let prepared = match &self.0.source {
            Source::Picture { backdrop, .. } => Prepared::Picture {
                key: pipeline.backdrop(device, queue, backdrop, passes),
            },
            Source::Screen => {
                let frame = viewport.physical_size();
                let Some(region) = self.region(bounds, scale, (frame.width, frame.height)) else {
                    return;
                };
                uniforms[0..4].copy_from_slice(&region.map(|n| n as f32));
                let screen = pipeline.screen(device, queue, (region[2], region[3]), passes);
                Prepared::Screen {
                    screen,
                    region,
                    bounds: physical(*bounds, scale),
                }
            }
        };
        let slot = pipeline.slot(device);
        let bytes: Vec<u8> = uniforms.iter().flat_map(|f| f.to_ne_bytes()).collect();
        queue.write_buffer(&pipeline.slots[slot].0, 0, &bytes);
        pipeline.frame.insert(self.key(), (slot, prepared));
    }

    fn draw(&self, pipeline: &Pipeline, pass: &mut wgpu::RenderPass<'_>) -> bool {
        let Some((slot, prepared)) = pipeline.frame.get(&self.key()) else {
            return true;
        };
        let Prepared::Picture { key } = prepared else {
            // Over the screen it needs the frame drawn so far: `render`.
            return false;
        };
        let Some(backdrop) = pipeline.backdrops.get(key) else {
            return true;
        };
        pass.set_pipeline(&pipeline.glass);
        pass.set_bind_group(0, &pipeline.slots[*slot].1, &[]);
        pass.set_bind_group(1, &backdrop.bind_group, &[]);
        pass.draw(0..3, 0..1);
        true
    }

    fn render(
        &self,
        pipeline: &Pipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip_bounds: &Rectangle<u32>,
    ) {
        let Some((
            slot,
            Prepared::Screen {
                screen,
                region,
                bounds,
            },
        )) = pipeline.frame.get(&self.key())
        else {
            return;
        };
        let screen = &pipeline.screens[*screen].1;
        let frame = target.texture();
        // The frame so far, under the glass. Where it can't be copied the
        // glass would bend a blank or an earlier frame's, so it is laid
        // over its own tint, solid: what is on it reads as on a card.
        if !frame.usage().contains(wgpu::TextureUsages::COPY_SRC)
            || frame.format() != screen.copy.format()
        {
            let tint = self.0.style.tint;
            let [r, g, b, _] = match pipeline.srgb_by_hand {
                false => tint.into_linear(),
                true => [tint.r, tint.g, tint.b, 1.0],
            };
            let _ = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("lantern.glass.solid"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &screen.sharp,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(r),
                            g: f64::from(g),
                            b: f64::from(b),
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
        } else {
            encoder.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: frame,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: region[0],
                        y: region[1],
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyTextureInfo {
                    texture: &screen.copy,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::Extent3d {
                    width: region[2],
                    height: region[3],
                    depth_or_array_layers: 1,
                },
            );
        }
        pipeline.record(&screen.chain, encoder);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("lantern.glass.screen"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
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
        });
        let [x, y, width, height] = *bounds;
        pass.set_viewport(x, y, width, height, 0.0, 1.0);
        pass.set_scissor_rect(
            clip_bounds.x,
            clip_bounds.y,
            clip_bounds.width,
            clip_bounds.height,
        );
        pass.set_pipeline(&pipeline.glass);
        pass.set_bind_group(0, &pipeline.slots[*slot].1, &[]);
        pass.set_bind_group(1, &screen.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// What a glass drawn this frame was given in `prepare`.
enum Prepared {
    /// Over a picture: which upload of it.
    Picture { key: (Id, u32) },
    /// Over the screen: its copy, the part of the frame it copies, and the
    /// widget's bounds, all in physical pixels.
    Screen {
        screen: usize,
        region: [u32; 4],
        bounds: [f32; 4],
    },
}

/// A blur, ready to record: each pass's pipeline, what it reads and where
/// it writes, and the blurred result.
struct Chain {
    passes: Vec<(bool, wgpu::BindGroup, wgpu::TextureView)>,
    out: wgpu::TextureView,
}

/// What glass over the screen copies the frame into, and its blur.
struct Screen {
    copy: wgpu::Texture,
    sharp: wgpu::TextureView,
    chain: Chain,
    bind_group: wgpu::BindGroup,
}

/// A backdrop on the GPU: the sharp picture and its blur, ready to sample.
struct Uploaded {
    bind_group: wgpu::BindGroup,
    last_used: u64,
}

/// The GPU side shared by every [`Glass`]: pipelines, uploaded backdrops, and
/// one uniform buffer per glass drawn this frame.
pub struct Pipeline {
    glass: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    uniform_layout: wgpu::BindGroupLayout,
    texture_layout: wgpu::BindGroupLayout,
    blur_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    format: wgpu::TextureFormat,
    srgb_by_hand: bool,
    backdrops: HashMap<(Id, u32), Uploaded>,
    slots: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    used: usize,
    screens: Vec<((u32, u32, u32), Screen)>,
    screens_used: usize,
    frame: HashMap<usize, (usize, Prepared)>,
    frame_number: u64,
}

impl fmt::Debug for Pipeline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pipeline")
            .field("backdrops", &self.backdrops.len())
            .field("slots", &self.slots.len())
            .finish_non_exhaustive()
    }
}

/// How many copies of sizes not drawn this frame are kept for the next.
const SPARE_SCREENS: usize = 4;

const BLUR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const UNIFORM_SIZE: u64 = 64 * 4;

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, _queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("lantern.glass"),
            source: wgpu::ShaderSource::Wgsl(include_str!("glass.wgsl").into()),
        });

        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampler_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let uniform = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };

        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lantern.glass.uniforms"),
            entries: &[uniform(0)],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lantern.glass.textures"),
            entries: &[texture(0), texture(1), sampler_entry(2)],
        });
        let blur_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lantern.glass.blur"),
            entries: &[texture(0), sampler_entry(1), uniform(2)],
        });

        let pipeline = |label, layouts: &[&wgpu::BindGroupLayout], entry, format, blend| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: layouts,
                push_constant_ranges: &[],
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_full"),
                    buffers: &[],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };

        let glass = pipeline(
            "lantern.glass.draw",
            &[&uniform_layout, &texture_layout],
            "fs_glass",
            format,
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );
        let down = pipeline(
            "lantern.glass.down",
            &[&blur_layout],
            "fs_down",
            BLUR_FORMAT,
            None,
        );
        let up = pipeline(
            "lantern.glass.up",
            &[&blur_layout],
            "fs_up",
            BLUR_FORMAT,
            None,
        );

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("lantern.glass.sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        Self {
            glass,
            down,
            up,
            uniform_layout,
            texture_layout,
            blur_layout,
            sampler,
            format,
            srgb_by_hand: !format.is_srgb(),
            backdrops: HashMap::new(),
            slots: Vec::new(),
            used: 0,
            screens: Vec::new(),
            screens_used: 0,
            frame: HashMap::new(),
            frame_number: 0,
        }
    }

    fn trim(&mut self) {
        self.used = 0;
        self.screens_used = 0;
        self.frame.clear();
        self.frame_number += 1;
        let now = self.frame_number;
        self.backdrops
            .retain(|_, uploaded| now - uploaded.last_used <= BACKDROP_TTL);
    }
}

impl Pipeline {
    /// A free uniform buffer for this frame.
    fn slot(&mut self, device: &wgpu::Device) -> usize {
        if self.used == self.slots.len() {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("lantern.glass.uniforms"),
                size: UNIFORM_SIZE,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("lantern.glass.uniforms"),
                layout: &self.uniform_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                }],
            });
            self.slots.push((buffer, bind_group));
        }
        self.used += 1;
        self.used - 1
    }

    /// Uploads and blurs `backdrop` the first time it is seen.
    fn backdrop(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        backdrop: &Backdrop,
        passes: u32,
    ) -> (Id, u32) {
        let key = (backdrop.handle.id(), passes);
        let now = self.frame_number;
        if let Some(uploaded) = self.backdrops.get_mut(&key) {
            uploaded.last_used = now;
            return key;
        }

        let shrunk = backdrop.shrunk(device.limits().max_texture_dimension_2d);
        let (width, height, pixels) = match &shrunk {
            Some((width, height, pixels)) => (*width, *height, pixels.as_slice()),
            None => (backdrop.width, backdrop.height, backdrop.pixels()),
        };
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let sharp = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("lantern.glass.backdrop"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &sharp,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            size,
        );
        let sharp = sharp.create_view(&wgpu::TextureViewDescriptor::default());
        let chain = self.chain(
            device,
            queue,
            &sharp,
            (size.width, size.height),
            passes,
            false,
        );
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("lantern.glass.blur"),
        });
        self.record(&chain, &mut encoder);
        queue.submit([encoder.finish()]);
        let bind_group = self.textures(device, &sharp, &chain.out);
        self.backdrops.insert(
            key,
            Uploaded {
                bind_group,
                last_used: now,
            },
        );
        key
    }

    /// A dual-Kawase blur of `source`, `size` big: `passes` halvings
    /// down, then back up to half size. Made once; recorded each time the
    /// source changes.
    fn chain(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        source: &wgpu::TextureView,
        size: (u32, u32),
        passes: u32,
        encoded: bool,
    ) -> Chain {
        let mut levels = vec![(source.clone(), size.0, size.1)];
        for level in 1..=passes {
            let width = (size.0 >> level).max(1);
            let height = (size.1 >> level).max(1);
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("lantern.glass.blur"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: BLUR_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            levels.push((
                texture.create_view(&wgpu::TextureViewDescriptor::default()),
                width,
                height,
            ));
        }
        let step = |down: bool, from: usize, to: usize| {
            let (source, width, height) = &levels[from];
            let decode = if encoded && from == 0 { 1.0 } else { 0.0 };
            let half_texel = [0.5 / *width as f32, 0.5 / *height as f32, decode, 0.0];
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("lantern.glass.blur"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bytes: Vec<u8> = half_texel.iter().flat_map(|f| f.to_ne_bytes()).collect();
            queue.write_buffer(&buffer, 0, &bytes);
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("lantern.glass.blur"),
                layout: &self.blur_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(source),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: buffer.as_entire_binding(),
                    },
                ],
            });
            (down, bind_group, levels[to].0.clone())
        };
        let passes = passes as usize;
        let mut steps: Vec<_> = (1..=passes)
            .map(|level| step(true, level - 1, level))
            .collect();
        steps.extend((1..passes).rev().map(|level| step(false, level + 1, level)));
        Chain {
            passes: steps,
            out: levels.swap_remove(1).0,
        }
    }

    /// Records `chain`'s passes into `encoder`.
    fn record(&self, chain: &Chain, encoder: &mut wgpu::CommandEncoder) {
        for (down, bind_group, target) in &chain.passes {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("lantern.glass.blur"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(if *down { &self.down } else { &self.up });
            pass.set_bind_group(0, bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    /// A copy of the frame `size` big, and its blur, for one glass over the
    /// screen this frame: one kept from an earlier frame when one that size
    /// is free.
    fn screen(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: (u32, u32),
        passes: u32,
    ) -> usize {
        let wanted = (size.0, size.1, passes);
        let free = self.screens[self.screens_used..]
            .iter()
            .position(|(made, _)| *made == wanted)
            .map(|at| at + self.screens_used);
        let at = match free {
            Some(at) => at,
            None => {
                let made = self.make_screen(device, queue, size, passes);
                self.screens.push((wanted, made));
                self.screens.len() - 1
            }
        };
        self.screens.swap(self.screens_used, at);
        // The copies this frame's glass uses come first; past a few spare,
        // ones of sizes no longer drawn go.
        self.screens.truncate(self.screens_used + 1 + SPARE_SCREENS);
        self.screens_used += 1;
        self.screens_used - 1
    }

    fn make_screen(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: (u32, u32),
        passes: u32,
    ) -> Screen {
        // In the frame's own format. An sRGB frame is read as light adds
        // up; another is decoded by the shader (`misc.w`), since reading
        // it through an sRGB view needs view formats, which wgpu's GL
        // backend lacks.
        let copy = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("lantern.glass.screen"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            // Drawn to when the frame can't be copied: see `render`.
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let sharp = copy.create_view(&wgpu::TextureViewDescriptor::default());
        let chain = self.chain(device, queue, &sharp, size, passes, self.srgb_by_hand);
        let bind_group = self.textures(device, &sharp, &chain.out);
        Screen {
            copy,
            sharp,
            chain,
            bind_group,
        }
    }

    /// The glass's bind group for a sharp picture and its blur.
    fn textures(
        &self,
        device: &wgpu::Device,
        sharp: &wgpu::TextureView,
        frosted: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lantern.glass.textures"),
            layout: &self.texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(sharp),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(frosted),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backdrop_needs_four_bytes_a_pixel() {
        assert!(Backdrop::from_rgba(2, 2, vec![0; 16]).is_some());
        assert!(Backdrop::from_rgba(2, 2, vec![0; 15]).is_none());
        assert!(Backdrop::from_rgba(0, 0, Vec::new()).is_none());
        assert!(Backdrop::from_handle(&Handle::from_path("a.png")).is_none());
    }

    #[test]
    fn the_average_is_of_the_area_asked_for() {
        // Left half black, right half white.
        let pixels = [[0, 0, 0, 255], [255, 255, 255, 255]].concat();
        let backdrop = Backdrop::from_rgba(2, 1, pixels).unwrap();
        let left = Rectangle::new((0.0, 0.0).into(), (0.5, 1.0).into());
        assert_eq!(backdrop.average(left), Some(Color::BLACK));
        let whole = Rectangle::new((0.0, 0.0).into(), (1.0, 1.0).into());
        let grey = backdrop.average(whole).unwrap();
        // Half the light, which sRGB writes as about 0.735.
        assert!((grey.r - 0.735).abs() < 0.01, "{grey:?}");
        let past = Rectangle::new((1.5, 0.0).into(), (1.0, 1.0).into());
        assert_eq!(backdrop.average(past), None);
    }

    #[test]
    fn a_picture_past_the_gpus_limit_is_averaged_down_to_it() {
        // 9 × 2, white then black in blocks of three, down to at most 4.
        let mut pixels = Vec::new();
        for _ in 0..2 {
            for x in 0..9 {
                let v = if x / 3 % 2 == 0 { 255 } else { 0 };
                pixels.extend([v, v, v, 255]);
            }
        }
        let backdrop = Backdrop::from_rgba(9, 2, pixels).unwrap();
        assert!(backdrop.shrunk(9).is_none(), "one that fits is left alone");
        let (width, height, shrunk) = backdrop.shrunk(4).unwrap();
        // Blocks of 3: two rows make less than one, and it keeps one.
        assert_eq!((width, height), (3, 1));
        assert_eq!(shrunk.len(), 3 * 4);
        assert_eq!(&shrunk[0..4], &[255, 255, 255, 255]);
        assert_eq!(&shrunk[4..8], &[0, 0, 0, 255]);
    }

    #[test]
    fn each_backdrop_is_its_own_upload() {
        let a = Backdrop::from_rgba(1, 1, vec![0; 4]).unwrap();
        let b = Backdrop::from_rgba(1, 1, vec![0; 4]).unwrap();
        assert_ne!(a.handle.id(), b.handle.id());
        assert_eq!(a.clone().handle.id(), a.handle.id());
    }

    #[test]
    fn uniforms_place_shapes_in_physical_pixels() {
        let backdrop = Backdrop::from_rgba(1, 1, vec![0; 4]).unwrap();
        let glass = Glass::new(backdrop).shape(
            Rectangle::new((10.0, 20.0).into(), (30.0, 40.0).into()),
            5.0,
        );
        let bounds = Rectangle::new((100.0, 0.0).into(), (400.0, 300.0).into());
        let u = Primitive(glass).uniforms(&bounds, 2.0, false);
        assert_eq!(&u[0..4], &[200.0, 0.0, 800.0, 600.0]);
        assert_eq!(&u[4..8], &[220.0, 40.0, 60.0, 80.0]);
        assert_eq!(u[36], 10.0);
        assert_eq!(u[56], 1.0);
        assert_eq!(u[63], 0.0, "no outside colour stretches the edge");
        let outside = Primitive(
            Glass::new(Backdrop::from_rgba(1, 1, vec![0; 4]).unwrap()).outside(Color::BLACK),
        )
        .uniforms(&bounds, 2.0, false);
        assert_eq!(&outside[60..64], &[0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn shapes_past_the_limit_are_dropped() {
        let backdrop = Backdrop::from_rgba(1, 1, vec![0; 4]).unwrap();
        let shape = Shape {
            bounds: Rectangle::new((0.0, 0.0).into(), (1.0, 1.0).into()),
            radius: 0.0,
        };
        let glass = Glass::new(backdrop).shapes(vec![shape; MAX_SHAPES + 3]);
        let u = Primitive(glass).uniforms(&Rectangle::default(), 1.0, false);
        assert_eq!(u[56], MAX_SHAPES as f32);
    }
}
