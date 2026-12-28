use crate::aside::Aside;
#[cfg(target_os = "linux")]
use crate::aside::Files;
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
    /// How much memory of the card each program uses, the most first. Nothing when the driver does
    /// not say.
    pub programs: Option<Vec<GpuProgram>>,
}

pub struct GpuProgram {
    pub name: String,
    pub memory: u64,
}
}

#[cfg(any(target_os = "linux", windows))]
use std::time::Instant;

#[cfg(any(target_os = "linux", windows))]
use std::collections::HashMap;

#[cfg(any(target_os = "linux", windows))]
use nvml_wrapper::{Nvml, enum_wrappers::device::TemperatureSensor};

/// All cards together, because one call reads them.
#[cfg(not(target_os = "linux"))]
pub(crate) struct Gpus {
    drivers: Aside<bool, Vec<Gpu>>,
    /// The cards of the last answer.
    names: Vec<String>,
}

#[cfg(not(target_os = "linux"))]
impl Default for Gpus {
    fn default() -> Self {
        let start = || -> Box<dyn FnMut(bool) -> Vec<Gpu>> {
            let mut drivers = Drivers::default();
            Box::new(move |with_programs| drivers.read(with_programs))
        };
        Self {
            drivers: Aside::new("gpus", start),
            names: Vec::new(),
        }
    }
}

#[cfg(not(target_os = "linux"))]
impl Gpus {
    /// With what each program uses, or without. A card whose driver does not answer has no values.
    pub(crate) fn read(&mut self, with_programs: bool) -> Vec<Gpu> {
        if let Some(gpus) = self.drivers.ask(with_programs) {
            self.names = gpus.iter().map(|gpu| gpu.name.clone()).collect();
            return gpus;
        }
        let names = self.names.iter().cloned();
        let gpus = names.map(|name| Gpu {
            name,
            ..Gpu::default()
        });
        gpus.collect()
    }
}

/// Opens the NVIDIA library on first use. Only machines with a card from NVIDIA get that far.
#[cfg(any(target_os = "linux", windows))]
#[derive(Default)]
struct Nvidia {
    library: Option<Nvml>,
    tried_at: Option<Instant>,
}

#[cfg(any(target_os = "linux", windows))]
impl Nvidia {
    fn read(&mut self, pci_address: &str, with_programs: bool) -> Option<Gpu> {
        // It fails for as long as the driver is not ready, such as during an update.
        if self.library.is_none()
            && self
                .tried_at
                .is_none_or(|time| time.elapsed().as_secs() >= 300)
        {
            self.library = start_nvml();
            self.tried_at = Some(Instant::now());
        }
        let library = self.library.as_ref()?;
        let device = library.device_by_pci_bus_id(pci_address).ok()?;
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
            programs: with_programs.then(|| programs(library, &device)).flatten(),
        })
    }
}

/// Nothing when the driver does not say it, which is so for most cards on Windows.
#[cfg(any(target_os = "linux", windows))]
fn programs(library: &Nvml, device: &nvml_wrapper::Device) -> Option<Vec<GpuProgram>> {
    use nvml_wrapper::enums::device::UsedGpuMemory;

    let lists = [
        device.running_compute_processes(),
        device.running_graphics_processes(),
    ];
    if lists.iter().all(Result::is_err) {
        return None;
    }
    let mut by_pid = HashMap::new();
    let mut is_silent = false;
    for process in lists.into_iter().flatten().flatten() {
        match process.used_gpu_memory {
            // One that does both is in both lists.
            UsedGpuMemory::Used(memory) => {
                by_pid.insert(process.pid, memory);
            }
            UsedGpuMemory::Unavailable => is_silent = true,
        }
    }
    if by_pid.is_empty() && is_silent {
        return None;
    }
    let named = by_pid.into_iter().map(|(pid, memory)| {
        #[cfg(target_os = "linux")]
        let _ = library;
        #[cfg(target_os = "linux")]
        let name = crate::procfs::stat(pid, &mut [0; 4096])
            .map(|process| crate::processes::name_of(pid, &process.name));
        #[cfg(windows)]
        let name = library.sys_process_name(pid, 256).ok().map(|path| {
            let name = path.rsplit(['/', '\\']).next();
            name.unwrap_or_default().to_owned()
        });
        (name.unwrap_or_else(|| format!("process {pid}")), memory)
    });
    Some(by_name(named))
}

#[cfg(any(target_os = "linux", windows, test))]
fn by_name(list: impl Iterator<Item = (String, u64)>) -> Vec<GpuProgram> {
    let mut sums = std::collections::BTreeMap::new();
    for (name, memory) in list {
        *sums.entry(name).or_insert(0) += memory;
    }
    let mut programs: Vec<_> = sums
        .into_iter()
        .map(|(name, memory)| GpuProgram { name, memory })
        .collect();
    programs.sort_by_key(|program| std::cmp::Reverse(program.memory));
    programs
}

#[cfg(any(target_os = "linux", windows))]
fn start_nvml() -> Option<Nvml> {
    use std::sync::Mutex;

    static STARTED: Mutex<bool> = Mutex::new(false);
    // While this is locked, nobody else in this process can be using the library.
    let mut started = STARTED.lock().unwrap_or_else(|error| error.into_inner());
    let nvml = Nvml::init().ok()?;
    if !*started {
        *started = true;
        #[cfg(target_os = "linux")]
        give_back_zeros();
    }
    Some(nvml)
}

/// When NVML starts, it fills 20 MB of its own memory with zeros and then uses almost none of it.
/// Pages without content go back to the system, and read as zeros again when they are used.
#[cfg(target_os = "linux")]
fn give_back_zeros() {
    let Ok(maps) = std::fs::read_to_string("/proc/self/maps") else {
        return;
    };
    // SAFETY: only asks for a number.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as usize;
    let mut follows_nvml = false;
    for line in maps.lines() {
        let mut fields = line.split_ascii_whitespace();
        let (range, rights, path) = (fields.next(), fields.next(), fields.nth(3));
        let range = range.and_then(|range| {
            let (start, end) = range.split_once('-')?;
            let number = |text| usize::from_str_radix(text, 16).ok();
            Some(number(start)?..number(end)?)
        });
        // The library's own zero-initialised memory has no path and comes right after it.
        if follows_nvml && path.is_none() && rights == Some("rw-p") {
            for start in range.into_iter().flat_map(|range| range.step_by(page)) {
                let address = std::ptr::with_exposed_provenance_mut::<u8>(start);
                // SAFETY: this is mapped, private memory of the library, which works only during
                // calls, and there are none now. A page of zeros has the same content afterwards.
                unsafe {
                    let content = std::slice::from_raw_parts(address, page);
                    if content.iter().all(|byte| *byte == 0) {
                        libc::madvise(address.cast(), page, libc::MADV_DONTNEED);
                    }
                }
            }
        }
        follows_nvml = path.is_some_and(|path| path.contains("/libnvidia-ml.so"));
    }
}

/// Reads sysfs and NVML directly. sysinfo's Linux GPU code reloads NVML on every refresh, wakes
/// sleeping NVIDIA cards, and loads the whole Vulkan driver for Intel.
#[cfg(target_os = "linux")]
#[derive(Default)]
pub(crate) struct Gpus {
    /// By the address of the card. Asks for it, with its programs or without.
    nvidia: HashMap<String, Aside<(String, bool), Option<Gpu>>>,
    amd: Files,
    /// Names of cards from NVIDIA by their address.
    names: HashMap<String, String>,
    missing: crate::kept::Missing,
}

#[cfg(target_os = "linux")]
impl Gpus {
    /// With what each program uses, or without. A card whose driver does not answer has no values.
    pub(crate) fn read(&mut self, with_programs: bool) -> Vec<Gpu> {
        if self.missing.is_recent() {
            return Vec::new();
        }
        let drivers = std::path::Path::new("/sys/bus/pci/drivers");
        let mut gpus = Vec::new();
        for device in pci_devices(&drivers.join("nvidia")) {
            let address = device.file_name().unwrap_or_default().to_string_lossy();
            // The driver says it without waking the card, which the library would do.
            let name = self.names.entry(address.clone().into_owned());
            let name = name.or_insert_with(|| {
                let file = format!("/proc/driver/nvidia/gpus/{address}/information");
                let text = std::fs::read_to_string(file).unwrap_or_default();
                nvidia_name(&text).unwrap_or("NVIDIA GPU").to_owned()
            });
            gpus.push(if is_asleep(&device) {
                asleep(name)
            } else {
                let address = address.into_owned();
                let card = self.nvidia.entry(address.clone()).or_insert_with(|| {
                    Aside::new("nvidia", || {
                        let mut nvidia = Nvidia::default();
                        Box::new(move |(address, with_programs): (String, bool)| {
                            nvidia.read(&address, with_programs)
                        })
                    })
                });
                let answer = card.ask((address, with_programs));
                Gpu {
                    name: name.clone(),
                    ..answer.flatten().unwrap_or_default()
                }
            });
        }
        for device in pci_devices(&drivers.join("amdgpu")) {
            gpus.push(if is_asleep(&device) {
                asleep("AMD GPU")
            } else {
                read_amd(&device, &mut self.amd)
            });
        }
        self.missing.set(gpus.is_empty());
        number(&mut gpus);
        gpus
    }
}

/// From a line such as `Model:           NVIDIA GeForce RTX 3050 Laptop GPU`.
#[cfg(target_os = "linux")]
fn nvidia_name(information: &str) -> Option<&str> {
    let model = information
        .lines()
        .find_map(|line| line.strip_prefix("Model:"))?
        .trim();
    // The driver does not know every card.
    (!model.is_empty() && model != "Unknown").then_some(model)
}

/// Tells cards with the same name apart: the second one becomes `AMD GPU 2`. They must always
/// come in the same order.
fn number(gpus: &mut [Gpu]) {
    let names: Vec<_> = gpus.iter().map(|gpu| gpu.name.clone()).collect();
    for (index, gpu) in gpus.iter_mut().enumerate() {
        let before = names[..index].iter().filter(|name| **name == gpu.name);
        match before.count() {
            0 => {}
            before => gpu.name = format!("{} {}", gpu.name, before + 1),
        }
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
        .is_ok_and(|status| is_suspended(&status))
}

/// From the file `power/runtime_status` of a device.
#[cfg(target_os = "linux")]
pub(crate) fn is_suspended(status: &str) -> bool {
    status.trim() == "suspended"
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
fn read_amd(device: &std::path::Path, files: &mut Files) -> Gpu {
    let sensors = std::fs::read_dir(device.join("hwmon"))
        .ok()
        .and_then(|mut entries| entries.next()?.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .unwrap_or_default();
    let sensor = |name: &str| format!("hwmon/{sensors}/{name}");
    let names = [
        "gpu_busy_percent".into(),
        "mem_info_vram_used".into(),
        "mem_info_vram_total".into(),
        sensor("temp1_input"),
        sensor("power1_average"),
        sensor("power1_input"),
    ];
    let answer = files.read(vec![((device.to_owned(), "gpu"), names.to_vec())]);
    let texts = answer.into_iter().flatten().next().unwrap_or_default();
    let number = |name: &str| texts.get(name)?.parse::<u64>().ok();
    Gpu {
        name: "AMD GPU".into(),
        asleep: false,
        usage: number("gpu_busy_percent").map(|usage| usage as f32),
        memory_used: number("mem_info_vram_used"),
        memory_total: number("mem_info_vram_total"),
        celsius: number(&sensor("temp1_input")).map(|millidegrees| millidegrees as f32 / 1000.0),
        watts: number(&sensor("power1_average"))
            .or_else(|| number(&sensor("power1_input")))
            .map(|microwatts| microwatts as f32 / 1e6),
        // shortcut: only /proc/<pid>/fdinfo of every open file has it, which costs more than the
        // whole process list. Add it when the driver sums it up somewhere.
        programs: None,
    }
}

/// sysinfo covers every vendor here, but not temperature or power. NVML adds those for NVIDIA.
#[cfg(not(target_os = "linux"))]
#[derive(Default)]
struct Drivers {
    system: Option<sysinfo::Gpus>,
    #[cfg(windows)]
    nvidia: Nvidia,
}

#[cfg(not(target_os = "linux"))]
impl Drivers {
    #[cfg_attr(not(windows), expect(unused_variables))]
    fn read(&mut self, with_programs: bool) -> Vec<Gpu> {
        if self.system.is_none() {
            self.system = sysinfo::Gpus::new().ok();
        }
        let Some(system) = &mut self.system else {
            return Vec::new();
        };
        system.refresh(true);
        let mut gpus: Vec<_> = system
            .iter()
            // Windows always lists this one, but it draws with the CPU.
            .filter(|gpu| gpu.model() != Some("Microsoft Basic Render Driver"))
            .map(|gpu| {
                #[cfg(windows)]
                if gpu.vendor().is_some_and(|vendor| vendor.contains("NVIDIA"))
                    && let Some(gpu) = self.nvidia.read(&gpu.pci().to_string(), with_programs)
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
            .collect();
        number(&mut gpus);
        gpus
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_with_the_same_name_get_a_number() {
        let mut gpus = ["AMD GPU", "GeForce", "AMD GPU", "AMD GPU"].map(|name| Gpu {
            name: name.into(),
            ..Gpu::default()
        });
        // Sleeping cards count too.
        gpus[0].asleep = true;
        number(&mut gpus);
        let names = gpus.map(|gpu| gpu.name);
        assert_eq!(names, ["AMD GPU", "GeForce", "AMD GPU 2", "AMD GPU 3"]);
    }

    #[test]
    fn programs_are_added_up_by_name() {
        let list = [("code", 5), ("game", 9), ("code", 6)];
        let programs = by_name(list.into_iter().map(|(name, memory)| (name.into(), memory)));
        let program = |name: &str, memory| GpuProgram {
            name: name.into(),
            memory,
        };
        assert_eq!(programs, [program("code", 11), program("game", 9)]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reads_the_name_of_a_sleeping_nvidia_card() {
        let text = "Model: \t\t NVIDIA GeForce RTX 3050 Laptop GPU\nIRQ:   \t\t 88\n";
        assert_eq!(
            nvidia_name(text),
            Some("NVIDIA GeForce RTX 3050 Laptop GPU")
        );
        assert_eq!(nvidia_name("Model: \t\t Unknown\n"), None);
        assert_eq!(nvidia_name(""), None);
    }

    #[cfg(target_os = "linux")]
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
        let gpu = read_amd(&device, &mut Files::default());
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
                programs: None,
            }
        );
    }
}
