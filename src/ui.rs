//! One merged menu-bar item. Its image shows CPU, RAM and SSD side by side (usage on top and
//! temperature below where there are two values). A left click opens the memory panel; a right
//! click opens the menu with the "Show CPU / RAM / SSD" switches. One timer samples and redraws.

use std::time::{Duration, Instant};

use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use objc2::MainThreadMarker;
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::autostart;
use crate::cells::visible_cells;
use crate::metrics::{Sampler, Snapshot};
use crate::popover::panel::Panel;
use crate::popover::render as popover;
use crate::render::{render, Image};
use crate::settings::{self, Kind, Visible};

const TICK: Duration = Duration::from_secs(2);

fn to_icon(img: Image) -> Option<Icon> {
    Icon::from_rgba(img.rgba, img.width as u32, img.height as u32).ok()
}

/// The right-click menu: the switches and the login item.
struct Dropdown {
    switches: Vec<(Kind, CheckMenuItem)>,
    login: CheckMenuItem,
}

fn build_menu(visible: Visible) -> Option<(Menu, Dropdown)> {
    let menu = Menu::new();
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
    Some((menu, Dropdown { switches, login }))
}

struct Bar {
    tray: TrayIcon,
    dropdown: Dropdown,
    panel: Panel,
    last: Snapshot,
}

impl Bar {
    fn create(visible: Visible, first: Snapshot) -> Option<Self> {
        let (menu, dropdown) = build_menu(visible)?;
        let icon = to_icon(render(&visible_cells(&first, visible)))?;
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_icon_templated(icon)
            .with_tooltip("Mac Monitor")
            .build()
            .ok()?;
        let panel = Panel::new(MainThreadMarker::new()?, popover::height())?;
        let mut bar = Self { tray, dropdown, panel, last: first };
        bar.refresh(visible);
        if std::env::args().any(|a| a == "--show-popover") {
            bar.toggle_panel(); // to look at the panel without clicking (also used for screenshots)
        }
        Some(bar)
    }

    /// Left click on the menu-bar item: opens the memory panel, or closes it when it is open.
    fn toggle_panel(&mut self) {
        if self.panel.is_visible() {
            self.panel.hide();
        } else {
            self.panel.update(&popover::render(&self.last));
            self.panel.show_below_cursor();
        }
    }

    /// Redraws the image and the panel from the latest snapshot.
    fn refresh(&mut self, visible: Visible) {
        if let Some(icon) = to_icon(render(&visible_cells(&self.last, visible))) {
            let _ = self.tray.set_icon_templated(Some(icon));
        }
        if self.panel.is_visible() {
            self.panel.update(&popover::render(&self.last));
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
                if let Some(b) = &mut bar {
                    b.refresh(prefs.visible); // re-reads the real state, so a failure shows as unchanged
                }
            } else if let Some(kind) = Kind::from_toggle_id(&ev.id.0) {
                prefs.visible = prefs.visible.toggled(kind);
                settings::save(prefs);
                if let Some(b) = &mut bar {
                    b.refresh(prefs.visible);
                }
            }
        }
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                if let Some(b) = &mut bar {
                    b.toggle_panel();
                }
            }
        }
    });
}
