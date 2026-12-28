// SPDX-License-Identifier: MIT OR Apache-2.0

//! Visual tokens and reusable widget styling matching `sbx-command` (`iced 0.14` + `tiny-skia`).

use iced::widget::{Space, button, column, container, progress_bar, row, slider, text, toggler};
use iced::{Alignment, Background, Border, Color, Element, Length, Shadow, border};

use crate::icons;

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color,
    pub header_bg: Color,
    pub sidebar_bg: Color,
    pub brand_bg: Color,
    pub card_bg: Color,
    pub footer_bg: Color,
    pub chip_bg: Color,
    pub chip_hover: Color,
    pub border: Color,
    pub track_bg: Color,
    pub text_primary: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub value_fg: Color,
    pub ok_bg: Color,
    pub ok_fg: Color,
    pub warn_bg: Color,
    pub warn_fg: Color,
    pub warn_border: Color,
    pub info_bg: Color,
    pub info_fg: Color,
    pub nav_active_bg: Color,
}

impl Palette {
    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                dark: true,
                bg: hex(0x0b0e14),
                header_bg: hex(0x121620),
                sidebar_bg: hex(0x10141e),
                brand_bg: hex(0x171c29),
                card_bg: hex(0x141925),
                footer_bg: hex(0x10141e),
                chip_bg: hex(0x1d2332),
                chip_hover: hex(0x262e42),
                border: hex(0x242c3e),
                track_bg: hex(0x242b3b),
                text_primary: hex(0xe8ecf5),
                text_muted: hex(0x8f99b2),
                accent: hex(0xe62832),
                accent_hover: hex(0xf3363f),
                value_fg: hex(0xff545e),
                ok_bg: rgba(0.180, 0.800, 0.443, 0.18),
                ok_fg: hex(0x5ee694),
                warn_bg: rgba(0.945, 0.769, 0.059, 0.14),
                warn_fg: hex(0xffbd4a),
                warn_border: rgba(0.945, 0.769, 0.059, 0.35),
                info_bg: rgba(0.220, 0.596, 0.925, 0.18),
                info_fg: hex(0x74bef7),
                nav_active_bg: rgba(0.902, 0.157, 0.196, 0.18),
            }
        } else {
            Self {
                dark: false,
                bg: hex(0xf2f5fa),
                header_bg: hex(0xffffff),
                sidebar_bg: hex(0xe9eef6),
                brand_bg: hex(0xffffff),
                card_bg: hex(0xffffff),
                footer_bg: hex(0xffffff),
                chip_bg: hex(0xeef2f8),
                chip_hover: hex(0xe3e9f3),
                border: hex(0xdce2ee),
                track_bg: hex(0xd8dfec),
                text_primary: hex(0x182030),
                text_muted: hex(0x5c6780),
                accent: hex(0xd41c26),
                accent_hover: hex(0xe62832),
                value_fg: hex(0xc91822),
                ok_bg: rgba(0.094, 0.620, 0.322, 0.14),
                ok_fg: hex(0x11753d),
                warn_bg: rgba(0.851, 0.510, 0.0, 0.12),
                warn_fg: hex(0xb56500),
                warn_border: rgba(0.851, 0.510, 0.0, 0.32),
                info_bg: rgba(0.098, 0.463, 0.824, 0.14),
                info_fg: hex(0x135ca8),
                nav_active_bg: rgba(0.831, 0.110, 0.149, 0.12),
            }
        }
    }
}

const fn hex(rgb: u32) -> Color {
    Color::from_rgb(
        ((rgb >> 16) & 0xff) as f32 / 255.0,
        ((rgb >> 8) & 0xff) as f32 / 255.0,
        (rgb & 0xff) as f32 / 255.0,
    )
}

const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color {
    Color { r, g, b, a }
}

pub fn card<'a, M: 'a>(pal: Palette, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    card_inner(pal, false, content)
}

pub fn card_hero<'a, M: 'a>(pal: Palette, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    card_inner(pal, true, content)
}

fn card_inner<'a, M: 'a>(
    pal: Palette,
    hero: bool,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let content_el: Element<'a, M> = content.into();
    let inner = if hero {
        let strip = container(Space::new().height(2.0).width(Length::Fill)).style(move |_| {
            container::Style {
                background: Some(Background::Color(Color {
                    a: 0.85,
                    ..pal.accent
                })),
                ..Default::default()
            }
        });
        Element::from(column![strip, container(content_el).padding(15.0)].width(Length::Fill))
    } else {
        Element::from(container(content_el).padding(15.0).width(Length::Fill))
    };

    container(inner)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.card_bg)),
            border: Border {
                color: pal.border,
                width: 1.0,
                radius: border::radius(12.0),
            },
            shadow: Shadow::default(),
            ..Default::default()
        })
        .into()
}

pub fn badge<'a, M: 'a>(label: impl Into<String>, bg: Color, fg: Color) -> Element<'a, M> {
    container(text(label.into()).size(11.5).color(fg))
        .padding([3, 8])
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: border::radius(6.0),
            },
            ..Default::default()
        })
        .into()
}

pub fn chip_button<'a, M: Clone + 'a>(
    pal: Palette,
    label: impl Into<String>,
    active: bool,
    enabled: bool,
    on_press: M,
) -> Element<'a, M> {
    button(text(label.into()).size(12.5))
        .padding([6, 12])
        .on_press_maybe(enabled.then_some(on_press))
        .style(move |_, status| {
            let (bg, border_c, fg) = if !enabled {
                (Color { a: 0.5, ..pal.chip_bg }, pal.border, pal.text_muted)
            } else if active {
                (pal.accent, hex(0xff4d56), Color::WHITE)
            } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                (pal.chip_hover, pal.border, pal.text_primary)
            } else {
                (pal.chip_bg, pal.border, pal.text_primary)
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: fg,
                border: Border {
                    color: border_c,
                    width: 1.0,
                    radius: border::radius(8.0),
                },
                shadow: Shadow::default(),
                snap: true,
            }
        })
        .into()
}

pub fn pill_button<'a, M: Clone + 'a>(
    pal: Palette,
    label: impl Into<String>,
    active: bool,
    on_press: M,
) -> Element<'a, M> {
    chip_button(pal, label, active, true, on_press)
}

pub fn nav_button<'a, M: Clone + 'a>(
    pal: Palette,
    svg_bytes: &'static [u8],
    label: &'a str,
    active: bool,
    on_press: M,
) -> Element<'a, M> {
    let fg = if active {
        pal.text_primary
    } else if pal.dark {
        hex(0xb7c0d4)
    } else {
        hex(0x465269)
    };
    let indicator_color = if active {
        pal.accent
    } else {
        Color::TRANSPARENT
    };
    let indicator = container(Space::new().width(3.0).height(18.0)).style(move |_| {
        container::Style {
            background: Some(Background::Color(indicator_color)),
            border: Border {
                radius: border::radius(2.0),
                ..Default::default()
            },
            ..Default::default()
        }
    });

    let body = row![
        indicator,
        icons::icon(svg_bytes, 16.0, Some(fg)),
        text(label).size(13.5).color(fg),
    ]
    .spacing(9)
    .align_y(Alignment::Center);

    button(body)
        .width(Length::Fill)
        .padding([9, 10])
        .on_press(on_press)
        .style(move |_, status| {
            let bg = if active {
                Some(Background::Color(pal.nav_active_bg))
            } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                Some(Background::Color(if pal.dark {
                    rgba(1.0, 1.0, 1.0, 0.06)
                } else {
                    rgba(0.08, 0.12, 0.2, 0.06)
                }))
            } else {
                None
            };
            button::Style {
                background: bg,
                text_color: fg,
                border: Border {
                    radius: border::radius(9.0),
                    ..Default::default()
                },
                shadow: Shadow::default(),
                snap: true,
            }
        })
        .into()
}

pub fn styled_toggler<'a, M: Clone + 'a>(
    pal: Palette,
    value: bool,
    enabled: bool,
    size: f32,
    on_toggle: impl Fn(bool) -> M + 'a,
) -> Element<'a, M> {
    toggler(value)
        .on_toggle_maybe(enabled.then_some(on_toggle))
        .size(size)
        .style(move |_, status| {
            let (is_on, disabled) = match status {
                toggler::Status::Active { is_toggled }
                | toggler::Status::Hovered { is_toggled } => (is_toggled, false),
                toggler::Status::Disabled { is_toggled } => (is_toggled, true),
            };
            let bg = if disabled || !is_on {
                pal.track_bg
            } else {
                pal.accent
            };
            let fg = if disabled {
                pal.text_muted
            } else {
                Color::WHITE
            };
            toggler::Style {
                background: Background::Color(bg),
                background_border_width: 1.0,
                background_border_color: if is_on && !disabled {
                    pal.accent
                } else {
                    pal.border
                },
                foreground: Background::Color(fg),
                foreground_border_width: 0.0,
                foreground_border_color: Color::TRANSPARENT,
                text_color: Some(pal.text_primary),
                border_radius: None,
                padding_ratio: 0.15,
            }
        })
        .into()
}

pub fn slider_appearance(pal: Palette, enabled: bool, status: slider::Status) -> slider::Style {
    let active_fill = if !enabled {
        pal.text_muted
    } else if matches!(status, slider::Status::Hovered | slider::Status::Dragged) {
        pal.accent_hover
    } else {
        pal.accent
    };
    let handle_bg = if enabled { Color::WHITE } else { pal.chip_bg };
    let handle_border = if enabled { active_fill } else { pal.border };

    slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(active_fill),
                Background::Color(pal.track_bg),
            ),
            width: 5.0,
            border: Border {
                radius: border::radius(3.0),
                ..Default::default()
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius: 7.5 },
            background: Background::Color(handle_bg),
            border_width: 2.0,
            border_color: handle_border,
        },
    }
}

pub fn meter_bar_style(pal: Palette, peak: f32) -> impl Fn(&iced::Theme) -> progress_bar::Style {
    move |_| {
        let bar_color = if peak > 0.90 {
            pal.accent
        } else if peak > 0.70 {
            pal.warn_fg
        } else {
            pal.ok_fg
        };
        progress_bar::Style {
            background: Background::Color(pal.track_bg),
            bar: Background::Color(bar_color),
            border: Border {
                color: pal.border,
                width: 1.0,
                radius: border::radius(4.0),
            },
        }
    }
}

pub fn action_button<'a, M: Clone + 'a>(
    pal: Palette,
    label: impl Into<String>,
    primary: bool,
    enabled: bool,
    on_press: M,
) -> Element<'a, M> {
    button(text(label.into()).size(13))
        .padding([7, 14])
        .on_press_maybe(enabled.then_some(on_press))
        .style(move |_, status| {
            let disabled = matches!(status, button::Status::Disabled);
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let bg = if primary {
                if disabled {
                    Color {
                        a: 0.40,
                        ..pal.accent
                    }
                } else if hovered {
                    pal.accent_hover
                } else {
                    pal.accent
                }
            } else if disabled {
                Color {
                    a: 0.5,
                    ..pal.chip_bg
                }
            } else if hovered {
                pal.chip_hover
            } else {
                pal.chip_bg
            };
            let fg = if disabled {
                if primary {
                    rgba(1.0, 1.0, 1.0, 0.65)
                } else {
                    pal.text_muted
                }
            } else if primary {
                Color::WHITE
            } else {
                pal.text_primary
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: fg,
                border: Border {
                    color: if primary && !disabled {
                        pal.accent
                    } else {
                        pal.border
                    },
                    width: 1.0,
                    radius: border::radius(8.0),
                },
                shadow: Shadow::default(),
                snap: true,
            }
        })
        .into()
}

pub fn link_button<'a, M: Clone + 'a>(
    pal: Palette,
    label: impl Into<String>,
    on_press: M,
) -> Element<'a, M> {
    button(text(label.into()).size(12.5))
        .padding([2, 0])
        .on_press(on_press)
        .style(move |_, status| {
            let fg = if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                pal.text_primary
            } else {
                pal.info_fg
            };
            button::Style {
                background: None,
                text_color: fg,
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: border::radius(4.0),
                },
                ..Default::default()
            }
        })
        .into()
}

pub fn warn_banner<'a, M: 'a>(pal: Palette, msg: impl Into<String>) -> Element<'a, M> {
    container(text(msg.into()).size(12.5).color(pal.warn_fg))
        .padding([10, 14])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.warn_bg)),
            border: Border {
                color: pal.warn_border,
                width: 1.0,
                radius: border::radius(10.0),
            },
            ..Default::default()
        })
        .into()
}
