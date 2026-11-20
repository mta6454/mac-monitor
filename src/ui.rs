//! One merged menu-bar item. Its image shows CPU, RAM and SSD side by side (usage on top and
//! temperature below where there are two values). The dropdown holds the details and the
//! "Show CPU / RAM / SSD" switches. One timer samples and redraws.

use std::time::{Duration, Instant};

use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::autostart;
use crate::cells::visible_cells;
use crate::format::{degrees, gib, percent, temps_line};
use crate::metrics::{Sampler, Snapshot};
use crate::render::{render, Image};
use crate::settings::{self, Kind, Visible};

const TICK: Duration = Duration::from_secs(2);

fn to_icon(img: Image) -> Option<Icon> {
    Icon::from_rgba(img.rgba, img.width as u32, img.height as u32).ok()
}

/// The dropdown: header + detail lines for each of the three sections, then the switches.
struct Dropdown {
    lines: Vec<MenuItem>,
    switches: Vec<(Kind, CheckMenuItem)>,
    login: CheckMenuItem,
}

fn build_menu(visible: Visible) -> Option<(Menu, Dropdown)> {
    let menu = Menu::new();
    let mut lines = Vec::new();
    for kind in Kind::ALL {
        menu.append(&MenuItem::new(kind.name(), false, None)).ok()?;
        for _ in 0..3 {
            let l = MenuItem::new("…", false, None);
            menu.append(&l).ok()?;
            lines.push(l);
        }
        menu.append(&PredefinedMenuItem::separator()).ok()?;
    }
    let mut switches = Vec::new();
    for k in Kind::ALL {
        let sw = CheckMenuItem::with_id(k.toggle_id(), format!("Show {}", k.name()), true, visible.is_shown(k), None);
        menu.append(&sw).ok()?;
        switches.push((k, sw));
    }
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    let login = CheckMenuItem::with_id("autostart", "Start at login", true, autostart::is_enabled(), None);
    menu.append(&login).ok()?;
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    menu.append(&MenuItem::with_id("quit", "Quit Mac Monitor", true, None)).ok()?;
    Some((menu, Dropdown { lines, switches, login }))
}

fn detail_text(s: &Snapshot) -> Vec<String> {
    let ram_pct = percent(s.ram_used, s.ram_total);
    let disk_pct = percent(s.disk_used, s.disk_total);
    vec![
        format!("Usage: {:.1}% across {} cores", s.cpu_percent, s.cpu_cores),
        format!("Load average: {:.2} · {:.2} · {:.2}", s.load_avg[0], s.load_avg[1], s.load_avg[2]),
        format!("Temperature: CPU {} · GPU {}", degrees(s.temps.cpu), degrees(s.temps.gpu)),
        format!("Used: {} of {} ({ram_pct:.0}%)", gib(s.ram_used), gib(s.ram_total)),
        format!("Swap: {} of {}", gib(s.swap_used), gib(s.swap_total)),
        String::from("Memory has no temperature sensor"),
        format!("Used: {} of {} ({disk_pct:.0}%)", gib(s.disk_used), gib(s.disk_total)),
        format!("Free: {}", gib(s.disk_total.saturating_sub(s.disk_used))),
        temps_line(&s.temps),
    ]
}

struct Bar {
    tray: TrayIcon,
    dropdown: Dropdown,
    last: Snapshot,
}

impl Bar {
    fn create(visible: Visible, first: Snapshot) -> Option<Self> {
        let (menu, dropdown) = build_menu(visible)?;
        let icon = to_icon(render(&visible_cells(&first, visible)))?;
        let tray = TrayIconBuilder::new().with_menu(Box::new(menu)).with_icon_templated(icon).with_tooltip("Mac Monitor").build().ok()?;
        let bar = Self { tray, dropdown, last: first };
        bar.refresh(visible);
        Some(bar)
    }

    /// Redraws the image and the dropdown text from the latest snapshot.
    fn refresh(&self, visible: Visible) {
        if let Some(icon) = to_icon(render(&visible_cells(&self.last, visible))) {
            let _ = self.tray.set_icon_templated(Some(icon));
        }
        for (item, text) in self.dropdown.lines.iter().zip(detail_text(&self.last)) {
            item.set_text(text);
        }
        for (k, sw) in &self.dropdown.switches {
            sw.set_checked(visible.is_shown(*k)); // also undoes the native tick when a toggle was refused
        }
        self.dropdown.login.set_checked(autostart::is_enabled());
    }
}

/// First run turns "start at login" on (the app is meant to stay in the menu bar across reboots).
/// Later runs keep the user's choice; when it is on, the login item is rewritten so it follows
/// the app if it was moved.
fn startup_choice(saved: Option<bool>) -> bool {
    let want = saved.unwrap_or(true);
    let result = if want { autostart::enable() } else { Ok(()) };
    if let Err(e) = result {
        eprintln!("Mac Monitor cannot set up the login item: {e}");
    }
    want
}

pub fn run() {
    let mut event_loop = EventLoopBuilder::new().build();
    event_loop.set_activation_policy(ActivationPolicy::Accessory); // menu bar only, no Dock icon

    let mut sampler = match Sampler::new() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Mac Monitor cannot read system information: {e}");
            std::process::exit(1);
        }
    };
    let mut prefs = settings::load();
    prefs.autostart = Some(startup_choice(prefs.autostart));
    settings::save(prefs);
    let mut bar: Option<Bar> = None;

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + TICK);
        match event {
            // The tray item must be created once the loop is running (required on macOS).
            Event::NewEvents(StartCause::Init) => match Bar::create(prefs.visible, sampler.sample()) {
                Some(b) => bar = Some(b),
                None => *flow = ControlFlow::Exit,
            },
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                if let Some(b) = &mut bar {
                    b.last = sampler.sample();
                    b.refresh(prefs.visible);
                }
            }
            _ => {}
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id.0 == "quit" {
                *flow = ControlFlow::Exit;
            } else if ev.id.0 == "autostart" {
                let want = !autostart::is_enabled();
                let done = if want { autostart::enable() } else { autostart::disable() };
                if done.is_ok() {
                    prefs.autostart = Some(want);
                    settings::save(prefs);
                } else if let Err(e) = done {
                    eprintln!("Mac Monitor cannot change the login item: {e}");
                }
                if let Some(b) = &bar {
                    b.refresh(prefs.visible); // re-reads the real state, so a failure shows as unchanged
                }
            } else if let Some(kind) = Kind::from_toggle_id(&ev.id.0) {
                prefs.visible = prefs.visible.toggled(kind);
                settings::save(prefs);
                if let Some(b) = &bar {
                    b.refresh(prefs.visible);
                }
            }
        }
    });
}
