//! Start at login through a per-user LaunchAgent: a plist in `~/Library/LaunchAgents` that
//! launchd runs at every login. The app only writes or deletes the file; it never loads or
//! unloads the job itself, because unloading a job from inside the process it started would
//! kill it. Deleting the file is enough: without `KeepAlive`, launchd just stops launching it.

use std::path::{Path, PathBuf};

pub const LABEL: &str = "io.github.mta6454.mac-monitor.login";

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn plist_text(exe: &Path) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n<dict>\n\
\t<key>Label</key>\n\t<string>{LABEL}</string>\n\
\t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>{}</string>\n\t</array>\n\
\t<key>RunAtLoad</key>\n\t<true/>\n\
\t<key>LimitLoadToSessionType</key>\n\t<string>Aqua</string>\n\
\t<key>ProcessType</key>\n\t<string>Interactive</string>\n\
</dict>\n</plist>\n",
        xml_escape(&exe.to_string_lossy())
    )
}

fn agents_dir() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/LaunchAgents"))
}

fn plist_in(dir: &Path) -> PathBuf {
    dir.join(format!("{LABEL}.plist"))
}

fn enable_in(dir: &Path, exe: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(plist_in(dir), plist_text(exe))
}

fn disable_in(dir: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(plist_in(dir)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn no_home() -> std::io::Error {
    std::io::Error::other("no home folder")
}

/// Whether the login item is installed (the menu check mark).
pub fn is_enabled() -> bool {
    agents_dir().is_some_and(|d| plist_in(&d).exists())
}

/// Installs (or rewrites, pointing at the current location of the app) the login item.
pub fn enable() -> std::io::Result<()> {
    let exe = std::env::current_exe().and_then(|p| p.canonicalize())?;
    enable_in(&agents_dir().ok_or_else(no_home)?, &exe)
}

pub fn disable() -> std::io::Result<()> {
    disable_in(&agents_dir().ok_or_else(no_home)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mac-monitor-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn test_plist_text_runs_the_app_at_login() {
        let t = plist_text(Path::new("/Applications/MacMonitor.app/Contents/MacOS/MacMonitor"));
        assert!(t.contains(LABEL));
        assert!(t.contains("<key>RunAtLoad</key>\n\t<true/>"));
        assert!(t.contains("/Applications/MacMonitor.app/Contents/MacOS/MacMonitor"));
        assert!(!t.contains("KeepAlive"), "KeepAlive would make Quit pointless");
    }

    #[test]
    fn test_plist_text_escapes_xml_in_the_path() {
        let t = plist_text(Path::new("/Users/a&b/<x>/MacMonitor"));
        assert!(t.contains("/Users/a&amp;b/&lt;x&gt;/MacMonitor"));
    }

    #[test]
    fn test_enable_in_writes_the_plist_and_disable_in_removes_it() {
        let dir = scratch("roundtrip");
        enable_in(&dir, Path::new("/tmp/MacMonitor")).unwrap();
        assert!(plist_in(&dir).exists());
        disable_in(&dir).unwrap();
        assert!(!plist_in(&dir).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_disable_in_when_nothing_is_installed_is_ok() {
        let dir = scratch("empty");
        assert!(disable_in(&dir).is_ok());
    }

    #[test]
    fn test_enable_in_twice_rewrites_with_the_new_path() {
        let dir = scratch("rewrite");
        enable_in(&dir, Path::new("/old/MacMonitor")).unwrap();
        enable_in(&dir, Path::new("/new/MacMonitor")).unwrap();
        let t = std::fs::read_to_string(plist_in(&dir)).unwrap();
        assert!(t.contains("/new/MacMonitor") && !t.contains("/old/MacMonitor"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
