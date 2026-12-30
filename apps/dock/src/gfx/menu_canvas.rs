//! One retained D2D surface per open menu. The preview and HWND use the same
//! paint closure. Coordinates stay in DIPs until the last drawing operation.
use super::*;
use std::collections::HashMap;
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_DRAW_TEXT_OPTIONS_CLIP, ID2D1SolidColorBrush,
};

pub(crate) type Atlas = windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn inset(self, value: f32) -> Self {
        Self::new(
            self.x + value,
            self.y + value,
            self.w - 2.0 * value,
            self.h - 2.0 * value,
        )
    }
    fn scaled(self, s: f32) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x * s,
            top: self.y * s,
            right: (self.x + self.w) * s,
            bottom: (self.y + self.h) * s,
        }
    }
}

#[derive(Clone, Copy, Default, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Align {
    #[default]
    Leading,
    Mid,
    End,
}
#[derive(Clone, Copy, Default, Debug, Eq, Hash, PartialEq)]
pub(crate) struct Font {
    pub size: u8,
    pub bold: bool,
    pub icon: bool,
    pub align: Align,
}
impl Font {
    pub fn regular(size: u8) -> Self {
        Self {
            size,
            ..Self::default()
        }
    }
    pub fn strong(size: u8) -> Self {
        Self {
            bold: true,
            ..Self::regular(size)
        }
    }
    pub fn symbol(size: u8) -> Self {
        Self {
            icon: true,
            ..Self::regular(size).center()
        }
    }
    pub fn center(self) -> Self {
        Self {
            align: Align::Mid,
            ..self
        }
    }
    pub fn end(self) -> Self {
        Self {
            align: Align::End,
            ..self
        }
    }
}

pub(crate) type Tone = u32; // ARGB, straight alpha
fn color(v: Tone) -> D2D1_COLOR_F {
    let [a, r, g, b] = v.to_be_bytes();
    rgb(
        f32::from(r) / 255.,
        f32::from(g) / 255.,
        f32::from(b) / 255.,
        f32::from(a) / 255.,
    )
}
type Layouts = HashMap<(Font, i32, i32, String), IDWriteTextLayout>;

#[derive(Default)]
pub(crate) struct Texture {
    surface: Option<(u32, u32, CompositionDrawingSurface, CompositionSurfaceBrush)>,
    scale: f32,
    layouts: Layouts,
    // Opt-in per texture. No tracing, counters or layout changes in release builds.
    #[cfg(test)]
    pub(crate) test_draw_origin: Option<(u32, f32, f32)>,
}

impl Texture {
    pub fn update(
        &mut self,
        gfx: &Gfx,
        size: (u32, u32),
        scale: f32,
        draw: impl FnOnce(&mut Canvas<'_>) -> Result<()>,
    ) -> Result<CompositionSurfaceBrush> {
        let (w, h) = size;
        if self.scale != scale || self.layouts.len() > 256 {
            self.layouts.clear();
        }
        self.scale = scale;
        let paint =
            |dc: &ID2D1DeviceContext| draw(&mut Canvas::new(gfx, dc, scale, &mut self.layouts)?);
        #[cfg(test)]
        let paint = |dc: &ID2D1DeviceContext| {
            if let Some((n, x, y)) = &mut self.test_draw_origin {
                let mut tx = Matrix3x2::default();
                // SAFETY: read only the transform of this active BeginDraw.
                unsafe { dc.GetTransform(&mut tx) };
                *n += 1;
                (*x, *y) = (tx.M31, tx.M32);
            }
            paint(dc)
        };
        if let Some((width, height, surface, brush)) = &self.surface
            && (w, h) == (*width, *height)
        {
            Gfx::repaint(surface, paint).inspect_err(|err| {
                if let Some(handler) = gfx.on_error {
                    handler(err);
                }
            })?;
            return Ok(brush.clone());
        }
        let surface = gfx.draw_surface(w, h, paint)?;
        let brush = gfx.compositor.CreateSurfaceBrushWithSurface(&surface)?;
        self.surface = Some((w, h, surface, brush.clone()));
        Ok(brush)
    }
}

pub(crate) struct Canvas<'a> {
    gfx: &'a Gfx,
    dc: &'a ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    scale: f32,
    layouts: &'a mut Layouts,
}
impl<'a> Canvas<'a> {
    fn new(
        gfx: &'a Gfx,
        dc: &'a ID2D1DeviceContext,
        scale: f32,
        layouts: &'a mut Layouts,
    ) -> Result<Self> {
        // SAFETY: the brush and context belong to this BeginDraw only.
        let brush = unsafe { dc.CreateSolidColorBrush(&TRANSPARENT, None)? };
        Ok(Self {
            gfx,
            dc,
            brush,
            scale,
            layouts,
        })
    }
    pub fn clip(&mut self, area: Rect, draw: impl FnOnce(&mut Self) -> Result<()>) -> Result<()> {
        // SAFETY: Always balance the clip, including rendering failures.
        unsafe {
            self.dc
                .PushAxisAlignedClip(&area.scaled(self.scale), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        let result = draw(self);
        unsafe {
            self.dc.PopAxisAlignedClip();
        }
        result
    }
    pub fn round(&mut self, area: Rect, radius: f32, tone: Tone) {
        self.shape(area, radius, tone, 0.);
    }
    pub fn shape(&mut self, area: Rect, radius: f32, tone: Tone, stroke: f32) {
        if area.w <= 0. || area.h <= 0. || tone >> 24 == 0 {
            return;
        }
        let r = radius.min(area.w.min(area.h) / 2.) * self.scale;
        let box_ = D2D1_ROUNDED_RECT {
            rect: area.scaled(self.scale),
            radiusX: r,
            radiusY: r,
        };
        // SAFETY: All arguments belong to this drawing pass.
        unsafe {
            self.brush.SetColor(&color(tone));
            if stroke > 0. {
                self.dc
                    .DrawRoundedRectangle(&box_, &self.brush, stroke * self.scale, None);
            } else {
                self.dc.FillRoundedRectangle(&box_, &self.brush);
            }
        }
    }
    /// One upload per device. Source rectangles remain in atlas pixels.
    pub fn atlas(&self, image: &IconImage) -> Result<Atlas> {
        image_bitmap(self.dc, image)
    }
    pub fn blit(&mut self, bitmap: &Atlas, src: Rect, dest: Rect, flip: bool, opacity: f32) {
        let area = dest.scaled(self.scale);
        // SAFETY: A cached atlas and this BeginDraw share the graphics device.
        // Keep the compositor's allocation offset, even for a mirrored sprite.
        unsafe {
            let mut original = Matrix3x2::default();
            if flip {
                self.dc.GetTransform(&mut original);
                let mut transform = original;
                transform.M11 = -original.M11;
                transform.M31 += area.left + area.right;
                self.dc.SetTransform(&transform);
            }
            self.dc.DrawBitmap(
                bitmap,
                Some(&area),
                opacity,
                D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                Some(&src.scaled(1.)),
                None,
            );
            if flip {
                self.dc.SetTransform(&original);
            }
        }
    }
    /// Pixel sprites use exact texels, including at fractional desktop DPI.
    pub fn pixel_image(&mut self, area: Rect, icon: &IconImage) -> Result<()> {
        draw_image_in(
            self.dc,
            icon,
            area.scaled(self.scale),
            D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
        )
    }

    pub fn polygon(&mut self, points: &[(f32, f32)], tone: Tone, stroke: f32) -> Result<()> {
        self.path(points, tone, stroke, true)
    }

    /// Open traces end at their final sample, with no join back to the start.
    pub fn polyline(&mut self, points: &[(f32, f32)], tone: Tone, stroke: f32) -> Result<()> {
        if stroke <= 0. || points.len() < 2 {
            return Ok(());
        }
        self.path(points, tone, stroke, false)
    }

    fn path(&mut self, points: &[(f32, f32)], tone: Tone, stroke: f32, closed: bool) -> Result<()> {
        let Some((&(x, y), rest)) = points.split_first() else {
            return Ok(());
        };
        let point = |x, y| windows_numerics::Vector2::new(x * self.scale, y * self.scale);
        // SAFETY: The sink is closed before use. The geometry and brush
        // belong to this device context and never escape the drawing pass.
        unsafe {
            let path = self.dc.GetFactory()?.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(
                point(x, y),
                if closed {
                    D2D1_FIGURE_BEGIN_FILLED
                } else {
                    D2D1_FIGURE_BEGIN_HOLLOW
                },
            );
            for &(x, y) in rest {
                sink.AddLine(point(x, y));
            }
            sink.EndFigure(if closed {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
            sink.Close()?;
            self.brush.SetColor(&color(tone));
            if stroke > 0. {
                self.dc
                    .DrawGeometry(&path, &self.brush, stroke * self.scale, None);
            } else {
                self.dc.FillGeometry(&path, &self.brush, None);
            }
        }
        Ok(())
    }

    pub fn image(&mut self, area: Rect, icon: &IconImage) -> Result<()> {
        draw_image_in(
            self.dc,
            icon,
            area.scaled(self.scale),
            D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
        )
    }
    pub fn edit(
        &mut self,
        area: Rect,
        field: &muelle_search::textfield::TextField,
        fg: Tone,
        accent: Tone,
        selection: Tone,
    ) -> Result<()> {
        if area.w < 3. {
            return Ok(());
        }
        let scale = self.scale;
        let units = field.text().encode_utf16().collect::<Vec<_>>();
        // SAFETY: all ranges are offsets into this single, bounded UTF-16
        // string. DirectWrite supplies the actual caret offsets for CJK,
        // proportional Latin text, and supplementary characters.
        unsafe {
            let format = self.gfx.dwrite.CreateTextFormat(
                text_font(),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                16. * scale,
                w!(""),
            )?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let layout =
                self.gfx
                    .dwrite
                    .CreateTextLayout(&units, &format, 16384., area.h * scale)?;
            let x_of = |pos: u32| -> Result<f32> {
                if units.is_empty() {
                    return Ok(0.);
                }
                let (mut x, mut y) = (0., 0.);
                let mut hit = DWRITE_HIT_TEST_METRICS::default();
                layout.HitTestTextPosition(pos, false, &mut x, &mut y, &mut hit)?;
                Ok(x / scale)
            };
            let caret = x_of(field.caret_utf16())?;
            let left = area.x - (caret - area.w + 2.).max(0.);
            let mid = area.y + area.h * 0.5;
            self.clip(area, |c| {
                if let Some((a, b)) = field.selection_utf16() {
                    let (a, b) = (x_of(a)?, x_of(b)?);
                    c.round(
                        Rect::new(left + a.min(b), mid - 10., (a - b).abs(), 20.),
                        2.,
                        selection,
                    );
                }
                c.brush.SetColor(&color(fg));
                c.dc.DrawTextLayout(
                    Vector2::new((left * scale).round(), (area.y * scale).round()),
                    &layout,
                    &c.brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                );
                c.round(Rect::new(left + caret, mid - 9., 1.3, 18.), 0.5, accent);
                Ok(())
            })
        }
    }

    pub fn text(&mut self, area: Rect, value: &str, font: Font, tone: Tone) -> Result<()> {
        if value.is_empty() || area.w <= 1. || area.h <= 1. {
            return Ok(());
        }
        let w = (area.w * self.scale).round() as i32;
        let h = (area.h * self.scale).round() as i32;
        let key = (font, w, h, value.to_owned());
        // SAFETY: DirectWrite owns each resulting layout. No references to
        // strings, formats, or draw-scoped brushes escape the calls.
        unsafe {
            let layout = match self.layouts.entry(key) {
                std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    let format = self.gfx.dwrite.CreateTextFormat(
                        if font.icon { icon_font() } else { text_font() },
                        None,
                        if font.bold {
                            DWRITE_FONT_WEIGHT_SEMI_BOLD
                        } else {
                            DWRITE_FONT_WEIGHT_NORMAL
                        },
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        f32::from(font.size) * self.scale,
                        w!(""),
                    )?;
                    set_text_direction(&format, value)?;
                    match font.align {
                        Align::Leading => {}
                        Align::Mid => format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?,
                        Align::End => format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?,
                    }
                    format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                    format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                    let utf16: Vec<_> = value
                        .encode_utf16()
                        .map(|c| if c < 32 { 32 } else { c })
                        .collect();
                    let layout = self
                        .gfx
                        .dwrite
                        .CreateTextLayout(&utf16, &format, w as f32, h as f32)?;
                    if !font.icon {
                        let ellipsis = self.gfx.dwrite.CreateEllipsisTrimmingSign(&format)?;
                        layout.SetTrimming(
                            &DWRITE_TRIMMING {
                                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                                ..Default::default()
                            },
                            &ellipsis,
                        )?;
                    }
                    entry.insert(layout)
                }
            };
            self.brush.SetColor(&color(tone));
            self.dc.DrawTextLayout(
                Vector2::new((area.x * self.scale).round(), (area.y * self.scale).round()),
                &*layout,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) fn preview(
    gfx: &Gfx,
    size: (u32, u32),
    scale: f32,
    paint: impl FnOnce(&mut Canvas<'_>) -> Result<()>,
) -> Result<Vec<u8>> {
    use windows::Win32::Graphics::Direct2D::{
        D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_CPU_READ, D2D1_BITMAP_OPTIONS_TARGET,
        D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_MAP_OPTIONS_READ,
    };
    let size = D2D_SIZE_U {
        width: size.0,
        height: size.1,
    };
    let mut layouts = Layouts::new();
    // SAFETY: This is an isolated D2D render target. Map covers pitch * height
    // bytes. Copy each row while mapped and unmap before dropping the bitmap.
    unsafe {
        let dc = gfx
            ._d2d
            .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        let bitmap = |options| {
            dc.CreateBitmap(
                size,
                None,
                0,
                &D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.,
                    dpiY: 96.,
                    bitmapOptions: options | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                    ..Default::default()
                },
            )
        };
        let target = bitmap(D2D1_BITMAP_OPTIONS_TARGET)?;
        let read = bitmap(D2D1_BITMAP_OPTIONS_CPU_READ)?;
        dc.SetTarget(&target);
        let mut canvas = Canvas::new(gfx, &dc, scale, &mut layouts)?;
        dc.BeginDraw();
        dc.Clear(Some(&TRANSPARENT));
        let result = paint(&mut canvas);
        dc.EndDraw(None, None)?;
        result?;
        read.CopyFromBitmap(None, &target, None)?;
        let map = read.Map(D2D1_MAP_OPTIONS_READ)?;
        let mut pixels = Vec::with_capacity((size.width * size.height * 4) as usize);
        for row in 0..size.height {
            let line = std::slice::from_raw_parts(
                map.bits.add((map.pitch * row) as usize),
                size.width as usize * 4,
            );
            for &[b, g, r, a] in line.as_chunks::<4>().0 {
                let unmul = |c: u8| {
                    ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a.max(1))).min(255) as u8
                };
                pixels.extend_from_slice(&[unmul(r), unmul(g), unmul(b), a]);
            }
        }
        read.Unmap()?;
        Ok(pixels)
    }
}
