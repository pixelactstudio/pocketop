//! What the pages of services, containers and ports share: the table, an area for what does not run,
//! and the picked row below them.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Page, Sort};
use crate::closer::{Events, Subject};
use crate::events;
use crate::grid::{Stack, inside};
use crate::look::{companions, rows_of_companions};
use crate::model::Row;
use crate::paint::{DIM, HIGH, Rgb, bold, put};
use crate::processes::fold_all;
use crate::shell::found;
use crate::table::{self, Column, Line, Table, Time};

pub struct Listing<'a> {
    pub title: &'a str,
    /// How many there are of what.
    pub counts: Vec<(usize, &'a str, Rgb)>,
    pub word: &'a str,
    pub columns: &'a [Column],
    pub lines: Vec<Line>,
    pub empty: &'a str,
    /// Rows for what does not run.
    pub rest: u16,
    /// The events that tell of these things.
    pub kind: &'static str,
}

pub fn draw(
    app: &mut App,
    buf: &mut Buffer,
    body: Rect,
    airy: bool,
    listing: &Listing,
    rest: impl Fn(&mut Buffer, Rect),
) {
    let mut stack = Stack::new(body, airy);
    let below = rows_of_companions(body);
    let gap = 1 + u16::from(airy);
    let edge = if airy { 2 } else { 1 };
    let wanted = (listing.lines.len() as u16).max(1) + 1 + gap;
    let room = stack.left() - below;
    let more = if listing.rest == 0 || body.height < 30 {
        0
    } else {
        let left = room.saturating_sub(wanted + edge);
        listing.rest.min(left.max(room / 4))
    };
    let all = if more > 0 { room - more - edge } else { room };
    // Rows that a short list does not need go to the cards below it.
    let rows = if below > 0 { all.min(wanted) } else { all };
    let area = stack.panel(buf, rows);
    counts(
        app,
        buf,
        Rect {
            height: 1,
            ..inside(area)
        },
        listing,
    );
    if app.page == Page::Containers {
        // As wide as the longer one of its two words.
        fold_all(app, buf, area.right() - 16, area.y);
    }
    let rows = Rect {
        y: area.y + gap,
        height: area.height.saturating_sub(gap),
        ..area
    };
    let table = Table {
        names: 34,
        word: listing.word,
        columns: listing.columns,
        time: Time::Live,
        lines: &listing.lines,
        empty: listing.empty,
    };
    table::draw(app, buf, rows, table);
    if more > 0 {
        let area = stack.panel(buf, more);
        rest(buf, inside(area));
    }
    if below > 0 {
        lately(app, buf, &mut stack, listing.kind, below);
        companions(app, buf, &mut stack);
    }
}

/// What happened to all that stand on this page, where the cards below do not need the room.
fn lately(app: &mut App, buf: &mut Buffer, stack: &mut Stack, kind: &'static str, below: u16) {
    const LEAST: u16 = 4;
    let spare = stack.left().saturating_sub(below + 2);
    if spare < LEAST || !app.has_agent() {
        return;
    }
    let subject = Subject {
        events: Some(Events::Lately(kind)),
        ..Subject::default()
    };
    app.lately.need(&app.api, app.model.now.time, subject);
    let found = std::mem::take(&mut app.lately.found.events);
    if !found.is_empty() {
        let wanted = events::rows(found.len(), stack.width()) + 1;
        let most = (stack.left() / 4).max(LEAST);
        let area = inside(stack.panel(buf, wanted.min(most)));
        let x = bold(buf, area.x, area.y, 30, "LATELY", HIGH) + 3;
        put(
            buf,
            x,
            area.y,
            60,
            "newest first, a click on one shows that time",
            DIM,
        );
        let rows = Rect {
            y: area.y + 1,
            height: area.height - 1,
            ..area
        };
        events::list(app, buf, rows, &found);
    }
    app.lately.found.events = found;
}

fn counts(app: &App, buf: &mut Buffer, row: Rect, listing: &Listing) {
    let mut x = bold(buf, row.x, row.y, 20, listing.title, HIGH) + 3;
    for (n, what, color) in listing.counts.iter().filter(|one| one.0 > 0) {
        let room = row.right().saturating_sub(x);
        x = put(buf, x, row.y, room, &format!("{n} {what}"), *color) + 3;
    }
    found(app, buf, x, row);
}

/// Trouble first, then like the page is sorted.
pub fn order(app: &App, lines: &mut [Line]) {
    let size = |line: &Line| {
        let of = |row: &Row| match app.sort {
            Sort::By(what) => what.of(&row.long),
            Sort::Weight => row.weight,
            Sort::Name => 0.0,
        };
        line.group.and_then(|id| app.model.row(id)).map_or(0.0, of)
    };
    lines.sort_by(|a, b| {
        let trouble = b.said.is_some().cmp(&a.said.is_some());
        trouble
            .then_with(|| size(b).total_cmp(&size(a)))
            .then_with(|| a.name.cmp(&b.name))
    });
}
