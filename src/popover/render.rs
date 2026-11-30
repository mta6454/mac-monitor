//! Lays out and draws the memory popover (rings, breakdown, top processes, paging, swap, shortcuts)
//! into one RGBA bitmap at 2x. App icons are not drawn here: `Slot`s tell the window where to put them.

use std::path::PathBuf;

use core_graphics::base::kCGImageAlphaPremultipliedLast;
use core_graphics::color_space::CGColorSpace;
use core_graphics::context::CGContext;

use super::draw::{Canvas, Rgba, BLUE, DIM, GREY, PINK, WHITE, YELLOW};
use crate::format::{gib, kb_or_mb, percent};
use crate::metrics::Snapshot;
use crate::processes::TOP;
use crate::render::Image;
use crate::text::{Face, Weight};

pub const WIDTH: f64 = 270.0;
const SCALE: f64 = 2.0;
const MARGIN: f64 = 8.0;
const GAP: f64 = 8.0;
const CARD_RADIUS: f64 = 11.0;
const CARD_PAD: f64 = 11.0;
const ROW: f64 = 17.0;
const ICON: f64 = 17.0;
const RING_RADIUS: f64 = 44.0;
const RING_WIDTH: f64 = 8.0;
const CARD_FILL: Rgba = [1.0, 1.0, 1.0, 0.07];
const CARD_EDGE: Rgba = [1.0, 1.0, 1.0, 0.10];
const TRACK: Rgba = [0.62, 0.62, 0.66, 0.55];

/// Where the window must place an app icon (points, top-down, relative to the panel).
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub x: f64,
    pub y: f64,
    pub size: f64,
    /// App/file whose icon to show; `None` = a generic executable icon.
    pub icon_of: Option<PathBuf>,
    /// Opened on click (the bottom shortcuts); `None` for the process rows.
    pub opens: Option<PathBuf>,
}

pub struct Popover {
    pub image: Image,
    pub height: f64,
    pub slots: Vec<Slot>,
}

/// Hover highlight behind a shortcut icon: a soft rounded square, `HOVER_BOX` points wide.
pub const HOVER_BOX: f64 = 38.0;

pub fn hover_highlight() -> Image {
    let px = (HOVER_BOX * SCALE) as usize;
    let ctx = CGContext::create_bitmap_context(None, px, px, 8, px * 4, &CGColorSpace::create_device_rgb(), kCGImageAlphaPremultipliedLast);
    ctx.scale(SCALE, SCALE);
    Canvas { ctx: &ctx, height: HOVER_BOX }.fill_round(0.0, 0.0, HOVER_BOX, HOVER_BOX, 9.0, [1.0, 1.0, 1.0, 0.20]);
    let mut ctx = ctx;
    Image { rgba: ctx.data().to_vec(), width: px, height: px }
}

pub const SHORTCUTS: [&str; 5] = [
    "/System/Applications/Utilities/Activity Monitor.app",
    "/System/Applications/Utilities/Console.app",
    "/System/Applications/Utilities/Terminal.app",
    "/System/Applications/Utilities/Disk Utility.app",
    "/System/Applications/Utilities/System Information.app",
];

struct Faces {
    body: Face,
    unit: Face,
    head: Face,
    big: Face,
    big_unit: Face,
    caption: Face,
}

impl Faces {
    fn new() -> Self {
        Self {
            body: Face::new(Weight::Regular, 14.0),
            unit: Face::new(Weight::Regular, 11.0),
            head: Face::new(Weight::Regular, 12.5),
            big: Face::new(Weight::Regular, 31.0),
            big_unit: Face::new(Weight::Regular, 17.0),
            caption: Face::new(Weight::Regular, 11.5),
        }
    }
}

struct Pen<'a> {
    cv: &'a Canvas<'a>,
    f: &'a Faces,
}

impl Pen<'_> {
    fn text(&self, face: &Face, x: f64, row_top: f64, row_h: f64, s: &str, c: Rgba) {
        let baseline = self.cv.height - (row_top + (row_h + face.cap_height()) / 2.0);
        face.draw_rgb(self.cv.ctx, x, baseline, s, c);
    }

    /// "16.5 GB": number in the body face, unit small and dim; right edge at `right`.
    fn value_right(&self, right: f64, row_top: f64, s: &str) {
        let (num, unit) = s.rsplit_once(' ').unwrap_or((s, ""));
        let (wn, wu) = (self.f.body.width(num), self.f.unit.width(unit));
        let gap = if unit.is_empty() { 0.0 } else { 3.0 };
        self.text(&self.f.body, right - wu - gap - wn, row_top, ROW, num, WHITE);
        self.text(&self.f.unit, right - wu, row_top, ROW, unit, DIM);
    }

    fn row(&self, x: f64, right: f64, top: f64, label: &str, value: &str, dot: Option<Rgba>, label_c: Rgba) {
        let mut lx = x;
        if let Some(d) = dot {
            self.cv.dot(x + 5.0, top + ROW / 2.0, 10.0, d);
            lx += 17.0;
        }
        let room = right - lx - self.f.body.width(value) - self.f.unit.width("GB") - 12.0;
        self.text(&self.f.body, lx, top, ROW, &self.fit(label, room), label_c);
        self.value_right(right, top, value);
    }

    /// `s` cut with an ellipsis so it is at most `room` points wide.
    fn fit(&self, s: &str, room: f64) -> String {
        if self.f.body.width(s) <= room {
            return s.to_string();
        }
        let mut kept: String = s.to_string();
        while !kept.is_empty() && self.f.body.width(&format!("{kept}…")) > room {
            kept.pop();
        }
        format!("{}…", kept.trim_end())
    }

    fn header(&self, x: f64, top: f64, s: &str) {
        self.text(&self.f.head, x, top, ROW, s, BLUE);
    }

    fn centred(&self, face: &Face, cx: f64, row_top: f64, row_h: f64, s: &str, c: Rgba) {
        self.text(face, cx - face.width(s) / 2.0, row_top, row_h, s, c);
    }
}

fn card(cv: &Canvas, y: f64, h: f64) -> (f64, f64) {
    let (x, w) = (MARGIN, WIDTH - 2.0 * MARGIN);
    cv.fill_round(x, y, w, h, CARD_RADIUS, CARD_FILL);
    cv.stroke_round(x + 0.5, y + 0.5, w - 1.0, h - 1.0, CARD_RADIUS, CARD_EDGE);
    (x + CARD_PAD, x + w - CARD_PAD)
}

fn rings(pen: &Pen, s: &Snapshot, y: f64) {
    let cv = pen.cv;
    let cy = y + 111.0 / 2.0;
    let (lx, rx) = (74.0, 195.0);
    let used = s.mem.app + s.mem.wired + s.mem.compressed;
    let pct = |p: f32| format!("{:.0}", p.round());

    cv.arc(lx, cy, RING_RADIUS, 0.0, 1.0, RING_WIDTH, false, TRACK);
    cv.arc(lx, cy, RING_RADIUS, 0.0, f64::from(s.mem.pressure / 100.0), RING_WIDTH, true, BLUE);

    let total = (s.mem.app + s.mem.wired + s.mem.compressed + s.mem.free).max(1) as f64;
    cv.arc(rx, cy, RING_RADIUS, 0.0, 1.0, RING_WIDTH, false, TRACK);
    let mut at = 0.0;
    for (bytes, color) in [(s.mem.app, BLUE), (s.mem.wired, PINK), (s.mem.compressed, YELLOW)] {
        let span = bytes as f64 / total;
        cv.arc(rx, cy, RING_RADIUS, at, at + span, RING_WIDTH, false, color);
        at += span;
    }

    for (cx, value, label) in [(lx, pct(s.mem.pressure), "PRESSURE"), (rx, pct(percent(used, s.ram_total.max(1))), "MEMORY")] {
        let (wn, wp) = (pen.f.big.width(&value), pen.f.big_unit.width("%"));
        let x0 = cx - (wn + wp + 1.0) / 2.0;
        pen.text(&pen.f.big, x0, cy - 24.0, 34.0, &value, WHITE);
        pen.text(&pen.f.big_unit, x0 + wn + 1.0, cy - 30.0, 34.0, "%", WHITE);
        pen.centred(&pen.f.caption, cx, cy + 6.0, 16.0, label, WHITE);
    }
}

fn breakdown(pen: &Pen, s: &Snapshot, y: f64, (l, r): (f64, f64)) {
    let rows = [("App", s.mem.app, BLUE), ("Wired", s.mem.wired, PINK), ("Compressed", s.mem.compressed, YELLOW), ("Free", s.mem.free, GREY)];
    for (i, (name, bytes, color)) in rows.into_iter().enumerate() {
        pen.row(l, r, y + 4.0 + i as f64 * ROW, name, &gib(bytes), Some(color), WHITE);
    }
}

fn processes(pen: &Pen, s: &Snapshot, y: f64, (l, r): (f64, f64), slots: &mut Vec<Slot>) {
    pen.header(l, y + 5.0, "PROCESSES");
    for i in 0..TOP {
        let top = y + 24.0 + i as f64 * ROW;
        let Some(p) = s.top_procs.get(i) else { break };
        slots.push(Slot { x: l, y: top, size: ICON, icon_of: p.bundle.clone(), opens: None });
        pen.row(l + ICON + 7.0, r, top, &p.name, &gib(p.bytes), None, WHITE);
    }
}

fn paging(pen: &Pen, s: &Snapshot, y: f64, (l, r): (f64, f64)) {
    pen.row(l, r, y + 2.0, "Page Ins", &kb_or_mb(s.page_ins_per_sec), None, DIM);
    pen.row(l, r, y + 2.0 + ROW, "Page Outs", &kb_or_mb(s.page_outs_per_sec), None, DIM);
}

fn swap(pen: &Pen, s: &Snapshot, y: f64, (l, r): (f64, f64)) {
    pen.header(l, y + 3.0, "SWAP");
    let text = format!("{} of {}", gib(s.swap_used).replace(" GB", ""), gib(s.swap_total));
    pen.value_right(r, y + 3.0, &text);
    let (bx, by, bw) = (l, y + 25.0, r - l);
    pen.cv.fill_round(bx, by, bw, 8.0, 4.0, [1.0, 1.0, 1.0, 0.16]);
    let frac = if s.swap_total == 0 { 0.0 } else { (s.swap_used as f64 / s.swap_total as f64).clamp(0.0, 1.0) };
    if frac > 0.0 {
        pen.cv.fill_round(bx, by, (bw * frac).max(8.0), 8.0, 4.0, BLUE);
    }
}

fn shortcuts(y: f64, h: f64, slots: &mut Vec<Slot>) {
    let (inner, size) = (WIDTH - 2.0 * MARGIN, 24.0);
    let step = inner / SHORTCUTS.len() as f64;
    for (i, path) in SHORTCUTS.iter().enumerate() {
        let cx = MARGIN + step * (i as f64 + 0.5);
        slots.push(Slot { x: cx - size / 2.0, y: y + (h - size) / 2.0, size, icon_of: Some(path.into()), opens: Some(path.into()) });
    }
}

/// Card heights in points, top to bottom: rings, breakdown, processes, paging, swap, shortcuts.
const CARDS: [f64; 6] = [111.0, 75.0, 110.0, 40.0, 38.0, 33.0];

pub fn height() -> f64 {
    CARDS.iter().sum::<f64>() + GAP * (CARDS.len() - 1) as f64 + 2.0 * MARGIN
}

pub fn render(s: &Snapshot) -> Popover {
    let (h, faces) = (height(), Faces::new());
    let (pw, ph) = ((WIDTH * SCALE) as usize, (h * SCALE) as usize);
    let ctx = CGContext::create_bitmap_context(None, pw, ph, 8, pw * 4, &CGColorSpace::create_device_rgb(), kCGImageAlphaPremultipliedLast);
    ctx.set_allows_font_smoothing(false);
    ctx.set_should_smooth_fonts(false);
    ctx.scale(SCALE, SCALE);
    let cv = Canvas { ctx: &ctx, height: h };
    let pen = Pen { cv: &cv, f: &faces };

    let mut slots = Vec::new();
    let mut y = MARGIN;
    for (i, ch) in CARDS.iter().enumerate() {
        let edges = card(&cv, y, *ch);
        match i {
            0 => rings(&pen, s, y),
            1 => breakdown(&pen, s, y, edges),
            2 => processes(&pen, s, y, edges, &mut slots),
            3 => paging(&pen, s, y, edges),
            4 => swap(&pen, s, y, edges),
            _ => shortcuts(y, *ch, &mut slots),
        }
        y += ch + GAP;
    }

    let mut ctx = ctx;
    let rgba = ctx.data().to_vec(); // premultiplied, as NSBitmapImageRep expects
    Popover { image: Image { rgba, width: pw, height: ph }, height: h, slots }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::Breakdown;
    use crate::processes::ProcUsage;

    fn snap() -> Snapshot {
        Snapshot {
            ram_total: 64 << 30,
            swap_used: 14 << 30,
            swap_total: 15 << 30,
            mem: Breakdown { app: 16 << 30, wired: 5 << 30, compressed: 27 << 30, free: 16 << 30, pressure: 50.0 },
            top_procs: (0..TOP).map(|i| ProcUsage { name: format!("App {i}"), bytes: (8 - i as u64) << 30, bundle: None }).collect(),
            ..Snapshot::default()
        }
    }

    #[test]
    fn test_hover_highlight_is_square_and_not_blank() {
        let h = hover_highlight();
        assert_eq!(h.width, h.height);
        assert!(h.rgba.chunks(4).any(|p| p[3] != 0));
    }

    #[test]
    fn test_render_buffer_matches_the_panel_size() {
        let p = render(&snap());
        assert_eq!((p.image.width, p.image.height), ((WIDTH * 2.0) as usize, (height() * 2.0) as usize));
        assert_eq!(p.image.rgba.len(), p.image.width * p.image.height * 4);
    }

    #[test]
    fn test_render_gives_one_slot_per_process_plus_the_shortcuts() {
        assert_eq!(render(&snap()).slots.len(), TOP + SHORTCUTS.len());
    }

    #[test]
    fn test_render_only_shortcut_slots_are_clickable() {
        let slots = render(&snap()).slots;
        assert_eq!(slots.iter().filter(|s| s.opens.is_some()).count(), SHORTCUTS.len());
    }

    #[test]
    fn test_render_fewer_processes_than_rows_does_not_panic() {
        let mut s = snap();
        s.top_procs.truncate(2);
        assert_eq!(render(&s).slots.len(), 2 + SHORTCUTS.len());
    }

    #[test]
    fn test_render_empty_snapshot_does_not_panic() {
        assert!(render(&Snapshot::default()).image.width > 0);
    }

    #[test]
    fn test_render_slots_stay_inside_the_panel() {
        for s in render(&snap()).slots {
            assert!(s.x >= 0.0 && s.x + s.size <= WIDTH && s.y >= 0.0 && s.y + s.size <= height());
        }
    }
}
