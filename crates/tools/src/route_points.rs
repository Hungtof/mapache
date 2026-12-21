use mapache_core::{plane, DataSet, Member, NodeIdx, Prim, RelIdx};

pub(crate) fn ordered(ds: &DataSet, r: RelIdx) -> bool {
    let p = Prim::Relation(r);
    ds.tag(p, "type") == Some("route") && ds.tag(p, "route").is_some_and(|t| !mapache_core::route_roles::TRANSIT_ROUTES.contains(&t))
}

fn start(role: &str) -> bool {
    matches!(role, "start" | "start_stop")
}

fn end(role: &str) -> bool {
    matches!(role, "stop" | "end" | "finish")
}

pub(crate) fn sort(ds: &DataSet, members: &mut [Member], from: usize, along_ways: bool) -> (usize, usize) {
    let slots: Vec<usize> = (from..members.len()).filter(|&i| matches!(members[i].prim, Prim::Node(_))).collect();
    let role = |m: &Member| ds.str(m.role);
    let (first, rest): (Vec<Member>, Vec<Member>) = slots.iter().map(|&i| members[i]).partition(|m| start(role(m)));
    let (last, mut middle): (Vec<Member>, Vec<Member>) = rest.into_iter().partition(|m| end(role(m)));
    let mut roles: Vec<mapache_core::Sym> = middle.iter().map(|m| m.role).collect();
    roles.sort_unstable();
    roles.dedup();
    let mut line = None;
    let (mut against, mut moved) = (0, 0);
    for k in roles {
        let at: Vec<usize> = (0..middle.len()).filter(|&i| middle[i].role == k).collect();
        if at.len() < 2 {
            continue;
        }
        let points: Vec<Member> = at.iter().map(|&i| middle[i]).collect();
        let numbers: Vec<Option<Number>> = points.iter().map(|m| ds.tag(m.prim, "ref").and_then(number)).collect();
        let counted = count_along(&numbers);
        let order = if counted && numbers.iter().all(Option::is_some) {
            let mut order: Vec<usize> = (0..points.len()).collect();
            order.sort_by_key(|&i| numbers[i]);
            Some(order)
        } else {
            let along = line.get_or_insert_with(|| Line::read(ds, members)).as_ref().and_then(|l| l.order(ds, &points, if counted { &numbers } else { &[] }, along_ways));
            along.map(|(order, back)| {
                against += usize::from(back);
                moved += swapped(&order);
                order
            })
        };
        for (&to, k) in at.iter().zip(order.into_iter().flatten()) {
            middle[to] = points[k];
        }
    }
    for (slot, m) in slots.into_iter().zip(first.into_iter().chain(middle).chain(last)) {
        members[slot] = m;
    }
    (against, moved)
}

fn swapped(order: &[usize]) -> usize {
    (0..order.len()).map(|i| order[i + 1..].iter().filter(|&&j| j < order[i]).count()).sum()
}

type Number = (u32, Option<char>);

fn number(text: &str) -> Option<Number> {
    let text = text.trim();
    let digits = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    let n = text[..digits].parse().ok()?;
    let mut after = text[digits..].chars();
    let letter = after.next();
    (after.next().is_none() && letter.is_none_or(char::is_alphabetic)).then(|| (n, letter.map(|c| c.to_ascii_lowercase())))
}

fn count_along(numbers: &[Option<Number>]) -> bool {
    let mut n: Vec<Number> = numbers.iter().flatten().copied().collect();
    let all = n.len();
    n.sort_unstable();
    n.dedup();
    match n[..] {
        [a, .., b] => 2 * n.len() > all && ((b.0 - a.0) as usize) < 2 * numbers.len(),
        _ => false,
    }
}

struct Line {
    pts: Vec<plane::P>,
    length: f64,
    closed: bool,
    start: Option<f64>,
    end: Option<f64>,
}

impl Line {
    fn read(ds: &DataSet, members: &[Member]) -> Option<Line> {
        let nodes = mapache_core::continuity::route_line(ds, members)?;
        if !nodes.iter().all(|&n| ds.is_placed(n)) {
            return None;
        }
        let pts = ds.projected(&nodes);
        let length = Some(plane::length(&pts)).filter(|&l| l > 0.0)?;
        let mut line = Line { length, closed: nodes.first() == nodes.last(), pts, start: None, end: None };
        let at = |is: fn(&str) -> bool| {
            members.iter().find_map(|m| match m.prim {
                Prim::Node(n) if is(ds.str(m.role)) => line.along(ds, n),
                _ => None,
            })
        };
        (line.start, line.end) = (at(start), at(end));
        Some(line)
    }

    fn along(&self, ds: &DataSet, n: NodeIdx) -> Option<f64> {
        if !ds.is_placed(n) {
            return None;
        }
        plane::nearest_on_line(&self.pts, ds.projected(&[n])[0]).map(|o| o.along)
    }

    fn order(&self, ds: &DataSet, points: &[Member], numbers: &[Option<Number>], along_ways: bool) -> Option<(Vec<usize>, bool)> {
        let along: Vec<f64> = points
            .iter()
            .map(|m| match m.prim {
                Prim::Node(n) => self.along(ds, n),
                _ => None,
            })
            .collect::<Option<_>>()?;
        let back = match (self.start, self.end) {
            _ if self.closed => None,
            (Some(s), Some(e)) => Some(e < s),
            (Some(s), None) => Some(s > self.length / 2.0),
            (None, Some(e)) => Some(e < self.length / 2.0),
            (None, None) => None,
        };
        let ways = back.map_or(vec![false, true], |b| vec![b]);
        let from = self.start.filter(|_| self.closed).unwrap_or(0.0);
        let mut orders = ways
            .into_iter()
            .map(|back| {
                let far = |i: usize| {
                    let d = if back { from - along[i] } else { along[i] - from };
                    if self.closed { d.rem_euclid(self.length) } else { d }
                };
                let mut order: Vec<usize> = (0..points.len()).collect();
                order.sort_by(|&i, &j| far(i).total_cmp(&far(j)));
                (order, back)
            })
            .filter(|(order, _)| order.iter().filter_map(|&i| *numbers.get(i)?).is_sorted());
        if along_ways { orders.next() } else { orders.min_by_key(|(order, _)| swapped(order)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mapache_core::testkit::Builder;

    #[test]
    fn numbers_that_count_along() {
        assert_eq!([number("7"), number(" 12b "), number("A7"), number("7.5"), number("12ab"), number("")], [Some((7, None)), Some((12, Some('b'))), None, None, None, None]);
        let all = |v: &[u32]| count_along(&v.iter().map(|&n| Some((n, None))).collect::<Vec<_>>());
        assert!(all(&[3, 1, 2]) && all(&[10, 12, 15]) && !all(&[1402, 37, 512]));
        assert!(!count_along(&[None, None]));
        assert!(all(&[1, 2, 3, 7, 7, 8]) && !all(&[10, 10, 10]) && !all(&[10, 10, 10, 11]));
        assert!(count_along(&[Some((12, Some('a'))), Some((12, Some('b')))]));
    }

    fn sorted(route: &str, points: &[(&str, &str, f64)], gap: bool) -> Vec<usize> {
        sorted_listed(route, points, if gap { &[0, 1, 3] } else { &[0, 1, 2, 3] })
    }

    fn sorted_listed(route: &str, points: &[(&str, &str, f64)], listed: &[usize]) -> Vec<usize> {
        let mut b = Builder::new();
        let n: Vec<_> = (0..9).map(|i| b.point(0.0, f64::from(i) * 0.001)).collect();
        let nodes: Vec<Prim> = points.iter().map(|&(_, r, x)| Prim::Node(b.node(0.0001, x * 0.001, &[("tourism", "information"), ("ref", r)][..if r.is_empty() { 1 } else { 2 }]))).collect();
        let mut members: Vec<(Prim, &str)> = nodes.iter().zip(points).map(|(&p, &(role, ..))| (p, role)).collect();
        for &k in listed {
            members.push((Prim::Way(b.way(&n[2 * k..=2 * k + 2], &[])), ""));
        }
        let r = b.rel(&members, &[("type", "route"), ("route", route)]);
        let ds = b.done();
        let out = crate::relations::SortMembers::sorted(&ds, r, 0);
        assert_eq!(out.len(), members.len());
        out.iter().filter_map(|m| nodes.iter().position(|&p| p == m.prim)).collect()
    }

    #[test]
    fn by_number_or_along_the_route() {
        assert_eq!(sorted("hiking", &[("", "11", 1.0), ("", "10", 5.0), ("", "9", 3.0)], true), [2, 1, 0]);
        let plain = [("station", "", 4.0), ("station", "", 2.0), ("station", "", 6.0)];
        assert_eq!(sorted("worship", &plain, false), [1, 0, 2]);
        let back = [("", "", 6.0), ("", "", 4.0), ("", "", 2.0)];
        assert_eq!(sorted("worship", &back, false), [2, 1, 0]);
        assert_eq!(sorted_listed("worship", &back, &[3, 2, 1, 0]), [0, 1, 2]);
        assert_eq!(sorted_listed("worship", &back, &[0, 2, 1, 3]), [0, 1, 2]);
        assert_eq!(sorted("worship", &plain, true), [0, 1, 2]);
        assert_eq!(sorted("hiking", &[("guidepost", "37", 4.0), ("guidepost", "1402", 2.0), ("guidepost", "512", 6.0)], false), [1, 0, 2]);
        assert_eq!(sorted("hiking", &[("guidepost", "10", 4.0), ("guidepost", "10", 2.0), ("guidepost", "10", 6.0)], false), [1, 0, 2]);
        assert_eq!(sorted("hiking", &[("", "2", 6.0), ("", "", 4.0), ("", "1", 2.0)], false), [2, 1, 0]);
        assert_eq!(sorted("hiking", &[("", "1", 2.0), ("", "", 7.0), ("", "3", 4.0), ("", "2", 6.0)], false), [0, 1, 2, 3]);
        assert_eq!(sorted("hiking", &[("", "1", 6.0), ("", "", 2.0), ("", "2", 4.0)], false), [0, 2, 1]);
        assert_eq!(sorted("bus", &plain, false), [0, 1, 2]);
        assert_eq!(sorted("bus", &[("stop", "2", 6.0), ("stop", "1", 2.0)], false), [0, 1]);
    }

    #[test]
    fn the_start_first_the_end_last_each_role_in_its_places() {
        let p = [("stop", "", 8.0), ("station", "", 6.0), ("guidepost", "", 5.0), ("start", "", 0.0), ("station", "", 2.0), ("guidepost", "", 1.0)];
        assert_eq!(sorted("fitness_trail", &p, false), [3, 4, 5, 1, 2, 0]);
        let p = [("station", "", 2.0), ("station", "", 6.0), ("start", "", 8.0)];
        assert_eq!(sorted("fitness_trail", &p, false), [2, 1, 0]);
    }

    #[test]
    fn a_line_of_no_length_orders_nothing() {
        let mut b = Builder::new();
        let n: Vec<_> = (0..3).map(|_| b.point(0.0, 0.0)).collect();
        let ring = Prim::Way(b.way(&[n[0], n[1], n[2], n[0]], &[]));
        let p = [0.002, 0.001].map(|x| Prim::Node(b.point(0.0, x)));
        let r = b.rel(&[(p[0], ""), (p[1], ""), (ring, "")], &[("type", "route"), ("route", "hiking")]);
        let ds = b.done();
        assert!(Line::read(&ds, &ds.relation(r).members).is_none());
        assert_eq!(crate::relations::SortMembers::sorted(&ds, r, 0), ds.relation(r).members);
    }

    fn sorted_for_good(ds: &mut DataSet, r: RelIdx, what: &str) -> Vec<Prim> {
        let once = crate::relations::SortMembers::sorted(ds, r, 0);
        ds.apply_all(vec![mapache_core::Edit::Members { rel: r, members: once.clone() }]);
        assert_eq!(crate::relations::SortMembers::sorted(ds, r, 0), once, "{what}");
        once.iter().map(|m| m.prim).collect()
    }

    fn orders(n: usize) -> Vec<Vec<usize>> {
        if n == 0 {
            return vec![vec![]];
        }
        orders(n - 1).into_iter().flat_map(|o| (0..n).map(move |i| [&o[..i], &[n - 1], &o[i..]].concat())).collect()
    }

    #[test]
    fn sorting_twice_changes_nothing() {
        let line: Vec<(f64, f64)> = (0..9).map(|i| (0.0, f64::from(i))).collect();
        let square = vec![(0.0, 0.0), (0.0, 1.0), (0.0, 2.0), (1.0, 2.0), (2.0, 2.0), (2.0, 1.0), (2.0, 0.0), (1.0, 0.0)];
        let shapes: [(&str, &[(f64, f64)], &[&[usize]]); 4] = [
            ("line", &line, &[&[0, 1, 2], &[2, 3, 4], &[6, 5, 4], &[6, 7, 8]]),
            ("loop of four", &square, &[&[0, 1, 2], &[2, 3, 4], &[6, 5, 4], &[6, 7, 0]]),
            ("loop of two", &square, &[&[0, 1, 2, 3, 4], &[4, 5, 6, 7, 0]]),
            ("way to a ring", &square, &[&[0, 1, 2], &[2, 3, 4, 5, 2]]),
        ];
        for (name, at, ways) in shapes {
            for numbers in [["", "", ""], ["1", "", "2"], ["2", "", "1"]] {
                for (listed, points) in orders(ways.len()).iter().flat_map(|w| orders(3).into_iter().map(move |p| (w, p))) {
                    let mut b = Builder::new();
                    let n: Vec<_> = at.iter().map(|&(y, x)| b.point(y * 0.001, x * 0.001)).collect();
                    let mut m: Vec<(Prim, &str)> = Vec::new();
                    for &p in &points {
                        let ((y, x), r) = (at[[1, 3, 5][p]], numbers[p]);
                        m.push((Prim::Node(b.node(y * 0.001 + 0.0001, x * 0.001, &[("tourism", "information"), ("ref", r)][..if r.is_empty() { 1 } else { 2 }])), ""));
                    }
                    for &k in listed {
                        m.push((Prim::Way(b.way(&ways[k].iter().map(|&i| n[i]).collect::<Vec<_>>(), &[])), ""));
                    }
                    let r = b.rel(&m, &[("type", "route"), ("route", "hiking")]);
                    sorted_for_good(&mut b.done(), r, &format!("{name}, ways {listed:?}, points {points:?}, numbers {numbers:?}"));
                }
            }
        }
    }

    #[test]
    fn a_loop_of_two_ways_keeps_its_points_way_round() {
        let mut b = Builder::new();
        let n = [(0.0, 0.0), (0.0, 0.002), (0.002, 0.002), (0.002, 0.0)].map(|(y, x)| b.point(y, x));
        let p = [(0.001, 0.0), (0.002, 0.001), (0.001, 0.002), (0.0, 0.001)].map(|(y, x)| Prim::Node(b.point(y, x)));
        let ways = [b.way(&[n[0], n[1], n[2]], &[]), b.way(&[n[2], n[3], n[0]], &[])].map(Prim::Way);
        let list: Vec<Prim> = p.into_iter().chain(ways).collect();
        let r = b.rel(&list.iter().map(|&x| (x, if matches!(x, Prim::Node(_)) { "station" } else { "" })).collect::<Vec<_>>(), &[("type", "route"), ("route", "fitness_trail")]);
        assert_eq!(sorted_for_good(&mut b.done(), r, "a loop of two ways"), list);
    }

    #[test]
    fn round_a_loop_from_its_start() {
        let mut b = Builder::new();
        let at = [(0.0, 0.0), (0.0, 0.002), (0.002, 0.002), (0.002, 0.0)];
        let n: Vec<_> = at.iter().map(|&(y, x)| b.point(y, x)).collect();
        let ring = Prim::Way(b.way(&[n[0], n[1], n[2], n[3], n[0]], &[]));
        let p: Vec<Prim> = [(0.0, 0.001), (0.001, 0.002), (0.002, 0.001), (0.001, 0.0)].iter().map(|&(y, x)| Prim::Node(b.point(y, x))).collect();
        let tags = [("type", "route"), ("route", "hiking")];
        let rel = |b: &mut Builder, start: usize, rest: [usize; 3]| {
            let mut m: Vec<(Prim, &str)> = rest.iter().map(|&i| (p[i], "station")).collect();
            m.extend([(p[start], "start"), (ring, "")]);
            b.rel(&m, &tags)
        };
        let on = rel(&mut b, 1, [3, 2, 0]);
        let back = rel(&mut b, 1, [0, 2, 3]);
        let ds = b.done();
        let order = |r| crate::relations::SortMembers::sorted(&ds, r, 0)[..4].iter().map(|m| p.iter().position(|&x| x == m.prim).unwrap()).collect::<Vec<_>>();
        assert_eq!(order(on), [1, 2, 3, 0]);
        assert_eq!(order(back), [1, 0, 3, 2]);
    }
}
