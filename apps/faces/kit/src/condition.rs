/// The condition of an alert rule as a person would say it. What is not known stays as it is written.
pub fn condition(when: &str, bytes: impl Fn(f64) -> String) -> String {
    let one = |part| one_condition(part, &bytes);
    let parts: Vec<String> = when.split(" and ").map(one).collect();
    let parts: Vec<&str> = parts
        .iter()
        .map(|part| &**part)
        .filter(|part| !part.is_empty())
        .collect();
    parts.join(" and ")
}

fn one_condition(part: &str, bytes: &impl Fn(f64) -> String) -> String {
    // Bytes can be written as a plain number, or with a unit.
    let amount = |limit: &str| limit.parse().map_or_else(|_| limit.into(), bytes);
    let words: Vec<&str> = part.split_whitespace().collect();
    let (metric, is_over, limit) = match words[..] {
        [metric, ">" | ">=", limit] => (metric, true, limit),
        [metric, "<" | "<=", limit] => (metric, false, limit),
        [what, event @ ("failed" | "stopped")] => {
            let (kind, name) = what.split_once('[').unwrap_or((what, ""));
            let name = name.trim_matches(['"', ']']);
            let name = if name.is_empty() {
                format!("a {kind}")
            } else {
                name.into()
            };
            return format!(
                "{name} {}",
                if event == "failed" { "fails" } else { "stops" }
            );
        }
        ["port", "opened"] => return "a program listens on a new port".into(),
        _ => return part.into(),
    };
    let than = if is_over { "more than" } else { "less than" };
    match metric {
        "disk.used_percent" => format!("a drive is {than} {limit}% full"),
        "disk.free_bytes" => format!("{than} {} is free on it", amount(limit)),
        "memory.used_percent" => format!("memory is {than} {limit}% full"),
        "swap.used_percent" => format!("swap is {than} {limit}% full"),
        "cpu.used_percent" => format!("the processor is {than} {limit}% busy"),
        "temperature.celsius" if is_over => format!("a sensor is hotter than {limit}°C"),
        "gpu.celsius" if is_over => format!("a graphics card is hotter than {limit}°C"),
        // Sensors that are broken say more than that.
        "temperature.celsius" | "gpu.celsius" => String::new(),
        "process.cpu_percent" => match limit.parse::<f64>() {
            Ok(limit) => format!("one process keeps {than} {:.0} cores busy", limit / 100.0),
            Err(_) => part.into(),
        },
        "process.memory_percent" => format!("one process has {than} {limit}% of the memory"),
        "battery.percent" => format!("the battery has {than} {limit}%"),
        "battery.discharging" => "is not charging".into(),
        "disk.failing" => "a drive says that it is failing".into(),
        "disk.wear_percent" => format!("a drive is {than} {limit}% worn"),
        "network.up_rate" => format!("{than} {}/s goes up", amount(limit)),
        "network.down_rate" => format!("{than} {}/s comes down", amount(limit)),
        _ => part.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions_in_words() {
        for (when, words) in [
            (
                "disk.used_percent > 90 and disk.free_bytes < 10GB",
                "a drive is more than 90% full and less than 10GB is free on it",
            ),
            (
                "temperature.celsius > 97 and temperature.celsius < 120",
                "a sensor is hotter than 97°C",
            ),
            ("disk.failing > 0", "a drive says that it is failing"),
            ("service[\"nginx\"] stopped", "nginx stops"),
            ("service failed", "a service fails"),
            ("container stopped", "a container stops"),
            (
                "network.up_rate > 50000000",
                "more than 50000000B/s goes up",
            ),
            ("something else", "something else"),
        ] {
            assert_eq!(condition(when, |bytes| format!("{bytes}B")), words);
        }
    }
}
