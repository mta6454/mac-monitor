//! Samples CPU, memory and disk usage plus temperatures.

use sysinfo::{Components, Disks, MemoryRefreshKind, System};

use crate::temps::{self, Temps};

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Snapshot {
    pub cpu_percent: f32,
    pub cpu_cores: usize,
    pub load_avg: [f64; 3],
    pub ram_used: u64,
    pub ram_total: u64,
    pub swap_used: u64,
    pub swap_total: u64,
    pub disk_used: u64,
    pub disk_total: u64,
    pub temps: Temps,
}

pub struct Sampler {
    system: System,
    disks: Disks,
    /// `None` when the OS exposes no sensors (the sampler then reports no temperatures).
    components: Option<Components>,
}

impl Sampler {
    /// Fails when the OS refuses to give system or disk information at all.
    pub fn new() -> Result<Self, sysinfo::Error> {
        let mut system = System::new()?;
        system.refresh_cpu_usage(); // the first reading is only a baseline for the next one
        Ok(Self {
            system,
            disks: Disks::new_with_refreshed_list()?,
            components: Components::new_with_refreshed_list().ok(),
        })
    }

    pub fn sample(&mut self) -> Snapshot {
        self.system.refresh_cpu_usage();
        self.system.refresh_memory_specifics(MemoryRefreshKind::everything());
        self.disks.refresh(true);

        let readings: Vec<(String, f32)> = match self.components.as_mut() {
            Some(c) => {
                c.refresh(false);
                c.iter().filter_map(|x| Some((x.label().to_string(), x.temperature()?))).collect()
            }
            None => Vec::new(),
        };

        let (disk_used, disk_total) = root_disk_usage(&self.disks);
        let load_avg = System::load_average().map(|l| [l.one, l.five, l.fifteen]).unwrap_or_default();
        Snapshot {
            cpu_percent: self.system.global_cpu_usage(),
            cpu_cores: self.system.cpus().len(),
            load_avg,
            ram_used: self.system.used_memory(),
            ram_total: self.system.total_memory(),
            swap_used: self.system.used_swap(),
            swap_total: self.system.total_swap(),
            disk_used,
            disk_total,
            temps: temps::pick(&readings),
        }
    }
}

/// Used and total bytes of the startup volume. On APFS the volumes share one container, so the
/// `/` entry reports the container's free space, which is what "disk usage" means to a user.
fn root_disk_usage(disks: &Disks) -> (u64, u64) {
    disks
        .iter()
        .find(|d| d.mount_point() == std::path::Path::new("/"))
        .map(|d| (d.total_space().saturating_sub(d.available_space()), d.total_space()))
        .unwrap_or((0, 0))
}
