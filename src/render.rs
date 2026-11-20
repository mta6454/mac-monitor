//! Draws the cells side by side into one RGBA image for the menu bar.
//!
//! macOS scales a menu-bar image to 22 pt tall, so `HEIGHT` = 44 px is exactly 2x. Each cell is a
//! label on the left, vertically centred, and its values on the right: usage over temperature,
//! both starting at the same x so the numbers line up. Text is white with an alpha mask; the image
//! is set as a template so macOS tints it for light and dark menu bars.

use core_graphics::base::kCGImageAlphaPremultipliedLast;
use core_graphics::color_space::CGColorSpace;
use core_graphics::context::CGContext;

use crate::cells::Cell;
use crate::text::{Face, Weight};

pub const HEIGHT: usize = 44;
const PAD_X: f64 = 4.0;
const LABEL_GAP: f64 = 8.0; // label to values
const CELL_GAP: f64 = 26.0; // between cells
const LINE_GAP: f64 = 6.0; // between usage and temperature
const LABEL_ALPHA: f64 = 0.72; // the label recedes a little behind the numbers
/// Widest ordinary values; the value column never gets narrower, so the item does not twitch.
const RESERVED_USAGE: &str = "00%";
const RESERVED_TEMP: &str = "00°C";

pub struct Image {
    pub rgba: Vec<u8>,
    pub width: usize,
    pub height: usize,
}

struct Faces {
    label: Face,
    usage: Face,
    temp: Face,
}

impl Faces {
    fn new() -> Self {
        Self { label: Face::new(Weight::Bold, 16.0), usage: Face::new(Weight::Bold, 18.0), temp: Face::new(Weight::Regular, 17.0) }
    }

    fn values_width(&self, c: &Cell) -> f64 {
        let usage = self.usage.width(&c.usage).max(self.usage.width(RESERVED_USAGE));
        match &c.temp {
            Some(t) => usage.max(self.temp.width(t).max(self.temp.width(RESERVED_TEMP))),
            None => usage,
        }
    }

    fn cell_width(&self, c: &Cell) -> f64 {
        self.label.width(&c.label) + LABEL_GAP + self.values_width(c)
    }
}

fn total_width(faces: &Faces, cells: &[Cell]) -> usize {
    let content: f64 = cells.iter().map(|c| faces.cell_width(c)).sum::<f64>() + CELL_GAP * cells.len().saturating_sub(1) as f64;
    (content + PAD_X * 2.0).ceil().max(1.0) as usize
}

/// Baseline (CoreGraphics y, upward) that centres a line of cap height `cap` on the image.
fn centred_baseline(cap: f64) -> f64 {
    (HEIGHT as f64 - cap) / 2.0
}

fn draw_cell(ctx: &CGContext, faces: &Faces, x: f64, c: &Cell) {
    faces.label.draw(ctx, x, centred_baseline(faces.label.cap_height()), &c.label, LABEL_ALPHA);
    let vx = x + faces.label.width(&c.label) + LABEL_GAP;
    match &c.temp {
        Some(temp) => {
            let (cu, ct) = (faces.usage.cap_height(), faces.temp.cap_height());
            let block = cu + LINE_GAP + ct;
            let top = (HEIGHT as f64 + block) / 2.0; // y of the top edge of the block
            faces.usage.draw(ctx, vx, top - cu, &c.usage, 1.0);
            faces.temp.draw(ctx, vx, top - cu - LINE_GAP - ct, temp, 1.0);
        }
        None => faces.usage.draw(ctx, vx, centred_baseline(faces.usage.cap_height()), &c.usage, 1.0),
    }
}

pub fn render(cells: &[Cell]) -> Image {
    let faces = Faces::new();
    let width = total_width(&faces, cells);
    let ctx = CGContext::create_bitmap_context(
        None,
        width,
        HEIGHT,
        8,
        width * 4,
        &CGColorSpace::create_device_rgb(),
        kCGImageAlphaPremultipliedLast,
    );
    ctx.set_allows_font_smoothing(false); // plain greyscale edges: only the alpha is used
    ctx.set_should_smooth_fonts(false);

    let mut x = PAD_X;
    for c in cells {
        draw_cell(&ctx, &faces, x, c);
        x += faces.cell_width(c) + CELL_GAP;
    }

    let mut ctx = ctx;
    let mut rgba = ctx.data().to_vec();
    for px in rgba.chunks_exact_mut(4) {
        if px[3] > 0 {
            px[..3].fill(255); // undo premultiplication: the template only reads alpha
        }
    }
    Image { rgba, width, height: HEIGHT }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(label: &str, usage: &str, temp: Option<&str>) -> Cell {
        Cell { label: label.into(), usage: usage.into(), temp: temp.map(Into::into) }
    }

    fn lit(img: &Image) -> usize {
        img.rgba.chunks(4).filter(|p| p[3] != 0).count()
    }

    #[test]
    fn test_render_buffer_matches_dimensions() {
        let img = render(&[one("CPU", "45%", Some("67°C")), one("RAM", "50%", None)]);
        assert_eq!(img.rgba.len(), img.width * img.height * 4);
        assert_eq!(img.height, HEIGHT);
    }

    #[test]
    fn test_render_two_value_cell_lights_more_pixels_than_one_value() {
        let single = render(&[one("CPU", "45%", None)]);
        let stacked = render(&[one("CPU", "45%", Some("67°C"))]);
        assert!(lit(&stacked) > lit(&single));
    }

    #[test]
    fn test_render_more_cells_make_a_wider_image() {
        let two = render(&[one("CPU", "45%", None), one("RAM", "50%", None)]);
        assert!(two.width > render(&[one("CPU", "45%", None)]).width);
    }

    #[test]
    fn test_render_width_does_not_change_between_two_and_one_digit_usage() {
        assert_eq!(render(&[one("CPU", "5%", None)]).width, render(&[one("CPU", "45%", None)]).width);
    }

    #[test]
    fn test_render_no_cells_is_a_blank_image() {
        assert_eq!(lit(&render(&[])), 0);
    }

    #[test]
    fn test_render_text_stays_inside_the_image_vertically() {
        let img = render(&[one("CPU", "100%", Some("125°C"))]);
        let row = |y: usize| (0..img.width).any(|x| img.rgba[(y * img.width + x) * 4 + 3] != 0);
        assert!(row(HEIGHT / 2), "nothing drawn in the middle");
        assert!(!row(0) && !row(HEIGHT - 1), "text touches the top or bottom edge");
    }
}
