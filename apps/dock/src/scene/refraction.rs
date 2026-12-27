//! A low-opacity reflection of the local wallpaper, over live DWM blur.
//! Generated on a worker at rest. The compositor fits it to the dock during
//! magnification. Never samples other applications or reads the screen.

use super::{CompositionStretch, Gfx, IconImage, Result, Scene};
use windows::Win32::Foundation::RECT;

// Signed distance to a rounded rectangle and its outward normal. In the
// curved band the normal tilts towards the perimeter. Snell's law gives the
// lateral displacement through the glass, zero at the flat inner join.
fn ray(x: f32, y: f32, w: f32, h: f32) -> Option<(f32, f32, f32)> {
    let short = w.min(h);
    let radius = short * 0.32;
    let depth = short * 0.13;
    let (u, v) = (x - 0.5 * w, y - 0.5 * h);
    let dx = (u.abs() - (w * 0.5 - radius)).max(0.);
    let dy = (v.abs() - (h * 0.5 - radius)).max(0.);
    let norm = (dx * dx + dy * dy).sqrt();
    let inset = radius - norm;
    if !(0.0..depth).contains(&inset) {
        return None;
    }
    let t = 1. - inset / depth;
    let weight = t * t * (3. - 2. * t);
    let incident = 1.16 * weight;
    let bend = incident - (incident.sin() / 1.46).asin();
    let offset = depth * 1.45 * bend.tan() / norm;
    Some((
        x - dx.copysign(u) * offset,
        y - dy.copysign(v) * offset,
        0.32 * weight,
    ))
}

pub(crate) fn render(image: &IconImage, screen: RECT, plate: RECT) -> Option<IconImage> {
    let (sw, sh) = (
        (screen.right - screen.left) as f32,
        (screen.bottom - screen.top) as f32,
    );
    let (w, h) = (
        (plate.right - plate.left) as f32,
        (plate.bottom - plate.top) as f32,
    );
    let (iw, ih) = (image.width as usize, image.height as usize);
    if sw <= 0.
        || sh <= 0.
        || w <= 0.
        || h <= 0.
        || iw == 0
        || ih == 0
        || image.bgra.len() != iw.checked_mul(ih)?.checked_mul(4)?
    {
        return None;
    }
    // The wall is already blurred by downsampling. Bound the film separately
    // from desktop DPI, including very long docks on ultra-wide displays.
    let step = (w.max(h) / 1536.).max(w.min(h) / 96.).max(1.);
    let size = |length: f32| (length / step).ceil().clamp(1., 1536.) as u32;
    let (width, height) = (size(w), size(h));
    let fill = (sw / iw as f32).max(sh / ih as f32);
    let ox = (plate.left - screen.left) as f32 - sw * 0.5;
    let oy = (plate.top - screen.top) as f32 - sh * 0.5;
    let axis = |v: f32, n: usize| {
        let pos = (v / fill + (n - 1) as f32 * 0.5).clamp(0., (n - 1) as f32);
        (pos as usize, (pos as usize + 1).min(n - 1), pos.fract())
    };
    let mut bgra = vec![0; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let Some((rx, ry, alpha)) = ray(
                (x as f32 + 0.5) * w / width as f32,
                (y as f32 + 0.5) * h / height as f32,
                w,
                h,
            ) else {
                continue;
            };
            let (x0, x1, tx) = axis(ox + rx, iw);
            let (y0, y1, ty) = axis(oy + ry, ih);
            let index = ((y * width + x) * 4) as usize;
            for channel in 0..4 {
                let at = |i: usize, j: usize| f32::from(image.bgra[(j * iw + i) * 4 + channel]);
                let row = |j| at(x0, j) * (1. - tx) + at(x1, j) * tx;
                bgra[index + channel] =
                    ((row(y0) * (1. - ty) + row(y1) * ty) * alpha).round() as u8;
            }
        }
    }
    Some(IconImage {
        width,
        height,
        bgra,
    })
}

impl Scene {
    pub(crate) fn wants_reflection(&self, invalidate: bool) -> bool {
        let Some(layer) = &self.reflection else {
            return false;
        };
        if invalidate {
            let _ = layer.SetIsVisible(false);
        }
        !layer.IsVisible().unwrap_or(false)
    }

    pub(crate) fn set_reflection(&self, gfx: &Gfx, image: &IconImage) -> Result<()> {
        if let Some(layer) = &self.reflection {
            let brush = gfx
                .compositor
                .CreateSurfaceBrushWithSurface(&gfx.image_surface(image)?)?;
            brush.SetStretch(CompositionStretch::Fill)?;
            layer.SetBrush(&brush)?;
            layer.SetIsVisible(true)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bends_inward_on_all_edges_and_corners_without_a_seam() {
        for (w, h) in [(300., 100.), (100., 300.)] {
            let (cx, cy) = (w * 0.5, h * 0.5);
            for (x, y) in [(1., cy), (w - 1., cy), (cx, 1.), (cx, h - 1.), (10., 10.)] {
                let (a, b, alpha) = ray(x, y, w, h).unwrap();
                assert!((a - cx).hypot(b - cy) < (x - cx).hypot(y - cy));
                assert!(alpha > 0.2 && alpha <= 0.32);
            }
            assert!(ray(cx, cy, w, h).is_none() && ray(0., 0., w, h).is_none());
            let (a, _, opacity) = ray(12.99, cy, w, h).unwrap();
            assert!((a - 12.99).abs() < 0.001 && opacity < 0.001);
        }
    }

    #[test]
    fn reflected_film_is_bounded_premultiplied_and_clear_inside() {
        let image = IconImage {
            width: 1,
            height: 1,
            bgra: vec![70, 30, 255, 255],
        };
        let rect = RECT {
            left: -8000,
            top: 0,
            right: 0,
            bottom: 240,
        };
        let film = render(&image, rect, rect).unwrap();
        assert!(film.width <= 1536 && film.height <= 96);
        assert!(
            film.bgra
                .chunks_exact(4)
                .all(|p| p[2] == p[3] && p[3] <= 82)
        );
        assert!(film.bgra[2 * film.width as usize + 3] > 65);
        assert_eq!(
            film.bgra[(film.height / 2 * film.width * 4 + film.width * 2 + 3) as usize],
            0
        );
        assert!(render(&image, rect, RECT::default()).is_none());
    }
}
