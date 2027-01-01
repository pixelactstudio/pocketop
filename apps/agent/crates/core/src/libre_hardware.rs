//! What LibreHardwareMonitor says, for those who run it on Windows and allow it in the config. It has a
//! driver, so it can read the sensors inside the processor, the fans and the power.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::Value;

use crate::aside::Aside;
use crate::collector::distinct;
use crate::{Fan, Temperature};

/// Where its web server is, unless somebody has changed that.
/// shortcut: always this port. Make it a setting when somebody needs another one.
const PORT: u16 = 8085;
/// Windows tries a closed port for two seconds, and every reading would wait for that.
const CONNECT: Duration = Duration::from_millis(500);
const ANSWER: Duration = Duration::from_millis(1500);
/// How long to leave it alone after it did not answer.
const PAUSE: Duration = Duration::from_secs(30);
/// Many sensors make about 200 KB. Any program could be at the other end.
const MOST: u64 = 8 << 20;

#[derive(Debug, Clone, Default)]
pub(crate) struct Found {
    pub(crate) temperatures: Vec<Temperature>,
    pub(crate) fans: Vec<Fan>,
    /// The power of the processor.
    pub(crate) watts: Option<f32>,
}

/// Another thread asks, so that nothing else waits when it hangs.
pub(crate) struct LibreHardware {
    aside: Aside<(), Result<Found, String>>,
    problem: Option<String>,
}

impl Default for LibreHardware {
    fn default() -> Self {
        let aside = Aside::new("libre-hardware", || {
            let mut failed: Option<(Instant, String)> = None;
            Box::new(move |()| {
                if let Some((at, why)) = &failed
                    && at.elapsed() < PAUSE
                {
                    return Err(why.clone());
                }
                let found = ask(PORT).and_then(|answer| parse(&answer));
                failed = found.clone().err().map(|why| (Instant::now(), why));
                found
            })
        });
        Self {
            aside,
            problem: None,
        }
    }
}

impl LibreHardware {
    pub(crate) fn read(&mut self) -> Found {
        let answer = self.aside.ask(());
        let answer = answer.unwrap_or_else(|| Err("it takes too long to answer".into()));
        self.problem = answer.as_ref().err().cloned();
        answer.unwrap_or_default()
    }

    /// Why the last reading has nothing.
    pub(crate) fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }
}

/// Gets its list of sensors as JSON.
fn ask(port: u16) -> Result<Vec<u8>, String> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let answer = || {
        let mut stream = TcpStream::connect_timeout(&address, CONNECT)?;
        stream.set_read_timeout(Some(ANSWER))?;
        stream.set_write_timeout(Some(ANSWER))?;
        let question =
            format!("GET /data.json HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
        stream.write_all(question.as_bytes())?;
        let mut answer = Vec::new();
        stream.take(MOST).read_to_end(&mut answer)?;
        Ok(answer)
    };
    let answer = answer().map_err(|error: std::io::Error| format!("{address}: {error}"))?;
    let end = answer.windows(4).position(|part| part == b"\r\n\r\n");
    let (head, body) = answer.split_at(end.map_or(answer.len(), |end| end + 4));
    let head = String::from_utf8_lossy(head);
    match head.split(' ').nth(1) {
        Some("200") => Ok(body.to_vec()),
        Some("401") => Err(format!("{address} wants a password")),
        _ => Err(format!("{address} is not LibreHardwareMonitor")),
    }
}

/// A sensor, or what has some: the computer, a part of it, or all of one kind.
#[derive(Deserialize)]
struct Node {
    #[serde(rename = "Text", default)]
    text: String,
    #[serde(rename = "HardwareId")]
    hardware: Option<String>,
    /// Such as `/amdcpu/0/temperature/2`.
    #[serde(rename = "SensorId")]
    sensor: Option<String>,
    #[serde(rename = "Type")]
    kind: Option<String>,
    /// A number, or a text with a unit up to version 0.9.6. `Value` can be in Fahrenheit.
    #[serde(rename = "RawValue")]
    value: Option<Value>,
    #[serde(rename = "Children", default)]
    children: Vec<Node>,
}

fn parse(answer: &[u8]) -> Result<Found, String> {
    let root: Node = serde_json::from_slice(answer)
        .map_err(|error| format!("its answer makes no sense: {error}"))?;
    let (mut temperatures, mut fans, mut watts) = (Vec::new(), Vec::new(), None);
    let mut left = vec![(&root, "")];
    while let Some((node, part)) = left.pop() {
        let part = match node.hardware {
            Some(_) => &node.text,
            None => part,
        };
        left.extend(node.children.iter().rev().map(|child| (child, part)));
        let (Some(id), Some(kind)) = (&node.sensor, &node.kind) else {
            continue;
        };
        let value = node.value.as_ref().and_then(number);
        match &**kind {
            "Temperature" => {
                let value = value.filter(|celsius| (0.1..150.0).contains(celsius));
                temperatures.extend(temperature(id, &node.text, part).map(|label| (label, value)));
            }
            "Fan" => fans.push((fan(id, &node.text, part), value)),
            "Power" if is_processor(id) && node.text.ends_with("Package") => {
                // It says 0 for a processor that it cannot ask, such as that of a virtual machine.
                let value = value.filter(|watts| *watts > 0.0);
                watts = value.map(|value| watts.unwrap_or(0.0) + value).or(watts);
            }
            _ => {}
        }
    }
    let temperatures = distinct(temperatures, " #").into_iter();
    let fans = distinct(fans, " ").into_iter();
    Ok(Found {
        temperatures: temperatures
            .map(|(label, celsius)| Temperature {
                label,
                celsius,
                critical: None,
            })
            .collect(),
        fans: fans
            .map(|(label, rpm)| Fan {
                label,
                rpm: rpm as u32,
            })
            .collect(),
        watts,
    })
}

/// From `45.5`, `"45.5 °C"`, or `"45,5 °C"` where people write it like that.
fn number(value: &Value) -> Option<f32> {
    let value = match value {
        Value::Number(number) => number.as_f64()? as f32,
        Value::String(text) => text.split(' ').next()?.replace(',', ".").parse().ok()?,
        _ => return None,
    };
    value.is_finite().then_some(value)
}

fn is_processor(id: &str) -> bool {
    id.starts_with("/intelcpu/") || id.starts_with("/amdcpu/")
}

/// The kind of part that a sensor belongs to, and which one of them.
fn owner(id: &str) -> (&str, &str) {
    let mut parts = id.trim_start_matches('/').split('/');
    (
        parts.next().unwrap_or_default(),
        parts.next().unwrap_or_default(),
    )
}

/// Under the name that Linux has for the same sensor, where there is one. Nothing for those that are
/// worked out from others, for limits, and for NVMe drives, which Windows tells by itself.
fn temperature(id: &str, text: &str, part: &str) -> Option<String> {
    const OTHERS: [&str; 8] = [
        "Distance to TjMax",
        "Core Max",
        "Core Average",
        "CCDs ",
        "Limit",
        "Resolution",
        "Warning",
        "Critical",
    ];
    let (kind, which) = owner(id);
    if kind == "nvme" || OTHERS.iter().any(|other| text.contains(other)) {
        return None;
    }
    let number = |before: &str| text.strip_prefix(before)?.parse::<u32>().ok();
    Some(match (kind, text) {
        ("intelcpu", "CPU Package") => format!("coretemp Package id {which}"),
        ("intelcpu", _) => match number("CPU Core #") {
            Some(core) => format!("coretemp Core {}", core.saturating_sub(1)),
            None => named("coretemp", text),
        },
        ("amdcpu", "Core (Tdie)") => "k10temp Tdie".into(),
        ("amdcpu", "Core (Tctl/Tdie)" | "Core (Tctl)" | "CPU Cores") => "k10temp Tctl".into(),
        ("amdcpu", _) => match text.strip_suffix(" (Tdie)") {
            Some(die) => named("k10temp", &die.replace("CCD", "Tccd")),
            None => named("k10temp", text),
        },
        ("gpu-amd", "GPU Core") => "amdgpu edge".into(),
        ("gpu-amd", "GPU Hot Spot") => "amdgpu junction".into(),
        ("gpu-amd", "GPU Memory") => "amdgpu mem".into(),
        ("hdd" | "ssd", "Temperature") => format!("drivetemp {part}").trim_end().to_owned(),
        ("lpc", _) => match number("Temperature #") {
            Some(sensor) => format!("{which} temp{sensor}"),
            None => named(which, text),
        },
        _ => named(driver(kind).unwrap_or(part), text),
    })
}

fn fan(id: &str, text: &str, part: &str) -> String {
    let (kind, which) = owner(id);
    let chip = match kind {
        "lpc" => which,
        _ => driver(kind).unwrap_or(part),
    };
    match text.strip_prefix("Fan #") {
        Some(number) => format!("{chip} fan{number}"),
        None => named(chip, text),
    }
}

/// What Linux calls the driver of a graphics card.
fn driver(kind: &str) -> Option<&'static str> {
    match kind {
        "gpu-amd" => Some("amdgpu"),
        "gpu-nvidia" => Some("nvidia"),
        _ if kind.starts_with("gpu-intel") => Some("i915"),
        _ => None,
    }
}

/// Without `#`, which tells two sensors with the same name apart.
fn named(owner: &str, text: &str) -> String {
    format!("{owner} {text}")
        .replace(" #", " ")
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use serde_json::json;

    use super::*;

    fn sensor(id: &str, kind: &str, text: &str, value: Value) -> Value {
        json!({"Text": text, "SensorId": id, "Type": kind, "RawValue": value, "Children": []})
    }

    fn computer(parts: &[(&str, Vec<Value>)]) -> Vec<u8> {
        let parts = parts.iter().map(|(name, sensors)| {
            let kinds = [json!({"Text": "All of one kind", "Children": sensors})];
            json!({"Text": name, "HardwareId": "/some/0", "Children": kinds})
        });
        let parts: Vec<_> = parts.collect();
        let computer = json!({"Text": "PC", "Children": parts});
        serde_json::to_vec(&json!({"Text": "Sensor", "Children": [computer]})).unwrap()
    }

    #[test]
    fn sensors_get_the_names_that_linux_has() {
        let heat = |id: &str, text: &str, value: f32| {
            sensor(id, "Temperature", text, json!(format!("{value:.1} °C")))
        };
        let answer = computer(&[
            (
                "Intel Core i5-12450HX",
                vec![
                    heat("/intelcpu/0/temperature/0", "CPU Package", 71.0),
                    heat("/intelcpu/0/temperature/1", "CPU Core #1", 70.0),
                    heat("/intelcpu/0/temperature/2", "P-Core #2", 69.0),
                    heat(
                        "/intelcpu/0/temperature/3",
                        "CPU Core #1 Distance to TjMax",
                        30.0,
                    ),
                    heat("/intelcpu/0/temperature/4", "Core Max", 71.0),
                    sensor(
                        "/intelcpu/0/power/0",
                        "Power",
                        "CPU Package",
                        json!("45,5 W"),
                    ),
                    sensor("/intelcpu/0/power/1", "Power", "CPU Cores", json!("40.0 W")),
                ],
            ),
            (
                "Nuvoton NCT6798D",
                vec![
                    heat("/lpc/nct6798d/0/temperature/1", "Temperature #1", 35.0),
                    heat("/lpc/nct6798d/0/temperature/0", "CPU Core", 60.0),
                    sensor("/lpc/nct6798d/0/fan/0", "Fan", "Fan #1", json!("940 RPM")),
                    sensor("/lpc/nct6798d/0/fan/1", "Fan", "CPU Fan", json!(1200.4)),
                    sensor("/lpc/nct6798d/0/fan/2", "Fan", "Fan #3", Value::Null),
                ],
            ),
            (
                "Radeon",
                vec![
                    heat("/gpu-amd/0/temperature/0", "GPU Core", 50.0),
                    heat("/gpu-amd/0/temperature/2", "GPU VR SoC", 48.0),
                    sensor("/gpu-amd/0/fan/0", "Fan", "GPU Fan", json!(0.0)),
                ],
            ),
            (
                "DISK 2TB",
                vec![heat("/hdd/1/temperature/0", "Temperature", 33.0)],
            ),
            (
                "DISK 2TB",
                vec![
                    heat("/hdd/2/temperature/0", "Temperature", 34.0),
                    heat("/hdd/2/temperature/11", "Critical Temperature", 60.0),
                ],
            ),
            (
                "SSD",
                vec![heat("/nvme/0/temperature/0", "Composite Temperature", 40.0)],
            ),
        ]);
        let found = parse(&answer).unwrap();
        let temperatures = found.temperatures.iter();
        let temperatures: Vec<_> = temperatures
            .map(|one| (&*one.label, one.celsius as u32))
            .collect();
        assert_eq!(
            temperatures,
            [
                ("coretemp Package id 0", 71),
                ("coretemp Core 0", 70),
                ("coretemp P-Core 2", 69),
                ("nct6798d temp1", 35),
                ("nct6798d CPU Core", 60),
                ("amdgpu edge", 50),
                ("amdgpu GPU VR SoC", 48),
                ("drivetemp DISK 2TB", 33),
                ("drivetemp DISK 2TB #2", 34),
            ]
        );
        let fans = found.fans.iter().map(|fan| (&*fan.label, fan.rpm));
        assert_eq!(
            fans.collect::<Vec<_>>(),
            [
                ("nct6798d fan1", 940),
                ("nct6798d CPU Fan", 1200),
                ("amdgpu GPU Fan", 0)
            ]
        );
        assert_eq!(found.watts, Some(45.5));
    }

    #[test]
    fn names_of_amd_processors() {
        let name = |text| temperature("/amdcpu/0/temperature/2", text, "AMD Ryzen 7 7840HS");
        assert_eq!(name("Core (Tctl/Tdie)").unwrap(), "k10temp Tctl");
        assert_eq!(name("CCD1 (Tdie)").unwrap(), "k10temp Tccd1");
        assert_eq!(name("CCDs Max (Tdie)"), None);
    }

    #[test]
    fn a_processor_that_it_cannot_ask_has_no_power() {
        let answer = br#"{"Text": "AMD EPYC 7763", "HardwareId": "/amdcpu/0", "Children": [{
            "Text": "Package", "SensorId": "/amdcpu/0/power/0", "Type": "Power", "RawValue": "0.0 W"}]}"#;
        assert_eq!(parse(answer).unwrap().watts, None);
    }

    #[test]
    fn says_why_it_has_nothing() {
        let answers = [
            ("HTTP/1.1 200 OK\r\nX: y\r\n\r\n{\"Text\":\"PC\"}", ""),
            ("HTTP/1.1 401 Unauthorized\r\n\r\n", "password"),
            ("hello", "is not LibreHardwareMonitor"),
            ("HTTP/1.1 200 OK\r\n\r\n<html>", "makes no sense"),
        ];
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            for (answer, _) in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let mut asked = [0; 512];
                let length = stream.read(&mut asked).unwrap();
                assert!(
                    asked[..length].starts_with(b"GET /data.json HTTP/1.1\r\nHost: 127.0.0.1:")
                );
                stream.write_all(answer.as_bytes()).unwrap();
            }
        });
        for (_, expected) in answers {
            let found = ask(port).and_then(|answer| parse(&answer));
            let why = found.err().unwrap_or_default();
            assert!(
                why.contains(expected) && why.is_empty() == expected.is_empty(),
                "{why}"
            );
        }
        server.join().unwrap();
        assert!(ask(port).is_err(), "nobody is there any more");
    }
}
