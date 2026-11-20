//! What each menu-bar cell says: a label on the left and its values on the right. A cell with two
//! values (usage and temperature) stacks them, usage on top; a cell with one value (RAM) shows one.

use crate::format::percent;
use crate::metrics::Snapshot;
use crate::settings::{Kind, Visible};

#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub label: String,
    pub usage: String,
    pub temp: Option<String>,
}

fn cell(kind: Kind, s: &Snapshot) -> Cell {
    let (pct, temp) = match kind {
        Kind::Cpu => (s.cpu_percent, s.temps.cpu),
        Kind::Ram => (percent(s.ram_used, s.ram_total), None),
        Kind::Ssd => (percent(s.disk_used, s.disk_total), s.temps.ssd),
    };
    Cell { label: kind.name().into(), usage: format!("{pct:.0}%"), temp: temp.map(|v| format!("{v:.0}°C")) }
}

/// The cells to draw, left to right, for the items the user has switched on.
pub fn visible_cells(s: &Snapshot, v: Visible) -> Vec<Cell> {
    Kind::ALL.into_iter().filter(|k| v.is_shown(*k)).map(|k| cell(k, s)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temps::Temps;

    fn snap() -> Snapshot {
        Snapshot {
            cpu_percent: 45.4,
            ram_used: 50,
            ram_total: 100,
            disk_used: 90,
            disk_total: 100,
            temps: Temps { cpu: Some(66.6), gpu: None, ssd: Some(50.0) },
            ..Snapshot::default()
        }
    }

    fn cell_of(label: &str, usage: &str, temp: Option<&str>) -> Cell {
        Cell { label: label.into(), usage: usage.into(), temp: temp.map(Into::into) }
    }

    #[test]
    fn test_visible_cells_cpu_with_temperature_has_two_values() {
        assert_eq!(visible_cells(&snap(), Visible::default())[0], cell_of("CPU", "45%", Some("67°C")));
    }

    #[test]
    fn test_visible_cells_ram_has_a_single_value() {
        assert_eq!(visible_cells(&snap(), Visible::default())[1], cell_of("RAM", "50%", None));
    }

    #[test]
    fn test_visible_cells_missing_temperature_falls_back_to_one_value() {
        let mut s = snap();
        s.temps.ssd = None;
        assert_eq!(visible_cells(&s, Visible::default())[2], cell_of("SSD", "90%", None));
    }

    #[test]
    fn test_visible_cells_hidden_item_is_left_out() {
        let cells = visible_cells(&snap(), Visible::default().toggled(Kind::Ram));
        assert_eq!(cells.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), ["CPU", "SSD"]);
    }
}
