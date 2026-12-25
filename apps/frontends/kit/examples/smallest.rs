//! The smallest frontend: `POCKETOP=target/debug/demo cargo run --example smallest`.

use kit::{App, Flow, Input, Machine, News};
use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;

struct Smallest(Machine);

impl App for Smallest {
    fn news(&mut self, news: News) -> Flow {
        if let News::Snapshot(now) = news {
            self.0.past.push(*now);
            self.0.past.remove(0);
            return Flow::Draw;
        }
        Flow::Idle
    }

    fn event(&mut self, event: Input) -> Flow {
        match event {
            Input::Key(key) if key.code == KeyCode::Char('q') => Flow::Quit,
            Input::Key(key) if key.code == KeyCode::Char('!') => panic!("on purpose"),
            Input::Resize(..) => Flow::Draw,
            _ => Flow::Idle,
        }
    }

    fn draw(&mut self, frame: &mut Frame) {
        let now = &self.0.past[self.0.past.len() - 1];
        let used = now.cpu.as_ref().map_or(0.0, |cpu| cpu.usage);
        let named = now.processes.iter().filter_map(|p| p.container.as_deref());
        let text = format!(
            "{}: {used:.1}% of the processor, {} processes, {} readings\n{:?}",
            self.0.extra.status.host_name,
            now.processes.len(),
            self.0.past.len(),
            named.collect::<std::collections::BTreeSet<_>>(),
        );
        frame.render_widget(text, frame.area());
    }
}

fn main() -> std::process::ExitCode {
    kit::run(Smallest)
}
