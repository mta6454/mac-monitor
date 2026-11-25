//! Text shown in the menu bar and the dropdown menus. Pure functions so they can be tested.

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

pub fn percent(used: u64, total: u64) -> f32 {
    if total == 0 { 0.0 } else { (used as f64 / total as f64 * 100.0) as f32 }
}

pub fn gib(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / GIB)
}

/// Bytes with the unit a person would pick: "0 KB", "512 KB", "1.5 MB".
pub fn kb_or_mb(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let kb = bytes as f64 / KB;
    if kb < KB { format!("{kb:.0} KB") } else { format!("{:.1} MB", kb / KB) }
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
    fn test_kb_or_mb_switches_unit_at_one_megabyte() {
        assert_eq!((kb_or_mb(0), kb_or_mb(512 * 1024), kb_or_mb(3 * 1024 * 1024 / 2)), ("0 KB".into(), "512 KB".into(), "1.5 MB".into()));
    }
}
