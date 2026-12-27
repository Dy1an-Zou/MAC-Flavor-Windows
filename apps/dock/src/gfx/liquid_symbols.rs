//! Optical sizing inside the existing hit boxes. Paths use an 18-unit grid.
use super::*;

#[derive(Clone, Copy)]
pub(crate) enum Symbol {
    Controls,
    Search,
    Speaker(Option<u8>),
}

impl Gfx {
    pub(crate) fn liquid_symbol(&self, symbol: Symbol, scale: f32, ink: Ink) -> Result<LabelBrush> {
        let (width, height) = match symbol {
            Symbol::Controls => (
                (19. * (scale * 0.82)).round(),
                (16. * (scale * 0.82)).round(),
            ),
            _ => ((18. * scale).round(), (18. * scale).round()),
        };
        let at = |x: f32, y: f32| {
            Vector2::new(
                width * 0.5 + (x - 9.) * scale,
                height * 0.5 + (y - 9.) * scale,
            )
        };
        let circle = |x, y, r: f32| D2D1_ELLIPSE {
            point: at(x, y),
            radiusX: r * scale,
            radiusY: r * scale,
        };
        let brush = self.draw(width as u32, height as u32, |dc| {
            // SAFETY: All geometry and brushes stay alive during drawing.
            unsafe {
                let fg = dc.CreateSolidColorBrush(&ink.color(), None)?;
                let line = |x, y, u, v, stroke: f32| {
                    dc.DrawLine(at(x, y), at(u, v), &fg, scale * stroke, None);
                    dc.FillEllipse(&circle(x, y, stroke * 0.5), &fg);
                    dc.FillEllipse(&circle(u, v, stroke * 0.5), &fg);
                };
                match symbol {
                    Symbol::Search => {
                        dc.DrawEllipse(&circle(8., 8., 3.95), &fg, 1.22 * scale, None);
                        line(10.9, 10.9, 14., 14., 1.58);
                    }
                    Symbol::Controls => {
                        let pill = |y: f32| D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: at(3.45, y).X,
                                top: at(9., y - 2.45).Y,
                                right: at(14.55, y).X,
                                bottom: at(9., y + 2.45).Y,
                            },
                            radiusX: 2.45 * scale,
                            radiusY: 2.45 * scale,
                        };
                        dc.DrawRoundedRectangle(&pill(6.), &fg, 0.95 * scale, None);
                        dc.FillEllipse(&circle(5.95, 6., 1.58), &fg);
                        dc.FillRoundedRectangle(&pill(12.), &fg);
                        let clear = dc.CreateSolidColorBrush(&TRANSPARENT, None)?;
                        dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
                        dc.FillEllipse(&circle(12., 12., 1.55), &clear);
                        dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
                    }
                    Symbol::Speaker(level) => {
                        let cone = dc.GetFactory()?.CreatePathGeometry()?;
                        let sink = cone.Open()?;
                        sink.BeginFigure(at(1.3, 7.), D2D1_FIGURE_BEGIN_FILLED);
                        for (x, y) in [
                            (4., 7.),
                            (7.55, 3.95),
                            (8.15, 4.2),
                            (8.15, 13.8),
                            (7.55, 14.05),
                            (4., 11.),
                            (1.3, 11.),
                        ] {
                            sink.AddLine(at(x, y));
                        }
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        sink.Close()?;
                        dc.FillGeometry(&cone, &fg, None);
                        if let Some(n) = level {
                            for i in 0..n.min(3) {
                                let x = 10.25 + 2.15 * f32::from(i);
                                let h = 1.95 + 1.65 * f32::from(i);
                                let wave = dc.GetFactory()?.CreatePathGeometry()?;
                                let sink = wave.Open()?;
                                sink.BeginFigure(at(x, 9. - h), D2D1_FIGURE_BEGIN_HOLLOW);
                                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                                    point1: at(x + h * 0.42, 9. - h * 0.4),
                                    point2: at(x + h * 0.42, 9. + h * 0.4),
                                    point3: at(x, 9. + h),
                                });
                                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                                sink.Close()?;
                                dc.DrawGeometry(&wave, &fg, scale * 1.18, None);
                                for y in [9. - h, 9. + h] {
                                    dc.FillEllipse(&circle(x, y, 0.59), &fg);
                                }
                            }
                        } else {
                            line(10.8, 6.8, 15.2, 11.2, 1.34);
                            line(10.8, 11.2, 15.2, 6.8, 1.34);
                        }
                    }
                }
            }
            Ok(())
        })?;
        Ok(LabelBrush {
            brush,
            width,
            height,
        })
    }
}
