use std::time::SystemTime;

use mapache_core::Prim;

const MAX_ENTRIES: usize = 20;
const MAX_OBJECTS: usize = 1_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Change {
    Replace,
    Refine,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub prims: Vec<Prim>,
    pub when: SystemTime,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pin {
    pub name: String,
    pub prims: Vec<Prim>,
}

#[derive(Default, Debug)]
pub struct SelectionHistory {
    pins: Vec<Pin>,
    pins_version: u64,
    entries: Vec<Entry>,
    at: usize,
    live: bool,
    left: bool,
}

impl SelectionHistory {
    pub(crate) fn record(&mut self, sel: &[Prim], change: Change) {
        let leaving = self.live && self.entries.get(self.at).is_some_and(|e| e.prims.len() > 1);
        self.left = false;
        if sel.is_empty() || sel.len() > MAX_OBJECTS {
            self.left = leaving;
            self.live = false;
            return;
        }
        if change == Change::Refine && self.live {
            let e = &mut self.entries[self.at];
            e.prims = sel.to_vec();
            e.when = SystemTime::now();
            self.trim();
            return;
        }
        if !self.entries.is_empty() {
            self.entries.truncate(self.at + 1);
        }
        self.entries.retain(|e| !same_objects(&e.prims, sel));
        self.entries.push(Entry { prims: sel.to_vec(), when: SystemTime::now() });
        self.at = self.entries.len() - 1;
        self.live = true;
        self.trim();
        self.left = leaving && self.at > 0;
    }

    fn trim(&mut self) {
        let total = |s: &Self| s.entries.iter().map(|e| e.prims.len()).sum::<usize>();
        while self.entries.len() > 1 && (self.entries.len() > MAX_ENTRIES || total(self) > MAX_OBJECTS) {
            let others = (0..self.entries.len()).filter(|&i| i != self.at);
            let single = others.clone().find(|&i| self.entries[i].prims.len() == 1);
            let i = if self.entries.len() > MAX_ENTRIES && let Some(i) = single { i } else { others.into_iter().next().expect("more than one entry") };
            self.entries.remove(i);
            if i < self.at {
                self.at -= 1;
            }
        }
    }

    pub(crate) fn step(&mut self, back: bool, alive: &dyn Fn(Prim) -> bool) -> Option<Vec<Prim>> {
        loop {
            let target = match (back, self.live) {
                (true, true) => self.at.checked_sub(1)?,
                (true, false) => self.at.min(self.entries.len().checked_sub(1)?),
                (false, true) => Some(self.at + 1).filter(|&i| i < self.entries.len())?,
                (false, false) => return None,
            };
            let kept: Vec<Prim> = self.entries[target].prims.iter().copied().filter(|&p| alive(p)).collect();
            if !kept.is_empty() {
                self.at = target;
                self.live = true;
                self.left = false;
                return Some(kept);
            }
            self.entries.remove(target);
            if target < self.at {
                self.at -= 1;
            } else if target == self.at {
                if self.at == 0 {
                    return None;
                }
                self.at -= 1;
            }
        }
    }

    pub(crate) fn restore(&mut self, index: usize, alive: &dyn Fn(Prim) -> bool) -> Option<Vec<Prim>> {
        let i = self.entries.len().checked_sub(index + 1)?;
        let kept: Vec<Prim> = self.entries[i].prims.iter().copied().filter(|&p| alive(p)).collect();
        if kept.is_empty() {
            return None;
        }
        self.at = i;
        self.live = true;
        self.left = false;
        Some(kept)
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().rev()
    }

    pub fn current(&self) -> Option<usize> {
        self.live.then(|| self.entries.len() - 1 - self.at)
    }

    pub fn previous(&self) -> Option<&Entry> {
        if self.live { self.at.checked_sub(1).map(|i| &self.entries[i]) } else { self.entries.get(self.at) }
    }

    pub fn has_next(&self) -> bool {
        self.live && self.at + 1 < self.entries.len()
    }

    pub fn take_left(&mut self) -> bool {
        std::mem::take(&mut self.left)
    }

    pub fn pins(&self) -> &[Pin] {
        &self.pins
    }

    pub fn pins_version(&self) -> u64 {
        self.pins_version
    }

    pub(crate) fn set_pins(&mut self, pins: Vec<Pin>) {
        self.pins = pins;
        self.pins_version += 1;
    }

    pub(crate) fn pin(&mut self, prims: Vec<Prim>, name: Option<String>) -> usize {
        self.pins_version += 1;
        if let Some(i) = self.pins.iter().position(|p| same_objects(&p.prims, &prims)) {
            if let Some(name) = name {
                self.pins[i].name = name;
            }
            return i;
        }
        self.pins.push(Pin { name: name.unwrap_or_default(), prims });
        self.pins.len() - 1
    }

    pub(crate) fn unpin(&mut self, index: usize) -> bool {
        self.pins_version += 1;
        (index < self.pins.len()).then(|| self.pins.remove(index)).is_some()
    }

    pub(crate) fn rename_pin(&mut self, index: usize, name: String) -> bool {
        self.pins_version += 1;
        self.pins.get_mut(index).map(|p| p.name = name).is_some()
    }
}

pub fn same_objects(a: &[Prim], b: &[Prim]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    if a == b {
        return true;
    }
    let (mut a, mut b) = (a.to_vec(), b.to_vec());
    a.sort_unstable();
    b.sort_unstable();
    a == b
}

#[cfg(test)]
mod tests {
    use super::*;
    use mapache_core::NodeIdx;

    fn n(i: u32) -> Prim {
        Prim::Node(NodeIdx(i))
    }

    fn ns(ids: &[u32]) -> Vec<Prim> {
        ids.iter().map(|&i| n(i)).collect()
    }

    const ALL: &dyn Fn(Prim) -> bool = &|_| true;

    #[test]
    fn a_selection_built_click_by_click_is_one_entry() {
        let mut h = SelectionHistory::default();
        h.record(&ns(&[1]), Change::Replace);
        h.record(&ns(&[1, 2]), Change::Refine);
        h.record(&ns(&[1, 2, 3]), Change::Refine);
        h.record(&ns(&[2]), Change::Replace);
        assert!(h.take_left());
        assert!(!h.take_left());
        assert_eq!(h.step(true, ALL), Some(ns(&[1, 2, 3])));
        assert_eq!(h.step(true, ALL), None);
        assert_eq!(h.step(false, ALL), Some(ns(&[2])));
        assert_eq!(h.step(false, ALL), None);
    }

    #[test]
    fn back_after_clearing_brings_the_one_cleared() {
        let mut h = SelectionHistory::default();
        h.record(&ns(&[1]), Change::Replace);
        h.record(&ns(&[2, 3]), Change::Replace);
        h.record(&[], Change::Replace);
        assert!(h.take_left());
        assert_eq!(h.current(), None);
        assert_eq!(h.previous().map(|e| e.prims.clone()), Some(ns(&[2, 3])));
        assert_eq!(h.step(false, ALL), None);
        assert_eq!(h.step(true, ALL), Some(ns(&[2, 3])));
        assert_eq!(h.step(true, ALL), Some(ns(&[1])));
        h.record(&ns(&[4]), Change::Replace);
        assert!(!h.take_left());
    }

    #[test]
    fn a_new_selection_after_going_back_drops_those_ahead() {
        let mut h = SelectionHistory::default();
        for i in 1..=3 {
            h.record(&ns(&[i]), Change::Replace);
        }
        h.step(true, ALL);
        h.step(true, ALL);
        h.record(&ns(&[9]), Change::Replace);
        let all: Vec<Vec<Prim>> = h.entries().map(|e| e.prims.clone()).collect();
        assert_eq!(all, [ns(&[9]), ns(&[1])]);
        h.record(&ns(&[1]), Change::Replace);
        assert_eq!(h.entries().count(), 2);
        assert_eq!(h.current(), Some(0));
        h.record(&ns(&[5, 6]), Change::Replace);
        h.record(&ns(&[6, 5]), Change::Replace);
        assert_eq!(h.entries().count(), 3);
    }

    #[test]
    fn deleted_objects_are_left_out_and_empty_entries_dropped() {
        let mut h = SelectionHistory::default();
        h.record(&ns(&[1, 2]), Change::Replace);
        h.record(&ns(&[3]), Change::Replace);
        h.record(&ns(&[4]), Change::Replace);
        let alive = |p: Prim| p != n(2) && p != n(3);
        assert_eq!(h.step(true, &alive), Some(ns(&[1])));
        assert_eq!(h.entries().count(), 2);
        assert_eq!(h.step(false, &alive), Some(ns(&[4])));
        assert_eq!(h.restore(1, &alive), Some(ns(&[1])));
        assert_eq!(h.restore(5, &alive), None);
    }

    #[test]
    fn pins_stay_and_pinning_again_keeps_the_place() {
        let mut h = SelectionHistory::default();
        assert_eq!(h.pin(ns(&[1, 2]), None), 0);
        assert_eq!(h.pin(ns(&[3]), Some("Plaza".into())), 1);
        assert_eq!(h.pin(ns(&[1, 2]), None), 0);
        assert_eq!(h.pin(ns(&[2, 1]), Some("Arroyo".into())), 0);
        assert_eq!(h.pins().iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Arroyo", "Plaza"]);
        for i in 0..30 {
            h.record(&ns(&[i]), Change::Replace);
        }
        assert_eq!(h.pins().len(), 2);
        assert!(h.rename_pin(1, "Sol".into()));
        assert!(!h.rename_pin(2, "x".into()));
        assert!(h.unpin(0));
        assert!(!h.unpin(1));
        assert_eq!(h.pins(), [Pin { name: "Sol".into(), prims: ns(&[3]) }]);
    }

    #[test]
    fn kept_within_its_limits() {
        let mut h = SelectionHistory::default();
        h.record(&ns(&[100, 101]), Change::Replace);
        for i in 0..30 {
            h.record(&ns(&[i]), Change::Replace);
        }
        assert_eq!(h.entries().count(), MAX_ENTRIES);
        assert_eq!(h.entries().next().map(|e| e.prims.clone()), Some(ns(&[29])));
        assert_eq!(h.entries().last().map(|e| e.prims.clone()), Some(ns(&[100, 101])));
        let big: Vec<Prim> = (0..MAX_OBJECTS as u32 + 1).map(n).collect();
        h.record(&big, Change::Replace);
        assert_eq!(h.entries().count(), MAX_ENTRIES);
        assert_eq!(h.step(true, ALL), Some(ns(&[29])));
    }
}
