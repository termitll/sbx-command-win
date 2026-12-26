//! Visual tokens and reusable widget styling for `sbx-command-win` (`iced 0.14` + `tiny-skia`).

use iced::widget::{button, container, progress_bar, text};
use iced::{Background, Border, Color, Element, Length, Shadow, border};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub header_bg: Color,
    pub sidebar_bg: Color,
    pub card_bg: Color,
    pub chip_bg: Color,
    pub chip_hover: Color,
    pub border: Color,
    pub track_bg: Color,
    pub text_primary: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_hover: Color,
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
                bg: hex(0x0b0e14),
                header_bg: hex(0x121620),
                sidebar_bg: hex(0x10141e),
                card_bg: hex(0x141925),
                chip_bg: hex(0x1d2332),
                chip_hover: hex(0x262e42),
                border: hex(0x242c3e),
                track_bg: hex(0x242b3b),
                text_primary: hex(0xe8ecf5),
                text_muted: hex(0x8f99b2),
                accent: hex(0xe62832),
                accent_hover: hex(0xf3363f),
                ok_bg: rgba(0.18, 0.80, 0.44, 0.18),
                ok_fg: hex(0x5ee694),
                warn_bg: rgba(0.95, 0.77, 0.06, 0.14),
                warn_fg: hex(0xf8cf4e),
                warn_border: rgba(0.95, 0.77, 0.06, 0.36),
                info_bg: rgba(0.22, 0.60, 0.93, 0.18),
                info_fg: hex(0x74bef7),
                nav_active_bg: rgba(0.90, 0.16, 0.20, 0.18),
            }
        } else {
            Self {
                bg: hex(0xf2f5fa),
                header_bg: hex(0xffffff),
                sidebar_bg: hex(0xe9eef6),
                card_bg: hex(0xffffff),
                chip_bg: hex(0xeef2f8),
                chip_hover: hex(0xe3e9f3),
                border: hex(0xdce2ee),
                track_bg: hex(0xd8dfec),
                text_primary: hex(0x182030),
                text_muted: hex(0x5c6780),
                accent: hex(0xd41c26),
                accent_hover: hex(0xe62832),
                ok_bg: rgba(0.09, 0.62, 0.32, 0.14),
                ok_fg: hex(0x11753d),
                warn_bg: rgba(0.85, 0.51, 0.0, 0.12),
                warn_fg: hex(0x965700),
                warn_border: rgba(0.85, 0.51, 0.0, 0.32),
                info_bg: rgba(0.10, 0.46, 0.82, 0.14),
                info_fg: hex(0x135ca8),
                nav_active_bg: rgba(0.83, 0.11, 0.15, 0.12),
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

pub fn card<'a, M: 'a>(
    pal: Palette,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    container(content)
        .padding([12, 16])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.card_bg)),
            border: Border {
                color: pal.border,
                width: 1.0,
                radius: border::radius(10.0),
            },
            shadow: Shadow::default(),
            ..Default::default()
        })
        .into()
}

pub fn badge<'a, M: 'a>(label: impl Into<String>, bg: Color, fg: Color) -> Element<'a, M> {
    container(text(label.into()).size(12).color(fg))
        .padding([4, 10])
        .style(move |_| container::Style {
            background: Some(Background::Color(bg)),
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: border::radius(999.0),
            },
            ..Default::default()
        })
        .into()
}

pub fn pill_button<'a, M: Clone + 'a>(
    pal: Palette,
    label: impl Into<String>,
    active: bool,
    on_press: M,
) -> Element<'a, M> {
    button(text(label.into()).size(13))
        .padding([8, 14])
        .on_press(on_press)
        .style(move |_, status| {
            let bg = if active {
                if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    pal.accent_hover
                } else {
                    pal.accent
                }
            } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                pal.chip_hover
            } else {
                pal.chip_bg
            };
            let fg = if active { Color::WHITE } else { pal.text_primary };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: fg,
                border: Border {
                    color: if active { pal.accent } else { pal.border },
                    width: 1.0,
                    radius: border::radius(8.0),
                },
                ..Default::default()
            }
        })
        .into()
}

pub fn nav_button<'a, M: Clone + 'a>(
    pal: Palette,
    label: impl Into<String>,
    active: bool,
    on_press: M,
) -> Element<'a, M> {
    button(text(label.into()).size(14))
        .width(Length::Fill)
        .padding([10, 14])
        .on_press(on_press)
        .style(move |_, status| {
            let bg = if active {
                pal.nav_active_bg
            } else if matches!(status, button::Status::Hovered) {
                pal.chip_bg
            } else {
                Color::TRANSPARENT
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: if active { pal.accent } else { pal.text_primary },
                border: Border {
                    color: Color::TRANSPARENT,
                    width: 0.0,
                    radius: border::radius(8.0),
                },
                ..Default::default()
            }
        })
        .into()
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
        .padding([8, 16])
        .on_press_maybe(if enabled { Some(on_press) } else { None })
        .style(move |_, status| {
            let disabled = matches!(status, button::Status::Disabled);
            let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
            let bg = if primary {
                if disabled {
                    pal.chip_bg
                } else if hovered {
                    pal.accent_hover
                } else {
                    pal.accent
                }
            } else if disabled {
                pal.card_bg
            } else if hovered {
                pal.chip_hover
            } else {
                pal.chip_bg
            };
            let fg = if disabled {
                pal.text_muted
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
                ..Default::default()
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
    container(text(msg.into()).size(12).color(pal.warn_fg))
        .padding([10, 14])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(pal.warn_bg)),
            border: Border {
                color: pal.warn_border,
                width: 1.0,
                radius: border::radius(8.0),
            },
            ..Default::default()
        })
        .into()
}
