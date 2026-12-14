use crate::changesets::Changeset;
use crate::osm_auth::Server;

const FIRST: usize = 1_000;
const MOST: usize = 100_000;
const HOUR: i64 = 3600;
const GROWS: f64 = 7.0 * 24.0 * 3600.0;

pub fn known(server: &Server) -> bool {
    server.is_live() || *server == Server::dev()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Allowance {
    first: Option<i64>,
    latest: Vec<(i64, usize)>,
}

impl Allowance {
    pub fn new(latest: &[Changeset], first: Option<i64>) -> Allowance {
        Allowance { first, latest: latest.iter().filter_map(|c| Some((c.created()?, c.changes as usize))).collect() }
    }

    pub fn is_new(&self) -> bool {
        self.first.is_none()
    }

    fn per_hour(&self, at: i64) -> usize {
        let age = self.first.map_or(0, |f| (at - f).max(0)) as f64;
        ((MOST as f64 * (age / GROWS).powi(2)) as usize).clamp(FIRST, MOST)
    }

    fn sent(&self, at: i64) -> usize {
        self.latest.iter().filter(|(t, _)| *t >= at - HOUR).map(|(_, n)| n).sum()
    }

    pub fn left(&self, now: i64) -> usize {
        self.per_hour(now).saturating_sub(self.sent(now))
    }

    pub fn wait(&self, n: usize, now: i64) -> Option<i64> {
        let from = std::iter::once(now).chain(self.latest.iter().map(|(t, _)| t + HOUR + 1).filter(|t| *t > now));
        from.filter_map(|t| {
            let needed = n + self.sent(t);
            let grown = if needed <= FIRST {
                t
            } else if needed <= MOST {
                self.first? + (GROWS * (needed as f64 / MOST as f64).sqrt()).ceil() as i64
            } else {
                return None;
            };
            Some(t.max(grown) - now)
        })
        .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 24 * HOUR;

    fn account(first: Option<i64>, latest: &[(i64, usize)]) -> Allowance {
        Allowance { first, latest: latest.to_vec() }
    }

    #[test]
    fn the_limit_grows_in_the_first_week() {
        let a = account(Some(0), &[]);
        for (at, n) in [(0, 1_000), (DAY / 2, 1_000), (DAY, 2_040), (3 * DAY, 18_367), (7 * DAY, 100_000), (400 * DAY, 100_000)] {
            assert_eq!(a.left(at), n, "after {at} s");
        }
        assert_eq!(account(None, &[]).left(400 * DAY), 1_000, "nothing uploaded yet");
    }

    #[test]
    fn the_last_hours_changes_count() {
        let a = account(Some(0), &[(0, 600), (1800, 300)]);
        assert_eq!(a.left(1800), 100);
        assert_eq!(a.left(HOUR), 100, "an hour old still counts");
        assert_eq!(a.left(HOUR + 1), 700);
        assert_eq!(account(Some(0), &[(0, 1_000), (60, 50)]).left(120), 0);
    }

    #[test]
    fn when_they_fit_says_the_same_as_what_is_left() {
        let now = 1800;
        let a = account(Some(0), &[(0, 600), (900, 300)]);
        for n in [1, 100, 101, 700, 701, 1_000, 1_001, 3_000, 100_000] {
            let w = a.wait(n, now).unwrap();
            assert!(a.left(now + w) >= n, "{n} fit after {w} s");
            assert!(w == 0 || a.left(now + w - 2) < n, "{n} not before {w} s");
        }
        assert_eq!(a.wait(100, now), Some(0));
        assert_eq!(a.wait(100_001, now), None, "more than anyone's");
        assert_eq!(account(None, &[]).wait(1_001, now), None);
        assert_eq!(account(None, &[]).wait(1_000, now), Some(0));
    }

    #[test]
    fn only_where_the_numbers_are_known() {
        assert!(known(&Server::live()) && known(&Server::dev()));
        assert!(!known(&Server { name: "other".into(), web: "https://example.org".into() }));
    }
}
