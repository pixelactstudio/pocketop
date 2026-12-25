//! Divides land into blocks. Knows nothing about what they are or how they look.
//!
//! A map is only good when one finds things again, so a plan is kept: blocks move when their size has
//! clearly changed, and change their order only when they no longer fit.

use std::collections::HashMap;
use std::hash::Hash;

use ratatui::layout::Rect;

use crate::paint::Spot;

/// Cells that a block needs for a name and a number.
const LEAST: f64 = 40.0;
/// More blocks than this are a pattern and no map.
const MOST: usize = 18;
/// A block is this many times as wide as it is high, in halves of a cell. Good for a name and a graph.
const SHAPE: f64 = 1.7;
const NARROW: u16 = 9;

/// Left, top, width and height, the last two of them down in halves of a cell.
type Area = [f64; 4];

/// One column of blocks at the left of wide land, or one row at the top of high land.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Strip {
    is_column: bool,
    blocks: usize,
}

/// What stands on the land beside the blocks that have a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Block<K> {
    Own(K),
    /// All that are too small for a block of their own.
    Small,
    /// What belongs to none of them.
    Rest,
}

pub struct Plan<K> {
    size: (u16, u16),
    /// In the order in which they stand, with the size that they had when they were put there.
    blocks: Vec<(Block<K>, f64)>,
    strips: Vec<Strip>,
    /// Who is in [`Block::Small`], largest first.
    pub small: Vec<K>,
}

impl<K> Default for Plan<K> {
    fn default() -> Self {
        Self {
            size: (0, 0),
            blocks: Vec::new(),
            strips: Vec::new(),
            small: Vec::new(),
        }
    }
}

impl<K: Copy + Eq + Hash> Plan<K> {
    /// Takes the sizes of now. `rest` is what belongs to nobody. `calm` says how much a block may change
    /// before it moves, as a part of itself.
    pub fn keep(&mut self, area: Rect, items: &[(K, f64)], rest: f64, calm: f64) {
        let size = (area.width, area.height);
        if size != self.size {
            *self = Self {
                size,
                ..Self::default()
            };
        }
        let new = self.sort_out(items, rest);
        let all: f64 = new.iter().map(|one| one.1).sum();
        let sizes: HashMap<Block<K>, f64> = new.iter().copied().collect();
        let is_same = new.len() == self.blocks.len()
            && self.blocks.iter().all(|one| sizes.contains_key(&one.0));
        if is_same {
            let is_near = |(block, was): &(Block<K>, f64)| {
                (sizes[block] - was).abs() <= (was * calm).max(all * calm / 12.0)
            };
            if self.blocks.iter().all(is_near) {
                return;
            }
        }
        self.reorder(new);
        for (block, size) in &mut self.blocks {
            *size = sizes[block];
        }
        let is_good = |(_, spot): &(Block<K>, Spot)| spot.width() >= NARROW && spot.halves() >= 3;
        if !is_same || !self.places(area).iter().all(is_good) {
            self.strips = cut(&self.sizes(), land(area));
        }
    }

    fn sizes(&self) -> Vec<f64> {
        self.blocks.iter().map(|one| one.1).collect()
    }

    /// Who has a block of their own. Who has one keeps it a little longer.
    fn sort_out(&mut self, items: &[(K, f64)], rest: f64) -> Vec<(Block<K>, f64)> {
        let all = items.iter().map(|one| one.1).sum::<f64>() + rest;
        let cells = f64::from(self.size.0) * f64::from(self.size.1);
        let least = all * (LEAST / cells.max(1.0)).max(0.007);
        let has_one = |key: K| self.blocks.iter().any(|one| one.0 == Block::Own(key));
        let bonus = |key: K| if has_one(key) { 1.35 } else { 1.0 };
        let mut own: Vec<(K, f64)> = items.iter().copied().filter(|one| one.1 > 0.0).collect();
        own.sort_by(|a, b| (b.1 * bonus(b.0)).total_cmp(&(a.1 * bonus(a.0))));
        let fits = own
            .iter()
            .take(MOST)
            .take_while(|(key, size)| size * bonus(*key) >= least)
            .count();
        let mut small = own.split_off(fits);
        small.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut blocks: Vec<(Block<K>, f64)> = own
            .into_iter()
            .map(|(key, size)| (Block::Own(key), size))
            .collect();
        blocks.sort_by(|a, b| b.1.total_cmp(&a.1));
        if !small.is_empty() {
            // It is there even when all of them together are too small for a block.
            let size: f64 = small.iter().map(|one| one.1).sum();
            blocks.push((Block::Small, size.max(least * 1.2)));
        }
        if rest >= least {
            blocks.push((Block::Rest, rest));
        }
        self.small = small.into_iter().map(|one| one.0).collect();
        blocks
    }

    /// Keeps the order as far as it goes. `new` is sorted.
    fn reorder(&mut self, new: Vec<(Block<K>, f64)>) {
        let place: HashMap<Block<K>, usize> = self
            .blocks
            .iter()
            .enumerate()
            .map(|(at, one)| (one.0, at))
            .collect();
        let mut old: Vec<(Block<K>, f64)> = Vec::new();
        let mut late: Vec<(Block<K>, f64)> = Vec::new();
        for one in new {
            if place.contains_key(&one.0) {
                old.push(one);
            } else {
                late.push(one);
            }
        }
        old.sort_by_key(|one| place[&one.0]);
        let is_last = |block: &Block<K>| !matches!(block, Block::Own(_));
        // Only a block that has clearly outgrown the one before it goes further to the front.
        for at in 1..old.len() {
            let mut at = at;
            while at > 0
                && !is_last(&old[at].0)
                && (is_last(&old[at - 1].0) || old[at].1 > old[at - 1].1 * 1.5)
            {
                old.swap(at, at - 1);
                at -= 1;
            }
        }
        for one in late {
            let at = if is_last(&one.0) {
                old.len()
            } else {
                let is_behind = |other: &(Block<K>, f64)| is_last(&other.0) || other.1 < one.1;
                old.iter().position(is_behind).unwrap_or(old.len())
            };
            old.insert(at, one);
        }
        // What belongs to nobody is always the last one.
        old.sort_by_key(|one| match one.0 {
            Block::Own(_) => 0,
            Block::Small => 1,
            Block::Rest => 2,
        });
        self.blocks = old;
    }

    /// Where the blocks stand, with streets between them.
    pub fn places(&self, area: Rect) -> Vec<(Block<K>, Spot)> {
        let all = divide(&self.sizes(), &self.strips, land(area));
        let edge = |value: f64, least: u16| (value.round() as u16).saturating_sub(1).max(least);
        self.blocks
            .iter()
            .zip(all)
            .map(|(one, [x, y, w, h])| {
                let (left, top) = (x.round() as u16, y.round() as u16);
                let spot = Spot {
                    left,
                    top,
                    right: edge(x + w, left).min(area.right()),
                    bottom: edge(y + h, top).min(area.bottom() * 2),
                };
                (one.0, spot)
            })
            .collect()
    }
}

/// There is a street above and below, and the last one at the right would be outside.
fn land(area: Rect) -> Area {
    [
        f64::from(area.x),
        f64::from(area.y) * 2.0 + 1.0,
        f64::from(area.width) + 1.0,
        f64::from(area.height) * 2.0 - 1.0,
    ]
}

/// Finds strips in which the blocks have good shapes.
fn cut(sizes: &[f64], [_, _, mut w, mut h]: Area) -> Vec<Strip> {
    let sum: f64 = sizes.iter().sum();
    let mut strips = Vec::new();
    if sum <= 0.0 || w <= 0.0 || h <= 0.0 {
        return strips;
    }
    let scale = w * h / sum;
    let mut rest: Vec<f64> = sizes.iter().map(|size| size * scale).collect();
    while !rest.is_empty() {
        let is_column = w >= h * 1.5;
        let along = if is_column { h } else { w };
        let worst = |row: &[f64]| {
            let deep = row.iter().sum::<f64>() / along;
            let bad = |size: &f64| {
                let long = size / deep;
                let (w, h) = if is_column {
                    (deep, long)
                } else {
                    (long, deep)
                };
                // A block that is too narrow for a name, or too low for it, is the worst.
                (w / (h * SHAPE)).max(h * SHAPE / w)
                    * (20.0 / w).max(1.0).powi(2)
                    * (4.0 / h).max(1.0).powi(2)
            };
            row.iter().map(bad).fold(0.0, f64::max)
        };
        let mut blocks = 1;
        while blocks < rest.len() && worst(&rest[..=blocks]) <= worst(&rest[..blocks]) {
            blocks += 1;
        }
        let deep = rest.drain(..blocks).sum::<f64>() / along;
        strips.push(Strip { is_column, blocks });
        if is_column {
            w -= deep;
        } else {
            h -= deep;
        }
    }
    strips
}

/// A length in parts as large as the sizes, but none below the least one as far as there is room.
fn lengths(sizes: &[f64], along: f64, least: f64) -> Vec<f64> {
    let least = least.min(along / sizes.len().max(1) as f64);
    let sum = sizes.iter().sum::<f64>().max(1e-9);
    let all: Vec<f64> = sizes.iter().map(|size| along * size / sum).collect();
    let missing: f64 = all.iter().map(|one| (least - one).max(0.0)).sum();
    let over: f64 = all.iter().map(|one| (one - least).max(0.0)).sum();
    let give = missing / over.max(1e-9);
    let fair = |one: f64| {
        if one < least {
            least
        } else {
            one - (one - least) * give
        }
    };
    all.into_iter().map(fair).collect()
}

fn divide(sizes: &[f64], strips: &[Strip], [mut x, mut y, mut w, mut h]: Area) -> Vec<Area> {
    let mut left: f64 = sizes.iter().sum();
    let mut rest = sizes;
    let mut places = Vec::new();
    for strip in strips {
        let (row, more) = rest.split_at(strip.blocks.min(rest.len()));
        rest = more;
        let sum: f64 = row.iter().sum();
        let part = if rest.is_empty() {
            1.0
        } else {
            sum / left.max(1e-9)
        };
        left -= sum;
        let mut at = 0.0;
        // With its street, a block has at least one whole row and room for a short name.
        let (low, narrow) = (4.0, f64::from(NARROW) + 1.0);
        let (all, along, least) = if strip.is_column {
            (w, h, low)
        } else {
            (h, w, narrow)
        };
        let shallow = if strip.is_column { narrow } else { low };
        let is_last = rest.is_empty() || all < shallow * 2.0;
        let deep = if is_last {
            all * part
        } else {
            (all * part).clamp(shallow, all - shallow)
        };
        for long in lengths(row, along, least) {
            places.push(if strip.is_column {
                [x, y + at, deep, long]
            } else {
                [x + at, y, long, deep]
            });
            at += long;
        }
        if strip.is_column {
            (x, w) = (x + deep, w - deep);
        } else {
            (y, h) = (y + deep, h - deep);
        }
    }
    places
}

/// Equal tiles, as many beside each other as makes them look best. Nothing when they do not fit with
/// at least `least` cells and rows. `shape` is how many times as wide as high a good one is, in cells.
/// All are equally high, so some rows can be left over.
pub fn tiles(area: Rect, number: usize, least: (u16, u16), shape: f64) -> Option<Vec<Spot>> {
    let wide = area.width + 1;
    let most = usize::from(wide / (least.0 + 1)).min(number);
    let bad = |per: usize| {
        let rows = number.div_ceil(per);
        let (w, h) = (
            f64::from(wide) / per as f64,
            f64::from(area.height) / rows as f64,
        );
        // Full rows are easier to count.
        let holes = if per * rows > number { 3.0 } else { 1.0 };
        (w / (h * shape)).max(h * shape / w) * holes
    };
    let per = (1..=most)
        .filter(|per| usize::from(area.height) >= number.div_ceil(*per) * usize::from(least.1))
        .min_by(|a, b| bad(*a).total_cmp(&bad(*b)))?;
    let rows = number.div_ceil(per);
    let edge = |at: usize| (usize::from(wide) * at / per) as u16;
    let high = area.height / rows as u16;
    // Tiles of a single row have no street between them.
    let street = u16::from(high > 1);
    let spots = (0..number).map(|n| {
        let (column, row) = (n % per, (n / per) as u16);
        Spot {
            left: area.x + edge(column),
            right: area.x + edge(column + 1) - 1,
            top: (area.y + row * high) * 2,
            bottom: (area.y + (row + 1) * high) * 2 - street,
        }
    });
    Some(spots.collect())
}

/// Shares rows out: everyone gets the least, and then all grow up to their most, by weight. What is
/// left over goes to the first one that can take it.
pub fn share(total: u16, wants: &[(u16, u16, u16)]) -> Vec<u16> {
    let mut all: Vec<u16> = Vec::new();
    let mut left = total;
    for (least, _, _) in wants {
        let own = (*least).min(left);
        all.push(if own < *least { 0 } else { own });
        left -= all[all.len() - 1];
    }
    while left > 0 {
        // Who is furthest behind its share grows next.
        let next = (0..wants.len())
            .filter(|at| all[*at] > 0 && all[*at] < wants[*at].1)
            .min_by_key(|at| u32::from(all[*at]) * 100 / u32::from(wants[*at].2.max(1)));
        let Some(next) = next else { break };
        all[next] += 1;
        left -= 1;
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect::new(3, 2, 100, 30);

    fn spots(plan: &Plan<u32>) -> Vec<(Block<u32>, Spot)> {
        plan.places(AREA)
    }

    #[test]
    fn land_is_divided_without_overlaps() {
        let sizes = [50.0, 30.0, 10.0, 6.0, 4.0];
        let area = [2.0, 8.0, 60.0, 40.0];
        let places = divide(&sizes, &cut(&sizes, area), area);
        for (size, [x, y, w, h]) in sizes.iter().zip(&places) {
            assert!((w * h - size / 100.0 * 2400.0).abs() < 0.01);
            assert!(*x >= 2.0 && *y >= 8.0 && x + w < 62.01 && y + h < 48.01);
        }
        assert!(cut(&[], [0.0; 4]).is_empty() && cut(&[0.0], area).is_empty());
    }

    #[test]
    fn blocks_stay_when_little_changes() {
        let mut plan = Plan::default();
        let mut items: Vec<(u32, f64)> = (1..12).map(|n| (n, f64::from(200 / n))).collect();
        plan.keep(AREA, &items, 60.0, 0.1);
        let before = spots(&plan);
        items[0].1 += 12.0;
        items[4].1 -= 3.0;
        plan.keep(AREA, &items, 63.0, 0.1);
        assert_eq!(spots(&plan), before);
        // One grows, and all are still in the same order.
        items[2].1 *= 1.4;
        plan.keep(AREA, &items, 63.0, 0.1);
        let after = spots(&plan);
        assert_ne!(after, before);
        let order = |all: &[(Block<u32>, Spot)]| all.iter().map(|one| one.0).collect::<Vec<_>>();
        assert_eq!(order(&after), order(&before));
    }

    #[test]
    fn small_ones_share_a_block_and_the_rest_is_last() {
        let mut plan = Plan::default();
        let mut items = vec![(1, 500.0), (2, 300.0), (3, 0.0)];
        items.extend((10..30).map(|n| (n, 1.0)));
        plan.keep(AREA, &items, 100.0, 0.1);
        let all: Vec<Block<u32>> = spots(&plan).iter().map(|one| one.0).collect();
        assert_eq!(
            all,
            [Block::Own(1), Block::Own(2), Block::Small, Block::Rest]
        );
        assert_eq!(plan.small.len(), 20);
        plan.keep(AREA, &[], 0.0, 0.1);
        assert!(spots(&plan).is_empty());
    }

    #[test]
    fn tiles_fill_their_place() {
        let all = tiles(Rect::new(0, 0, 71, 12), 32, (7, 2), 1.6).expect("they fit");
        assert_eq!(all.len(), 32);
        assert_eq!(all.iter().map(|spot| spot.right).max(), Some(71));
        assert_eq!(all.iter().map(|spot| spot.bottom).max(), Some(23));
        assert!(
            all.iter()
                .all(|spot| spot.width() >= 7 && spot.halves() == 5)
        );
        assert_eq!(tiles(Rect::new(0, 0, 40, 2), 128, (7, 1), 1.6), None);
        assert_eq!(tiles(Rect::new(0, 0, 40, 2), 0, (7, 1), 1.6), None);
    }

    #[test]
    fn rows_are_shared_by_weight() {
        assert_eq!(share(20, &[(3, 30, 1), (3, 5, 1)]), [15, 5]);
        assert_eq!(share(5, &[(3, 30, 1), (3, 5, 1)]), [5, 0]);
        assert_eq!(share(100, &[(3, 30, 1)]), [30]);
    }
}
