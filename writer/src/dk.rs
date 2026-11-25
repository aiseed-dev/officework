//! Colours of the older panels and bars, which were written with fixed light values. In the night
//! theme each light value maps to the colour Euro-Office's night theme gives the same job
//! (`ui::theme::chrome`), so a panel is not left light in a dark window.

use gpui::{rgb, Rgba};
use ui::theme::{chrome, App};

/// `hex` as it is drawn now: itself in the light theme, the night theme's colour for the
/// same job otherwise. A value that is not one of the panels' palette stays as it is.
pub(crate) fn lc(hex: u32) -> Rgba {
    if !ui::theme::is_dark() {
        return rgb(hex);
    }
    let c = chrome(true, App::Doc);
    match hex {
        // Backgrounds of panels, bars and fields
        0xFFFFFF | 0xF7F9FA | 0xF1F3F5 | 0xEFF2F4 => c.toolbar,
        // Edges
        0xC6CDD3 | 0xD5DBE0 => c.control_border,
        // Secondary text and normal text
        0x66707A | 0x4A5560 | 0x60707C | 0x5A6672 => c.text2,
        // Hints and ghost text
        0x9AA5AE | 0x9AA3AB => c.text3,
        // Errors and the remove button's hover (the night theme's red of the icon set)
        0xB00020 | 0xC0392B => rgb(0xFCA5A5),
        0xF6E5E2 => c.hover,
        0x1B1B1B => c.text,
        // The accent (green or blue in the light theme)
        0x1B6E3C | 0x165E83 => c.primary,
        // Hover and selected
        0xEAF5EE | 0xEAF2F7 => c.hover,
        0xCFE6D8 => c.pressed,
        _ => rgb(hex),
    }
}
