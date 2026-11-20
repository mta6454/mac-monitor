//! Picks CPU, GPU and SSD temperatures out of the raw sensor list.
//!
//! On Apple Silicon `sysinfo` reads the IOHID thermal sensors (no sudo). Their labels are
//! Apple-internal, e.g. `PMU tdie1` (CPU die), `GPU MTR Temp Sensor1`, `NAND CH0 temp` (SSD).
//! `PMU tdev*` sensors report bogus negative values on some Macs, so readings are range-checked.

/// A reading outside this range is a broken sensor, not a temperature.
const VALID_RANGE: std::ops::RangeInclusive<f32> = 1.0..=125.0;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Temps {
    pub cpu: Option<f32>,
    pub gpu: Option<f32>,
    pub ssd: Option<f32>,
}

fn hottest<'a>(readings: &'a [(String, f32)], matches: impl Fn(&str) -> bool + 'a) -> Option<f32> {
    readings
        .iter()
        .filter(|(label, v)| matches(label) && VALID_RANGE.contains(v))
        .map(|(_, v)| *v)
        .reduce(f32::max)
}

pub fn pick(readings: &[(String, f32)]) -> Temps {
    Temps {
        // CPU die sensors; fall back to the performance/efficiency core cluster sensors.
        cpu: hottest(readings, |l| l.contains("tdie")).or_else(|| hottest(readings, |l| l.contains("ACC MTR"))),
        gpu: hottest(readings, |l| l.starts_with("GPU MTR")),
        ssd: hottest(readings, |l| l.starts_with("NAND")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(items: &[(&str, f32)]) -> Vec<(String, f32)> {
        items.iter().map(|(l, v)| (l.to_string(), *v)).collect()
    }

    #[test]
    fn test_pick_several_cpu_sensors_returns_hottest_die() {
        let t = pick(&r(&[("PMU tdie1", 60.0), ("PMU2 tdie2", 66.5), ("NAND CH0 temp", 49.0)]));
        assert_eq!(t.cpu, Some(66.5));
        assert_eq!(t.ssd, Some(49.0));
    }

    #[test]
    fn test_pick_negative_reading_is_ignored() {
        let t = pick(&r(&[("PMU tdie1", -21.7), ("PMU tdie2", 55.0)]));
        assert_eq!(t.cpu, Some(55.0));
    }

    #[test]
    fn test_pick_no_die_sensor_falls_back_to_core_cluster() {
        let t = pick(&r(&[("pACC MTR Temp Sensor2", 66.3), ("eACC MTR Temp Sensor0", 61.0)]));
        assert_eq!(t.cpu, Some(66.3));
    }

    #[test]
    fn test_pick_no_sensors_returns_none() {
        assert_eq!(pick(&[]), Temps::default());
    }
}
