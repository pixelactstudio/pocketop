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

/// Up to four dots from the bottom of a line, for the left and the right half of a character.
const LEFT: [u32; 5] = [0, 0x40, 0x44, 0x46, 0x47];
const RIGHT: [u32; 5] = [0, 0x80, 0xa0, 0xb0, 0xb8];

/// A line with two readings per column, in dots, with the newest first and on the right. The color is
/// for the higher one of the two.
pub fn draw_dotted(
    frame: &mut Frame,
    line: Rect,
    mut values: impl Iterator<Item = Option<f64>>,
    color: impl Fn(f64) -> Color,
) {
    for x in (line.left()..line.right()).rev() {
        let right = values.next().flatten();
        let pair = [values.next().flatten(), right];
        // Something that is there never looks like nothing.
        let [left, right] = pair.map(|value| value.map_or(0, |value| steps(value, 4).max(1)));
        let shape = LEFT[left] | RIGHT[right];
        if shape > 0 {
            let highest = pair.into_iter().flatten().fold(0.0, f64::max);
            let symbol = char::from_u32(0x2800 + shape).unwrap_or(' ');
            let cell = &mut frame.buffer_mut()[(x, line.y)];
            cell.set_char(symbol).set_fg(color(highest));
        }
    }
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
    fn dots_have_two_readings_per_column() {
        let mut terminal = Terminal::new(TestBackend::new(3, 1)).unwrap();
        let frame = terminal.draw(|frame| {
            // The newest comes first: full, half, almost nothing, and one that is not there.
            let values = [Some(1.0), Some(0.5), Some(0.001), None].into_iter();
            draw_dotted(frame, frame.area(), values, |_| CPU);
        });
        let buffer = frame.unwrap().buffer.clone();
        let line = (0..3).map(|x| buffer[(x, 0)].symbol()).collect::<String>();
        assert_eq!(line, " ⢀⣼");
    }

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
