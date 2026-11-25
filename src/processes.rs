//! Top memory users, grouped by app the way Activity Monitor users expect (every helper of
//! "Microsoft Edge.app" counts towards "Microsoft Edge").

use std::path::{Path, PathBuf};

use sysinfo::System;

pub const TOP: usize = 5;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProcUsage {
    pub name: String,
    pub bytes: u64,
    /// The `.app` folder when the process lives in one (used to fetch its icon).
    pub bundle: Option<PathBuf>,
}

unsafe extern "C" {
    fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
}

/// `ri_phys_footprint` (the "Memory" column of Activity Monitor) is the 10th u64 of `rusage_info_v0`.
const FOOTPRINT_SLOT: usize = 9;

fn footprint(pid: u32) -> Option<u64> {
    let mut buf = [0u64; 32]; // rusage_info_v0 is 22 u64 wide
    // SAFETY: `buf` is larger than any rusage_info_v0 the kernel writes.
    let rc = unsafe { proc_pid_rusage(pid as i32, 0, buf.as_mut_ptr()) };
    (rc == 0).then_some(buf[FOOTPRINT_SLOT])
}

/// Outermost `Something.app` folder of an executable path, if any.
pub fn app_bundle(exe: &Path) -> Option<PathBuf> {
    let mut so_far = PathBuf::new();
    for part in exe.components() {
        so_far.push(part);
        if part.as_os_str().to_str().is_some_and(|s| s.ends_with(".app")) {
            return Some(so_far);
        }
    }
    None
}

/// Sums `(name, exe, bytes)` entries per app (or per process name) and keeps the `TOP` biggest.
pub fn top_groups(entries: impl IntoIterator<Item = (String, Option<PathBuf>, u64)>) -> Vec<ProcUsage> {
    let mut groups: Vec<ProcUsage> = Vec::new();
    for (name, exe, bytes) in entries {
        let bundle = exe.as_deref().and_then(app_bundle);
        let label = bundle
            .as_ref()
            .and_then(|b| b.file_stem())
            .map_or(name, |s| s.to_string_lossy().into_owned());
        match groups.iter_mut().find(|g| g.name == label) {
            Some(g) => g.bytes += bytes,
            None => groups.push(ProcUsage { name: label, bytes, bundle }),
        }
    }
    groups.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    groups.truncate(TOP);
    groups
}

/// Reads every process of `system` (already refreshed) and returns the top groups.
pub fn top_from(system: &System) -> Vec<ProcUsage> {
    top_groups(system.processes().values().map(|p| {
        let bytes = footprint(p.pid().as_u32()).unwrap_or_else(|| p.memory());
        (p.name().to_string_lossy().into_owned(), p.exe().map(Path::to_path_buf), bytes)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, exe: Option<&str>, bytes: u64) -> (String, Option<PathBuf>, u64) {
        (name.into(), exe.map(PathBuf::from), bytes)
    }

    #[test]
    fn test_app_bundle_nested_helper_resolves_to_outermost_app() {
        let exe = Path::new("/Applications/Microsoft Edge.app/Contents/Frameworks/X.app/Contents/MacOS/Helper");
        assert_eq!(app_bundle(exe), Some(PathBuf::from("/Applications/Microsoft Edge.app")));
    }

    #[test]
    fn test_app_bundle_plain_binary_has_none() {
        assert_eq!(app_bundle(Path::new("/usr/local/bin/bun")), None);
    }

    #[test]
    fn test_top_groups_helpers_of_one_app_are_summed() {
        let g = top_groups([
            entry("Edge Helper", Some("/Applications/Microsoft Edge.app/Contents/A/Helper"), 3),
            entry("Edge", Some("/Applications/Microsoft Edge.app/Contents/MacOS/Edge"), 4),
        ]);
        assert_eq!(g, vec![ProcUsage { name: "Microsoft Edge".into(), bytes: 7, bundle: Some("/Applications/Microsoft Edge.app".into()) }]);
    }

    #[test]
    fn test_top_groups_keeps_only_the_biggest_in_descending_order() {
        let g = top_groups((0..9).map(|i| entry(&format!("p{i}"), None, i)));
        assert_eq!(g.len(), TOP);
        assert_eq!(g[0].name, "p8");
        assert!(g.windows(2).all(|w| w[0].bytes >= w[1].bytes));
    }

    #[test]
    fn test_top_groups_same_name_without_bundle_is_merged() {
        let g = top_groups([entry("bun", None, 1), entry("bun", None, 2)]);
        assert_eq!(g, vec![ProcUsage { name: "bun".into(), bytes: 3, bundle: None }]);
    }
}
