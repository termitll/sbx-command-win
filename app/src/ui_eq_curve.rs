// SPDX-License-Identifier: MIT OR Apache-2.0

//! Pure-Rust `iced::widget::canvas` 10-band EQ frequency response curve (`tiny-skia`).

use iced::alignment;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Geometry, Path, Stroke};
use iced::{Color, Element, Length, Pixels, Point, Rectangle, Renderer, Size, Theme};

use sbx_win_core::EQ_BAND_LABELS;

/// Canvas program drawing the smooth `-24..+24 dB` curve including preamp offset.
pub struct EqCurveProgram<'a, M> {
    pub bands_db: [f32; 10],
    pub preamp_db: f32,
    pub active: bool,
    pub dark: bool,
    pub cache: &'a canvas::Cache,
    pub _marker: std::marker::PhantomData<M>,
}

impl<'a, M: 'a> EqCurveProgram<'a, M> {
    pub fn view(self) -> Element<'a, M> {
        Canvas::new(self)
            .width(Length::Fill)
            .height(Length::Fixed(185.0))
            .into()
    }
}

impl<M> canvas::Program<M> for EqCurveProgram<'_, M> {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let geom = self.cache.draw(renderer, bounds.size(), |frame| {
            let width = frame.width();
            let height = frame.height();
            let pad_x = 40.0_f32;
            let pad_y = 20.0_f32;
            let plot_w = (width - pad_x * 2.0).max(40.0);
            let plot_h = (height - pad_y * 2.0).max(40.0);

            let bg_color = if self.dark {
                Color::from_rgb(0.055, 0.068, 0.098)
            } else {
                Color::from_rgb(0.96, 0.97, 0.99)
            };
            frame.fill_rectangle(Point::ORIGIN, bounds.size(), bg_color);

            let border_color = if self.dark {
                Color::from_rgba(0.24, 0.28, 0.38, 0.50)
            } else {
                Color::from_rgba(0.75, 0.79, 0.88, 0.75)
            };
            frame.stroke(
                &Path::rectangle(
                    Point::new(0.5, 0.5),
                    Size::new((width - 1.0).max(1.0), (height - 1.0).max(1.0)),
                ),
                Stroke::default().with_color(border_color).with_width(1.0),
            );

            let db_to_y = |db: f32| -> f32 {
                let c = db.clamp(-24.0, 24.0);
                pad_y + ((24.0 - c) / 48.0) * plot_h
            };

            // Horizontal dB grid (+24, +12, 0, -12, -24)
            for db in [24.0_f32, 12.0, 0.0, -12.0, -24.0] {
                let y = db_to_y(db);
                let line_color = if db == 0.0 {
                    if self.dark {
                        Color::from_rgba(0.62, 0.67, 0.78, 0.55)
                    } else {
                        Color::from_rgba(0.32, 0.38, 0.50, 0.48)
                    }
                } else if self.dark {
                    Color::from_rgba(0.35, 0.39, 0.50, 0.22)
                } else {
                    Color::from_rgba(0.55, 0.60, 0.70, 0.25)
                };
                frame.stroke(
                    &Path::line(Point::new(pad_x, y), Point::new(pad_x + plot_w, y)),
                    Stroke::default().with_color(line_color).with_width(1.0),
                );
                let lbl_color = if self.dark {
                    Color::from_rgba(0.72, 0.76, 0.86, 0.82)
                } else {
                    Color::from_rgba(0.28, 0.33, 0.44, 0.88)
                };
                frame.fill_text(canvas::Text {
                    content: format!("{db:+.0}"),
                    position: Point::new(34.0, y),
                    color: lbl_color,
                    size: Pixels(10.0),
                    align_x: iced::widget::text::Alignment::Right,
                    align_y: alignment::Vertical::Center,
                    ..canvas::Text::default()
                });
            }

            // Vertical frequency grid + labels
            let mut pts = [Point::ORIGIN; 10];
            for (i, label) in EQ_BAND_LABELS.iter().enumerate() {
                let x = pad_x + (i as f32 / 9.0) * plot_w;
                let y = db_to_y(self.bands_db[i] + self.preamp_db);
                pts[i] = Point::new(x, y);

                let vcolor = if self.dark {
                    Color::from_rgba(0.35, 0.39, 0.50, 0.22)
                } else {
                    Color::from_rgba(0.55, 0.60, 0.70, 0.25)
                };
                frame.stroke(
                    &Path::line(Point::new(x, pad_y), Point::new(x, pad_y + plot_h)),
                    Stroke::default().with_color(vcolor).with_width(1.0),
                );

                let lbl_color = if self.dark {
                    Color::from_rgba(0.72, 0.76, 0.86, 0.82)
                } else {
                    Color::from_rgba(0.28, 0.33, 0.44, 0.88)
                };
                frame.fill_text(canvas::Text {
                    content: (*label).to_string(),
                    position: Point::new(x, height - 9.0),
                    color: lbl_color,
                    size: Pixels(10.0),
                    align_x: iced::widget::text::Alignment::Center,
                    align_y: alignment::Vertical::Center,
                    ..canvas::Text::default()
                });
            }

            let curve_color = if self.active {
                Color::from_rgb(0.90, 0.16, 0.20)
            } else {
                Color::from_rgba(0.55, 0.60, 0.70, 0.55)
            };
            let fill_color = if self.active {
                Color::from_rgba(0.90, 0.16, 0.20, 0.16)
            } else {
                Color::from_rgba(0.55, 0.60, 0.70, 0.08)
            };

            let zero_y = db_to_y(0.0);
            let curve_path = Path::new(|b| {
                b.move_to(pts[0]);
                for i in 0..9 {
                    let p0 = pts[i];
                    let p1 = pts[i + 1];
                    let mid_x = (p0.x + p1.x) * 0.5;
                    b.bezier_curve_to(Point::new(mid_x, p0.y), Point::new(mid_x, p1.y), p1);
                }
            });
            let area_path = Path::new(|b| {
                b.move_to(Point::new(pts[0].x, zero_y));
                b.line_to(pts[0]);
                for i in 0..9 {
                    let p0 = pts[i];
                    let p1 = pts[i + 1];
                    let mid_x = (p0.x + p1.x) * 0.5;
                    b.bezier_curve_to(Point::new(mid_x, p0.y), Point::new(mid_x, p1.y), p1);
                }
                b.line_to(Point::new(pts[9].x, zero_y));
                b.close();
            });

            frame.fill(&area_path, fill_color);
            frame.stroke(
                &curve_path,
                Stroke::default().with_color(curve_color).with_width(2.2),
            );
            for pt in pts {
                frame.fill(&Path::circle(pt, 4.0), curve_color);
                frame.fill(&Path::circle(pt, 1.8), Color::WHITE);
            }
        });
        vec![geom]
    }
}
