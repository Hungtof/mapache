use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use mapache_core::Prim;

#[derive(Clone, Debug)]
pub struct Picked {
    pub rel: Prim,
    generation: u64,
    pub rows: BTreeSet<usize>,
    anchor: usize,
    pub cursor: usize,
    pending: Option<(Vec<Option<usize>>, Instant)>,
    n: usize,
    insert: Option<usize>,
    added: Option<std::ops::Range<usize>>,
}

impl Picked {
    pub fn new(rel: Prim, generation: u64) -> Self {
        Picked { rel, generation, rows: BTreeSet::new(), anchor: 0, cursor: 0, pending: None, n: 0, insert: None, added: None }
    }

    pub fn sync(&mut self, rel: Prim, generation: u64, n: usize) {
        if rel != self.rel {
            *self = Picked::new(rel, generation);
            return;
        }
        let insert = self.insert.take();
        if generation != self.generation {
            self.generation = generation;
            match self.pending.take().filter(|(_, at)| at.elapsed() < Duration::from_secs(2)) {
                _ if insert.is_some() && n == self.n + 1 => {
                    let at = insert.unwrap_or_default();
                    self.rows = BTreeSet::from([at]);
                    (self.anchor, self.cursor) = (at, at);
                }
                Some(_) if self.added.as_ref().is_some_and(|a| n == self.n + a.len()) => {
                    let a = self.added.take().unwrap_or_default();
                    (self.anchor, self.cursor) = (a.start, a.end.saturating_sub(1));
                    self.rows = a.collect();
                }
                Some((to, _)) => {
                    let go = |i: usize| to.get(i).copied().flatten();
                    self.rows = self.rows.iter().filter_map(|&i| go(i)).collect();
                    self.anchor = go(self.anchor).unwrap_or(0);
                    self.cursor = go(self.cursor).or_else(|| self.rows.first().copied()).unwrap_or(self.cursor);
                }
                None => self.rows.clear(),
            }
            self.added = None;
        }
        self.n = n;
        self.rows.retain(|&i| i < n);
        self.cursor = self.cursor.min(n.saturating_sub(1));
        self.anchor = self.anchor.min(n.saturating_sub(1));
    }

    pub fn expect(&mut self, to: Vec<Option<usize>>) {
        self.pending = Some((to, Instant::now()));
    }

    pub fn expect_added(&mut self, at: usize, count: usize) {
        let to = (0..self.n).map(|i| Some(if i < at { i } else { i + count })).collect();
        self.expect(to);
        self.added = Some(at..at + count);
    }

    pub fn expect_insert(&mut self, at: usize) {
        self.insert = Some(at);
    }

    pub fn click(&mut self, i: usize, range: bool, toggle: bool) {
        if range {
            self.rows = span(self.anchor, i);
        } else if toggle {
            if !self.rows.remove(&i) {
                self.rows.insert(i);
            }
            self.anchor = i;
        } else {
            self.rows = BTreeSet::from([i]);
            self.anchor = i;
        }
        self.cursor = i;
    }

    pub fn menu_on(&mut self, i: usize) {
        if !self.rows.contains(&i) {
            self.click(i, false, false);
        }
    }

    pub fn step(&mut self, up: bool, extend: bool, n: usize) {
        if n == 0 {
            return;
        }
        let at = if self.rows.is_empty() { self.cursor } else if up { self.cursor.saturating_sub(1) } else { (self.cursor + 1).min(n - 1) };
        self.cursor = at;
        if extend {
            self.rows = span(self.anchor, at);
        } else {
            self.rows = BTreeSet::from([at]);
            self.anchor = at;
        }
    }

    pub fn set(&mut self, rows: &[usize]) {
        self.rows = rows.iter().copied().collect();
        if let Some(&first) = rows.first() {
            (self.anchor, self.cursor) = (first, first);
        }
    }

    pub fn all(&mut self, n: usize) {
        self.rows = (0..n).collect();
    }

    pub fn indices(&self) -> Vec<usize> {
        self.rows.iter().copied().collect()
    }
}

fn span(a: usize, b: usize) -> BTreeSet<usize> {
    (a.min(b)..=a.max(b)).collect()
}

pub fn sent_by_order(order: &[usize]) -> Vec<Option<usize>> {
    mapache_tools::members::positions(order).into_iter().map(Some).collect()
}

pub fn sent_by_removing(n: usize, gone: &[usize]) -> Vec<Option<usize>> {
    let mut k = 0;
    (0..n)
        .map(|i| {
            if gone.contains(&i) {
                None
            } else {
                k += 1;
                Some(k - 1)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mapache_core::RelIdx;

    const R: Prim = Prim::Relation(RelIdx(0));

    #[test]
    fn clicks_and_keys_pick_rows() {
        let mut p = Picked::new(R, 1);
        p.click(2, false, false);
        p.click(5, true, false);
        assert_eq!(p.indices(), [2, 3, 4, 5], "Shift: the range from the anchor");
        p.click(3, false, true);
        assert_eq!(p.indices(), [2, 4, 5], "Ctrl/Cmd: one taken out");
        p.step(false, false, 8);
        assert_eq!((p.indices(), p.cursor), (vec![4], 4));
        p.step(false, true, 8);
        p.step(false, true, 8);
        assert_eq!(p.indices(), [4, 5, 6]);
        p.step(true, false, 8);
        assert_eq!(p.indices(), [5]);
        let mut p = Picked::new(R, 1);
        p.menu_on(3);
        assert_eq!(p.indices(), [3]);
        p.click(5, true, false);
        p.menu_on(4);
        assert_eq!(p.indices(), [3, 4, 5]);
        p.menu_on(7);
        assert_eq!((p.indices(), p.cursor), (vec![7], 7));
    }

    #[test]
    fn the_pick_follows_its_own_actions_and_goes_on_others() {
        let mut p = Picked::new(R, 1);
        p.click(1, false, false);
        p.click(3, false, true);
        p.expect(sent_by_order(&mapache_tools::members::shifted(5, &[1, 3], true).unwrap()));
        p.sync(R, 2, 5);
        assert_eq!(p.indices(), [0, 2]);
        p.expect(sent_by_removing(5, &[0]));
        p.sync(R, 3, 4);
        assert_eq!(p.indices(), [1]);
        p.sync(R, 4, 5);
        assert!(p.rows.is_empty());
        p.click(0, false, false);
        p.expect_insert(1);
        p.sync(R, 5, 6);
        assert_eq!(p.indices(), [1]);
        p.expect_insert(2);
        p.sync(R, 6, 5);
        assert!(p.rows.is_empty());
        p.click(1, false, false);
        p.expect_added(2, 2);
        p.sync(R, 7, 7);
        assert_eq!((p.indices(), p.cursor), (vec![2, 3], 3));
        p.click(1, false, false);
        p.sync(Prim::Relation(RelIdx(1)), 4, 3);
        assert!(p.rows.is_empty());
    }
}
