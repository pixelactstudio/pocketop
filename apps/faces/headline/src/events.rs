//! What happened, as rows that lead to their time in History.

use kit::{Event, Trouble};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, Hit};
use crate::paint::{DIM, TEXT, TICK, put};
use crate::shell::color_of;
use crate::words::date_and_time;

/// From here on, two columns of them have room.
const WIDE: u16 = 170;

/// Rows that so many events need at this width.
pub fn rows(count: usize, width: u16) -> u16 {
    let count = u16::try_from(count).unwrap_or(u16::MAX);
    count.div_ceil(if width >= WIDE { 2 } else { 1 })
}

pub fn list(app: &mut App, buf: &mut Buffer, area: Rect, events: &[Event]) {
    let columns = if area.width >= WIDE { 2 } else { 1 };
    let wide = area.width.saturating_sub((columns - 1) * 4) / columns;
    for (n, event) in (0..area.height * columns).zip(events) {
        let spot = Rect {
            x: area.x + n / area.height * (wide + 4),
            y: area.y + n % area.height,
            width: wide,
            height: 1,
        };
        let trouble = event.trouble();
        // The end of an alert matters less than its start.
        let is_over = event.kind == "alertResolved";
        let dot = match trouble {
            Trouble::None => TICK,
            _ => color_of(trouble),
        };
        put(buf, spot.x, spot.y, 1, "●", dot);
        let time = format!("{:>21}", date_and_time(event.time));
        let x = put(buf, spot.x + 2, spot.y, 22, &time, DIM) + 2;
        let color = if is_over { DIM } else { TEXT };
        put(
            buf,
            x,
            spot.y,
            spot.right().saturating_sub(x),
            &event.sentence(),
            color,
        );
        app.hit(spot, Hit::Time(event.time));
    }
}
