//! The glass window of the popover: an `NSPanel` over a vibrancy view, showing the bitmap from
//! `render` with real app icons laid on top. Clicks are caught with event monitors, so no custom
//! Objective-C class is needed: a click outside closes the panel, a click on a shortcut opens it.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::ptr::{self, NonNull};
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, MainThreadMarker};
use objc2_app_kit::{
    NSBackingStoreType, NSBitmapImageRep, NSColor, NSDeviceRGBColorSpace, NSEvent, NSEventMask, NSImage, NSImageScaling, NSImageView,
    NSPanel, NSScreen, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindowCollectionBehavior,
    NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, NSURL};

use super::render::{hover_highlight, Popover, Slot, HOVER_BOX, WIDTH};
use crate::render::Image;

const POP_UP_LEVEL: isize = 101; // NSPopUpMenuWindowLevel
const CORNER_RADIUS: f64 = 14.0;
const SCREEN_EDGE: f64 = 6.0;
const BELOW_MENU_BAR: f64 = 2.0;
/// Any executable stands in for the icon of a process that is not an app.
/// How much a hovered shortcut icon grows on each side, in points.
const HOVER_GROW: f64 = 3.0;
const GENERIC_ICON_OF: &str = "/usr/bin/true";

pub struct Panel {
    mtm: MainThreadMarker,
    window: Retained<NSPanel>,
    backdrop: Retained<NSImageView>,
    icons: Rc<RefCell<Vec<Retained<NSImageView>>>>,
    shown: Vec<Option<PathBuf>>,
    hover: Rc<Hover>,
    host: Retained<NSVisualEffectView>,
    slots: Rc<RefCell<Vec<Slot>>>,
    height: f64,
    _monitors: Vec<Retained<AnyObject>>,
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

/// An `NSImage` of `img` (premultiplied RGBA at 2x) that AppKit draws at `w` x `h` points.
fn to_image(mtm: MainThreadMarker, img: &Image, w: f64, h: f64) -> Option<Retained<NSImage>> {
    // SAFETY: plain AppKit constructors; the rep allocates its own buffer, which is filled below
    // with exactly `bytes_per_row * height` bytes.
    unsafe {
        let rep = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            mtm.alloc::<NSBitmapImageRep>(),
            ptr::null_mut(),
            img.width as isize,
            img.height as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            (img.width * 4) as isize,
            32,
        )?;
        let dst = NonNull::new(rep.bitmapData())?;
        if rep.bytesPerRow() as usize != img.width * 4 {
            return None;
        }
        ptr::copy_nonoverlapping(img.rgba.as_ptr(), dst.as_ptr(), img.rgba.len());
        let image = NSImage::initWithSize(mtm.alloc::<NSImage>(), NSSize::new(w, h));
        image.addRepresentation(&rep);
        Some(image)
    }
}

fn icon_of(path: Option<&PathBuf>) -> Retained<NSImage> {
    let p = path.map_or(GENERIC_ICON_OF.to_string(), |p| p.to_string_lossy().into_owned());
    NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(&p))
}

/// Hover state shared with the mouse monitor.
struct Hover {
    highlight: Retained<NSImageView>,
    index: Cell<Option<usize>>,
}

/// Index of the clickable slot under `at` (window coordinates, origin bottom-left).
fn slot_at(slots: &[Slot], height: f64, at: NSPoint) -> Option<usize> {
    slots.iter().position(|s| {
        let (bottom, top) = (height - s.y - s.size, height - s.y);
        s.opens.is_some() && at.x >= s.x && at.x <= s.x + s.size && at.y >= bottom && at.y <= top
    })
}

/// Puts every icon at its normal frame, then grows the hovered one and shows the highlight behind it.
fn apply_hover(hover: &Hover, icons: &[Retained<NSImageView>], slots: &[Slot], height: f64) {
    for (view, slot) in icons.iter().zip(slots) {
        view.setFrame(rect(slot.x, height - slot.y - slot.size, slot.size, slot.size));
    }
    match hover.index.get().and_then(|i| slots.get(i).zip(icons.get(i))) {
        Some((slot, view)) => {
            let (cx, cy) = (slot.x + slot.size / 2.0, height - slot.y - slot.size / 2.0);
            let g = HOVER_GROW;
            view.setFrame(rect(slot.x - g, height - slot.y - slot.size - g, slot.size + 2.0 * g, slot.size + 2.0 * g));
            hover.highlight.setFrame(rect(cx - HOVER_BOX / 2.0, cy - HOVER_BOX / 2.0, HOVER_BOX, HOVER_BOX));
            hover.highlight.setHidden(false);
        }
        None => hover.highlight.setHidden(true),
    }
}

impl Panel {
    pub fn new(mtm: MainThreadMarker, height: f64) -> Option<Self> {
        let frame = rect(0.0, 0.0, WIDTH, height);
        // SAFETY: standard NSPanel/NSVisualEffectView setup on the main thread.
        let (window, host, backdrop) = unsafe {
            let window = NSPanel::initWithContentRect_styleMask_backing_defer(
                mtm.alloc(),
                frame,
                NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                NSBackingStoreType::Buffered,
                false,
            );
            window.setReleasedWhenClosed(false);
            window.setLevel(POP_UP_LEVEL);
            window.setOpaque(false);
            window.setBackgroundColor(Some(&NSColor::clearColor()));
            window.setHasShadow(true);
            window.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::FullScreenAuxiliary,
            );

            let host = NSVisualEffectView::initWithFrame(mtm.alloc(), frame);
            host.setMaterial(NSVisualEffectMaterial::HUDWindow);
            host.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            host.setState(NSVisualEffectState::Active);
            host.setWantsLayer(true);
            let layer: *mut AnyObject = msg_send![&*host, layer];
            if !layer.is_null() {
                let _: () = msg_send![layer, setCornerRadius: CORNER_RADIUS];
                let _: () = msg_send![layer, setMasksToBounds: true];
            }
            window.setContentView(Some(&host));

            let backdrop = NSImageView::initWithFrame(mtm.alloc(), frame);
            backdrop.setImageScaling(NSImageScaling::ScaleAxesIndependently);
            host.addSubview(&backdrop);
            (window, host, backdrop)
        };

        // The highlight is added before the icon views, so it sits under them.
        let highlight = {
            let v = NSImageView::initWithFrame(mtm.alloc(), rect(0.0, 0.0, HOVER_BOX, HOVER_BOX));
            v.setImage(to_image(mtm, &hover_highlight(), HOVER_BOX, HOVER_BOX).as_deref());
            v.setHidden(true);
            host.addSubview(&v);
            v
        };
        let hover = Rc::new(Hover { highlight, index: Cell::new(None) });
        let slots = Rc::new(RefCell::new(Vec::new()));
        let icons = Rc::new(RefCell::new(Vec::new()));
        window.setAcceptsMouseMovedEvents(true);
        let monitors = install_monitors(&window, &slots, &icons, &hover, height);
        Some(Self { mtm, window, backdrop, icons, shown: Vec::new(), hover, host, slots, height, _monitors: monitors })
    }

    pub fn is_visible(&self) -> bool {
        self.window.isVisible()
    }

    pub fn hide(&self) {
        self.hover.index.set(None);
        self.window.orderOut(None);
    }

    /// Opens the panel under the menu-bar item that was just clicked.
    pub fn show_below_cursor(&self) {
        let mouse = NSEvent::mouseLocation();
        let screens = NSScreen::screens(self.mtm);
        let screen = screens.iter().find(|s| {
            let f = s.frame();
            mouse.x >= f.origin.x && mouse.x <= f.origin.x + f.size.width && mouse.y >= f.origin.y && mouse.y <= f.origin.y + f.size.height
        });
        let Some(screen) = screen.or_else(|| NSScreen::mainScreen(self.mtm)) else { return };
        let area = screen.visibleFrame();
        let (min_x, max_x) = (area.origin.x + SCREEN_EDGE, area.origin.x + area.size.width - WIDTH - SCREEN_EDGE);
        let x = (mouse.x - WIDTH / 2.0).clamp(min_x, max_x.max(min_x));
        let y = area.origin.y + area.size.height - self.height - BELOW_MENU_BAR;
        self.window.setFrameOrigin(NSPoint::new(x, y));
        self.window.orderFrontRegardless();
    }

    /// Swaps in a freshly drawn bitmap and re-places the app icons.
    pub fn update(&mut self, pop: &Popover) {
        if let Some(image) = to_image(self.mtm, &pop.image, WIDTH, pop.height) {
            self.backdrop.setImage(Some(&image));
        }
        let mut icons = self.icons.borrow_mut();
        while icons.len() < pop.slots.len() {
            let view = NSImageView::initWithFrame(self.mtm.alloc(), rect(0.0, 0.0, 1.0, 1.0));
            self.host.addSubview(&view);
            icons.push(view);
            self.shown.push(None);
        }
        for (i, view) in icons.iter().enumerate() {
            let Some(slot) = pop.slots.get(i) else {
                view.setHidden(true);
                continue;
            };
            view.setHidden(false);
            if self.shown[i].as_ref() != slot.icon_of.as_ref() || view.image().is_none() {
                view.setImage(Some(&icon_of(slot.icon_of.as_ref())));
                self.shown[i] = slot.icon_of.clone();
            }
        }
        *self.slots.borrow_mut() = pop.slots.clone();
        apply_hover(&self.hover, &icons, &pop.slots, pop.height);
    }
}

/// A click outside the panel closes it; a click on a shortcut opens that app and closes it.
fn install_monitors(
    window: &Retained<NSPanel>,
    slots: &Rc<RefCell<Vec<Slot>>>,
    icons: &Rc<RefCell<Vec<Retained<NSImageView>>>>,
    hover: &Rc<Hover>,
    height: f64,
) -> Vec<Retained<AnyObject>> {
    let mask = NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;
    let mut monitors = Vec::new();

    let w = window.clone();
    let outside = RcBlock::new(move |_: NonNull<NSEvent>| {
        if w.isVisible() {
            w.orderOut(None);
        }
    });
    if let Some(m) = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &outside) {
        monitors.push(m);
    }

    let (w, click_slots) = (window.clone(), Rc::clone(slots));
    let inside = RcBlock::new(move |e: NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit hands the monitor a live event for the duration of the call.
        let ev = unsafe { e.as_ref() };
        if w.isVisible() && ev.windowNumber() == w.windowNumber() {
            let at = ev.locationInWindow();
            let hit = {
                let slots = click_slots.borrow();
                slot_at(&slots, height, at).and_then(|i| slots[i].opens.clone())
            };
            if let Some(path) = hit {
                let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
                NSWorkspace::sharedWorkspace().openURL(&url);
                w.orderOut(None);
            }
        }
        e.as_ptr()
    });
    // SAFETY: the block returns the event it was given (or nothing), as the API requires.
    if let Some(m) = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &inside) } {
        monitors.push(m);
    }

    // Hover: follows the real cursor position, so it works whichever app is active.
    let (w, slots, icons, hover) = (window.clone(), Rc::clone(slots), Rc::clone(icons), Rc::clone(hover));
    let moved = Rc::new(move || {
        if !w.isVisible() {
            return;
        }
        let (mouse, origin) = (NSEvent::mouseLocation(), w.frame().origin);
        let now = slot_at(&slots.borrow(), height, NSPoint::new(mouse.x - origin.x, mouse.y - origin.y));
        if now != hover.index.get() {
            hover.index.set(now);
            apply_hover(&hover, &icons.borrow(), &slots.borrow(), height);
        }
    });
    let move_mask = NSEventMask::MouseMoved;
    let on_global = Rc::clone(&moved);
    let global_move = RcBlock::new(move |_: NonNull<NSEvent>| on_global());
    if let Some(m) = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(move_mask, &global_move) {
        monitors.push(m);
    }
    let local_move = RcBlock::new(move |e: NonNull<NSEvent>| -> *mut NSEvent {
        moved();
        e.as_ptr()
    });
    // SAFETY: the block returns the event it was given, as the API requires.
    if let Some(m) = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(move_mask, &local_move) } {
        monitors.push(m);
    }
    monitors
}
