//! Text shown in the menu bar and the dropdown menus. Pure functions so they can be tested.

use crate::temps::Temps;

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

pub fn percent(used: u64, total: u64) -> f32 {
    if total == 0 { 0.0 } else { (used as f64 / total as f64 * 100.0) as f32 }
}

pub fn gib(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / GIB)
}

pub fn degrees(t: Option<f32>) -> String {
    t.map_or_else(|| "n/a".into(), |v| format!("{v:.0}°C"))
}

pub fn temps_line(t: &Temps) -> String {
    format!("Temperature: CPU {} · GPU {} · SSD {}", degrees(t.cpu), degrees(t.gpu), degrees(t.ssd))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_percent_zero_total_returns_zero() {
        assert_eq!(percent(5, 0), 0.0);
    }

    #[test]
    fn test_percent_half_used_returns_fifty() {
        assert_eq!(percent(50, 100), 50.0);
    }

    #[test]
    fn test_gib_formats_one_decimal() {
        assert_eq!(gib(3 * 1024 * 1024 * 1024 / 2), "1.5 GB");
    }

    #[test]
    fn test_degrees_missing_reading_shows_na() {
        assert_eq!(degrees(None), "n/a");
    }
}
