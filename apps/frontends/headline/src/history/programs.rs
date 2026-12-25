//! The programs of the chosen time, in the same table as on all other pages.

use kit::clock::{DAY, HOUR, MINUTE};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::picture::Picture;
use super::{READING, is_reading};
use crate::app::{App, Pick, Sort};
use crate::grid::inside;
use crate::model::{Gid, Use, What, add, count};
use crate::paint::{DIM, HIGH, bold, put};
use crate::table::{self, Line, Look, Table, Time};
use crate::words::{self, bytes, percent, rate, worked};

const NAMES: u16 = 28;

/// Without a cursor, what each one used in the whole window. With it, what each one used in the time of
/// that column.
pub fn lines(app: &App, picture: &Picture) -> Vec<Line> {
    let model = &app.model;
    let mut sums: Vec<(Gid, Use)> = Vec::new();
    if let Some(at) = picture.cursor {
        sums.clone_from(&picture.live.columns[at].groups);
    } else {
        let known = picture.live.columns.iter();
        let known: Vec<_> = known.filter(|column| column.is_known).collect();
        let seconds = picture.live.step as f64 / 1000.0;
        for (id, used) in known.iter().flat_map(|column| &column.groups) {
            let mut sum = Use::default();
            add(&mut sum, used, seconds);
            sum[1] = used[1] / known.len() as f64;
            count(&mut sums, *id, &sum);
        }
    }
    let want = app.history.past.filter.to_lowercase();
    sums.retain(|(id, _)| model.groups[*id].name.to_lowercase().contains(&want));
    match app.sort {
        Sort::Name => sums.sort_by_key(|sum| model.groups[sum.0].name.to_lowercase()),
        Sort::By(what) => sums.sort_by(|a, b| what.of(&b.1).total_cmp(&what.of(&a.1))),
        Sort::Weight => sums.sort_by(|a, b| b.1[0].total_cmp(&a.1[0])),
    }
    let line = |(id, used): (Gid, Use)| {
        let group = &model.groups[id];
        Line {
            texts: Some(numbers(&used, picture.cursor.is_none(), model.cores)),
            look: if group.hue.is_some() {
                Look::Own
            } else {
                Look::Plain
            },
            ..Line::new(Pick::Group(id), Some(id), &group.name)
        }
    };
    sums.into_iter().map(line).collect()
}

/// Processor, memory, disk and network in words: sums of a time, or what each was at a moment.
fn numbers(used: &Use, is_sum: bool, cores: usize) -> [String; 4] {
    let cpu = match used[0] {
        // Percent times seconds, back to the time of one core.
        sum if is_sum => worked(sum * 10.0 * cores as f64),
        n if n >= 0.05 => percent(n),
        _ => "0%".into(),
    };
    let amount = |n: f64| match n {
        n if n < 1.0 => "–".into(),
        n if is_sum => bytes(n),
        n => rate(n),
    };
    let memory = if used[1] >= 1.0 {
        bytes(used[1])
    } else {
        "–".into()
    };
    [
        cpu,
        memory,
        amount(What::Disk.of(used)),
        amount(What::Network.of(used)),
    ]
}

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect, picture: &Picture) {
    let lines = lines(app, picture);
    let narrow = Picture::new(app, table::graph_width(inside(area), NAMES, &[]));
    let head = if picture.cursor.is_some() {
        "cpu"
    } else {
        "cpu time"
    };
    let empty = if is_reading(app) {
        READING.into()
    } else {
        let missing = &app.history.past.missing;
        missing.or(kit::Topic::Usage, "Nobody is known for this time.")
    };
    let table = Table {
        names: NAMES,
        word: "",
        columns: &[],
        time: Time::Past(&narrow.live, [head, "memory"]),
        lines: &lines,
        empty: &empty,
    };
    table::draw(app, buf, area, table);
    let x = bold(buf, area.x + 2, area.y, 10, "PROGRAMS", HIGH);
    if let Some(at) = picture.cursor {
        let (from, to) = (picture.time(at), picture.time(at + 1));
        let text = match picture.to - picture.from {
            long if long > 200 * DAY => format!("{} – {}", words::day(from), words::day(to)),
            long if long > DAY + HOUR => format!("{} {}", words::day(from), words::hm(from)),
            _ if to - from < MINUTE => format!("at {}", words::hms(from)),
            _ => format!("{} – {}", words::hm(from), words::hm(to)),
        };
        put(buf, x + 1, area.y, NAMES - 11, &text, DIM);
    }
}
