//! Small CoreGraphics drawing helpers for the popover. Coordinates are points, top-down (y grows
//! downward as in a layout); `Canvas` flips them into CoreGraphics' bottom-up space.

use core_graphics::context::{CGContext, CGLineCap};

pub type Rgba = [f64; 4];

pub const WHITE: Rgba = [1.0, 1.0, 1.0, 1.0];
pub const DIM: Rgba = [1.0, 1.0, 1.0, 0.62];
pub const BLUE: Rgba = [0.04, 0.52, 1.0, 1.0];
pub const PINK: Rgba = [1.0, 0.27, 0.58, 1.0];
pub const YELLOW: Rgba = [1.0, 0.8, 0.0, 1.0];
pub const GREY: Rgba = [0.55, 0.55, 0.58, 1.0];

const KAPPA: f64 = 0.552_284_75; // bezier handle length of a quarter circle
const ARC_STEP: f64 = 0.04; // radians per polyline segment

pub struct Canvas<'a> {
    pub ctx: &'a CGContext,
    pub height: f64,
}

impl Canvas<'_> {
    fn y(&self, top_down: f64) -> f64 {
        self.height - top_down
    }

    fn fill(&self, c: Rgba) {
        self.ctx.set_rgb_fill_color(c[0], c[1], c[2], c[3]);
    }

    /// Rounded rectangle path (does not paint).
    fn round_path(&self, x: f64, y: f64, w: f64, h: f64, r: f64) {
        let r = r.min(w / 2.0).min(h / 2.0);
        let k = r * KAPPA;
        let (l, t, rt, b) = (x, self.y(y), x + w, self.y(y + h)); // t is the top edge in CG space
        let c = self.ctx;
        c.begin_path();
        c.move_to_point(l + r, t);
        c.add_line_to_point(rt - r, t);
        c.add_curve_to_point(rt - r + k, t, rt, t - r + k, rt, t - r);
        c.add_line_to_point(rt, b + r);
        c.add_curve_to_point(rt, b + r - k, rt - r + k, b, rt - r, b);
        c.add_line_to_point(l + r, b);
        c.add_curve_to_point(l + r - k, b, l, b + r - k, l, b + r);
        c.add_line_to_point(l, t - r);
        c.add_curve_to_point(l, t - r + k, l + r - k, t, l + r, t);
        c.close_path();
    }

    pub fn fill_round(&self, x: f64, y: f64, w: f64, h: f64, r: f64, c: Rgba) {
        self.round_path(x, y, w, h, r);
        self.fill(c);
        self.ctx.fill_path();
    }

    pub fn stroke_round(&self, x: f64, y: f64, w: f64, h: f64, r: f64, c: Rgba) {
        self.round_path(x, y, w, h, r);
        self.ctx.set_rgb_stroke_color(c[0], c[1], c[2], c[3]);
        self.ctx.set_line_width(1.0);
        self.ctx.stroke_path();
    }

    pub fn dot(&self, cx: f64, cy: f64, diameter: f64, c: Rgba) {
        self.fill_round(cx - diameter / 2.0, cy - diameter / 2.0, diameter, diameter, diameter / 2.0, c);
    }

    /// Arc of a circle centred at (`cx`, `cy`), from `from` to `to` turns (0 = 12 o'clock, 1 = a
    /// full circle, clockwise). Nothing is drawn for an empty span.
    pub fn arc(&self, cx: f64, cy: f64, radius: f64, from: f64, to: f64, width: f64, round: bool, c: Rgba) {
        if to - from <= 1e-6 {
            return;
        }
        let tau = std::f64::consts::TAU;
        let (a0, a1) = (from * tau, to * tau);
        let steps = (((a1 - a0) / ARC_STEP).ceil() as usize).max(1);
        let ctx = self.ctx;
        ctx.begin_path();
        for i in 0..=steps {
            let a = a0 + (a1 - a0) * i as f64 / steps as f64;
            let (px, py) = (cx + radius * a.sin(), self.y(cy) + radius * a.cos());
            if i == 0 { ctx.move_to_point(px, py) } else { ctx.add_line_to_point(px, py) }
        }
        ctx.set_rgb_stroke_color(c[0], c[1], c[2], c[3]);
        ctx.set_line_width(width);
        ctx.set_line_cap(if round { CGLineCap::CGLineCapRound } else { CGLineCap::CGLineCapButt });
        ctx.stroke_path();
    }
}
