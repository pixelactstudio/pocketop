//! Graphs with one column per value and eight steps per line.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::theme;

const STEPS: [&str; 8] = ["▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
/// From the bottom of a line to its top.
const DOTS: [&str; 4] = ["⣀", "⠤", "⠒", "⠉"];

/// Least height of the bright edge of a graph, in steps.
const EDGE: usize = 5;

/// One column, with 1.0 up to the top.
pub fn draw_bar(frame: &mut Frame, area: Rect, column: u16, ratio: f64, color: Color) {
    if column >= area.width || area.height == 0 || ratio <= 0.0 {
        return;
    }
    // Something that is there never looks like nothing.
    let height = steps(ratio, usize::from(area.height) * 8).max(1);
    let edge = (height - 1) / 8;
    for line in 0..=edge {
        let y = area.bottom() - 1 - line as u16;
        let cell = &mut frame.buffer_mut()[(area.x + column, y)];
        // The light is on the edge, which is what a graph says. The area below it stays calm.
        let filled = (height - line * 8).min(8);
        let area = (height - line * 8).saturating_sub(EDGE).min(8);
        // Two colors fit into a cell only when it is full.
        if filled < 8 {
            cell.set_symbol(STEPS[filled - 1]).set_fg(color);
        } else {
            cell.set_symbol(STEPS[area - 1]).set_fg(theme::area(color));
            if area < 8 {
                cell.set_bg(color);
            }
        }
    }
}

/// A dotted line at a height, unless a bar is already there.
pub fn draw_dots(frame: &mut Frame, area: Rect, column: u16, ratio: f64, color: Color) {
    if column >= area.width || area.height == 0 || ratio <= 0.0 {
        return;
    }
    let step = steps(ratio, usize::from(area.height) * 4).max(1) - 1;
    let y = area.bottom() - 1 - (step / 4) as u16;
    let cell = &mut frame.buffer_mut()[(area.x + column, y)];
    if cell.symbol() == " " {
        cell.set_symbol(DOTS[step % 4]).set_fg(color);
    }
}

fn steps(ratio: f64, most: usize) -> usize {
    ((ratio * most as f64).round() as usize).min(most)
}

/// Shape of a load in a single character.
pub fn block(ratio: f64) -> &'static str {
    STEPS[steps(ratio, 7)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{BAD, CPU, area};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    #[test]
    fn the_edge_of_a_graph_is_bright_and_at_least_as_high_as_it_should_be() {
        let mut terminal = Terminal::new(TestBackend::new(3, 3)).unwrap();
        let frame = terminal.draw(|frame| {
            // 18, 7 and 24 of 24 steps.
            draw_bar(frame, frame.area(), 0, 0.75, CPU);
            draw_bar(frame, frame.area(), 1, 0.29, CPU);
            draw_bar(frame, frame.area(), 2, 1.0, BAD);
        });
        let buffer = frame.unwrap().buffer.clone();
        let cell = |x, y| {
            let cell = &buffer[(x, y)];
            (cell.symbol().to_owned(), cell.fg, cell.bg)
        };
        // Two steps on top, and three more in the line below.
        assert_eq!(cell(0, 0), ("▂".into(), CPU, Color::Reset));
        assert_eq!(cell(0, 1), ("▅".into(), area(CPU), CPU));
        assert_eq!(cell(0, 2), ("█".into(), area(CPU), Color::Reset));
        assert_eq!(cell(1, 1).0, " ");
        assert_eq!(cell(1, 2), ("▇".into(), CPU, Color::Reset));
        assert_eq!(cell(2, 0), ("▃".into(), area(BAD), BAD));
        assert_eq!(cell(2, 1), ("█".into(), area(BAD), Color::Reset));
    }
}
