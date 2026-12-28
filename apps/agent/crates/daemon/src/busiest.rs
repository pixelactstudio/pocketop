//! The programs that use the most, for screens that do not list all processes.

use std::cmp::Reverse;
use std::collections::HashMap;

use pocketop_core::{Busiest, Process, Program};
use pocketop_store::app_name;

/// Of each kind: CPU, memory, disk and network.
const LARGEST: usize = 6;

pub fn busiest(processes: &[Process]) -> Busiest {
    let mut index = HashMap::new();
    let mut programs: Vec<Program> = Vec::new();
    for process in processes {
        // The history has the same names.
        let name = app_name(&process.name);
        let key = (
            name,
            &process.user,
            process.service.as_ref(),
            process.container.as_ref(),
        );
        let place = *index.entry(key).or_insert_with(|| {
            programs.push(Program {
                name: name.to_owned(),
                user: process.user.to_string(),
                service: process.service.as_deref().map(str::to_owned),
                container: process.container.as_deref().map(str::to_owned),
                ..Program::default()
            });
            programs.len() - 1
        });
        let program = &mut programs[place];
        program.processes += 1;
        program.cpu += process.cpu;
        program.memory += process.memory;
        program.read_rate += process.read_rate;
        program.write_rate += process.write_rate;
        for (sum, rate) in [
            (&mut program.down_rate, process.down_rate),
            (&mut program.up_rate, process.up_rate),
        ] {
            if let Some(rate) = rate {
                *sum.get_or_insert(0.0) += rate;
            }
        }
    }

    let kinds: [fn(&Program) -> f64; 4] = [
        |program| program.cpu.into(),
        |program| program.memory as f64,
        |program| program.read_rate + program.write_rate,
        |program| program.down_rate.unwrap_or(0.0) + program.up_rate.unwrap_or(0.0),
    ];
    let mut wanted = vec![false; programs.len()];
    let mut order: Vec<usize> = (0..programs.len()).collect();
    for amount in kinds {
        order.sort_by(|a, b| amount(&programs[*b]).total_cmp(&amount(&programs[*a])));
        for place in order.iter().take(LARGEST) {
            // The first of many that do nothing says nothing.
            wanted[*place] |= amount(&programs[*place]) > 0.0;
        }
    }
    let mut wanted = wanted.into_iter();
    programs.retain(|_| wanted.next().unwrap_or(false));
    programs.sort_by_key(|program| Reverse(program.memory));
    programs.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
    Busiest {
        processes: processes.len() as u32,
        programs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_up_programs_and_takes_the_largest_of_each_kind() {
        let process = |name: &str, user: &str| Process {
            name: name.into(),
            user: user.into(),
            memory: 1,
            ..Process::default()
        };
        let mut processes: Vec<_> = (0..20)
            .map(|number| Process {
                cpu: number as f32,
                ..process(&format!("app{number}"), "me")
            })
            .collect();
        processes.extend([
            Process {
                cpu: 60.0,
                memory: 500,
                down_rate: Some(5.0),
                ..process("web", "me")
            },
            Process {
                cpu: 50.0,
                memory: 700,
                down_rate: Some(0.0),
                ..process("web", "me")
            },
            process("web", "root"),
            Process {
                write_rate: 9.0,
                ..process("kworker/3:1-events", "root")
            },
            process("kworker/u8:2", "root"),
        ]);
        let found = busiest(&processes);
        assert_eq!(found.processes, 25);
        let names: Vec<_> = found.programs.iter().map(|one| &*one.name).collect();
        assert_eq!(
            names[..6],
            ["web", "app19", "app18", "app17", "app16", "app15"]
        );
        // Six by CPU, up to six by memory, one by disk, and one by network that is there already.
        assert!((7..=12).contains(&names.len()), "{names:?}");
        let web = &found.programs[0];
        assert_eq!((web.processes, web.cpu, web.memory), (2, 110.0, 1_200));
        assert_eq!((web.down_rate, web.up_rate), (Some(5.0), None));
        let mut others = found.programs.iter();
        let kernel = others.find(|one| one.name == "kworker").unwrap();
        assert_eq!((kernel.processes, kernel.write_rate), (2, 9.0));
        assert_eq!(busiest(&[]), Busiest::default());
    }
}
