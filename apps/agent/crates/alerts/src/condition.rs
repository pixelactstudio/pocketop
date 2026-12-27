//! The small language of `when`.

use std::fmt::Display;
use std::str::FromStr;

use pocketop_core::{Metric, Needs};

/// What a rule watches for.
#[derive(Debug, Clone, PartialEq)]
pub struct Condition {
    /// Which disk, process and so on. Each one on its own when missing.
    pub label: Option<String>,
    pub what: What,
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    /// All of them must hold for the same subject.
    Values(Vec<Test>),
    ProcessStopped,
    ServiceStopped,
    ServiceFailed,
    ContainerStopped,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Test {
    pub quantity: Quantity,
    pub compare: Compare,
    pub limit: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Compare {
    Above,
    AtLeast,
    Below,
    AtMost,
}

impl Test {
    pub fn holds(&self, value: f64) -> bool {
        match self.compare {
            Compare::Above => value > self.limit,
            Compare::AtLeast => value >= self.limit,
            Compare::Below => value < self.limit,
            Compare::AtMost => value <= self.limit,
        }
    }

    pub fn is_below(&self) -> bool {
        matches!(self.compare, Compare::Below | Compare::AtMost)
    }
}

/// A number to compare.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Quantity {
    Metric(Metric),
    ProcessCpu,
    ProcessMemory,
    ProcessMemoryPercent,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Unit {
    Percent,
    Bytes,
    Rate,
    Celsius,
    Watts,
    /// Turns per minute.
    Rpm,
    None,
}

/// Which part of an observation a condition looks at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    Readings,
    Processes,
    Services,
    Containers,
}

impl Quantity {
    fn all() -> impl Iterator<Item = Self> {
        let processes = [
            Self::ProcessCpu,
            Self::ProcessMemory,
            Self::ProcessMemoryPercent,
        ];
        Metric::ALL
            .iter()
            .copied()
            .map(Self::Metric)
            .chain(processes)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Metric(metric) => metric.name(),
            Self::ProcessCpu => "process.cpu_percent",
            Self::ProcessMemory => "process.memory_bytes",
            Self::ProcessMemoryPercent => "process.memory_percent",
        }
    }

    pub fn unit(self) -> Unit {
        let name = self.name();
        let units = [
            ("percent", Unit::Percent),
            ("bytes", Unit::Bytes),
            ("rate", Unit::Rate),
            ("celsius", Unit::Celsius),
            ("watts", Unit::Watts),
            ("rpm", Unit::Rpm),
        ];
        units
            .into_iter()
            .find(|(ending, _)| name.ends_with(ending))
            .map_or(Unit::None, |(_, unit)| unit)
    }

    /// What its labels name, such as `disk`. Nothing when there is only one reading.
    pub fn group(self) -> Option<&'static str> {
        match self {
            Self::Metric(
                Metric::CpuUsed
                | Metric::CpuLoad
                | Metric::CpuPower
                | Metric::MemoryUsed
                | Metric::MemoryBytes
                | Metric::SwapUsed,
            ) => None,
            Self::Metric(Metric::CpuCoreUsed) => Some("CPU core"),
            _ => Some(self.area()),
        }
    }

    /// The part of the name before the dot.
    pub fn area(self) -> &'static str {
        area(self.name())
    }
}

fn area(name: &str) -> &str {
    name.split('.').next().unwrap_or(name)
}

impl Condition {
    /// What the subjects of this condition are, such as `disk`. Nothing when there is only one.
    pub fn group(&self) -> Option<&'static str> {
        match &self.what {
            What::Values(tests) => tests.iter().find_map(|test| test.quantity.group()),
            What::ProcessStopped => Some("process"),
            What::ServiceStopped | What::ServiceFailed => Some("service"),
            What::ContainerStopped => Some("container"),
        }
    }

    /// The collector calls the second sensor with the same name `name #2`. What a rule says about
    /// `name` is about both.
    pub fn first_of<'a>(&self, subject: &'a str) -> &'a str {
        let sensors = Quantity::Metric(Metric::Temperature).group();
        match subject.rsplit_once(" #") {
            Some((name, number)) if self.group() == sensors && number.parse::<u32>().is_ok() => {
                name
            }
            _ => subject,
        }
    }

    pub fn part(&self) -> Part {
        match self.group() {
            Some("process") => Part::Processes,
            Some("service") => Part::Services,
            Some("container") => Part::Containers,
            _ => Part::Readings,
        }
    }

    pub fn is_stopped(&self) -> bool {
        matches!(
            self.what,
            What::ProcessStopped | What::ServiceStopped | What::ContainerStopped
        )
    }

    pub fn needs(&self) -> Needs {
        let mut needs = Needs {
            processes: self.part() == Part::Processes,
            services: self.part() == Part::Services,
            containers: self.part() == Part::Containers,
            ..Needs::default()
        };
        if let What::Values(tests) = &self.what {
            for test in tests {
                match test.quantity.area() {
                    "cpu" => needs.cpu = true,
                    "memory" | "swap" => needs.memory = true,
                    "disk" => needs.disks = true,
                    "network" => needs.networks = true,
                    "temperature" => needs.temperatures = true,
                    "gpu" => needs.gpus = true,
                    "fan" => needs.fans = true,
                    "battery" => needs.batteries = true,
                    _ => {}
                }
                // The percentage needs to know how much memory there is.
                needs.memory |= test.quantity == Quantity::ProcessMemoryPercent;
            }
        }
        needs
    }
}

impl FromStr for Condition {
    /// Says what is wrong, marks the place, and says what is possible.
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        Parser { text, at: 0 }.condition()
    }
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Parser<'a> {
    fn condition(&mut self) -> Result<Condition, String> {
        let mut label = None;
        let mut tests: Vec<Test> = Vec::new();
        loop {
            self.skip_spaces();
            let start = self.at;
            let (name, own_label) = self.name()?;
            if let Some(own_label) = own_label {
                if label.as_ref().is_some_and(|label| *label != own_label) {
                    return Err(self.problem(start, "both sides must name the same one"));
                }
                label = Some(own_label);
            }
            if ["process", "service", "container"].contains(&&*name) {
                let what = self.state(&name, start, label.is_some())?;
                self.skip_spaces();
                if !tests.is_empty() || !self.rest().is_empty() {
                    let text = "`stopped` and `failed` cannot be combined with something else";
                    return Err(self.problem(start, text));
                }
                return Ok(Condition { label, what });
            }
            let test = self.test(&name, start)?;
            if label.is_some() && test.quantity.group().is_none() && tests.is_empty() {
                let text = format!("there is only one `{name}`, so it takes no name in brackets");
                return Err(self.problem(start, text));
            }
            let group = tests.iter().find_map(|test| test.quantity.group());
            if let (Some(one), Some(other)) = (group, test.quantity.group())
                && one != other
            {
                let text = format!("a {one} and a {other} cannot be compared. Use two alerts");
                return Err(self.problem(start, text));
            }
            tests.push(test);

            self.skip_spaces();
            if self.rest().is_empty() {
                let is_low = |test: &Test| test.quantity.area() == "process" && test.is_below();
                if label.is_none() && tests.iter().any(is_low) {
                    let text = "this holds for almost every process, so say which one";
                    return Err(self.problem(0, text));
                }
                let what = What::Values(tests);
                return Ok(Condition { label, what });
            }
            let start = self.at;
            if self.take(|c| !c.is_whitespace()) != "and" {
                return Err(self.problem(start, "expected the end or `and`"));
            }
        }
    }

    /// `disk.used_percent`, `disk.used_percent["/home"]` or `process["node"].cpu_percent`.
    fn name(&mut self) -> Result<(String, Option<String>), String> {
        let start = self.at;
        let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.';
        let mut name = self.take(is_name).to_owned();
        if name.is_empty() {
            let text = "expected what to watch, such as `disk.used_percent`";
            return Err(self.problem(start, text));
        }
        let mut label = None;
        if self.rest().starts_with('[') {
            let start = self.at;
            self.at += 1;
            let quote = self.rest().chars().next().filter(|c| "\"'".contains(*c));
            let end = quote.and_then(|quote| {
                let inside = &self.rest()[1..];
                let end = inside.find(quote)?;
                inside[end + 1..].starts_with(']').then_some(end)
            });
            let Some(end) = end else {
                self.take(|c| c != ']' && !c.is_whitespace());
                self.take(|c| c == ']');
                let text = format!("write the name in quotes, such as `{name}[\"name\"]`");
                return Err(self.problem(start, text));
            };
            let inside = &self.rest()[1..=end];
            self.at += end + 3;
            if inside.is_empty() {
                return Err(self.problem(start, "the name is empty"));
            }
            label = Some(inside.to_owned());
            name.push_str(self.take(is_name));
        }
        Ok((name, label))
    }

    fn state(&mut self, name: &str, start: usize, has_label: bool) -> Result<What, String> {
        self.skip_spaces();
        let word_start = self.at;
        let what = match (name, self.take(|c| c.is_ascii_alphabetic())) {
            ("process", "stopped") => What::ProcessStopped,
            ("service", "stopped") => What::ServiceStopped,
            ("container", "stopped") => What::ContainerStopped,
            ("service", "failed") => return Ok(What::ServiceFailed),
            _ => {
                self.at = self.at.max(word_start);
                let text = format!("expected {}", possible(name));
                return Err(self.problem(word_start, text));
            }
        };
        if !has_label {
            // Most services and programs are not meant to run all the time.
            let text = format!("say which one, such as `{name}[\"nginx\"] stopped`");
            return Err(self.problem(start, text));
        }
        Ok(what)
    }

    fn test(&mut self, name: &str, start: usize) -> Result<Test, String> {
        let Some(quantity) = Quantity::all().find(|quantity| quantity.name() == name) else {
            let text = format!("unknown `{name}`. Possible: {}", possible(area(name)));
            return Err(self.problem(start, text));
        };
        self.skip_spaces();
        let start = self.at;
        let compare = match self.take(|c| "<>=!".contains(c)) {
            ">" => Compare::Above,
            ">=" => Compare::AtLeast,
            "<" => Compare::Below,
            "<=" => Compare::AtMost,
            _ => return Err(self.problem(start, "expected `>`, `>=`, `<` or `<=`")),
        };
        self.skip_spaces();
        let start = self.at;
        let number = self.take(|c| c.is_ascii_digit() || c == '.' || c == '-');
        let Ok(number) = number.parse::<f64>() else {
            return Err(self.problem(start, "expected a number"));
        };
        let end = self.at;
        self.skip_spaces();
        let mut unit = self.take(|c| c.is_alphabetic() || "%/°".contains(c));
        if unit == "and" || unit == "or" {
            unit = "";
            self.at = end;
        }
        let factor = match (quantity.unit(), unit) {
            (_, "") | (Unit::Percent, "%") => 1.0,
            (Unit::Celsius, "C" | "°C") | (Unit::Watts, "W") | (Unit::Rpm, "rpm") => 1.0,
            (Unit::Bytes, unit) => self.bytes(start, unit)?,
            (Unit::Rate, unit) => self.bytes(start, unit.trim_end_matches("/s"))?,
            _ => {
                let text = format!("`{name}` does not go with `{unit}`. Write the number alone");
                return Err(self.problem(start, text));
            }
        };
        let limit = number * factor;
        let is_share = quantity.unit() == Unit::Percent && quantity != Quantity::ProcessCpu;
        if is_share && !(0.0..=100.0).contains(&limit) {
            let text = format!("`{name}` goes from 0 to 100");
            return Err(self.problem(start, text));
        }
        Ok(Test {
            quantity,
            compare,
            limit,
        })
    }

    fn bytes(&self, start: usize, unit: &str) -> Result<f64, String> {
        let power = ["B", "KB", "MB", "GB", "TB"]
            .iter()
            .position(|name| *name == unit)
            .ok_or_else(|| {
                let text = format!("unknown unit `{unit}`. Possible: B, KB, MB, GB, TB");
                self.problem(start, text)
            })?;
        Ok(1024_f64.powi(power as i32))
    }

    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn take(&mut self, accept: impl Fn(char) -> bool) -> &'a str {
        let rest = self.rest();
        let end = rest.find(|c| !accept(c)).unwrap_or(rest.len());
        self.at += end;
        &rest[..end]
    }

    fn skip_spaces(&mut self) {
        self.take(char::is_whitespace);
    }

    /// Marks everything from `start` up to here.
    fn problem(&self, start: usize, text: impl Display) -> String {
        let before = self.text[..start].chars().count();
        let marked = self.text[start..self.at].trim_end().chars().count().max(1);
        format!(
            "{text}\n    {}\n    {}{}",
            self.text,
            " ".repeat(before),
            "^".repeat(marked)
        )
    }
}

/// Everything that can be watched in an area, or everything there is when the area is unknown.
fn possible(wanted: &str) -> String {
    let states = [
        "process[\"name\"] stopped",
        "service[\"name\"] stopped",
        "service failed",
        "container[\"name\"] stopped",
    ];
    let all: Vec<_> = Quantity::all().map(Quantity::name).chain(states).collect();
    let of_area = |name: &&str| area(name).starts_with(wanted) && !wanted.is_empty();
    let mut names: Vec<_> = all.iter().copied().filter(of_area).collect();
    if names.is_empty() {
        names = all;
    }
    format!("`{}`", names.join("`, `"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Condition {
        text.parse()
            .unwrap_or_else(|problem| panic!("{text}: {problem}"))
    }

    fn one(text: &str) -> (Option<String>, Test) {
        let condition = parse(text);
        let What::Values(tests) = condition.what else {
            panic!("{text}");
        };
        assert_eq!(tests.len(), 1, "{text}");
        (condition.label, tests[0])
    }

    #[test]
    fn every_metric_can_be_watched() {
        for metric in Metric::ALL {
            let (label, test) = one(&format!("{metric} > 5"));
            assert_eq!(label, None);
            assert_eq!(test.quantity, Quantity::Metric(*metric));
            assert!(!test.holds(5.0) && test.holds(5.1));
        }
    }

    #[test]
    fn labels_units_and_comparisons() {
        const GB: f64 = 1024.0 * 1024.0 * 1024.0;
        for (text, label, limit) in [
            ("disk.used_percent > 90", None, 90.0),
            ("disk.used_percent[\"/home\"] > 90%", Some("/home"), 90.0),
            ("disk[\"/home\"].used_percent>90", Some("/home"), 90.0),
            ("disk.used_percent['/a b'] > 90.5", Some("/a b"), 90.5),
            ("disk.free_bytes < 5GB", None, 5.0 * GB),
            ("network.down_rate >= 0.5 GB/s", None, 0.5 * GB),
            ("temperature.celsius <= -3 °C", None, -3.0),
            (
                "process[\"node\"].memory_bytes > 2GB",
                Some("node"),
                2.0 * GB,
            ),
            (
                "process.memory_bytes[\"node\"] > 2GB",
                Some("node"),
                2.0 * GB,
            ),
            ("process.cpu_percent > 300", None, 300.0),
            (
                "fan[\"nct6798 CPU Fan\"].rpm < 200 rpm",
                Some("nct6798 CPU Fan"),
                200.0,
            ),
            ("cpu.watts > 150W", None, 150.0),
        ] {
            let (found, test) = one(text);
            assert_eq!((found.as_deref(), test.limit), (label, limit), "{text}");
        }
        assert_eq!(one("cpu.load < 1").1.compare, Compare::Below);
        assert!(one("cpu.load <= 1").1.holds(1.0) && !one("cpu.load < 1").1.holds(1.0));

        let both = parse("disk.used_percent[\"/\"] > 90 and disk.free_bytes < 5GB");
        assert_eq!(both.label.as_deref(), Some("/"));
        assert!(matches!(both.what, What::Values(tests) if tests.len() == 2));
        parse("process.memory_percent > 50 and memory.used_percent > 90");
    }

    #[test]
    fn processes_and_services() {
        for (text, label, what) in [
            (
                "process[\"postgres\"] stopped",
                Some("postgres"),
                What::ProcessStopped,
            ),
            (
                "service[\"nginx\"] stopped",
                Some("nginx"),
                What::ServiceStopped,
            ),
            (
                "service[\"nginx\"] failed",
                Some("nginx"),
                What::ServiceFailed,
            ),
            ("service failed", None, What::ServiceFailed),
            (
                "container[\"shop\"] stopped",
                Some("shop"),
                What::ContainerStopped,
            ),
        ] {
            let condition = parse(text);
            assert_eq!(condition.label.as_deref(), label, "{text}");
            assert_eq!(condition.what, what, "{text}");
        }
    }

    #[test]
    fn mistakes_are_marked_and_say_what_is_possible() {
        for (text, marked, hint) in [
            ("", "", "such as `disk.used_percent`"),
            ("disk.used > 90", "disk.used", "`disk.free_bytes`"),
            ("dsk.used_percent > 90", "dsk.used_percent", "`cpu.load`"),
            ("disk.used_percent 90", "9", "`>=`"),
            ("disk.used_percent == 90", "==", "`>=`"),
            ("disk.used_percent > lots", "l", "number"),
            ("disk.used_percent > 1.2.3", "1.2.3", "number"),
            ("disk.used_percent > 90GB", "90GB", "number alone"),
            ("disk.used_percent > 900", "900", "0 to 100"),
            ("disk.free_bytes < 5GiB", "5GiB", "GB, TB"),
            ("disk.used_percent[/home] > 90", "[/home]", "quotes"),
            ("disk.used_percent[\"/home > 90", "[\"/home", "quotes"),
            ("disk.used_percent[\"\"] > 90", "[\"\"]", "empty"),
            (
                "cpu.used_percent[\"1\"] > 90",
                "cpu.used_percent[\"1\"] > 90",
                "only one",
            ),
            (
                "process stopped",
                "process stopped",
                "process[\"nginx\"] stopped",
            ),
            (
                "service stopped",
                "service stopped",
                "service[\"nginx\"] stopped",
            ),
            (
                "container[\"a\"] failed",
                "failed",
                "container[\"name\"] stopped",
            ),
            ("container stopped", "container stopped", "say which one"),
            ("service[\"é\"] missing", "missing", "service failed"),
            ("process > 5", ">", "`process.cpu_percent`"),
            (
                "process.cpu_percent < 5",
                "process.cpu_percent < 5",
                "almost every",
            ),
            ("cpu.load > 5 or cpu.load < 1", "or", "`and`"),
            ("cpu.load > 5 and", "", "such as"),
            (
                "disk.used_percent > 5 and gpu.watts > 5",
                "gpu.watts > 5",
                "two alerts",
            ),
            (
                "service failed and cpu.load > 5",
                "service failed",
                "combined",
            ),
            (
                "disk.used_percent[\"a\"] > 5 and disk.free_bytes[\"b\"] > 5",
                "disk.free_bytes[\"b\"]",
                "same one",
            ),
        ] {
            let problem = text.parse::<Condition>().unwrap_err();
            let lines: Vec<_> = problem.lines().collect();
            assert!(lines[0].contains(hint), "{problem}");
            assert_eq!(lines[1].strip_prefix("    "), Some(text));
            let under = lines[1].chars().chain([' '; 5]).zip(lines[2].chars());
            let found: String = under
                .filter(|(_, mark)| *mark == '^')
                .map(|(c, _)| c)
                .collect();
            assert_eq!(found.trim(), marked, "{problem}");
        }
    }

    #[test]
    fn needs_follow_the_condition() {
        let needs = parse("process.memory_percent > 50").needs();
        assert!(needs.processes && needs.memory && !needs.services && !needs.cpu);
        assert!(parse("service failed").needs().services);
        assert!(parse("container['a'] stopped").needs().containers);
        assert!(parse("fan.rpm < 200").needs().fans && parse("cpu.watts > 5").needs().cpu);
        assert!(parse("temperature.celsius > 90").needs().temperatures);
        let both = parse("process.cpu_percent > 5 and cpu.used_percent > 90");
        assert!(both.needs().cpu && both.needs().processes);
        assert_eq!(both.part(), Part::Processes);
    }
}
