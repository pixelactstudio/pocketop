//! What drives say about their own health (SMART). On Linux, UDisks2 reads it from the drives and
//! keeps it, so this only asks UDisks2 for what it has: that wakes no drive, and the agent needs no
//! right to use the disks. On Windows, any account may ask the drives for it.
//!
//! What cannot be found out is missing, and never counts as healthy.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use crate::DiskHealth;

/// UDisks2 reads the drives every ten minutes.
const EVERY: Duration = Duration::from_secs(600);
/// While there is nobody to ask. At the start of a system, UDisks2 can come after the agent.
const AGAIN: Duration = Duration::from_secs(60);

/// What a file system is on: names of devices on Linux, the volume on Windows.
type Devices = Vec<String>;
type Answer = Option<HashMap<Devices, DiskHealth>>;

/// Another thread asks, because a drive that fails can make it wait for long. It ends after each
/// answer, which the next reading takes.
#[derive(Default)]
pub(crate) struct Health {
    known: HashMap<Devices, DiskHealth>,
    asked: Vec<Devices>,
    asked_at: Option<Instant>,
    answer: Option<Receiver<Answer>>,
    nobody_answers: bool,
}

impl Health {
    pub(crate) fn of(&self, devices: &Devices) -> Option<DiskHealth> {
        self.known.get(devices).cloned()
    }

    /// Asks when it is time to, and takes the answer to the time before.
    pub(crate) fn refresh<'a>(&mut self, disks: impl Iterator<Item = &'a Devices>) {
        self.refresh_with(disks, ask);
    }

    fn refresh_with<'a>(
        &mut self,
        disks: impl Iterator<Item = &'a Devices>,
        ask: fn(Vec<Devices>) -> Answer,
    ) {
        if let Some(answer) = &self.answer {
            let answer = match answer.try_recv() {
                Ok(answer) => answer,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => None,
            };
            self.nobody_answers = answer.is_none();
            self.known = answer.unwrap_or_default();
            self.answer = None;
        }
        let mut disks: Vec<_> = disks.filter(|disk| !disk.is_empty()).cloned().collect();
        disks.sort_unstable();
        disks.dedup();
        let wait = if self.nobody_answers { AGAIN } else { EVERY };
        let is_recent = self.asked_at.is_some_and(|at| at.elapsed() < wait);
        if disks.is_empty() || is_recent && disks == self.asked {
            return;
        }
        self.asked.clone_from(&disks);
        self.asked_at = Some(Instant::now());
        let (send, answer) = channel();
        let thread = std::thread::Builder::new().name("health".into());
        // Nobody listens any more when the collector is gone.
        if thread.spawn(move || _ = send.send(ask(disks))).is_ok() {
            self.answer = Some(answer);
        }
    }
}

/// The health of a file system on these drives. It fails when one of them does. It is only well when
/// all of them say so.
#[cfg(any(target_os = "linux", windows, test))]
fn together(drives: Vec<Option<DiskHealth>>) -> Option<DiskHealth> {
    let is_whole = drives.iter().all(Option::is_some);
    let mut drives: Vec<_> = drives.into_iter().flatten().collect();
    if drives.iter().any(|drive| drive.failing) {
        drives.retain(|drive| drive.failing);
    } else if !is_whole {
        return None;
    }
    let sum = |a: Option<u64>, b: Option<u64>| match (a, b) {
        (Some(a), Some(b)) => Some(a.saturating_add(b)),
        (a, b) => a.or(b),
    };
    drives.into_iter().reduce(|mut all, drive| {
        all.drives.extend(drive.drives);
        all.wear_percent = all.wear_percent.max(drive.wear_percent);
        all.hours = all.hours.max(drive.hours);
        all.media_errors = sum(all.media_errors, drive.media_errors);
        all.bad_sectors = sum(all.bad_sectors, drive.bad_sectors);
        all
    })
}

#[cfg(target_os = "linux")]
use linux::ask;
#[cfg(windows)]
use windows::ask;

#[cfg(not(any(target_os = "linux", windows)))]
fn ask(_: Vec<Devices>) -> Answer {
    None
}

/// The drives below a device: a partition is on one drive, and what LUKS, LVM or a RAID makes is on
/// all that the kernel lists as its `slaves`.
#[cfg(target_os = "linux")]
fn drives_below(devices: &std::path::Path, device: &str, found: &mut Vec<String>) {
    let path = devices.join(device);
    if path.join("partition").exists() {
        let whole = std::fs::canonicalize(&path).ok();
        let whole = whole.as_deref().and_then(std::path::Path::parent);
        if let Some(whole) = whole.and_then(|whole| whole.file_name()?.to_str()) {
            return drives_below(devices, whole, found);
        }
    }
    let below = std::fs::read_dir(path.join("slaves")).into_iter().flatten();
    let below = below
        .flatten()
        .filter_map(|it| it.file_name().into_string().ok());
    let mut below: Vec<_> = below.collect();
    below.sort_unstable();
    for device in &below {
        drives_below(devices, device, found);
    }
    if below.is_empty() && !found.iter().any(|known| known == device) {
        found.push(device.to_owned());
    }
}

/// [UDisks2](https://storaged.org/doc/udisks2-api/latest/) over the system bus. Its methods that make
/// a drive measure or read something are never called.
#[cfg(target_os = "linux")]
mod linux {
    use std::io::{self, ErrorKind};
    use std::path::Path;

    use super::{Answer, Devices, DiskHealth, HashMap, drives_below, together};
    use crate::systemd::{Bus, Cursor, OF_BUS, PROPERTIES, text};

    const UDISKS: &str = "org.freedesktop.UDisks2";
    const BLOCK: &str = "org.freedesktop.UDisks2.Block";
    const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
    const NVME: &str = "org.freedesktop.UDisks2.NVMe.Controller";
    const ATA: &str = "org.freedesktop.UDisks2.Drive.Ata";

    /// Nothing without UDisks2.
    pub(super) fn ask(disks: Vec<Devices>) -> Answer {
        let mut bus = Bus::open().ok()?;
        let mut call = |path: &str, interface: &str, member: &str, arguments: &[&str]| {
            answer(&mut bus, path, interface, member, arguments)
        };
        ask_with(&mut call, disks, "/sys/class/block".as_ref()).ok()?
    }

    /// Nothing when it was refused.
    type Call<'a> = dyn FnMut(&str, &str, &str, &[&str]) -> io::Result<Option<Vec<u8>>> + 'a;

    fn answer(
        bus: &mut Bus,
        path: &str,
        interface: &str,
        member: &str,
        arguments: &[&str],
    ) -> io::Result<Option<Vec<u8>>> {
        let service = if path == OF_BUS[0] { OF_BUS[1] } else { UDISKS };
        let mut body = Vec::new();
        for argument in arguments {
            text(&mut body, argument);
        }
        let signature = match member {
            // No options.
            "SmartGetAttributes" => {
                body = vec![0; 8];
                "a{sv}"
            }
            _ => &"sss"[..arguments.len()],
        };
        match bus.call([path, service], interface, member, signature, &body) {
            Ok(body) => Ok(Some(body)),
            Err(error) if error.kind() == ErrorKind::Other => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub(super) fn ask_with(
        call: &mut Call,
        disks: Vec<Devices>,
        devices: &Path,
    ) -> io::Result<Answer> {
        let is_there = call(OF_BUS[0], OF_BUS[1], "NameHasOwner", &[UDISKS])?;
        if is_there.is_none_or(|body| body.first() != Some(&1)) {
            return Ok(None);
        }
        // By the object of the drive. Its name has the serial number, so it stays in here.
        let mut drives: HashMap<String, Option<DiskHealth>> = HashMap::new();
        let mut known = HashMap::new();
        for disk in disks {
            let mut names = Vec::new();
            for device in &disk {
                drives_below(devices, device, &mut names);
            }
            // The same drive can be there on two ways.
            let mut seen = Vec::new();
            let mut all = Vec::new();
            for name in names {
                let Some(path) = drive_of(call, &name)? else {
                    all.push(None);
                    continue;
                };
                if seen.contains(&path) {
                    continue;
                }
                if !drives.contains_key(&path) {
                    let health = match name.starts_with("nvme") {
                        true => nvme(call, &path, &name)?,
                        false => ata(call, &path, &name)?,
                    };
                    drives.insert(path.clone(), health);
                }
                all.push(drives[&path].clone());
                seen.push(path);
            }
            if let Some(health) = together(all) {
                known.insert(disk, health);
            }
        }
        Ok(Some(known))
    }

    fn drive_of(call: &mut Call, device: &str) -> io::Result<Option<String>> {
        let mut path = String::from("/org/freedesktop/UDisks2/block_devices/");
        for byte in device.bytes() {
            match byte {
                b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'_' => path.push(byte.into()),
                _ => path.push_str(&format!("_{byte:02x}")),
            }
        }
        let body = call(&path, PROPERTIES, "Get", &[BLOCK, "Drive"])?;
        let drive = body.and_then(|body| match value(&mut Cursor::new(&body))? {
            Value::Text(drive) => Some(drive.to_owned()),
            _ => None,
        });
        // `/` when it is on no drive, such as a file that is mounted.
        Ok(drive.filter(|drive| drive != "/"))
    }

    fn nvme(call: &mut Call, path: &str, name: &str) -> io::Result<Option<DiskHealth>> {
        let Some(body) = call(path, PROPERTIES, "GetAll", &[NVME])? else {
            return Ok(None);
        };
        let more = call(path, NVME, "SmartGetAttributes", &[])?;
        let find = || {
            let all = values(&body)?;
            // Before that, the others have no meaning.
            all.whole("SmartUpdated").filter(|time| *time > 0)?;
            let Some(Value::Texts(warnings)) = all.0.get("SmartCriticalWarning") else {
                return None;
            };
            let more = more.as_deref().and_then(values).unwrap_or_default();
            super::Nvme {
                // Too hot is no defect, and passes.
                failing: warnings.iter().any(|warning| *warning != "temperature"),
                spare: more.whole("avail_spare"),
                used: more.whole("percent_used"),
                hours: all.whole("SmartPowerOnHours"),
                media_errors: more.whole("media_errors"),
            }
            .health(name)
        };
        Ok(find())
    }

    fn ata(call: &mut Call, path: &str, name: &str) -> io::Result<Option<DiskHealth>> {
        let Some(body) = call(path, PROPERTIES, "GetAll", &[ATA])? else {
            return Ok(None);
        };
        let attributes = call(path, ATA, "SmartGetAttributes", &[])?;
        let model = call(path, PROPERTIES, "Get", &[DRIVE, "Model"])?;
        let find = || {
            let all = values(&body)?;
            all.whole("SmartUpdated").filter(|time| *time > 0)?;
            all.whole("SmartEnabled").filter(|enabled| *enabled == 1)?;
            let model = model.as_deref().map(Cursor::new);
            let model = match model.and_then(|mut model| value(&mut model)) {
                Some(Value::Text(model)) => model,
                _ => "",
            };
            Some(DiskHealth {
                drives: vec![name.to_owned()],
                failing: all.whole("SmartFailing")? == 1,
                wear_percent: attributes.and_then(|body| wear(&body, model)),
                hours: all
                    .whole("SmartPowerOnSeconds")
                    .map(|seconds| seconds / 3600)
                    .filter(|hours| *hours > 0),
                media_errors: None,
                // -1 when it is not known.
                bad_sectors: all.whole("SmartNumBadSectors"),
            })
        };
        Ok(find())
    }

    /// Percent of the life of a SATA SSD that is used. There is no standard for it, so this only
    /// takes what is known to count from 100 down to 0: the attribute of Intel, and that of Samsung,
    /// which others use with another meaning.
    fn wear(attributes: &[u8], model: &str) -> Option<u8> {
        let mut read = Cursor::new(attributes);
        let length = read.number()? as usize;
        read.align(8);
        let end = read.at.checked_add(length)?;
        let is_samsung = model.to_ascii_lowercase().starts_with("samsung");
        while read.at < end {
            read.align(8);
            read.bytes(1)?;
            let name = read.text()?;
            read.align(2);
            read.bytes(2)?;
            let left = read.number()?;
            // The worst value, the limit, and what the value means in two ways.
            read.number()?;
            read.number()?;
            read.long()?;
            read.number()?;
            skip_list(&mut read, "{")?;
            let is_wear =
                name == "media-wearout-indicator" || name == "wear-leveling-count" && is_samsung;
            if is_wear {
                return 100_u8.checked_sub(left.try_into().ok()?);
            }
        }
        None
    }

    #[derive(Debug, PartialEq)]
    enum Value<'a> {
        /// Also of a switch, as 0 or 1.
        Whole(i64),
        Text(&'a str),
        Texts(Vec<&'a str>),
        Other,
    }

    #[derive(Default)]
    struct Values<'a>(HashMap<&'a str, Value<'a>>);

    impl Values<'_> {
        /// Nothing below zero.
        fn whole(&self, name: &str) -> Option<u64> {
            match self.0.get(name)? {
                Value::Whole(value) => (*value).try_into().ok(),
                _ => None,
            }
        }
    }

    /// Names with a value of any type each.
    fn values(body: &[u8]) -> Option<Values<'_>> {
        let mut read = Cursor::new(body);
        let length = read.number()? as usize;
        read.align(8);
        let end = read.at.checked_add(length)?;
        let mut values = HashMap::new();
        while read.at < end {
            read.align(8);
            let name = read.text()?;
            values.insert(name, value(&mut read)?);
        }
        Some(Values(values))
    }

    /// A value that comes with its type.
    fn value<'a>(read: &mut Cursor<'a>) -> Option<Value<'a>> {
        let whole = |value: i64| Some(Value::Whole(value));
        match read.signature()? {
            "y" => whole(read.bytes(1)?[0].into()),
            "b" | "u" => whole(read.number()?.into()),
            "i" => whole(read.number()?.cast_signed().into()),
            "q" => {
                read.align(2);
                whole(u16::from_le_bytes(read.bytes(2)?.try_into().ok()?).into())
            }
            "x" => whole(read.long()?.cast_signed()),
            "t" => whole(read.long()?.try_into().unwrap_or(i64::MAX)),
            "d" => read.long().map(|_| Value::Other),
            "s" | "o" => read.text().map(Value::Text),
            "as" => {
                let length = read.number()? as usize;
                let end = read.at.checked_add(length)?;
                let mut texts = Vec::new();
                while read.at < end {
                    texts.push(read.text()?);
                }
                Some(Value::Texts(texts))
            }
            kind => skip_list(read, kind.strip_prefix('a')?).map(|()| Value::Other),
        }
    }

    /// A list of `kind`.
    fn skip_list(read: &mut Cursor, kind: &str) -> Option<()> {
        let length = read.number()? as usize;
        read.align(match kind.as_bytes().first()? {
            b'y' | b'g' | b'v' => 1,
            b'n' | b'q' => 2,
            b'x' | b't' | b'd' | b'(' | b'{' => 8,
            _ => 4,
        });
        read.bytes(length).map(|_| ())
    }
}

/// From the health log of an NVMe drive, as far as it is known.
#[cfg(any(target_os = "linux", windows, test))]
struct Nvme {
    failing: bool,
    /// Percent of the spare blocks that are left.
    spare: Option<u64>,
    /// Percent of its life, which can be more than 100.
    used: Option<u64>,
    hours: Option<u64>,
    media_errors: Option<u64>,
}

#[cfg(any(target_os = "linux", windows, test))]
impl Nvme {
    fn health(self, name: &str) -> Option<DiskHealth> {
        let hours = self.hours.filter(|hours| *hours > 0);
        // The drives of many virtual machines leave the log empty. That does not mean that they are
        // well.
        if !self.failing && hours.is_none() && self.spare.unwrap_or(0) == 0 {
            return None;
        }
        Some(DiskHealth {
            drives: vec![name.to_owned()],
            failing: self.failing,
            wear_percent: self.used.and_then(|used| used.try_into().ok()),
            hours,
            media_errors: self.media_errors,
            bad_sectors: None,
        })
    }
}

/// Asks the drives themselves. Windows lets every account do so, with a handle that can neither read nor
/// write.
#[cfg(windows)]
pub(crate) mod windows {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

    use ::windows::Win32::Foundation::HANDLE;
    use ::windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use ::windows::Win32::System::IO::DeviceIoControl;
    use ::windows::Win32::System::Power::GetDevicePowerState;
    use ::windows::core::HSTRING;

    use super::{Answer, Devices, DiskHealth, together};

    pub(super) fn ask(disks: Vec<Devices>) -> Answer {
        let known = disks.into_iter().filter_map(|disk| {
            let drives = drives_of(disk.first()?)?;
            let health = together(drives.into_iter().map(health_of).collect())?;
            Some((disk, health))
        });
        Some(known.collect())
    }

    pub(crate) const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x2d_1400;

    pub(crate) fn open(path: &str) -> Option<OwnedHandle> {
        // SAFETY: the path outlives the call, and nobody else has the new handle.
        unsafe {
            let handle = CreateFileW(
                &HSTRING::from(path),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            );
            Some(OwnedHandle::from_raw_handle(handle.ok()?.0))
        }
    }

    /// Sends a question, and returns how many bytes of the answer there are.
    pub(crate) fn control(
        device: &OwnedHandle,
        code: u32,
        question: &[u32],
        answer: &mut [u32],
    ) -> Option<usize> {
        let mut length = 0;
        // SAFETY: both buffers have the given sizes and outlive the call, which does not go on
        // afterwards because the handle was not opened for that.
        unsafe {
            DeviceIoControl(
                HANDLE(device.as_raw_handle()),
                code,
                (!question.is_empty()).then_some(question.as_ptr().cast()),
                size_of_val(question) as u32,
                Some(answer.as_mut_ptr().cast()),
                size_of_val(answer) as u32,
                Some(&mut length),
                None,
            )
        }
        .ok()?;
        Some(length as usize)
    }

    /// The numbers of the drives that a volume such as `\\?\Volume{GUID}\` is on.
    fn drives_of(volume: &str) -> Option<Vec<u32>> {
        const IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS: u32 = 0x56_0000;
        /// More drives than that fail with an error.
        const MOST: usize = 32;

        // With the last backslash, it would be the folder on it.
        let volume = open(volume.trim_end_matches('\\'))?;
        // How many there are, then for each its number, a gap, and where it begins and how long it is.
        let mut answer = [0; 2 + MOST * 6];
        control(
            &volume,
            IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS,
            &[],
            &mut answer,
        )?;
        let parts = answer[2..].chunks(6).take(answer[0] as usize);
        let mut drives: Vec<_> = parts.map(|part| part[0]).collect();
        drives.sort_unstable();
        drives.dedup();
        (!drives.is_empty()).then_some(drives)
    }

    /// The `STORAGE_DEVICE_DESCRIPTOR` of a drive.
    pub(crate) fn about(drive: &OwnedHandle) -> Option<[u32; 256]> {
        const STORAGE_DEVICE_PROPERTY: u32 = 0;

        let mut about = [0; 256];
        let question = [STORAGE_DEVICE_PROPERTY, 0, 0];
        control(drive, IOCTL_STORAGE_QUERY_PROPERTY, &question, &mut about)?;
        Some(about)
    }

    fn health_of(drive: u32) -> Option<DiskHealth> {
        const ATA: u32 = 3;
        const SATA: u32 = 11;

        let device = open(&format!(r"\\.\PhysicalDrive{drive}"))?;
        let name = format!("Disk {drive}");
        let about = about(&device)?;
        if [ATA, SATA].contains(&about[7]) {
            let model = crate::sensors::model(&about).unwrap_or_default();
            return health_of_sata(&device, &name, &model);
        }
        health_of_nvme(&device, &name)
    }

    /// Windows has its own question for SATA drives: whether one will fail soon. What the drive said comes
    /// with the answer.
    fn health_of_sata(device: &OwnedHandle, name: &str, model: &str) -> Option<DiskHealth> {
        const IOCTL_STORAGE_PREDICT_FAILURE: u32 = 0x2d_1100;

        // The question would wake a hard disk that sleeps.
        let mut is_awake = ::windows::core::BOOL(1);
        // SAFETY: the handle is open, and the pointer is valid for the whole call.
        let _ = unsafe { GetDevicePowerState(HANDLE(device.as_raw_handle()), &mut is_awake) };
        if !is_awake.as_bool() {
            return None;
        }
        let mut answer = [0; 1 + super::SMART / 4];
        let length = control(device, IOCTL_STORAGE_PREDICT_FAILURE, &[], &mut answer)?;
        if length < size_of_val(&answer) {
            return None;
        }
        let data: Vec<u8> = answer[1..]
            .iter()
            .flat_map(|part| part.to_le_bytes())
            .collect();
        super::parse_smart(&data, answer[0] != 0, name, model)
    }

    /// Nothing for what is no NVMe drive.
    fn health_of_nvme(device: &OwnedHandle, name: &str) -> Option<DiskHealth> {
        const STORAGE_DEVICE_PROTOCOL_SPECIFIC_PROPERTY: u32 = 50;
        const PROTOCOL_TYPE_NVME: u32 = 3;
        const NVME_DATA_TYPE_LOG_PAGE: u32 = 2;
        const NVME_LOG_PAGE_HEALTH_INFO: u32 = 2;
        /// Bytes of the part that says what is asked for, and where the answer is.
        const PROTOCOL: u32 = 40;

        // Two numbers, that part, and room for the log.
        let mut buffer = [0_u32; 2 + 10 + super::LOG / 4];
        buffer[..8].copy_from_slice(&[
            STORAGE_DEVICE_PROTOCOL_SPECIFIC_PROPERTY,
            0,
            PROTOCOL_TYPE_NVME,
            NVME_DATA_TYPE_LOG_PAGE,
            NVME_LOG_PAGE_HEALTH_INFO,
            0,
            PROTOCOL,
            super::LOG as u32,
        ]);
        let question = buffer;
        let length = control(device, IOCTL_STORAGE_QUERY_PROPERTY, &question, &mut buffer)?;
        let is_whole =
            length == size_of_val(&buffer) && buffer[6..8] == [PROTOCOL, super::LOG as u32];
        let log: Vec<u8> = buffer[12..]
            .iter()
            .flat_map(|part| part.to_le_bytes())
            .collect();
        let log = is_whole.then(|| super::parse_log(&log)).flatten()?;
        log.health(name)
    }
}

/// Bytes of what a SATA drive says.
#[cfg(any(windows, test))]
const SMART: usize = 512;

/// The attributes of a SATA drive. There is no standard for their meaning, so this only takes those that
/// UDisks2 takes too.
#[cfg(any(windows, test))]
fn parse_smart(data: &[u8], failing: bool, name: &str, model: &str) -> Option<DiskHealth> {
    const REALLOCATED: u8 = 5;
    const HOURS: u8 = 9;
    const WEAR_OF_SAMSUNG: u8 = 177;
    const PENDING: u8 = 197;
    const WEAR: u8 = 233;

    let is_whole = data.len() == SMART
        && data.iter().any(|byte| *byte != 0)
        && data.iter().fold(0_u8, |sum, byte| sum.wrapping_add(*byte)) == 0;
    if !is_whole {
        return None;
    }
    // Each has its number, two bytes of flags, the value from 100 down, the worst one, and the count.
    let all = data[2..].as_chunks::<12>().0.iter().take(30);
    let find = |id| all.clone().find(|attribute| attribute[0] == id);
    // Some drives keep something else in the upper bytes.
    let count = |id, bytes: usize| {
        let count = find(id)?[5..5 + bytes].iter().rev();
        Some(count.fold(0, |count, byte| count << 8 | u64::from(*byte)))
    };
    let (moved, pending) = (count(REALLOCATED, 2), count(PENDING, 4));
    let is_samsung = model.to_ascii_lowercase().starts_with("samsung");
    let wear = find(WEAR).or_else(|| find(WEAR_OF_SAMSUNG).filter(|_| is_samsung));
    Some(DiskHealth {
        drives: vec![name.to_owned()],
        failing,
        wear_percent: wear.and_then(|attribute| 100_u8.checked_sub(attribute[3])),
        hours: count(HOURS, 3).filter(|hours| *hours > 0),
        media_errors: None,
        bad_sectors: match (moved, pending) {
            (None, None) => None,
            (moved, pending) => Some(moved.unwrap_or(0) + pending.unwrap_or(0)),
        },
    })
}

/// Bytes of the health log.
#[cfg(any(windows, test))]
const LOG: usize = 512;

/// The log page 02h of the NVMe specification.
#[cfg(any(windows, test))]
fn parse_log(log: &[u8]) -> Option<Nvme> {
    /// Too hot is no defect, and passes.
    const TEMPERATURE: u8 = 1 << 1;
    /// The spare blocks run out, the drive is degraded, it can only be read, its memory that needs power
    /// is no longer safe, or its persistent memory is.
    const KNOWN: u8 = 0b11_1111;

    let log: &[u8; LOG] = log.try_into().ok()?;
    let number = |at: usize| {
        let number = u128::from_le_bytes(log[at..at + 16].try_into().unwrap());
        number.try_into().unwrap_or(u64::MAX)
    };
    Some(Nvme {
        failing: log[0] & KNOWN & !TEMPERATURE != 0,
        spare: Some(log[3].into()),
        used: Some(log[5].into()),
        hours: Some(number(128)),
        media_errors: Some(number(160)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drive(name: &str) -> DiskHealth {
        DiskHealth {
            drives: vec![name.into()],
            ..DiskHealth::default()
        }
    }

    #[test]
    fn several_drives_are_only_well_when_all_say_so() {
        let old = DiskHealth {
            wear_percent: Some(40),
            hours: Some(9_000),
            bad_sectors: Some(2),
            ..drive("sda")
        };
        let new = DiskHealth {
            wear_percent: Some(3),
            hours: Some(10),
            media_errors: Some(1),
            bad_sectors: Some(1),
            ..drive("nvme0n1")
        };
        let both = together(vec![Some(old.clone()), Some(new.clone())]).unwrap();
        assert_eq!(both.drives, ["sda", "nvme0n1"]);
        assert_eq!((both.wear_percent, both.hours), (Some(40), Some(9_000)));
        assert_eq!((both.media_errors, both.bad_sectors), (Some(1), Some(3)));

        assert_eq!(together(vec![Some(old.clone()), None]), None);
        assert_eq!(together(vec![None]), None);
        assert_eq!(together(Vec::new()), None);
        // Then it does not matter what the others say.
        let bad = DiskHealth {
            failing: true,
            ..new
        };
        let found = together(vec![Some(old), None, Some(bad.clone())]);
        assert_eq!(found, Some(bad));
    }

    #[test]
    fn asks_again_after_a_while_and_when_the_disks_change() {
        fn ask(disks: Vec<Devices>) -> Answer {
            let known = disks.into_iter().filter(|disk| disk[0] != "nobody");
            let known: HashMap<_, _> = known.map(|disk| (disk.clone(), drive(&disk[0]))).collect();
            (!known.is_empty()).then_some(known)
        }
        let read = |health: &mut Health, disks: &[Devices]| {
            health.refresh_with(disks.iter(), ask);
            // The answer comes with the next reading.
            let deadline = Instant::now() + Duration::from_secs(10);
            while health.answer.is_some() {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(1));
                health.refresh_with(disks.iter(), ask);
            }
        };
        let [a, b, nobody] = ["a", "b", "nobody"].map(|name| vec![name.to_owned()]);
        let mut health = Health::default();
        read(&mut health, &[Vec::new()]);
        assert_eq!(health.asked_at, None, "nothing to ask about");
        read(&mut health, &[a.clone(), Vec::new(), a.clone()]);
        assert_eq!(health.of(&a), Some(drive("a")));
        let first = health.asked_at;
        read(&mut health, std::slice::from_ref(&a));
        assert_eq!(health.asked_at, first, "not again so soon");
        read(&mut health, &[a.clone(), b.clone()]);
        assert_ne!(health.asked_at, first);
        assert_eq!(health.of(&b), Some(drive("b")));
        // UDisks2 has stopped, so what it said is no longer known.
        read(&mut health, std::slice::from_ref(&nobody));
        assert!(health.nobody_answers);
        assert_eq!((health.of(&a), health.of(&nobody)), (None, None));
    }

    #[test]
    fn reads_the_attributes_of_a_sata_drive() {
        let smart = |attributes: &[(u8, u8, u32)]| {
            let mut data = vec![0; SMART];
            data[0] = 16;
            for (index, (id, value, count)) in attributes.iter().enumerate() {
                let at = 2 + index * 12;
                data[at] = *id;
                data[at + 3] = *value;
                data[at + 5..at + 9].copy_from_slice(&count.to_le_bytes());
            }
            let sum = data.iter().fold(0_u8, |sum, byte| sum.wrapping_add(*byte));
            data[SMART - 1] = sum.wrapping_neg();
            data
        };
        let data = smart(&[
            (5, 100, 0x0007_0003),
            (9, 90, 0x0100_0000 + 41_000),
            (177, 88, 120),
            (197, 100, 2),
        ]);
        let found = parse_smart(&data, false, "Disk 1", "Samsung SSD 860").unwrap();
        let expected = DiskHealth {
            wear_percent: Some(12),
            hours: Some(41_000),
            bad_sectors: Some(5),
            ..drive("Disk 1")
        };
        assert_eq!(found, expected);
        // The same number means something else for others.
        let other = parse_smart(&data, true, "Disk 1", "KINGSTON").unwrap();
        assert_eq!((other.failing, other.wear_percent), (true, None));

        let mut broken = data;
        broken[7] ^= 1;
        assert_eq!(parse_smart(&broken, false, "Disk 1", ""), None);
        assert_eq!(parse_smart(&[0; SMART], false, "Disk 1", ""), None);
    }

    #[test]
    fn reads_the_health_log_of_a_drive() {
        let mut log = [0; LOG];
        let health = |log: &[u8]| parse_log(log).and_then(|log| log.health("Disk 0"));
        assert_eq!(health(&log), None, "an empty log is not a healthy drive");
        assert_eq!(health(&log[1..]), None);

        (log[3], log[4], log[5]) = (100, 10, 8);
        log[128..130].copy_from_slice(&17_794_u16.to_le_bytes());
        let well = DiskHealth {
            wear_percent: Some(8),
            hours: Some(17_794),
            media_errors: Some(0),
            ..drive("Disk 0")
        };
        assert_eq!(health(&log), Some(well));
        // Too hot, but not broken. Worn out, but it still works.
        (log[0], log[5]) = (0b10, 255);
        let old = health(&log).unwrap();
        assert_eq!((old.failing, old.wear_percent), (false, Some(255)));
        for warning in [0b1, 0b100, 0b1000, 0b1_0000, 0b10_0000] {
            log[0] = warning;
            assert!(health(&log).unwrap().failing);
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_system_volume_is_on_a_drive() {
        // Whatever the drive is, asking must not fail badly.
        let volume = vec![r"\\.\C:\".to_owned()];
        let answer = ask(vec![volume]).unwrap();
        assert!(answer.values().all(|health| !health.drives.is_empty()));
    }

    #[cfg(target_os = "linux")]
    mod udisks {
        use std::io;
        use std::os::unix::fs::symlink;
        use std::path::PathBuf;

        use super::super::linux::ask_with;
        use super::*;
        use crate::systemd::{pad, text};

        /// Each with the end of its path, the interface or property, and the answer.
        type Answers = Vec<(&'static str, &'static str, Vec<u8>)>;

        struct Property(&'static str, Vec<u8>, usize);

        fn whole(kind: &'static str, value: i64) -> Property {
            let bytes = value.to_le_bytes();
            let size = match kind {
                "y" => 1,
                "q" => 2,
                "x" | "t" => 8,
                _ => 4,
            };
            Property(kind, bytes[..size].to_vec(), size)
        }

        fn list(kind: &'static str, content: Vec<u8>) -> Property {
            let mut bytes = (content.len() as u32).to_le_bytes().to_vec();
            bytes.extend(content);
            Property(kind, bytes, 4)
        }

        fn warnings(all: &[&str]) -> Property {
            let mut content = Vec::new();
            all.iter().for_each(|warning| text(&mut content, warning));
            list("as", content)
        }

        fn write(body: &mut Vec<u8>, Property(kind, bytes, align): Property) {
            body.push(kind.len() as u8);
            body.extend(kind.as_bytes());
            body.push(0);
            pad(body, align);
            body.extend(bytes);
        }

        /// Of the type `a{sv}`.
        fn dictionary(all: Vec<(&str, Property)>) -> Vec<u8> {
            // The length and the gap after it, so that everything is where it will be.
            let mut body = vec![0; 8];
            for (name, property) in all {
                pad(&mut body, 8);
                text(&mut body, name);
                write(&mut body, property);
            }
            let length = body.len() as u32 - 8;
            body[..4].copy_from_slice(&length.to_le_bytes());
            body
        }

        fn words(kind: &'static str, value: &str) -> Vec<u8> {
            let mut content = Vec::new();
            text(&mut content, value);
            let mut body = Vec::new();
            write(&mut body, Property(kind, content, 4));
            body
        }

        fn nvme(critical: &[&str], updated: i64) -> Vec<u8> {
            dictionary(vec![
                ("State", Property("s", b"\x04\0\0\0live\0".to_vec(), 4)),
                ("SubsystemNQN", list("ay", b"nqn".to_vec())),
                ("ControllerID", whole("q", 1)),
                ("SmartUpdated", whole("t", updated)),
                ("SmartCriticalWarning", warnings(critical)),
                ("SmartPowerOnHours", whole("t", 17_793)),
                ("SmartSelftestPercentRemaining", whole("i", -1)),
            ])
        }

        fn nvme_attributes() -> Vec<u8> {
            dictionary(vec![
                ("avail_spare", whole("y", 100)),
                ("spare_thresh", whole("y", 10)),
                ("percent_used", whole("y", 8)),
                ("temp_sensors", list("aq", vec![1; 16])),
                ("media_errors", whole("t", 0)),
                ("warning_temp_time", whole("u", 0)),
            ])
        }

        fn ata(failing: bool, bad_sectors: i64, enabled: bool) -> Vec<u8> {
            dictionary(vec![
                ("SmartSupported", whole("b", 1)),
                ("SmartEnabled", whole("b", enabled.into())),
                ("SmartUpdated", whole("t", 1_798_577_486)),
                ("SmartFailing", whole("b", failing.into())),
                ("SmartTemperature", Property("d", vec![0; 8], 8)),
                ("SmartPowerOnSeconds", whole("t", 3600 * 41_000 + 59)),
                ("SmartNumBadSectors", whole("x", bad_sectors)),
            ])
        }

        /// Of the type `a(ysqiiixia{sv})`.
        fn ata_attributes(all: &[(&str, i32)]) -> Vec<u8> {
            let mut body = vec![0; 8];
            for (name, value) in all {
                pad(&mut body, 8);
                body.push(7);
                text(&mut body, name);
                pad(&mut body, 2);
                body.extend(3_u16.to_le_bytes());
                pad(&mut body, 4);
                for number in [*value, *value, 5] {
                    body.extend(number.to_le_bytes());
                }
                pad(&mut body, 8);
                body.extend(77_i64.to_le_bytes());
                body.extend(1_i32.to_le_bytes());
                // No extensions.
                body.extend([0; 4]);
                pad(&mut body, 8);
            }
            let length = body.len() as u32 - 8;
            body[..4].copy_from_slice(&length.to_le_bytes());
            body
        }

        /// A machine with these drives, partitions, and devices that are on others.
        struct Devices(PathBuf);

        impl Devices {
            fn new(name: &str) -> Self {
                let folder = format!("pocketop-health-{name}-{}", std::process::id());
                let path = std::env::temp_dir().join(folder);
                std::fs::create_dir_all(path.join("class")).unwrap();
                Self(path)
            }

            fn add(&self, name: &str, path: &str) -> PathBuf {
                let folder = self.0.join("devices").join(path);
                std::fs::create_dir_all(&folder).unwrap();
                symlink(&folder, self.0.join("class").join(name)).unwrap();
                folder
            }

            fn partition(&self, name: &str, drive: &str) {
                let folder = self.add(name, &format!("{drive}/{name}"));
                std::fs::write(folder.join("partition"), "1\n").unwrap();
            }

            fn on(&self, name: &str, below: &[&str]) {
                let folder = self.add(name, name).join("slaves");
                std::fs::create_dir(&folder).unwrap();
                for device in below {
                    symlink("anywhere", folder.join(device)).unwrap();
                }
            }

            fn below(&self, device: &str) -> Vec<String> {
                let mut found = Vec::new();
                drives_below(&self.0.join("class"), device, &mut found);
                found
            }
        }

        impl Drop for Devices {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }

        /// What is known about a disk on each of these devices.
        fn health(answers: &Answers, devices: &[&str]) -> Option<DiskHealth> {
            let mut answers = answers.clone();
            let body = |yes: u32| yes.to_le_bytes().to_vec();
            answers.push(("/DBus", "org.freedesktop.UDisks2", body(1)));
            asked(&answers, devices).unwrap()
        }

        /// Nothing at all without UDisks2.
        fn asked(answers: &Answers, devices: &[&str]) -> Option<Option<DiskHealth>> {
            let mut call = |path: &str, _: &str, member: &str, arguments: &[&str]| {
                assert!(
                    ["NameHasOwner", "Get", "GetAll", "SmartGetAttributes"].contains(&member),
                    "{member} can wake a drive"
                );
                let what = arguments.last().copied().unwrap_or(member);
                let mut answers = answers.iter();
                let answer = answers.find(|(end, name, _)| path.ends_with(end) && *name == what);
                // What is not there is refused.
                io::Result::Ok(answer.map(|(_, _, body)| body.clone()))
            };
            let disk: Vec<_> = devices.iter().map(|&device| device.to_owned()).collect();
            let answer = ask_with(&mut call, vec![disk.clone()], "/nowhere".as_ref());
            Some(answer.unwrap()?.remove(&disk))
        }

        const NVME: &str = "org.freedesktop.UDisks2.NVMe.Controller";
        const ATA: &str = "org.freedesktop.UDisks2.Drive.Ata";
        const ATTRIBUTES: &str = "SmartGetAttributes";

        fn with_nvme(properties: Vec<u8>, attributes: Option<Vec<u8>>) -> Answers {
            let drive = "/org/freedesktop/UDisks2/drives/MODEL_SERIAL";
            let mut answers = vec![
                ("/nvme0n1", "Drive", words("o", drive)),
                ("/MODEL_SERIAL", NVME, properties),
            ];
            let attributes = attributes.map(|all| ("/MODEL_SERIAL", ATTRIBUTES, all));
            answers.extend(attributes);
            answers
        }

        fn with_ata(properties: Vec<u8>, attributes: Vec<u8>, model: &str) -> Answers {
            vec![
                ("/sda", "Drive", words("o", "/drives/DISK_SERIAL")),
                ("/DISK_SERIAL", ATA, properties),
                ("/DISK_SERIAL", ATTRIBUTES, attributes),
                ("/DISK_SERIAL", "Model", words("s", model)),
            ]
        }

        #[test]
        fn a_healthy_nvme_drive() {
            let answers = with_nvme(nvme(&[], 1), Some(nvme_attributes()));
            let expected = DiskHealth {
                wear_percent: Some(8),
                hours: Some(17_793),
                media_errors: Some(0),
                ..drive("nvme0n1")
            };
            let found = health(&answers, &["nvme0n1"]);
            assert_eq!(found, Some(expected));
            let sent = serde_json::to_string(&found).unwrap();
            assert!(!sent.contains("SERIAL"), "{sent}");
        }

        #[test]
        fn an_nvme_drive_that_fails_or_is_only_too_hot() {
            let is_failing = |warnings: &[&str]| {
                let answers = with_nvme(nvme(warnings, 1), Some(nvme_attributes()));
                health(&answers, &["nvme0n1"]).unwrap().failing
            };
            assert!(is_failing(&["spare"]) && is_failing(&["temperature", "readonly"]));
            assert!(!is_failing(&["temperature"]));
        }

        #[test]
        fn a_sata_drive() {
            let disk = ata_attributes(&[("reallocated-sector-count", 100), ("attribute-240", 1)]);
            let found = health(
                &with_ata(ata(true, 12, true), disk.clone(), "WDC"),
                &["sda"],
            );
            let expected = DiskHealth {
                failing: true,
                hours: Some(41_000),
                bad_sectors: Some(12),
                ..drive("sda")
            };
            assert_eq!(found, Some(expected));

            let found = health(
                &with_ata(ata(false, -1, true), disk.clone(), "WDC"),
                &["sda"],
            );
            let found = found.unwrap();
            assert_eq!((found.failing, found.bad_sectors), (false, None));
            // Somebody has turned it off in the drive.
            let off = with_ata(ata(false, 0, false), disk, "WDC");
            assert_eq!(health(&off, &["sda"]), None);
        }

        #[test]
        fn the_wear_of_a_sata_ssd_is_only_taken_where_its_meaning_is_known() {
            let wear = |name, left, model| {
                let attributes = ata_attributes(&[("power-on-hours", 99), (name, left)]);
                let answers = with_ata(ata(false, 0, true), attributes, model);
                health(&answers, &["sda"]).unwrap().wear_percent
            };
            assert_eq!(
                wear("wear-leveling-count", 93, "Samsung SSD 860 EVO"),
                Some(7)
            );
            assert_eq!(wear("wear-leveling-count", 93, "Other SSD"), None);
            assert_eq!(wear("media-wearout-indicator", 60, "INTEL SSD"), Some(40));
            assert_eq!(wear("media-wearout-indicator", 200, "INTEL SSD"), None);
            assert_eq!(wear("media-wearout-indicator", -1, "INTEL SSD"), None);
        }

        #[test]
        fn what_is_not_known_is_not_healthy() {
            let well = || with_nvme(nvme(&[], 1), Some(nvme_attributes()));
            assert_eq!(asked(&Vec::new(), &["nvme0n1"]), None, "no UDisks2");
            let gone = vec![("/DBus", "org.freedesktop.UDisks2", vec![0; 4])];
            assert_eq!(asked(&gone, &["nvme0n1"]), None);

            // Refused: everything, the values, or only the method.
            assert_eq!(health(&Vec::new(), &["nvme0n1"]), None);
            assert_eq!(health(&well()[..1].to_vec(), &["nvme0n1"]), None);
            let less = health(&with_nvme(nvme(&["spare"], 1), None), &["nvme0n1"]).unwrap();
            assert_eq!((less.failing, less.wear_percent), (true, None));
            assert_eq!(less.hours, Some(17_793));

            // UDisks2 has not read the drive yet, or sends half of an answer.
            let early = with_nvme(nvme(&[], 0), Some(nvme_attributes()));
            assert_eq!(health(&early, &["nvme0n1"]), None);
            let mut cut = nvme(&[], 1);
            cut.truncate(cut.len() - 9);
            assert_eq!(health(&with_nvme(cut, None), &["nvme0n1"]), None);

            // On no drive that UDisks2 knows, such as a file, and one of two.
            let mut answers = well();
            answers.push(("/loop0", "Drive", words("o", "/")));
            assert_eq!(health(&answers, &["loop0"]), None);
            assert_eq!(health(&answers, &["loop0", "nvme0n1"]), None);
            // The same drive on two ways.
            let drive = "/org/freedesktop/UDisks2/drives/MODEL_SERIAL";
            answers.push(("/nvme1n1", "Drive", words("o", drive)));
            let found = health(&answers, &["nvme0n1", "nvme1n1"]).unwrap();
            assert_eq!(found.drives, ["nvme0n1"]);
        }

        #[test]
        fn finds_the_drives_below_partitions_luks_and_lvm() {
            let devices = Devices::new("below");
            for drive in ["sda", "sdb", "nvme0n1"] {
                devices.add(drive, drive);
            }
            devices.partition("nvme0n1p2", "nvme0n1");
            devices.partition("sda1", "sda");
            devices.partition("sda2", "sda");
            assert_eq!(devices.below("nvme0n1p2"), ["nvme0n1"]);
            assert_eq!(devices.below("sdb"), ["sdb"]);
            // LUKS on a partition, and LVM on that and on a whole drive.
            devices.on("dm-0", &["sda2"]);
            devices.on("dm-1", &["dm-0", "sdb"]);
            assert_eq!(devices.below("dm-0"), ["sda"]);
            assert_eq!(devices.below("dm-1"), ["sda", "sdb"]);
            // A RAID can have partitions of its own, and two on one drive.
            devices.on("md0", &["sda1", "sda2", "sdb"]);
            devices.partition("md0p1", "md0");
            assert_eq!(devices.below("md0p1"), ["sda", "sdb"]);
        }

        /// Only where the tests run on a system with UDisks2.
        #[test]
        fn what_udisks_says_can_be_read() {
            let blocks = std::fs::read_dir("/sys/class/block").into_iter().flatten();
            let names = blocks.flatten().map(|block| block.file_name());
            let disks = names.map(|name| vec![name.into_string().unwrap()]);
            for (disk, health) in ask(disks.collect()).unwrap_or_default() {
                assert!(!health.drives.is_empty(), "{disk:?}");
                println!("{disk:?} {health:?}");
            }
        }
    }
}
