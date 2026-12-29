//! ThinkUtils' restrained operator palette. One accent for selection and
//! actions; one family for controls and data; 8px rhythm across views.
use gpui::{px, rgb, Font, FontWeight, Hsla};

pub const INK: u32 = 0x0e1013;
pub const SIDEBAR: u32 = 0x15181c;
pub const HEADER: u32 = 0x1c2025;
pub const PANEL: u32 = 0x22272d;
pub const RAISED: u32 = 0x2a3037;
pub const BORDER: u32 = 0x3b424b;
pub const TEXT: u32 = 0xf1f3f5;
pub const MUTED: u32 = 0xbac3ce;
pub const DIM: u32 = 0xa9b5c3;
pub const ACCENT: u32 = 0xff455b;
#[allow(dead_code)]
pub const ACCENT_INK: u32 = 0x290a10;
pub const ACCENT_SOFT: u32 = 0x38212a;
pub const RING: u32 = 0xff8b9a;
pub const ROSE: u32 = 0xcc3249;
pub const HOVER: u32 = 0x343b44;
pub const OK: u32 = 0x86d9bd;
pub const WARN: u32 = 0xf4ca79;
pub const BAD: u32 = 0xff8a92;
pub const INFO: u32 = 0xaacaff;

pub fn font(_size: f32, weight: FontWeight) -> Font {
    Font {
        family: "DejaVu Sans".into(),
        weight,
        ..Font::default()
    }
}

pub fn mono(_size: f32) -> Font {
    Font {
        family: "DejaVu Sans Mono".into(),
        ..Font::default()
    }
}

pub fn alpha(hex: u32, a: f32) -> Hsla {
    let c: Hsla = rgb(hex).into();
    Hsla { a, ..c }
}

#[allow(dead_code)]
pub fn luminance(hex: u32) -> f64 {
    let c = (hex >> 16) as f64 / 255.0;
    let b = (hex >> 8) as f64 / 255.0;
    let m = (hex & 255) as f64 / 255.0;
    let l = |n: f64| {
        if n <= 0.03928 {
            n / 12.92
        } else {
            ((n + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * l(c) + 0.7152 * l(b) + 0.0722 * l(m)
}

#[cfg(test)]
#[allow(dead_code)]
pub fn contrast(a: u32, b: u32) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub const CARD_RADIUS: gpui::Pixels = px(12.0);

/// Shared focus treatment for interactive native surfaces.
pub fn focus_ring(s: gpui::StyleRefinement) -> gpui::StyleRefinement {
    use gpui::Styled;
    s.border_2().border_color(rgb(RING))
}
