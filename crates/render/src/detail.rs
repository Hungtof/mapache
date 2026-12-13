use crate::style::{layer, layer_max_scale, LAYERS};

const FEW: f64 = 50_000.0;
const DENSE: f64 = 0.5;
const STAYS: f64 = 1.25;

const ORDER: [u8; 10] = [layer::SECONDARY, layer::RAIL, layer::WATER, layer::MINOR, layer::PATH, layer::CROSSING, layer::STREAM, layer::LANDUSE, layer::OTHER, layer::BUILDING];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Detail {
    pub shown: u32,
    pub hidden: u32,
}

impl Detail {
    pub(crate) fn of(chunks: impl Iterator<Item = ([f64; 4], [u32; LAYERS])>, view: [f64; 4], meters_per_point: f64, before: Detail) -> Detail {
        let mut drawn = [0.0; LAYERS];
        let mut on = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for (b, n) in chunks {
            let c = [b[0].max(view[0]), b[1].max(view[1]), b[2].min(view[2]), b[3].min(view[3])];
            if c[0] > c[2] || c[1] > c[3] {
                continue;
            }
            on = [on[0].min(c[0]), on[1].min(c[1]), on[2].max(c[2]), on[3].max(c[3])];
            let part = |i: usize| if b[i + 2] > b[i] { (c[i + 2] - c[i]) / (b[i + 2] - b[i]) } else { 1.0 };
            let part = part(0) * part(1);
            for (d, n) in drawn.iter_mut().zip(n) {
                *d += f64::from(n) * part;
            }
        }
        let area = (on[2] - on[0]).max(0.0) * (on[3] - on[1]).max(0.0) / (meters_per_point * meters_per_point);
        let room = (area * DENSE).max(FEW);
        let mut shown = (0..LAYERS).filter(|&l| meters_per_point as f32 <= layer_max_scale(l)).fold(0, |s, l| s | 1 << l);
        let mut used = drawn[usize::from(layer::MAJOR)] + drawn[usize::from(layer::TOP)];
        for l in ORDER.map(usize::from) {
            used += drawn[l];
            if shown & 1 << l != 0 {
                continue;
            }
            if used > if before.shown & 1 << l != 0 { room * STAYS } else { room } {
                break;
            }
            shown |= 1 << l;
        }
        let hidden = (0..LAYERS).filter(|&l| shown & 1 << l == 0 && drawn[l] > 0.0).fold(0, |s, l| s | 1 << l);
        Detail { shown, hidden }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KM: f64 = 1000.0;

    fn chunk(b: [f64; 4], n: &[(u8, u32)]) -> ([f64; 4], [u32; LAYERS]) {
        let mut drawn = [0; LAYERS];
        for &(l, n) in n {
            drawn[usize::from(l)] = n;
        }
        (b.map(|x| x * KM), drawn)
    }

    fn at(chunks: &[([f64; 4], [u32; LAYERS])], scale: f64, before: Detail) -> Detail {
        Detail::of(chunks.iter().copied(), [0.0, 0.0, 1000.0 * scale, 1000.0 * scale], scale, before)
    }

    fn has(mask: u32, l: u8) -> bool {
        mask & 1 << l != 0
    }

    #[test]
    fn a_long_route_shows_whole_and_a_city_by_what_says_most() {
        let route = [chunk([0.0, 0.0, 100.0, 100.0], &[(layer::PATH, 30_000), (layer::MINOR, 14_000), (layer::MAJOR, 900)])];
        for scale in [10.0, 100.0, 1000.0] {
            let d = at(&route, scale, Detail::default());
            assert!(has(d.shown, layer::PATH) && d.hidden == 0, "{scale}: {d:?}");
        }
        let long = [chunk([0.0, 0.0, 100.0, 100.0], &[(layer::PATH, 300_000)])];
        assert_eq!(at(&long, 100.0, Detail::default()).hidden, 0);
        let city = [chunk([0.0, 0.0, 100.0, 100.0], &[(layer::MAJOR, 30_000), (layer::SECONDARY, 30_000), (layer::MINOR, 200_000), (layer::PATH, 400_000), (layer::BUILDING, 900_000)])];
        let d = at(&city, 100.0, Detail::default());
        assert!(has(d.shown, layer::MINOR) && has(d.shown, layer::MAJOR));
        assert_eq!(d.hidden, 1 << layer::PATH | 1 << layer::BUILDING);
        assert_eq!(at(&city, 10.0, Detail::default()).hidden, 0);
        assert!(has(at(&city, 1000.0, Detail::default()).hidden, layer::MINOR));
    }

    #[test]
    fn only_what_is_in_view_counts() {
        let village = chunk([0.0, 0.0, 10.0, 10.0], &[(layer::BUILDING, 20_000)]);
        let city = chunk([200.0, 0.0, 300.0, 100.0], &[(layer::MINOR, 5_000_000)]);
        let d = at(&[village, city], 100.0, Detail::default());
        assert_eq!(d.hidden, 0);
        let quarter = chunk([50.0, 50.0, 150.0, 150.0], &[(layer::PATH, 160_000)]);
        assert_eq!(at(&[quarter], 100.0, Detail::default()).hidden, 0, "40 000 of them in view");
        assert_eq!(at(&[city], 100.0, Detail::default()).hidden, 0);
    }

    #[test]
    fn a_layer_shown_stays_a_little_over_the_limit() {
        let data = |n| [chunk([0.0, 0.0, 100.0, 100.0], &[(layer::MINOR, n)])];
        let none = at(&data(550_000), 100.0, Detail::default());
        assert!(has(none.hidden, layer::MINOR));
        let shown = at(&data(450_000), 100.0, none);
        assert!(has(shown.shown, layer::MINOR));
        assert!(has(at(&data(550_000), 100.0, shown).shown, layer::MINOR));
        assert!(has(at(&data(700_000), 100.0, shown).hidden, layer::MINOR));
    }

    #[test]
    fn what_shows_anyway_takes_room_only_from_what_says_less() {
        let d = at(&[chunk([0.0, 0.0, 1.0, 1.0], &[(layer::LANDUSE, 45_000), (layer::MINOR, 15_000)])], 70.0, Detail::default());
        assert!(has(d.shown, layer::LANDUSE) && has(d.shown, layer::MINOR));
    }
}
