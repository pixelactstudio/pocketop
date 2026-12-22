use crate::types::wire;

wire! {
#[derive(Default)]
pub struct Gpu {
    pub name: String,
    /// Powered down by the system. Reading it would wake it and drain the battery.
    pub asleep: bool,
    /// 0 to 100.
    pub usage: Option<f32>,
    pub memory_used: Option<u64>,
    pub memory_total: Option<u64>,
    pub celsius: Option<f32>,
    pub watts: Option<f32>,
}
}

#[cfg(any(target_os = "linux", windows))]
use nvml_wrapper::{Nvml, enum_wrappers::device::TemperatureSensor};

/// Opens the NVIDIA library on first use. Most machines do not have it.
#[cfg(any(target_os = "linux", windows))]
#[derive(Default)]
struct Nvidia(Option<Option<Nvml>>);

#[cfg(any(target_os = "linux", windows))]
impl Nvidia {
    fn read(&mut self, pci_address: &str) -> Option<Gpu> {
        let nvml = self.0.get_or_insert_with(|| Nvml::init().ok());
        let device = nvml.as_ref()?.device_by_pci_bus_id(pci_address).ok()?;
        let memory = device.memory_info().ok();
        Some(Gpu {
            name: device.name().ok()?,
            asleep: false,
            usage: device
                .utilization_rates()
                .ok()
                .map(|usage| usage.gpu as f32),
            memory_used: memory.as_ref().map(|memory| memory.used),
            memory_total: memory.map(|memory| memory.total),
            celsius: device
                .temperature(TemperatureSensor::Gpu)
                .ok()
                .map(|celsius| celsius as f32),
            watts: device
                .power_usage()
                .ok()
                .map(|milliwatts| milliwatts as f32 / 1000.0),
        })
    }
}

/// Reads sysfs and NVML directly. sysinfo's Linux GPU code reloads NVML on every refresh, wakes
/// sleeping NVIDIA cards, and loads the whole Vulkan driver for Intel.
#[cfg(target_os = "linux")]
#[derive(Default)]
pub(crate) struct Gpus {
    nvidia: Nvidia,
}

#[cfg(target_os = "linux")]
impl Gpus {
    pub(crate) fn read(&mut self) -> Vec<Gpu> {
        let drivers = std::path::Path::new("/sys/bus/pci/drivers");
        let mut gpus = Vec::new();
        for device in pci_devices(&drivers.join("nvidia")) {
            if is_asleep(&device) {
                gpus.push(asleep("NVIDIA GPU"));
            } else if let Some(address) = device.file_name().and_then(|name| name.to_str()) {
                gpus.extend(self.nvidia.read(address));
            }
        }
        for device in pci_devices(&drivers.join("amdgpu")) {
            gpus.push(if is_asleep(&device) {
                asleep("AMD GPU")
            } else {
                read_amd(&device)
            });
        }
        gpus
    }
}

/// Devices bound to a driver are links named after their address, such as `0000:01:00.0`.
#[cfg(target_os = "linux")]
fn pci_devices(driver: &std::path::Path) -> Vec<std::path::PathBuf> {
    let Ok(entries) = std::fs::read_dir(driver) else {
        return Vec::new();
    };
    let mut devices: Vec<_> = entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().contains(':'))
        .map(|entry| entry.path())
        .collect();
    devices.sort();
    devices
}

#[cfg(target_os = "linux")]
fn is_asleep(device: &std::path::Path) -> bool {
    std::fs::read_to_string(device.join("power/runtime_status"))
        .is_ok_and(|status| status.trim() == "suspended")
}

#[cfg(target_os = "linux")]
fn asleep(name: &str) -> Gpu {
    Gpu {
        name: name.into(),
        asleep: true,
        ..Gpu::default()
    }
}

#[cfg(target_os = "linux")]
fn read_amd(device: &std::path::Path) -> Gpu {
    let number = |path: std::path::PathBuf| -> Option<u64> {
        std::fs::read_to_string(path).ok()?.trim().parse().ok()
    };
    let sensors = std::fs::read_dir(device.join("hwmon"))
        .ok()
        .and_then(|mut entries| entries.next()?.ok())
        .map(|entry| entry.path());
    let sensor = |name: &str| number(sensors.as_ref()?.join(name));
    Gpu {
        name: "AMD GPU".into(),
        asleep: false,
        usage: number(device.join("gpu_busy_percent")).map(|usage| usage as f32),
        memory_used: number(device.join("mem_info_vram_used")),
        memory_total: number(device.join("mem_info_vram_total")),
        celsius: sensor("temp1_input").map(|millidegrees| millidegrees as f32 / 1000.0),
        watts: sensor("power1_average")
            .or_else(|| sensor("power1_input"))
            .map(|microwatts| microwatts as f32 / 1e6),
    }
}

/// sysinfo covers every vendor here, but not temperature or power. NVML adds those for NVIDIA.
#[cfg(not(target_os = "linux"))]
#[derive(Default)]
pub(crate) struct Gpus {
    system: Option<sysinfo::Gpus>,
    #[cfg(windows)]
    nvidia: Nvidia,
}

#[cfg(not(target_os = "linux"))]
impl Gpus {
    pub(crate) fn read(&mut self) -> Vec<Gpu> {
        if self.system.is_none() {
            self.system = sysinfo::Gpus::new().ok();
        }
        let Some(system) = &mut self.system else {
            return Vec::new();
        };
        system.refresh(true);
        system
            .iter()
            // Windows always lists this one, but it draws with the CPU.
            .filter(|gpu| gpu.model() != Some("Microsoft Basic Render Driver"))
            .map(|gpu| {
                #[cfg(windows)]
                if gpu.vendor().is_some_and(|vendor| vendor.contains("NVIDIA"))
                    && let Some(gpu) = self.nvidia.read(&gpu.pci().to_string())
                {
                    return gpu;
                }
                Gpu {
                    name: gpu.model().or(gpu.vendor()).unwrap_or("GPU").to_owned(),
                    usage: gpu.usage(),
                    memory_used: gpu.used_memory(),
                    memory_total: gpu.total_memory(),
                    ..Gpu::default()
                }
            })
            .collect()
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn reads_amd_sysfs_and_sees_sleeping_cards() {
        let driver = std::env::temp_dir().join(format!("pocketop-gpu-{}", std::process::id()));
        let device = driver.join("0000:05:00.0");
        for (file, text) in [
            ("power/runtime_status", "active"),
            ("gpu_busy_percent", "48"),
            ("mem_info_vram_used", "1000"),
            ("mem_info_vram_total", "4000"),
            ("hwmon/hwmon3/temp1_input", "56000"),
            ("hwmon/hwmon3/power1_input", "36000000"),
        ] {
            let path = device.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, format!("{text}\n")).unwrap();
        }
        std::fs::create_dir_all(driver.join("module")).unwrap();

        let devices = pci_devices(&driver);
        let awake = is_asleep(&device);
        let gpu = read_amd(&device);
        std::fs::write(device.join("power/runtime_status"), "suspended\n").unwrap();
        let suspended = is_asleep(&device);
        std::fs::remove_dir_all(&driver).unwrap();

        assert_eq!(devices, [device]);
        assert!(!awake);
        assert!(suspended);
        assert_eq!(
            gpu,
            Gpu {
                name: "AMD GPU".into(),
                asleep: false,
                usage: Some(48.0),
                memory_used: Some(1000),
                memory_total: Some(4000),
                celsius: Some(56.0),
                watts: Some(36.0),
            }
        );
    }
}
