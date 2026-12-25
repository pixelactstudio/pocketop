//! What a graph shows: the programs as layers in their colors, or a single amount, and who it was in
//! words.

use std::rc::Rc;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::model::{CPU, Column, DOWN, Field, Gid, MEMORY, Model, READ, UP, Use, WRITE};
use crate::paint::*;
use crate::piles::Pile;
use crate::scene::Scene;
use crate::words::{bytes, count, per_second, percent, width};

const MEGA: f64 = 1024.0 * 1024.0;

/// A resource, which has a panel of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Cpu,
    Memory,
    Disk,
    Network,
}

impl What {
    pub fn title(self) -> &'static str {
        match self {
            Self::Cpu => "CPU",
            Self::Memory => "MEMORY",
            Self::Disk => "DISK",
            Self::Network => "NETWORK",
        }
    }

    /// The amounts that add up to it.
    pub fn fields(self) -> &'static [Field] {
        match self {
            Self::Cpu => &[CPU],
            Self::Memory => &[MEMORY],
            Self::Disk => &[READ, WRITE],
            Self::Network => &[DOWN, UP],
        }
    }

    pub fn of(self, used: &Use) -> f64 {
        self.fields().iter().map(|field| used[*field]).sum()
    }

    /// The highest value of a column. Of two ways nobody knows whether both were high at the same moment,
    /// so it is the higher one.
    pub fn peak(self, column: &Column) -> f64 {
        let ways = self.fields().iter().map(|field| column.peak[*field]);
        ways.fold(self.of(&column.total), f64::max)
    }

    /// An amount in short.
    pub fn amount(self, value: f64) -> String {
        match self {
            Self::Cpu => percent(value),
            Self::Memory => bytes(value),
            _ => per_second(value),
        }
    }

    /// Less than this is nothing.
    pub fn least(self) -> f64 {
        if self == Self::Cpu { 0.04 } else { 64.0 }
    }

    /// How high a value stands. Except for memory, small amounts keep a shape: a quarter is half of the
    /// height.
    pub fn height(self, value: f64, full: f64) -> f64 {
        let part = (value / full.max(1e-9)).clamp(0.0, 1.0);
        if self == Self::Memory {
            part
        } else {
            part.sqrt()
        }
    }

    /// What the top of a graph of the whole machine means.
    pub fn full(self, model: &Model, highest: f64) -> f64 {
        match self {
            Self::Cpu => 100.0,
            Self::Memory => memory_of(model),
            // A quiet disk or network never looks like a busy one.
            Self::Disk => round_up(highest.max(8.0 * MEGA)),
            Self::Network => round_up(highest.max(MEGA / 4.0)),
        }
    }

    /// A word of the scale, such as its middle with a half.
    pub fn scale(self, amount: f64) -> String {
        match self {
            Self::Cpu if amount < 1.0 => format!("{amount:.1}%"),
            Self::Cpu => format!("{amount:.0}%"),
            _ => bytes(amount),
        }
    }
}

fn memory_of(model: &Model) -> f64 {
    let memory = model.now.memory.as_ref();
    memory.map_or(1.0, |memory| memory.total.max(1) as f64)
}

/// A round number of bytes, so that the scale stays for a while.
pub fn round_up(amount: f64) -> f64 {
    let mut unit = 1024.0;
    while unit * 1000.0 < amount {
        unit *= 1024.0;
    }
    let steps = (0..10)
        .map(|n| f64::from(1 << n))
        .chain([1000.0])
        .map(|step| step * unit);
    steps
        .into_iter()
        .find(|step| *step >= amount)
        .unwrap_or(amount)
}

/// For each column, the programs that are large enough around it to have a shape there. The others
/// would only be specks of color, so they count with all others.
fn heavy(model: &Model, what: What, scene: &Scene, full: f64, rows: u16) -> Vec<Vec<Gid>> {
    const AROUND: usize = 12;
    let columns = &scene.columns;
    // Seconds jump more than hours. Memory is steady at any time, so a thin layer is calm there.
    let (least, once) = match (what, scene.is_past) {
        (What::Memory, false) => (1.2, 8.0),
        (What::Memory, true) => (0.9, 5.0),
        (_, false) => (1.8 + f64::from(rows) / 16.0, 6.0),
        _ => (1.6, 5.0),
    };
    // There a layer is drawn everywhere or nowhere.
    let is_steady = what == What::Memory && !scene.is_past;
    let scale = |column: &Column| {
        let whole = what.of(&column.total);
        what.height(whole, full) / whole.max(1e-9) * f64::from(rows) * 8.0
    };
    let scales: Vec<f64> = columns.iter().map(|column| scale(column)).collect();
    let mut heavy = vec![Vec::new(); columns.len()];
    let mut sizes: Vec<Option<f64>> = Vec::with_capacity(columns.len());
    for id in (0..model.groups.len()).filter(|id| model.groups[*id].hue.is_some()) {
        sizes.clear();
        // Nothing where nobody knows who it was.
        let own = columns
            .iter()
            .zip(&scales)
            .map(|(column, scale)| column.is_known.then(|| what.of(&column.group(id)) * scale));
        sizes.extend(own);
        let known = sizes.iter().flatten().count();
        let mean = sizes.iter().flatten().sum::<f64>() / known.max(1) as f64;
        let is_always = mean >= least;
        // How many columns around this one are known, and in how many it is large. One high column must
        // not give a shape to its neighbors, so it has to be large in most of them.
        let (mut near, mut large) = (0_usize, 0_usize);
        for n in 0..sizes.len() + AROUND {
            let is_large = |size: &Option<f64>| size.is_some_and(|size| size >= least);
            if let Some(size) = sizes.get(n) {
                near += usize::from(size.is_some());
                large += usize::from(is_large(size));
            }
            if let Some(size) = n.checked_sub(2 * AROUND + 1).and_then(|n| sizes.get(n)) {
                near -= usize::from(size.is_some());
                large -= usize::from(is_large(size));
            }
            let Some(at) = n.checked_sub(AROUND) else {
                continue;
            };
            let is_mostly = !is_steady && large > 0 && large >= near - near / 2;
            if is_always || is_mostly || sizes[at].is_some_and(|size| size >= once) {
                heavy[at].push(id);
            }
        }
    }
    heavy
}

/// The programs as layers of a graph. When one is picked, the others step back.
pub fn layers(
    model: &Model,
    what: What,
    scene: &Scene,
    full: f64,
    rows: u16,
    lit: Option<Gid>,
) -> Vec<Pile> {
    let heavy = heavy(model, what, scene, full, rows);
    // When no program is large enough for a layer of its own, the graph is about the whole amount.
    // Within one row there is no place for layers either.
    let highest = scene.highest(|column| what.of(&column.total));
    let is_low = what.height(highest, full) * f64::from(rows) < 1.0;
    let is_whole = is_low || heavy.iter().all(Vec::is_empty);
    let back = |color: Rgb| {
        if lit.is_some() {
            mix(color, PANEL, 0.66)
        } else {
            color
        }
    };
    let mut parts: Vec<(usize, Rgb, f64)> = Vec::new();
    let columns = scene.columns.iter().zip(&heavy);
    let pile = |(column, heavy): (&Rc<Column>, &Vec<Gid>)| {
        if !column.is_there {
            return Pile::new();
        }
        parts.clear();
        let mut others = 0.0;
        for (id, used) in &column.groups {
            let (hue, size) = (model.groups[*id].hue, what.of(used));
            match hue {
                // The picked one lies on the floor, where its shape is easy to see.
                _ if lit == Some(*id) => {
                    parts.push((0, hue.map_or(HIGH, |hue| HUES[hue]), size));
                }
                Some(hue) if heavy.contains(id) && !is_whole => {
                    parts.push((hue + 1, back(HUES[hue]), size));
                }
                _ => others += size,
            }
        }
        parts.sort_by_key(|part| part.0);
        let whole = what.of(&column.total);
        let named: f64 = parts.iter().map(|part| part.2).sum::<f64>() + others;
        let all = whole.max(named).max(1e-9);
        let tall = what.height(whole, full);
        let mut pile: Pile = parts
            .iter()
            .map(|part| (part.1, part.2 / all * tall))
            .collect();
        // The picked one is seen wherever it had something to do.
        if parts
            .first()
            .is_some_and(|part| part.0 == 0 && part.2 > what.least())
        {
            pile[0].1 = pile[0].1.max(0.125 / f64::from(rows.max(1))).min(tall);
        }
        let (others, rest) = (others / all * tall, (all - named).max(0.0) / all * tall);
        if is_whole {
            pile.push((back(FULL), others + rest));
        } else {
            pile.extend([(back(OTHER), others), (back(SYSTEM), rest)]);
        }
        pile.retain(|layer| layer.1 > 0.0);
        if pile.is_empty() {
            pile = zero();
        }
        behind(&mut pile, scene, what.height(what.peak(column), full));
        pile
    };
    columns.map(pile).collect()
}

/// The highest value of a longer time stands behind its average.
fn behind(pile: &mut Pile, scene: &Scene, peak: f64) {
    let tall: f64 = pile.iter().map(|layer| layer.1).sum();
    if scene.is_past && peak > tall {
        pile.push((PEAK, peak - tall));
    }
}

/// Nothing happened, but it was measured: a thin line.
pub fn zero() -> Pile {
    vec![(ZERO, 2e-5)]
}

/// Both ways of a drive or an adapter, one on the other. Nobody knows which programs they were.
pub fn both_ways(
    what: What,
    scene: &Scene,
    full: f64,
    of: impl Fn(&Column) -> crate::model::Part,
) -> Vec<Pile> {
    let pile = |column: &Rc<Column>| {
        if !column.is_there {
            return Pile::new();
        }
        let part = of(column);
        let whole = part.flow[0] + part.flow[1];
        let mut pile = if whole > what.least() {
            let tall = what.height(whole, full).max(2e-5);
            vec![
                (IN, part.flow[0] / whole * tall),
                (OUT, part.flow[1] / whole * tall),
            ]
        } else {
            zero()
        };
        pile.retain(|layer| layer.1 > 0.0);
        let peak = part.peak[0].max(part.peak[1]).max(whole);
        behind(&mut pile, scene, what.height(peak, full));
        pile
    };
    scene.columns.iter().map(pile).collect()
}

/// A graph of one color. Nothing where nothing is known.
pub fn plain(
    what: What,
    values: impl Iterator<Item = Option<f64>>,
    full: f64,
    color: Rgb,
) -> Vec<Pile> {
    let pile = |value: Option<f64>| match value {
        None => Pile::new(),
        Some(value) if value > what.least() => {
            vec![(color, what.height(value, full).max(2e-5))]
        }
        Some(_) => zero(),
    };
    values.map(pile).collect()
}

/// A color, its name, and how much it is.
pub type Share = (Rgb, String, f64);

/// Who it was: every program that has a color, then all others, then the rest. The most important ones come
/// first: those that use the most, and for a time in the past those with the highest peaks, because they
/// are what one sees in the graph.
pub fn who(model: &Model, what: What, scene: &Scene) -> Vec<Share> {
    let here = &scene.here;
    let is_of_time = scene.is_past && scene.axis.cursor.is_none();
    let mut all: Vec<(f64, Share)> = Vec::new();
    let (mut others, mut number, mut named) = (0.0, 0, 0.0);
    for (id, used) in &here.groups {
        let (group, size) = (&model.groups[*id], what.of(used));
        named += size;
        let rank = if is_of_time && group.hue.is_some() {
            scene.highest(|column| what.of(&column.group(*id)))
        } else {
            size
        };
        if rank <= what.least() {
            continue;
        }
        if let Some(hue) = group.hue {
            all.push((rank, (HUES[hue], group.name.to_string(), size)));
        } else {
            (others, number) = (others + size, number + 1);
        }
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut all: Vec<Share> = all.into_iter().map(|one| one.1).collect();
    if number > 0 {
        all.push((OTHER, count(number, "other", "others"), others));
    }
    let rest = what.of(&here.total) - named;
    if rest > what.of(&here.total) * 0.01 && rest > what.least() {
        let text = match what {
            What::Cpu => "kernel, short runs",
            What::Memory => "kernel, shared",
            _ => "the system",
        };
        all.push((SYSTEM, text.into(), rest));
    }
    all
}

/// Programs with their colors and what they use, one below the other. When there is no room for all, the
/// last row has the sum of those that are not named.
pub fn names(buf: &mut Buffer, area: Rect, list: &[Share], what: What) {
    let rows = usize::from(area.height);
    let named = if list.len() > rows && rows > 1 {
        rows - 1
    } else {
        rows.min(list.len())
    };
    let rest: f64 = list[named..].iter().map(|one| one.2).sum();
    let rest = (OTHER, "all others".to_owned(), rest);
    // The larger ones stand first, but what belongs to nobody stays at the end.
    let mut shown: Vec<&Share> = list[..named].iter().collect();
    let is_dull = |one: &Share| [OTHER, SYSTEM].contains(&one.0);
    shown.sort_by(|a, b| {
        let dull = is_dull(a).cmp(&is_dull(b));
        dull.then(b.2.total_cmp(&a.2))
    });
    shown.push(&rest);
    for (y, (color, name, value)) in
        (area.top()..area.bottom()).zip(shown.into_iter().take(list.len()))
    {
        // The unit of a speed is said beside the large number.
        let value = what.amount(*value).replace("/s", "");
        let room = area.width.saturating_sub(width(&value) + 3);
        dot(buf, area.x, y, "■", *color);
        put(buf, area.x + 2, y, room, name, TEXT);
        right(buf, area.right(), y, &value, HIGH);
    }
}

/// The top of the scale for the graphs of all rows of a list, so that they can be compared.
pub fn row_full(model: &Model, scene: &Scene, what: What) -> f64 {
    let most = scene.highest(|column| {
        let sizes = column.groups.iter().map(|one| what.of(&one.1));
        sizes.fold(0.0, f64::max)
    });
    let least = match what {
        What::Cpu => 4.0,
        _ => memory_of(model) / 16.0,
    };
    most.max(least)
}

/// The graph of one program in a row. Small amounts are lifted, because it is so low.
pub fn lane(scene: &Scene, what: What, used: &[Use], full: f64, color: Rgb) -> Vec<Pile> {
    // What did nothing at all has no line, or a list of them would look like ruled paper.
    if used.iter().all(|used| what.of(used) <= what.least()) {
        return Vec::new();
    }
    let lift = if what == What::Cpu { 0.36 } else { 0.55 };
    let pile = |(used, column): (&Use, &Rc<Column>)| match what.of(used) {
        _ if !column.is_there || !column.is_known => Pile::new(),
        value if value > what.least() => {
            let part = (value / full).clamp(0.0, 1.0).powf(lift);
            vec![(color, part * 0.94)]
        }
        _ => zero(),
    };
    used.iter().zip(&scene.columns).map(pile).collect()
}

/// What the memory of a program looks like beside its processor use.
pub fn deeper(color: Rgb) -> Rgb {
    mix(color, PANEL, 0.4)
}
