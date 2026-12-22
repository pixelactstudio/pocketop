//! Prints who uses the network, once a second: `traffic [seconds]`.

fn main() {
    let seconds = std::env::args().nth(1).and_then(|s| s.parse().ok());
    let mut meter = match pocketop_traffic::Meter::start() {
        Ok(meter) => meter,
        Err(reason) => {
            println!("{reason}");
            std::process::exit(1);
        }
    };
    for second in 1..=seconds.unwrap_or(10) {
        std::thread::sleep(std::time::Duration::from_secs(1));
        let started = std::time::Instant::now();
        let mut traffic = meter.read();
        println!("second {second}, read in {:?}", started.elapsed());
        traffic.sort_by_key(|t| std::cmp::Reverse(t.down + t.up));
        for t in traffic {
            let remote = t.remote.map_or("unknown".into(), |ip| ip.to_string());
            println!(
                "  {:>7} {remote:<40} down {:>10} up {:>10}",
                t.pid, t.down, t.up
            );
        }
    }
}
