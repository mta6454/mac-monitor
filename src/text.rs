//! Text drawing with the macOS system font (San Francisco) through CoreText.
//!
//! Digits are given one fixed width, so numbers that change every tick stay in the same
//! columns and the menu-bar item does not shake sideways.

use core_foundation::base::TCFType;
use core_graphics::context::CGContext;
use core_graphics::geometry::{CGPoint, CGSize};
use core_text::font::{
    kCTFontEmphasizedSystemFontType, kCTFontSystemFontType, new_ui_font_for_language, CTFont, CTFontRef, CTFontUIFontType,
};

type Glyph = u16;

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    fn CTFontGetGlyphsForCharacters(font: CTFontRef, chars: *const u16, glyphs: *mut Glyph, count: isize) -> bool;
    fn CTFontGetAdvancesForGlyphs(font: CTFontRef, orientation: u32, glyphs: *const Glyph, advances: *mut CGSize, count: isize) -> f64;
}

const ORIENTATION_DEFAULT: u32 = 0;

#[derive(Clone, Copy)]
pub enum Weight {
    Regular,
    Bold,
}

pub struct Face {
    font: CTFont,
    digit_advance: f64,
}

impl Face {
    /// `px` is the font size in image pixels (the menu-bar image is drawn 1:1, at 2x).
    pub fn new(weight: Weight, px: f64) -> Self {
        let kind: CTFontUIFontType = match weight {
            Weight::Regular => kCTFontSystemFontType,
            Weight::Bold => kCTFontEmphasizedSystemFontType,
        };
        let font = new_ui_font_for_language(kind, px, None);
        let mut face = Self { font, digit_advance: 0.0 };
        face.digit_advance = ('0'..='9').map(|d| face.raw_advance(d)).fold(0.0, f64::max);
        face
    }

    pub fn cap_height(&self) -> f64 {
        self.font.cap_height()
    }

    fn glyph(&self, c: char) -> Glyph {
        let mut unit = [0u16; 2];
        let units = c.encode_utf16(&mut unit);
        let mut glyph: Glyph = 0;
        // SAFETY: `units` holds `len` valid UTF-16 units, `glyph` has room for one glyph per
        // unit (a BMP character is one unit; for others the call fills only what it needs).
        unsafe { CTFontGetGlyphsForCharacters(self.font.as_concrete_TypeRef(), units.as_ptr(), &mut glyph, 1) };
        glyph
    }

    fn raw_advance(&self, c: char) -> f64 {
        let glyph = self.glyph(c);
        let mut size = CGSize::new(0.0, 0.0);
        // SAFETY: one glyph in, one advance out.
        unsafe { CTFontGetAdvancesForGlyphs(self.font.as_concrete_TypeRef(), ORIENTATION_DEFAULT, &glyph, &mut size, 1) };
        size.width
    }

    fn advance(&self, c: char) -> f64 {
        if c.is_ascii_digit() { self.digit_advance } else { self.raw_advance(c) }
    }

    pub fn width(&self, text: &str) -> f64 {
        text.chars().map(|c| self.advance(c)).sum()
    }

    /// Draws `text` white at `alpha`, left edge `x`, baseline `y` (y grows upward, as in CoreGraphics).
    pub fn draw(&self, ctx: &CGContext, x: f64, y: f64, text: &str, alpha: f64) {
        self.draw_rgb(ctx, x, y, text, [1.0, 1.0, 1.0, alpha]);
    }

    /// Same as `draw` with an explicit `[r, g, b, a]` colour.
    pub fn draw_rgb(&self, ctx: &CGContext, x: f64, y: f64, text: &str, rgba: [f64; 4]) {
        let mut pen = x;
        let mut glyphs = Vec::new();
        let mut positions = Vec::new();
        for c in text.chars() {
            let g = self.glyph(c);
            if g != 0 {
                // digits are centred in their fixed-width slot
                let slack = if c.is_ascii_digit() { (self.digit_advance - self.raw_advance(c)) / 2.0 } else { 0.0 };
                glyphs.push(g);
                positions.push(CGPoint::new(pen + slack, y));
            }
            pen += self.advance(c);
        }
        ctx.set_rgb_fill_color(rgba[0], rgba[1], rgba[2], rgba[3]);
        self.font.draw_glyphs(&glyphs, &positions, ctx.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_width_every_digit_takes_the_same_space() {
        let f = Face::new(Weight::Bold, 17.0);
        assert_eq!(f.width("1111"), f.width("0000"));
        assert_eq!(f.width("1"), f.width("8"));
    }

    #[test]
    fn test_width_longer_text_is_wider() {
        let f = Face::new(Weight::Regular, 16.0);
        assert!(f.width("100%") > f.width("5%"));
    }

    #[test]
    fn test_cap_height_is_positive_and_below_font_size() {
        let f = Face::new(Weight::Bold, 17.0);
        assert!(f.cap_height() > 5.0 && f.cap_height() < 17.0);
    }

    #[test]
    fn test_glyph_menu_bar_characters_exist_in_the_system_font() {
        let f = Face::new(Weight::Regular, 16.0);
        for c in "CPURAMSD0123456789%°- ".chars() {
            assert_ne!(f.glyph(c), 0, "no glyph for {c:?}");
        }
    }
}
