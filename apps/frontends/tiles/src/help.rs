//! All keys on one sheet.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::App;
use crate::paint::{HIGH, bold, put};
use crate::sheet::sheet;
use crate::tile::{Tone, across};

type Keys = &'static [(&'static str, &'static str)];

// Short enough for half of a window with 80 columns.
const GROUPS: [(&str, Keys); 4] = [
    (
        "Everywhere",
        &[
            ("1 to 9, 0", "open the tile with it"),
            ("G", "graphics"),
            ("T", "temperature"),
            ("B", "battery"),
            ("Tab", "the next tile or page"),
            ("Esc", "back, at last to home"),
            ("d D", "next drive, previous"),
            ("n N", "next adapter, previous"),
            ("v", "virtual adapters"),
            ("/", "find by name or number"),
            ("?", "these keys"),
            ("q", "quit"),
        ],
    ),
    (
        "Home",
        &[("← ↑ ↓ →", "choose a tile"), ("Enter", "open it")],
    ),
    (
        "Lists",
        &[
            ("↑ ↓", "pick a row"),
            ("Enter", "open it, switch a rule"),
            ("Space ← →", "fold a group, any row"),
            ("a", "fold or unfold all"),
            ("g t l", "groups, tree or list"),
            ("s S", "sort by something else"),
            ("x", "end a process"),
            ("r", "restart a service"),
            ("", "both ask first"),
        ],
    ),
    (
        "History",
        &[
            ("+ - a", "shorter, longer, all"),
            ("[ ]", "earlier, later"),
            ("← →", "cursor, Shift is faster"),
            ("c", "calendar: day to year"),
            ("e E", "event before, after"),
            ("p", "the highest peak"),
            ("o", "only problems"),
            ("0", "back to now"),
        ],
    ),
];

const MOUSE: [&str; 2] = [
    "Everything that looks like a control can be clicked.",
    "A click on a graph shows that time in History.",
];

pub fn draw(app: &mut App, buf: &mut Buffer, area: Rect) {
    let tone = Tone::NEUTRAL;
    let has_room = area.height >= 26;
    let inner = sheet(app, buf, area, 84, 26, tone);
    let columns: &[&[usize]] = &[&[0, 1], &[2, 3]];
    let places = across(inner, 3, &[1, 1]);
    for (place, groups) in places.into_iter().zip(columns) {
        let mut y = place.y;
        for group in *groups {
            let (name, keys) = GROUPS[*group];
            if y >= place.bottom() {
                break;
            }
            bold(buf, place.x, y, place.width, name, tone.light);
            y += 1;
            for (key, what) in keys {
                if y >= place.bottom() {
                    break;
                }
                bold(buf, place.x, y, 11, key, HIGH);
                put(
                    buf,
                    place.x + 11,
                    y,
                    place.width.saturating_sub(11),
                    what,
                    tone.dim(),
                );
                y += 1;
            }
            y += 1;
        }
    }
    if has_room {
        for (y, text) in (inner.bottom() - 2..).zip(MOUSE) {
            put(buf, inner.x, y, inner.width, text, tone.light);
        }
    }
}
