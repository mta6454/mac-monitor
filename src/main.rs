//! Mac Monitor: CPU, RAM and SSD usage and temperature in the macOS menu bar.

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Mac Monitor only works on macOS.");
    std::process::exit(1);
}

#[cfg(target_os = "macos")]
mod autostart;
#[cfg(target_os = "macos")]
mod cells;
#[cfg(target_os = "macos")]
mod format;
#[cfg(target_os = "macos")]
mod memory;
#[cfg(target_os = "macos")]
mod metrics;
#[cfg(target_os = "macos")]
mod popover;
#[cfg(target_os = "macos")]
mod processes;
#[cfg(target_os = "macos")]
mod render;
#[cfg(target_os = "macos")]
mod settings;
#[cfg(target_os = "macos")]
mod temps;
#[cfg(target_os = "macos")]
mod text;
#[cfg(target_os = "macos")]
mod ui;

#[cfg(target_os = "macos")]
fn main() {
    if std::env::args().any(|a| a == "--help" || a == "-h") {
        println!("Mac Monitor\n\nUsage: mac-monitor [--once | --preview <file> | --preview-popover <file>]\n  (no option)  run in the menu bar with CPU, RAM and SSD items; quit from any item's menu\n  --show-popover  open the memory panel at start\n  --once       print one reading and exit\n  --preview F  write the menu-bar image as raw RGBA to F and exit\n  --preview-popover F  same for the click-open memory panel");
        return;
    }
    if let Some(i) = std::env::args().position(|a| a == "--preview") {
        match std::env::args().nth(i + 1) {
            Some(path) => preview(&path),
            None => eprintln!("--preview needs an output path"),
        }
        return;
    }
    if let Some(i) = std::env::args().position(|a| a == "--preview-popover") {
        match std::env::args().nth(i + 1) {
            Some(path) => preview_popover(&path),
            None => eprintln!("--preview-popover needs an output path"),
        }
        return;
    }
    if std::env::args().any(|a| a == "--once") {
        print_once();
        return;
    }
    ui::run();
}

/// Writes the menu-bar image of one reading as raw RGBA (`<w> <h>` header line first), to check
/// the drawing without looking at the menu bar.
#[cfg(target_os = "macos")]
fn preview(path: &str) {
    let Ok(mut sampler) = metrics::Sampler::new() else { return };
    std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
    let cells = cells::visible_cells(&sampler.sample(), settings::load().visible);
    let img = render::render(&cells);
    let mut out = format!("{} {}\n", img.width, img.height).into_bytes();
    out.extend(img.rgba);
    if let Err(e) = std::fs::write(path, out) {
        eprintln!("cannot write {path}: {e}");
    }
}

/// Writes the popover image of one reading as raw RGBA (`<w> <h>` header line first).
#[cfg(target_os = "macos")]
fn preview_popover(path: &str) {
    let Ok(mut sampler) = metrics::Sampler::new() else { return };
    std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
    let pop = popover::render::render(&sampler.sample());
    let mut out = format!("{} {}\n", pop.image.width, pop.image.height).into_bytes();
    out.extend(pop.image.rgba);
    if let Err(e) = std::fs::write(path, out) {
        eprintln!("cannot write {path}: {e}");
    }
}

/// Prints one reading to the terminal (also a quick way to check the sensors work).
#[cfg(target_os = "macos")]
fn print_once() {
    let mut sampler = match metrics::Sampler::new() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Mac Monitor cannot read system information: {e}");
            std::process::exit(1);
        }
    };
    std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL); // CPU usage needs two samples
    println!("{:#?}", sampler.sample());
}
