//! Memory breakdown (App / Wired / Compressed / Free), pressure and paging counters from the Mach
//! VM statistics, the same source Activity Monitor uses.

use std::ffi::c_void;
use std::ptr;

const HOST_VM_INFO64: i32 = 4;
const KERN_SUCCESS: i32 = 0;

/// `vm_statistics64` from `<mach/vm_statistics.h>` (every field is 4 or 8 bytes wide and 8-byte aligned
/// where it matters, so the C layout matches the packed kernel one).
#[repr(C)]
#[derive(Default)]
struct VmStatistics64 {
    free_count: u32,
    active_count: u32,
    inactive_count: u32,
    wire_count: u32,
    zero_fill_count: u64,
    reactivations: u64,
    pageins: u64,
    pageouts: u64,
    faults: u64,
    cow_faults: u64,
    lookups: u64,
    hits: u64,
    purges: u64,
    purgeable_count: u32,
    speculative_count: u32,
    decompressions: u64,
    compressions: u64,
    swapins: u64,
    swapouts: u64,
    compressor_page_count: u32,
    throttled_count: u32,
    external_page_count: u32,
    internal_page_count: u32,
    total_uncompressed_pages_in_compressor: u64,
}

unsafe extern "C" {
    fn mach_host_self() -> u32;
    fn host_statistics64(host: u32, flavor: i32, info: *mut i32, count: *mut u32) -> i32;
}

/// Raw counters in pages, as the kernel reports them.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Counters {
    pub internal: u64,
    pub purgeable: u64,
    pub wired: u64,
    pub compressed: u64,
    pub pageins: u64,
    pub pageouts: u64,
    pub page_size: u64,
}

/// Bytes per bucket plus the pressure percentage (0 = plenty of free memory, 100 = starved).
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Breakdown {
    pub app: u64,
    pub wired: u64,
    pub compressed: u64,
    pub free: u64,
    pub pressure: f32,
}

/// Reads the counters; `None` when the kernel call fails.
pub fn read_counters() -> Option<Counters> {
    let mut vm = VmStatistics64::default();
    let mut count = (size_of::<VmStatistics64>() / size_of::<i32>()) as u32;
    // SAFETY: `vm` is a live, writable buffer of exactly `count` 32-bit words.
    let rc = unsafe { host_statistics64(mach_host_self(), HOST_VM_INFO64, (&raw mut vm).cast(), &mut count) };
    if rc != KERN_SUCCESS {
        return None;
    }
    // SAFETY: sysconf has no preconditions.
    let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(0) as u64;
    Some(Counters {
        internal: u64::from(vm.internal_page_count),
        purgeable: u64::from(vm.purgeable_count),
        wired: u64::from(vm.wire_count),
        compressed: u64::from(vm.compressor_page_count),
        pageins: vm.pageins,
        pageouts: vm.pageouts,
        page_size,
    })
}

/// Memory pressure as Activity Monitor's graph shows it: 100 minus the kernel's "free" level.
pub fn pressure_percent() -> f32 {
    let mut level: i32 = 0;
    let mut len = size_of::<i32>();
    // SAFETY: the name is NUL-terminated and `level`/`len` describe a valid i32 output buffer.
    let rc = unsafe {
        libc::sysctlbyname(c"kern.memorystatus_level".as_ptr(), (&raw mut level).cast::<c_void>(), &mut len, ptr::null_mut(), 0)
    };
    if rc != 0 { 0.0 } else { (100 - level.clamp(0, 100)) as f32 }
}

/// App = anonymous memory not purgeable; Free is whatever the other three leave of `total`.
pub fn breakdown(c: &Counters, total: u64, pressure: f32) -> Breakdown {
    let app = c.internal.saturating_sub(c.purgeable) * c.page_size;
    let wired = c.wired * c.page_size;
    let compressed = c.compressed * c.page_size;
    Breakdown { app, wired, compressed, free: total.saturating_sub(app + wired + compressed), pressure }
}

/// Bytes per second moved between two readings `secs` apart.
pub fn paging_rate(before: u64, after: u64, page_size: u64, secs: f64) -> u64 {
    if secs <= 0.0 { 0 } else { (after.saturating_sub(before) as f64 * page_size as f64 / secs) as u64 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counters() -> Counters {
        Counters { internal: 1000, purgeable: 200, wired: 300, compressed: 400, page_size: 4096, ..Counters::default() }
    }

    #[test]
    fn test_breakdown_app_excludes_purgeable_pages() {
        assert_eq!(breakdown(&counters(), u64::MAX, 0.0).app, 800 * 4096);
    }

    #[test]
    fn test_breakdown_free_is_the_remainder_of_total() {
        let b = breakdown(&counters(), 2000 * 4096, 0.0);
        assert_eq!(b.app + b.wired + b.compressed + b.free, 2000 * 4096);
    }

    #[test]
    fn test_breakdown_free_never_underflows_when_buckets_exceed_total() {
        assert_eq!(breakdown(&counters(), 10, 0.0).free, 0);
    }

    #[test]
    fn test_paging_rate_zero_interval_is_zero() {
        assert_eq!(paging_rate(0, 10, 4096, 0.0), 0);
    }

    #[test]
    fn test_paging_rate_counter_going_backwards_is_zero() {
        assert_eq!(paging_rate(10, 5, 4096, 2.0), 0);
    }

    #[test]
    fn test_paging_rate_divides_bytes_by_seconds() {
        assert_eq!(paging_rate(0, 10, 4096, 2.0), 20480);
    }

    #[test]
    fn test_read_counters_on_this_machine_reports_a_page_size_and_wired_pages() {
        let c = read_counters().expect("host_statistics64 failed");
        assert!(c.page_size >= 4096 && c.wired > 0);
    }

    #[test]
    fn test_pressure_percent_is_within_zero_to_hundred() {
        assert!((0.0..=100.0).contains(&pressure_percent()));
    }
}
