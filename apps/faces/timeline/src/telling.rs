//! The moment that the page is about, in a few sentences: now, the one under the cursor, or a whole time
//! in the archive.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::model::{CPU, Column, DOWN, Field, Gid, MEMORY, READ, UP, WRITE};
use crate::paint::*;
use crate::parts::Canvas;
use crate::words::{self, bytes, per_second, percent, width};

/// Words with a color.
#[derive(Debug, Clone, PartialEq)]
struct Piece {
    text: String,
    color: Rgb,
    is_bold: bool,
}

#[derive(Default)]
pub struct Telling(Vec<Piece>);

impl Telling {
    fn piece(&mut self, text: impl Into<String>, color: Rgb, is_bold: bool) -> &mut Self {
        self.0.push(Piece {
            text: text.into(),
            color,
            is_bold,
        });
        self
    }

    fn say(&mut self, text: impl Into<String>) -> &mut Self {
        self.piece(text, TEXT, false)
    }

    fn strong(&mut self, text: impl Into<String>) -> &mut Self {
        self.piece(text, HIGH, true)
    }

    /// Writes it into this place, and breaks lines between words. What does not fit is left out, one
    /// sentence after the other.
    pub fn draw(&self, buf: &mut Buffer, area: Rect) {
        if area.width < 10 || area.height == 0 {
            return;
        }
        // All that one can read in this place. A sentence that is cut would only annoy.
        let mut end = self.0.len();
        while end > 0 && place(&self.0[..end], area.width).1 > area.height {
            end -= 1;
            while end > 0 && !self.0[end - 1].text.trim_end().ends_with('.') {
                end -= 1;
            }
        }
        if end == 0 {
            end = self.0.len();
        }
        for (x, y, word, piece) in place(&self.0[..end], area.width).0 {
            if y >= area.height {
                break;
            }
            let (x, y) = (area.x + x, area.y + y);
            if piece.is_bold {
                bold(buf, x, y, area.right() - x, word, piece.color);
            } else {
                put(buf, x, y, area.right() - x, word, piece.color);
            }
        }
    }
}

type Placed<'a> = Vec<(u16, u16, &'a str, &'a Piece)>;

/// Where each word goes, and how many lines that takes.
fn place(pieces: &[Piece], room: u16) -> (Placed<'_>, u16) {
    let mut all: Placed = Vec::new();
    let (mut x, mut y) = (0, 0);
    // Whether there is a space before the next word.
    let mut has_gap = false;
    for piece in pieces {
        for (n, word) in piece.text.split(' ').enumerate() {
            has_gap |= n > 0;
            if word.is_empty() {
                continue;
            }
            let long = width(word);
            let gap = u16::from(has_gap && x > 0);
            if x > 0 && x + gap + long > room {
                // What follows without a space, such as a comma, stays with its word.
                let mut from = all.len();
                if !has_gap {
                    while from > 0 && all[from - 1].1 == y {
                        from -= 1;
                        let is_start = from == 0 || {
                            let before = &all[from - 1];
                            before.1 != y || before.0 + width(before.2) < all[from].0
                        };
                        if is_start {
                            break;
                        }
                    }
                }
                (x, y) = (0, y + 1);
                for moved in &mut all[from..] {
                    (moved.0, moved.1) = (x, y);
                    x += width(moved.2);
                }
                all.push((x, y, word, piece));
            } else {
                x += gap;
                all.push((x, y, word, piece));
            }
            x += long;
            has_gap = false;
        }
    }
    (all, if pieces.is_empty() { 0 } else { y + 1 })
}

/// The programs that used the most of something, with a part of all that is worth to be named.
fn top(column: &Column, fields: &[Field], most: usize) -> Vec<(Gid, f64)> {
    let sum = |used: &[f64; 6]| fields.iter().map(|field| used[*field]).sum::<f64>();
    let whole = sum(&column.total);
    let mut all: Vec<(Gid, f64)> = column
        .groups
        .iter()
        .map(|(id, used)| (*id, sum(used)))
        .filter(|one| one.1 > whole * 0.08)
        .collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    all.truncate(most);
    all
}

impl Canvas<'_> {
    fn program(&self, telling: &mut Telling, id: Gid) {
        let group = &self.app.model.groups[id];
        telling.piece(&*group.name, name(group.hue), true);
    }

    /// Names with their numbers, such as `rustc 17%, jellyfin 13% and firefox 6.2%`.
    fn list(&self, telling: &mut Telling, all: &[(Gid, f64)], say: impl Fn(f64) -> String) {
        for (n, (id, used)) in all.iter().enumerate() {
            if n > 0 {
                telling.say(if n + 1 == all.len() { " and " } else { ", " });
            }
            self.program(telling, *id);
            telling.say(format!(" {}", say(*used)));
        }
    }

    pub fn telling(&self) -> Telling {
        let mut telling = Telling::default();
        let scene = &self.scene;
        let here = &scene.here;
        let is_moment = scene.axis.cursor.is_some();
        let cpu = here.total[CPU];
        match scene.axis.cursor {
            Some(_) => {
                let time = scene.axis.moment;
                let ago = words::exact((self.app.model.now.time - time) / 1000);
                telling
                    .strong(self.moment(time))
                    .say(format!(", {ago} ago: "));
                if !here.is_there {
                    telling.say("nothing was recorded.");
                    return telling;
                }
                telling
                    .say("the processor was ")
                    .strong(format!("{} busy", percent(cpu)));
            }
            None if scene.is_past => {
                telling
                    .say(format!("In these {} ", words::long(scene.axis.span())))
                    .say("the processor was ")
                    .strong(format!("{} busy", percent(cpu)))
                    .say(" on average");
            }
            None => {
                telling
                    .strong("Now ")
                    .say("the processor is ")
                    .strong(format!("{} busy", percent(cpu)));
            }
        }
        if let Some(lit) = self.app.lit() {
            telling.say(". ");
            self.tell_of(&mut telling, lit);
            return telling;
        }
        // One row of a narrow window holds only one name after the longer beginning.
        let is_long = is_moment || scene.is_past;
        let most = if is_long && self.sheet.area.width < 100 {
            1
        } else {
            3
        };
        let workers = top(here, &[CPU], most);
        if workers.is_empty() {
            telling.say(". ");
        } else {
            telling.say(": ");
            self.list(&mut telling, &workers, percent);
            telling.say(". ");
        }
        if !is_moment {
            self.tell_of_peak(&mut telling);
        }
        self.tell_of_flows(&mut telling);
        if is_moment && let Some(memory) = self.app.model.now.memory.as_ref() {
            let part = here.total[MEMORY] / memory.total.max(1) as f64 * 100.0;
            telling.say(format!("Memory was {} full", percent(part)));
            let most = top(here, &[MEMORY], 1);
            if !most.is_empty() {
                telling.say(", most of it ");
                self.list(&mut telling, &most, bytes);
            }
            telling.say(". ");
        }
        telling
    }

    /// When the machine had the most to do in the time in sight, and because of whom.
    fn tell_of_peak(&self, telling: &mut Telling) {
        let is_past = self.scene.is_past;
        let peak = self.scene.peak(|column| {
            if is_past {
                column.peak[CPU]
            } else {
                column.total[CPU]
            }
        });
        // Right after the start without an agent there is no past yet.
        let known = self.scene.columns.iter().filter(|column| column.is_there);
        let Some((time, value, column)) = peak.filter(|_| known.count() > 5) else {
            return;
        };
        telling
            .say("It had the most to do at ")
            .strong(self.moment(time))
            .say(format!(" with {}", percent(value)));
        if let Some((id, _)) = top(column, &[CPU], 1).first() {
            telling.say(", because of ");
            self.program(telling, *id);
        }
        telling.say(". ");
    }

    fn tell_of_flows(&self, telling: &mut Telling) {
        let here = &self.scene.here;
        let is_now = self.scene.axis.cursor.is_none() && !self.scene.is_past;
        for (fields, what, least) in [
            ([READ, WRITE], "The drives", 1e6),
            ([DOWN, UP], "The network", 2e5),
        ] {
            let all = here.total[fields[0]] + here.total[fields[1]];
            if all < least {
                continue;
            }
            let verb = match (is_now, what) {
                (false, _) => "moved",
                (_, "The drives") => "move",
                _ => "moves",
            };
            telling.say(format!("{what} {verb} {}", per_second(all)));
            if fields[0] == DOWN && !self.app.model.knows_network() {
                telling.say(", for whom only the agent knows. ");
                continue;
            }
            if let Some((id, _)) = top(here, &fields, 1).first() {
                telling.say(", most for ");
                self.program(telling, *id);
            }
            telling.say(". ");
        }
    }

    /// The picked program: its part of everything, and its own peak.
    fn tell_of(&self, telling: &mut Telling, id: Gid) {
        let used = self.scene.here.group(id);
        let is_now = self.scene.axis.cursor.is_none() && !self.scene.is_past;
        if self.app.is_part_of(id) {
            telling.say("All of ");
        }
        self.program(telling, id);
        let verb = if is_now { "uses" } else { "used" };
        telling
            .say(format!(" {verb} "))
            .strong(percent(used[CPU]))
            .say(" of it, and ")
            .strong(bytes(used[MEMORY]))
            .say(" of memory. ");
        let peak = self.scene.peak(|column| column.group(id)[CPU]);
        if let Some((time, value, _)) = peak.filter(|peak| peak.1 >= 0.1) {
            telling
                .say("It had the most to do at ")
                .strong(self.moment(time))
                .say(format!(" with {}. ", percent(value)));
        }
        let flows = [
            (used[READ] + used[WRITE], "on the drives"),
            (used[DOWN] + used[UP], "over the network"),
        ];
        let flows = flows.iter().filter(|flow| flow.0 >= 1e5);
        let flows: Vec<String> = flows
            .map(|(rate, place)| format!("{} {place}", per_second(*rate)))
            .collect();
        if !flows.is_empty() {
            let verb = if is_now { "moves" } else { "moved" };
            telling.say(format!("It {verb} {}. ", flows.join(" and ")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(telling: &Telling, room: u16) -> Vec<String> {
        let (words, count) = place(&telling.0, room);
        let mut lines = vec![String::new(); count.into()];
        for (x, y, word, _) in words {
            let line = &mut lines[usize::from(y)];
            line.push_str(&" ".repeat(usize::from(x - width(line))));
            line.push_str(word);
        }
        lines
    }

    #[test]
    fn words_break_between_lines_and_keep_their_commas() {
        let mut telling = Telling::default();
        telling
            .say("one ")
            .strong("two")
            .say(", ")
            .strong("three")
            .say(". ");
        assert_eq!(lines(&telling, 80), ["one two, three."]);
        assert_eq!(lines(&telling, 10), ["one two,", "three."]);
        // The comma does not fit any more, so its word comes along.
        assert_eq!(lines(&telling, 7), ["one", "two,", "three."]);
    }

    #[test]
    fn whole_sentences_are_left_out() {
        let mut telling = Telling::default();
        telling
            .say("One two. ")
            .say("Three ")
            .strong("four")
            .say(". ");
        let area = Rect::new(0, 0, 12, 1);
        let mut buf = Buffer::empty(area);
        telling.draw(&mut buf, area);
        let text: String = buf.content().iter().map(|cell| cell.symbol()).collect();
        assert_eq!(text.trim(), "One two.");
    }
}
