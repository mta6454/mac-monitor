//! Which menu-bar items are shown, remembered between runs in a small text file.

use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Cpu,
    Ram,
    Ssd,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Cpu, Kind::Ram, Kind::Ssd];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Cpu => "CPU",
            Kind::Ram => "RAM",
            Kind::Ssd => "SSD",
        }
    }

    /// Menu-event id of this item's "show" switch.
    pub fn toggle_id(self) -> String {
        format!("toggle-{}", self.name().to_lowercase())
    }

    pub fn from_toggle_id(id: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.toggle_id() == id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Visible {
    cpu: bool,
    ram: bool,
    ssd: bool,
}

impl Default for Visible {
    fn default() -> Self {
        Self { cpu: true, ram: true, ssd: true }
    }
}

impl Visible {
    pub fn is_shown(&self, k: Kind) -> bool {
        match k {
            Kind::Cpu => self.cpu,
            Kind::Ram => self.ram,
            Kind::Ssd => self.ssd,
        }
    }

    fn with(self, k: Kind, on: bool) -> Self {
        let mut v = self;
        match k {
            Kind::Cpu => v.cpu = on,
            Kind::Ram => v.ram = on,
            Kind::Ssd => v.ssd = on,
        }
        v
    }

    fn shown_count(&self) -> usize {
        Kind::ALL.into_iter().filter(|k| self.is_shown(*k)).count()
    }

    /// Flips one item. Hiding the last visible item is refused: with no item left there would be
    /// no menu to bring them back, so the app could only be stopped from Activity Monitor.
    pub fn toggled(self, k: Kind) -> Self {
        let next = self.with(k, !self.is_shown(k));
        if next.shown_count() == 0 { self } else { next }
    }

    pub fn to_text(self) -> String {
        Kind::ALL.iter().map(|k| format!("{}={}\n", k.name().to_lowercase(), u8::from(self.is_shown(*k)))).collect()
    }

    /// Unknown or malformed lines are ignored; an empty result falls back to "all shown".
    pub fn from_text(text: &str) -> Self {
        let mut v = Self::default();
        for line in text.lines() {
            let Some((key, val)) = line.split_once('=') else { continue };
            if let Some(k) = Kind::ALL.into_iter().find(|k| k.name().eq_ignore_ascii_case(key.trim())) {
                v = v.with(k, val.trim() != "0");
            }
        }
        if v.shown_count() == 0 { Self::default() } else { v }
    }
}

/// Everything remembered between runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Prefs {
    pub visible: Visible,
    /// `None` until the user (or the first run) has decided about starting at login.
    pub autostart: Option<bool>,
}

impl Prefs {
    pub fn to_text(self) -> String {
        let mut t = self.visible.to_text();
        if let Some(on) = self.autostart {
            t.push_str(&format!("autostart={}\n", u8::from(on)));
        }
        t
    }

    pub fn from_text(text: &str) -> Self {
        let autostart = text
            .lines()
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case("autostart"))
            .map(|(_, v)| v.trim() != "0");
        Self { visible: Visible::from_text(text), autostart }
    }
}

fn path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support/mac-monitor/settings"))
}

pub fn load() -> Prefs {
    path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Prefs::from_text(&t)).unwrap_or_default()
}

/// Best effort: a failed save only means the choice is forgotten at the next launch.
pub fn save(prefs: Prefs) {
    let Some(p) = path() else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(p, prefs.to_text());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_toggled_visible_item_becomes_hidden() {
        let v = Visible::default().toggled(Kind::Ram);
        assert!(!v.is_shown(Kind::Ram));
        assert!(v.is_shown(Kind::Cpu) && v.is_shown(Kind::Ssd));
    }

    #[test]
    fn test_toggled_last_visible_item_is_refused() {
        let v = Visible::default().toggled(Kind::Cpu).toggled(Kind::Ram).toggled(Kind::Ssd);
        assert!(v.is_shown(Kind::Ssd));
        assert_eq!(v.shown_count(), 1);
    }

    #[test]
    fn test_toggled_hidden_item_becomes_visible_again() {
        let v = Visible::default().toggled(Kind::Cpu).toggled(Kind::Cpu);
        assert_eq!(v, Visible::default());
    }

    #[test]
    fn test_text_round_trip_keeps_choices() {
        let v = Visible::default().toggled(Kind::Ssd);
        assert_eq!(Visible::from_text(&v.to_text()), v);
    }

    #[test]
    fn test_from_text_garbage_falls_back_to_all_shown() {
        assert_eq!(Visible::from_text("nonsense\n=\ncpu"), Visible::default());
    }

    #[test]
    fn test_from_text_everything_hidden_falls_back_to_all_shown() {
        assert_eq!(Visible::from_text("cpu=0\nram=0\nssd=0\n"), Visible::default());
    }

    #[test]
    fn test_toggle_id_round_trip_finds_the_kind() {
        for k in Kind::ALL {
            assert_eq!(Kind::from_toggle_id(&k.toggle_id()), Some(k));
        }
        assert_eq!(Kind::from_toggle_id("quit"), None);
    }

    #[test]
    fn test_prefs_round_trip_keeps_visibility_and_autostart() {
        let p = Prefs { visible: Visible::default().toggled(Kind::Ram), autostart: Some(false) };
        assert_eq!(Prefs::from_text(&p.to_text()), p);
    }

    #[test]
    fn test_prefs_old_file_without_autostart_means_undecided() {
        assert_eq!(Prefs::from_text("cpu=1\nram=0\nssd=1\n").autostart, None);
    }

    #[test]
    fn test_prefs_autostart_on_is_read_back() {
        assert_eq!(Prefs::from_text("autostart=1\n").autostart, Some(true));
    }
}
