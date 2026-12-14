use mapache_editor::module::DayHours;

pub type Week = [DayHours; 8];

pub const PH: usize = 7;

pub const OPEN_END: u16 = u16::MAX;

const EVENTS: [(&str, u16); 4] = [("dawn", 330), ("sunrise", 360), ("sunset", 1200), ("dusk", 1230)];
const SUN_BASE: u16 = 60000;
pub const DAWN: u16 = SUN_BASE + 500;
pub const SUNRISE: u16 = SUN_BASE + 1500;
pub const SUNSET: u16 = SUN_BASE + 2500;
pub const DUSK: u16 = SUN_BASE + 3500;

pub fn sun(which: usize, off: i16) -> Option<u16> {
    (which < 4 && off.abs() < 500).then(|| SUN_BASE + which as u16 * 1000 + (off + 500) as u16)
}

pub fn sun_parts(m: u16) -> Option<(usize, i16)> {
    (SUN_BASE..SUN_BASE + 4000).contains(&m).then(|| (((m - SUN_BASE) / 1000) as usize, ((m - SUN_BASE) % 1000) as i16 - 500))
}

pub fn sun_name(which: usize) -> &'static str {
    EVENTS[which].0
}

pub fn is_event(m: u16) -> bool {
    m >= SUN_BASE
}

pub fn approx(m: u16) -> u16 {
    if m == OPEN_END {
        return 1440;
    }
    match sun_parts(m) {
        Some((w, off)) => (EVENTS[w].1 as i16 + off).clamp(0, 1440) as u16,
        None => m,
    }
}

pub fn valid_span(s: [u16; 2]) -> bool {
    let start = if is_event(s[0]) { s[0] != OPEN_END } else { s[0] < 1440 };
    let end = is_event(s[1]) || (is_event(s[0]) && s[1] <= 2880) || (s[1] > s[0] && s[1] - s[0] <= 1440 && s[1] <= 2880);
    start && end
}

const DAYS: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

pub type Months = u16;

pub type Date = (u8, u8);

#[derive(Clone, Debug, PartialEq)]
pub enum Period {
    Months(Months),
    Sh,
    Dates(Vec<[Date; 2]>),
    Weeks(Vec<(u8, u8, u8)>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hours {
    pub base: Week,
    pub seasons: Vec<(Period, Week)>,
}

pub fn empty() -> Week {
    std::array::from_fn(|_| DayHours::Unset)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tok {
    Day(usize),
    Ph,
    Dash,
    Comma,
    Semi,
    Time(u16),
    Off,
    AllWeek,
    Month(usize),
    Plus,
    Sh,
    Comment(usize),
    Num(u16),
    Week,
    Slash,
}

fn tokens(s: &str, comments: &mut Vec<String>) -> Option<Vec<Tok>> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let rest = &s[i..];
        if rest.starts_with("24/7") {
            out.push(Tok::AllWeek);
            i += 4;
        } else if c.is_ascii_digit() {
            let digits = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
            if b.get(i + digits) != Some(&b':') {
                if digits > 2 {
                    return None;
                }
                out.push(Tok::Num(s[i..i + digits].parse().ok()?));
                i += digits;
                continue;
            }
            if !(1..=2).contains(&digits) {
                return None;
            }
            let m = &b[i + digits + 1..];
            if m.len() < 2 || !m[0].is_ascii_digit() || !m[1].is_ascii_digit() || m.get(2).is_some_and(|c| c.is_ascii_digit()) {
                return None;
            }
            let h: u16 = s[i..i + digits].parse().ok()?;
            let min = ((m[0] - b'0') * 10 + (m[1] - b'0')) as u16;
            if h > 48 || min > 59 || (h == 48 && min > 0) {
                return None;
            }
            out.push(Tok::Time(h * 60 + min));
            i += digits + 3;
        } else if c == b'-' {
            out.push(Tok::Dash);
            i += 1;
        } else if c == b',' {
            out.push(Tok::Comma);
            i += 1;
        } else if c == b';' {
            out.push(Tok::Semi);
            i += 1;
        } else if c == b'+' {
            out.push(Tok::Plus);
            i += 1;
        } else if c == b'/' {
            out.push(Tok::Slash);
            i += 1;
        } else if c == b'(' {
            let end = s[i..].find(')')? + i;
            let inner = &s[i + 1..end];
            let at = inner.find(['+', '-'])?;
            let which = EVENTS.iter().position(|e| e.0 == &inner[..at])?;
            let sign: i16 = if &inner[at..at + 1] == "-" { -1 } else { 1 };
            let (h, m) = inner[at + 1..].split_once(':')?;
            if h.len() != 2 || m.len() != 2 {
                return None;
            }
            let off: i16 = h.parse::<i16>().ok()? * 60 + m.parse::<i16>().ok()?;
            out.push(Tok::Time(sun(which, sign * off)?));
            i = end + 1;
        } else if c == b'"' {
            let end = s[i + 1..].find('"')? + i + 1;
            let text = &s[i + 1..end];
            if text.trim().is_empty() {
                return None;
            }
            comments.push(text.to_string());
            out.push(Tok::Comment(comments.len() - 1));
            i = end + 1;
        } else if c.is_ascii_alphabetic() {
            let n = b[i..].iter().take_while(|c| c.is_ascii_alphabetic()).count();
            let word = &s[i..i + n];
            out.push(match word {
                "PH" => Tok::Ph,
                "SH" => Tok::Sh,
                "week" => Tok::Week,
                "off" | "closed" => Tok::Off,
                w if EVENTS.iter().any(|e| e.0 == w) => Tok::Time(sun(EVENTS.iter().position(|e| e.0 == w).expect("found"), 0).expect("in range")),
                w => match DAYS.iter().position(|d| *d == w) {
                    Some(d) => Tok::Day(d),
                    None => Tok::Month(MONTHS.iter().position(|m| *m == w)?),
                },
            });
            i += n;
        } else {
            return None;
        }
    }
    Some(out)
}

enum Body {
    Off,
    Spans(Vec<[u16; 2]>),
}

struct Parser {
    t: Vec<Tok>,
    i: usize,
}

impl Parser {
    fn peek(&self) -> Option<Tok> {
        self.t.get(self.i).copied()
    }
    fn peek2(&self) -> Option<Tok> {
        self.t.get(self.i + 1).copied()
    }
    fn next(&mut self) -> Option<Tok> {
        let t = self.peek();
        self.i += 1;
        t
    }

    fn days(&mut self) -> Option<Vec<usize>> {
        let mut out = Vec::new();
        loop {
            match self.next()? {
                Tok::Ph => out.push(PH),
                Tok::Day(a) => {
                    if self.peek() == Some(Tok::Dash) {
                        self.i += 1;
                        let Tok::Day(b) = self.next()? else { return None };
                        let mut d = a;
                        loop {
                            out.push(d);
                            if d == b {
                                break;
                            }
                            d = (d + 1) % 7;
                        }
                    } else {
                        out.push(a);
                    }
                }
                _ => return None,
            }
            if self.peek() == Some(Tok::Comma) && matches!(self.peek2(), Some(Tok::Day(_) | Tok::Ph)) {
                self.i += 1;
                continue;
            }
            return Some(out);
        }
    }

    fn period(&mut self) -> Option<Period> {
        match self.peek()? {
            Tok::Sh if self.peek2() != Some(Tok::Comma) => {
                self.i += 1;
                Some(Period::Sh)
            }
            Tok::Week => {
                self.i += 1;
                self.weeks().map(Period::Weeks)
            }
            Tok::Month(_) if matches!(self.peek2(), Some(Tok::Num(_))) => self.dates().map(Period::Dates),
            Tok::Month(_) => self.months().map(Period::Months),
            _ => None,
        }
    }

    fn dates(&mut self) -> Option<Vec<[Date; 2]>> {
        let mut out = Vec::new();
        let date = |m: usize, d: u16| (1..=31).contains(&d).then_some((m as u8, d as u8));
        loop {
            let Tok::Month(m) = self.next()? else { return None };
            let Tok::Num(d) = self.next()? else { return None };
            let from = date(m, d)?;
            let to = if self.peek() == Some(Tok::Dash) {
                self.i += 1;
                match self.next()? {
                    Tok::Num(d2) => date(m, d2)?,
                    Tok::Month(m2) => {
                        let Tok::Num(d2) = self.next()? else { return None };
                        date(m2, d2)?
                    }
                    _ => return None,
                }
            } else {
                from
            };
            out.push([from, to]);
            if self.peek() == Some(Tok::Comma) && matches!(self.peek2(), Some(Tok::Month(_))) {
                self.i += 1;
                continue;
            }
            return Some(out);
        }
    }

    fn weeks(&mut self) -> Option<Vec<(u8, u8, u8)>> {
        let mut out = Vec::new();
        let week = |n: u16| (1..=53).contains(&n).then_some(n as u8);
        loop {
            let Tok::Num(a) = self.next()? else { return None };
            let a = week(a)?;
            let b = if self.peek() == Some(Tok::Dash) {
                self.i += 1;
                let Tok::Num(b) = self.next()? else { return None };
                week(b).filter(|&b| b >= a)?
            } else {
                a
            };
            let step = if self.peek() == Some(Tok::Slash) {
                self.i += 1;
                let Tok::Num(n) = self.next()? else { return None };
                if !(2..=26).contains(&n) {
                    return None;
                }
                n as u8
            } else {
                1
            };
            out.push((a, b, if a == b { 1 } else { step }));
            if self.peek() == Some(Tok::Comma) && matches!(self.peek2(), Some(Tok::Num(_))) {
                self.i += 1;
                continue;
            }
            return Some(out);
        }
    }

    fn months(&mut self) -> Option<Months> {
        let mut out: Months = 0;
        loop {
            let Tok::Month(a) = self.next()? else { return None };
            if self.peek() == Some(Tok::Dash) {
                self.i += 1;
                let Tok::Month(b) = self.next()? else { return None };
                let mut m = a;
                loop {
                    out |= 1 << m;
                    if m == b {
                        break;
                    }
                    m = (m + 1) % 12;
                }
            } else {
                out |= 1 << a;
            }
            if self.peek() == Some(Tok::Comma) && matches!(self.peek2(), Some(Tok::Month(_))) {
                self.i += 1;
                continue;
            }
            return Some(out);
        }
    }

    fn spans(&mut self) -> Option<Vec<[u16; 2]>> {
        let mut out = Vec::new();
        loop {
            let Tok::Time(a) = self.next()? else { return None };
            if self.peek() == Some(Tok::Plus) {
                self.i += 1;
                if !valid_span([a, OPEN_END]) {
                    return None;
                }
                out.push([a, OPEN_END]);
                if self.peek() == Some(Tok::Comma) && matches!(self.peek2(), Some(Tok::Time(_))) {
                    self.i += 1;
                    continue;
                }
                return Some(out);
            }
            if self.next()? != Tok::Dash {
                return None;
            }
            let Tok::Time(b) = self.next()? else { return None };
            let b = if !is_event(a) && !is_event(b) && b <= a { b + 1440 } else { b };
            if !valid_span([a, b]) {
                return None;
            }
            out.push([a, b]);
            if self.peek() == Some(Tok::Comma) && matches!(self.peek2(), Some(Tok::Time(_))) {
                self.i += 1;
                continue;
            }
            return Some(out);
        }
    }
}

pub fn parse(value: &str) -> Option<Week> {
    parse_all(value).filter(|h| h.seasons.is_empty()).map(|h| h.base)
}

pub fn parse_all(value: &str) -> Option<Hours> {
    read(value).map(|(hours, _)| hours)
}

struct Rule {
    season: Option<usize>,
    days: Option<Vec<usize>>,
    open: bool,
    night: bool,
    added: bool,
}

fn read(value: &str) -> Option<(Hours, Vec<Rule>)> {
    let mut comments = Vec::new();
    let mut p = Parser { t: tokens(value, &mut comments)?, i: 0 };
    let mut hours = Hours { base: empty(), seasons: Vec::new() };
    let mut rules = Vec::new();
    let mut added = false;
    while p.peek().is_some() {
        let season = match p.peek() {
            Some(Tok::Month(_) | Tok::Sh | Tok::Week) => Some(p.period()?),
            _ => None,
        };
        let school = season == Some(Period::Sh);
        let season = season.map(|m| {
            hours.seasons.iter().position(|s| s.0 == m).unwrap_or_else(|| {
                hours.seasons.push((m, empty()));
                hours.seasons.len() - 1
            })
        });
        let (days, body) = if p.peek() == Some(Tok::AllWeek) {
            p.i += 1;
            (None, Body::Spans(vec![[0, 1440]]))
        } else {
            let days = if matches!(p.peek(), Some(Tok::Day(_) | Tok::Ph)) { Some(p.days()?) } else { None };
            if school && days.as_ref().is_some_and(|d| d.contains(&PH)) {
                return None;
            }
            let body = match p.peek() {
                Some(Tok::Off) => {
                    p.i += 1;
                    Body::Off
                }
                Some(Tok::Time(_)) => Body::Spans(p.spans()?),
                Some(Tok::Comment(_)) => return None,
                _ if days.is_some() => Body::Spans(vec![[0, 1440]]),
                _ => return None,
            };
            (days, body)
        };
        let comment = match p.peek() {
            Some(Tok::Comment(c)) => {
                p.i += 1;
                Some(comments[c].clone())
            }
            _ => None,
        };
        let state = match body {
            Body::Off => DayHours::Closed { comment },
            Body::Spans(s) => DayHours::Open { spans: s, comment },
        };
        let open = matches!(state, DayHours::Open { .. });
        let elsewhere = said_elsewhere(&hours, season);
        let week = match season {
            None => &mut hours.base,
            Some(i) => &mut hours.seasons[i].1,
        };
        let days = if added { days.or_else(|| Some((0..7).collect())) } else { days };
        if added && open && days.iter().flatten().any(|&d| week[d] == DayHours::Unset && elsewhere[d]) {
            return None;
        }
        rules.push(Rule { season, days: days.clone(), open, night: night_until(&state).is_some(), added });
        match days {
            Some(days) => {
                for d in days {
                    week[d] = match (&week[d], &state) {
                        (DayHours::Open { spans: a, comment: ca }, DayHours::Open { spans: b, comment: cb }) if added => DayHours::Open { spans: a.iter().chain(b).copied().collect(), comment: cb.clone().or_else(|| ca.clone()) },
                        _ => state.clone(),
                    };
                }
            }
            None => {
                for d in week.iter_mut().take(7) {
                    *d = state.clone();
                }
                week[PH] = DayHours::Unset;
            }
        }
        match p.next() {
            None => break,
            Some(Tok::Semi) => {
                added = false;
                if p.peek().is_none() {
                    break;
                }
            }
            Some(Tok::Comma) if matches!(p.peek(), Some(Tok::Day(_) | Tok::Ph)) => added = true,
            Some(Tok::Comma) if matches!(p.peek(), Some(Tok::Month(_) | Tok::Sh | Tok::Week)) => added = true,
            _ => return None,
        }
    }
    hours.base = hours.base.map(tidy);
    for s in &mut hours.seasons {
        s.1 = s.1.clone().map(tidy);
    }
    Some((hours, rules))
}

fn said_elsewhere(h: &Hours, season: Option<usize>) -> [bool; 8] {
    let apart = |a: &Period, b: &Period| matches!((a, b), (Period::Months(a), Period::Months(b)) if a & b == 0);
    let others = h.seasons.iter().enumerate().filter(|(i, (p, _))| season != Some(*i) && season.is_none_or(|s| !apart(p, &h.seasons[s].0))).map(|(_, (_, w))| w);
    let weeks: Vec<&Week> = season.map(|_| &h.base).into_iter().chain(others).collect();
    std::array::from_fn(|d| weeks.iter().any(|w| w[d] != DayHours::Unset || d != PH && night_until(&w[(d + 6) % 7]).is_some()))
}

fn night_until(d: &DayHours) -> Option<u16> {
    let DayHours::Open { spans, .. } = d else { return None };
    spans
        .iter()
        .filter_map(|&[a, b]| match (is_event(a), is_event(b)) {
            _ if b == OPEN_END => None,
            (_, false) if b > 1440 => Some(b - 1440),
            (true, false) if approx(b) <= approx(a) => Some(b),
            (_, true) if approx(b) <= approx(a) => Some(approx(b)),
            _ => None,
        })
        .filter(|&until| until > 0)
        .max()
}

fn night_at_risk(week: &Week, d: usize) -> bool {
    let Some(until) = night_until(&week[d]) else { return false };
    match &week[(d + 1) % 7] {
        DayHours::Unset => false,
        DayHours::Closed { .. } => true,
        DayHours::Open { spans, .. } => !spans.iter().any(|s| s[0] == 0 && !is_event(s[1]) && s[1] >= until),
    }
}

pub fn cut_nights(value: &str) -> Option<String> {
    let (h, rules) = read(value)?;
    let mut cut = Vec::new();
    for (season, week) in std::iter::once((None, &h.base)).chain(h.seasons.iter().enumerate().map(|(i, (_, w))| (Some(i), w))) {
        let of = |r: &Rule, d: usize| r.season == season && r.days.as_ref().is_none_or(|ds| ds.contains(&d));
        for d in (0..7).filter(|&d| night_at_risk(week, d)) {
            let mut from = None;
            for (i, r) in rules.iter().enumerate().filter(|(_, r)| of(r, d)) {
                let kept = from.filter(|_| r.added && r.open);
                from = kept.or(r.night.then_some(i));
            }
            let Some(from) = from else { continue };
            if rules[from + 1..].iter().any(|r| of(r, (d + 1) % 7) && (!r.open || !r.added && (r.days.is_some() || season.is_some()))) {
                cut.push(d);
            }
        }
    }
    cut.sort_unstable();
    cut.dedup();
    (!cut.is_empty()).then(|| days(&cut))
}

pub fn months_label(m: Months) -> String {
    let m = m & 0x0fff;
    if m == 0x0fff {
        return "Jan-Dec".into();
    }
    let on = |i: usize| m & (1 << i) != 0;
    let start = if on(0) && on(11) { (1..12).rev().find(|&i| !on(i - 1)).unwrap_or(0) } else { 0 };
    let mut parts = Vec::new();
    let mut k = 0;
    while k < 12 {
        let i = (start + k) % 12;
        if m & (1 << i) == 0 {
            k += 1;
            continue;
        }
        let mut len = 1;
        while k + len < 12 && m & (1 << ((start + k + len) % 12)) != 0 {
            len += 1;
        }
        let last = (i + len - 1) % 12;
        parts.push(match len {
            1 => MONTHS[i].to_string(),
            2 => format!("{},{}", MONTHS[i], MONTHS[last]),
            _ => format!("{}-{}", MONTHS[i], MONTHS[last]),
        });
        k += len;
    }
    parts.join(",")
}

pub fn period_label(p: &Period) -> String {
    let date = |d: Date| format!("{} {:02}", MONTHS[d.0 as usize], d.1);
    match p {
        Period::Months(m) => months_label(*m),
        Period::Sh => "SH".into(),
        Period::Dates(ds) => ds
            .iter()
            .map(|[a, b]| match (a == b, a.0 == b.0) {
                (true, _) => date(*a),
                (false, true) => format!("{}-{:02}", date(*a), b.1),
                (false, false) => format!("{}-{}", date(*a), date(*b)),
            })
            .collect::<Vec<_>>()
            .join(","),
        Period::Weeks(ws) => {
            let each: Vec<String> = ws
                .iter()
                .map(|&(a, b, n)| {
                    let mut s = format!("{a:02}");
                    if b != a {
                        s += &format!("-{b:02}");
                    }
                    if n > 1 && b != a {
                        s += &format!("/{n}");
                    }
                    s
                })
                .collect();
            format!("week {}", each.join(","))
        }
    }
}

pub fn parse_period(s: &str) -> Option<Period> {
    let mut p = Parser { t: tokens(s, &mut Vec::new())?, i: 0 };
    let period = p.period()?;
    p.peek().is_none().then_some(period)
}

pub fn format_all(h: &Hours) -> String {
    if h.seasons.is_empty() {
        return format(&h.base);
    }
    let without_ph = |w: &Week| {
        let mut w = w.clone();
        w[PH] = DayHours::Unset;
        w
    };
    let only_ph = |w: &Week| {
        let mut o = empty();
        o[PH] = w[PH].clone();
        o
    };
    let season = |p: &Period, w: &Week, elsewhere: [bool; 8]| -> Vec<Written> {
        let label = period_label(p);
        let text = |r: String| {
            let r = if r == "24/7" { "Mo-Su 00:00-24:00" } else { &r };
            let r = if matches!(p, Period::Dates(_)) { r.strip_prefix("Mo-Su ").unwrap_or(r) } else { r };
            format!("{label} {r}")
        };
        rules(w, elsewhere).into_iter().map(|r| Written { text: text(r.text), ..r }).collect()
    };
    let mut seasons: Vec<(Period, Week)> = Vec::new();
    for (m, w) in &h.seasons {
        match seasons.iter_mut().find(|(p, _)| p == m) {
            Some((_, merged)) => {
                for (d, day) in w.iter().enumerate().filter(|(_, d)| **d != DayHours::Unset) {
                    merged[d] = day.clone();
                }
            }
            None => seasons.push((m.clone(), w.clone())),
        }
    }
    seasons.retain(|(_, w)| w.iter().any(|d| *d != DayHours::Unset));
    if seasons.is_empty() {
        return format(&h.base);
    }
    let h = Hours { base: h.base.clone(), seasons };
    let mut parts = rules(&without_ph(&h.base), [false; 8]);
    for (i, (m, w)) in h.seasons.iter().enumerate() {
        parts.extend(season(m, &without_ph(w), said_elsewhere(&h, Some(i))));
    }
    parts.extend(rules(&only_ph(&h.base), [false; 8]));
    let (other, ph_alone): (Vec<_>, Vec<_>) = h.seasons.iter().partition(|(_, w)| w[..PH].iter().any(|d| *d != DayHours::Unset));
    for (m, w) in other.into_iter().chain(ph_alone) {
        parts.extend(season(m, &only_ph(w), [false; 8]));
    }
    join(&parts)
}

pub fn tidy(d: DayHours) -> DayHours {
    let DayHours::Open { mut spans, comment } = d else { return d };
    spans.sort_by_key(|s| (approx(s[0]), approx(s[1])));
    let mut out: Vec<[u16; 2]> = Vec::with_capacity(spans.len());
    for s in spans {
        match out.last_mut() {
            Some(last)
                if !is_event(s[0]) && !is_event(s[1]) && !is_event(last[1]) && s[0] <= last[1] && valid_span([last[0], last[1].max(s[1])]) =>
            {
                last[1] = last[1].max(s[1])
            }
            _ => out.push(s),
        }
    }
    if out.is_empty() { DayHours::Unset } else { DayHours::Open { spans: out, comment } }
}

fn time(m: u16) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}

fn moment(m: u16) -> String {
    match sun_parts(m) {
        Some((w, 0)) => EVENTS[w].0.to_string(),
        Some((w, off)) => format!("({}{}{:02}:{:02})", EVENTS[w].0, if off < 0 { '-' } else { '+' }, off.abs() / 60, off.abs() % 60),
        None => time(m),
    }
}

fn span(s: [u16; 2]) -> String {
    if s[1] == OPEN_END {
        return format!("{}+", moment(s[0]));
    }
    if is_event(s[0]) || is_event(s[1]) {
        return format!("{}-{}", moment(s[0]), moment(s[1]));
    }
    let end = if s[1] > 1440 && s[1] - 1440 < s[0] { s[1] - 1440 } else { s[1] };
    format!("{}-{}", time(s[0]), time(end))
}

fn days(ds: &[usize]) -> String {
    let mut parts = Vec::new();
    let week: Vec<usize> = ds.iter().copied().filter(|&d| d < 7).collect();
    let mut i = 0;
    while i < week.len() {
        let mut j = i;
        while j + 1 < week.len() && week[j + 1] == week[j] + 1 {
            j += 1;
        }
        match j - i {
            0 => parts.push(DAYS[week[i]].to_string()),
            1 => parts.push(format!("{},{}", DAYS[week[i]], DAYS[week[j]])),
            _ => parts.push(format!("{}-{}", DAYS[week[i]], DAYS[week[j]])),
        }
        i = j + 1;
    }
    if ds.contains(&PH) {
        parts.push("PH".into());
    }
    parts.join(",")
}

pub fn format(week: &Week) -> String {
    join(&rules(week, [false; 8]))
}

struct Written {
    added: bool,
    text: String,
}

fn join(rules: &[Written]) -> String {
    let mut out = String::new();
    for (i, r) in rules.iter().enumerate() {
        if i > 0 {
            out += if r.added { ", " } else { "; " };
        }
        out += &r.text;
    }
    out
}

fn rules(week: &Week, elsewhere: [bool; 8]) -> Vec<Written> {
    let week: Vec<DayHours> = week.iter().cloned().map(tidy).collect();
    let mut groups: Vec<(DayHours, Vec<usize>)> = Vec::new();
    for (d, h) in week.iter().enumerate() {
        if *h == DayHours::Unset {
            continue;
        }
        match groups.iter_mut().find(|(g, _)| g == h) {
            Some((_, ds)) => ds.push(d),
            None => groups.push((h.clone(), vec![d])),
        }
    }
    let text = |h: &DayHours, ds: &[usize]| {
        let body = match h {
            DayHours::Closed { .. } => "off".to_string(),
            DayHours::Open { spans, .. } => spans.iter().map(|&s| span(s)).collect::<Vec<_>>().join(","),
            DayHours::Unset => unreachable!(),
        };
        let note = h.comment().map(|c| format!(" \"{c}\"")).unwrap_or_default();
        if ds == [0, 1, 2, 3, 4, 5, 6] && *h == DayHours::open(vec![[0, 1440]]) {
            return "24/7".to_string();
        }
        format!("{} {body}{note}", days(ds))
    };
    let week: Week = week.try_into().expect("8 days");
    let cuts = |ds: &[usize], before: &[(DayHours, Vec<usize>)]| ds.iter().any(|&d| d != PH && night_at_risk(&week, (d + 6) % 7) && before.iter().any(|(_, b)| b.contains(&((d + 6) % 7))));
    let mut plain = groups.clone();
    if let Some(i) = plain.iter().position(|(h, ds)| ds.contains(&PH) && matches!(h, DayHours::Closed { .. })) {
        let closed = plain.remove(i);
        plain.push(closed);
    }
    let holidays_last = plain.iter().rev().skip(1).all(|(_, ds)| !ds.contains(&PH));
    if holidays_last && !(0..plain.len()).any(|i| cuts(&plain[i].1, &plain[..i])) {
        return plain.iter().map(|(h, ds)| Written { added: false, text: text(h, ds) }).collect();
    }
    let holidays = groups.iter_mut().find_map(|(h, ds)| (ds.last() == Some(&PH)).then(|| {
        ds.pop();
        h.clone()
    }));
    groups.retain(|(_, ds)| !ds.is_empty());
    let (mut off, open): (Vec<_>, Vec<_>) = (0..groups.len()).partition(|&i| matches!(groups[i].0, DayHours::Closed { .. }) && cuts(&groups[i].1, &groups[..i]));
    off.extend(open);
    let groups: Vec<_> = off.into_iter().map(|i| groups[i].clone()).collect();
    let added: Vec<bool> = (0..groups.len()).map(|i| cuts(&groups[i].1, &groups[..i])).collect();
    let mut out = Vec::new();
    let replaced: Vec<usize> = (0..PH).filter(|&d| elsewhere[d] && groups.iter().zip(&added).any(|((_, ds), added)| *added && ds.contains(&d))).collect();
    if !replaced.is_empty() {
        out.push(Written { added: false, text: text(&DayHours::CLOSED, &replaced) });
    }
    out.extend(groups.iter().zip(added).map(|((h, ds), added)| Written { added, text: text(h, ds) }));
    out.extend(holidays.map(|h| Written { added: false, text: text(&h, &[PH]) }));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(spans: &[[u16; 2]]) -> DayHours {
        DayHours::open(spans.to_vec())
    }
    const H9_18: [u16; 2] = [540, 1080];

    #[test]
    fn reads_weekdays_and_holidays() {
        let w = parse("Mo-Fr 09:00-18:00; Sa 10:00-14:00; Su,PH off").unwrap();
        for day in &w[..5] {
            assert_eq!(*day, open(&[H9_18]));
        }
        assert_eq!(w[5], open(&[[600, 840]]));
        assert_eq!(w[6], DayHours::CLOSED);
        assert_eq!(w[PH], DayHours::CLOSED);
    }

    #[test]
    fn later_rules_replace_added_rules_add() {
        let w = parse("Mo-Su 09:00-18:00; Su off").unwrap();
        assert_eq!(w[5], open(&[H9_18]));
        assert_eq!(w[6], DayHours::CLOSED);
        let w = parse("Mo-Fr 08:00-12:00; Mo-Fr 14:00-18:00").unwrap();
        assert_eq!(w[0], open(&[[840, 1080]]));
        let w = parse("Mo-Fr 08:00-12:00, Mo 14:00-18:00").unwrap();
        assert_eq!(w[0], open(&[[480, 720], [840, 1080]]));
        assert_eq!(w[1], open(&[[480, 720]]));
    }

    #[test]
    fn reads_several_spans_overnight_and_whole_days() {
        let w = parse("Mo-Fr 09:00-14:00,17:00-20:30").unwrap();
        assert_eq!(w[2], open(&[[540, 840], [1020, 1230]]));
        let w = parse("Fr,Sa 22:00-02:00").unwrap();
        assert_eq!(w[4], open(&[[1320, 1560]]));
        let w = parse("24/7").unwrap();
        assert!(w[..7].iter().all(|d| *d == open(&[[0, 1440]])));
        assert_eq!(w[PH], DayHours::Unset);
        let w = parse("Sa-Mo 10:00-12:00").unwrap();
        assert_eq!([&w[5], &w[6], &w[0]], [&open(&[[600, 720]]); 3]);
        assert_eq!(w[1], DayHours::Unset);
        let w = parse("09:00-18:00; PH off").unwrap();
        assert!(w[..7].iter().all(|d| *d == open(&[H9_18])));
        assert_eq!(w[PH], DayHours::CLOSED);
        assert_eq!(parse("Mo-Fr 9:00-18:00;").unwrap()[0], open(&[H9_18]));
    }

    #[test]
    fn leaves_what_a_week_cannot_show() {
        for v in [
            "SH,PH off",
            "Mo \"by appointment\"",
            "Mo-Fr 09:00-18:00 \"\"",
            "Mo-Fr 09:00-18:00 || \"call\"",
            "Mo[1] 09:00-12:00",
            "mo-fr 09:00-18:00",
            "Mo-Fr: 09:00-18:00",
            "Mo-Fr 9-18",
            "Mo-Fr 09:00-18:00 open",
        ] {
            assert!(parse(v).is_none(), "{v}");
        }
    }

    #[test]
    fn writes_one_tidy_form() {
        let mut w = empty();
        for day in &mut w[..5] {
            *day = open(&[H9_18]);
        }
        w[5] = open(&[[600, 840]]);
        w[6] = DayHours::CLOSED;
        w[PH] = DayHours::CLOSED;
        assert_eq!(format(&w), "Mo-Fr 09:00-18:00; Sa 10:00-14:00; Su,PH off");
        let mut w = empty();
        w[0] = open(&[[1020, 1230], [540, 840], [800, 900]]);
        w[2] = w[0].clone();
        w[5] = open(&[[1320, 1560]]);
        w[6] = open(&[[1320, 1560]]);
        assert_eq!(format(&w), "Mo,We 09:00-15:00,17:00-20:30; Sa,Su 22:00-02:00");
        assert_eq!(format(&parse("24/7").unwrap()), "24/7");
        assert_eq!(format(&parse("Mo-Su 00:00-24:00; PH off").unwrap()), "24/7; PH off");
        assert_eq!(format(&empty()), "");
        let mut w = empty();
        w[0] = open(&[[600, 1500]]);
        assert_eq!(format(&w), "Mo 10:00-01:00");
        w[0] = open(&[[60, 1500]]);
        assert_eq!(format(&w), "Mo 01:00-25:00");
        assert_eq!(parse("Mo 01:00-25:00").unwrap(), w);
    }

    #[test]
    fn reads_seasons_and_open_ends() {
        let h = parse_all("Mo-Fr 09:00-18:00; Jul-Aug Mo-Fr 09:00-14:00; Nov-Feb Sa off").unwrap();
        assert_eq!(h.base[0], open(&[H9_18]));
        assert_eq!(h.seasons.len(), 2);
        assert_eq!(h.seasons[0].0, Period::Months(0b0000_1100_0000));
        assert_eq!(h.seasons[0].1[0], open(&[[540, 840]]));
        assert_eq!(h.seasons[0].1[5], DayHours::Unset, "follows the rest of the year");
        assert_eq!(h.seasons[1].0, Period::Months(0b1100_0000_0011));
        assert_eq!(h.seasons[1].1[5], DayHours::CLOSED);
        assert!(parse("Jul-Aug Mo-Fr 09:00-14:00").is_none(), "one week can't show a season");
        assert_eq!(parse_all("Jun-Sep 10:00-22:00").unwrap().seasons[0].1[6], open(&[[600, 1320]]));
        let h = parse_all("Mo-Sa 09:00-14:00,17:00+").unwrap();
        assert_eq!(h.base[0], open(&[[540, 840], [1020, OPEN_END]]));
        assert!(parse_all("Mo 25:00+").is_none());
    }

    #[test]
    fn reads_school_holidays_the_sun_and_comments() {
        let h = parse_all("Mo-Fr 09:00-18:00; SH Mo-Fr 10:00-14:00; PH off \"except Easter\"").unwrap();
        assert_eq!(h.seasons, [(Period::Sh, {
            let mut w = empty();
            for day in &mut w[..5] {
                *day = open(&[[600, 840]]);
            }
            w
        })]);
        assert_eq!(h.base[PH], DayHours::Closed { comment: Some("except Easter".into()) });
        assert_eq!(parse_all("Mo-Fr 09:00-18:00; SH off").unwrap().seasons[0].1[3], DayHours::CLOSED);
        let w = parse("Mo-Su sunrise-sunset; Sa 10:00-dusk").unwrap();
        assert_eq!(w[0], open(&[[SUNRISE, SUNSET]]));
        assert_eq!(w[5], open(&[[600, DUSK]]));
        let w = parse("Mo-Fr 09:00-14:00 \"by appointment\"; Sa 10:00-12:00").unwrap();
        assert_eq!(w[0].comment(), Some("by appointment"));
        assert_eq!(w[5].comment(), None);
    }

    #[test]
    fn reads_dates_weeks_and_offsets() {
        let h = parse_all("Mo-Sa 09:00-21:00; Dec 24,Dec 31 09:00-14:00; Dec 25-26,Jan 01 off").unwrap();
        assert_eq!(h.seasons[0].0, Period::Dates(vec![[(11, 24), (11, 24)], [(11, 31), (11, 31)]]));
        assert_eq!(h.seasons[1].0, Period::Dates(vec![[(11, 25), (11, 26)], [(0, 1), (0, 1)]]));
        assert_eq!(h.seasons[1].1[2], DayHours::CLOSED);
        let h = parse_all("week 01-10,40-52/2 Mo 08:00-12:00").unwrap();
        assert_eq!(h.seasons[0].0, Period::Weeks(vec![(1, 10, 1), (40, 52, 2)]));
        let w = parse("Mo-Su (sunrise+01:00)-(sunset-00:30)").unwrap();
        assert_eq!(w[0], open(&[[sun(1, 60).unwrap(), sun(2, -30).unwrap()]]));
        assert_eq!(approx(sun(2, -30).unwrap()), 1170);
        assert_eq!(parse_period("Dec 24-Jan 06"), Some(Period::Dates(vec![[(11, 24), (0, 6)]])));
        for bad in ["Dec 32 off", "week 54 Mo 08:00-12:00", "(noon+01:00)-18:00", "Mo (sunrise+1:00)-18:00", "2025 Dec 24 off", "Dec 24 Jan off"] {
            assert!(parse_all(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn writes_dates_weeks_and_offsets_back() {
        for v in [
            "Mo-Sa 09:00-21:00; Dec 24,Dec 31 09:00-14:00; Dec 25-26,Jan 01 off",
            "week 01-10,40-52/2 Mo 08:00-12:00",
            "Mo-Su (sunrise+01:00)-(sunset-00:30)",
            "Dec 24-Jan 06 Sa 10:00-14:00",
            "Mo-Fr 09:00-18:00; Dec 24 off",
        ] {
            let h = parse_all(v).unwrap();
            assert_eq!(format_all(&h), v);
            assert_eq!(parse_all(&format_all(&h)).unwrap(), h);
        }
        assert_eq!(format_all(&parse_all("Mo-Fr 09:00-18:00; Dec 31 24/7").unwrap()), "Mo-Fr 09:00-18:00; Dec 31 00:00-24:00");
    }

    #[test]
    fn with_seasons_holidays_come_last() {
        let h = parse_all("Tu-Su 10:00-18:00; Su,PH off; SH Tu-Su 10:00-20:00").unwrap();
        assert_eq!(format_all(&h), "Tu-Sa 10:00-18:00; Su off; SH Tu-Su 10:00-20:00; PH off");
        let v = "Mo-Fr 09:00-18:00; SH Tu-Su 10:00-20:00; PH off \"except Easter\"";
        assert_eq!(format_all(&parse_all(v).unwrap()), v);
        let v = "Mo-Fr 09:00-18:00 \"a; b\"; Jul,Aug Mo-Fr 09:00-14:00";
        assert_eq!(format_all(&parse_all(v).unwrap()), v);
    }

    #[test]
    fn writes_school_holidays_the_sun_and_comments_back() {
        for v in [
            "Mo-Fr 09:00-18:00; SH Mo-Fr 10:00-14:00",
            "Mo-Su sunrise-sunset",
            "Mo-Fr 09:00-14:00,16:00-dusk; Sa dawn-12:00",
            "Mo-Fr 09:00-18:00 \"by appointment\"; Sa 10:00-14:00; PH off \"except Easter\"",
            "Fr,Sa sunset+",
        ] {
            let h = parse_all(v).unwrap();
            assert_eq!(format_all(&h), v);
            assert_eq!(parse_all(&format_all(&h)).unwrap(), h);
        }
        assert_eq!(format_all(&parse_all("Mo 09:00-12:00 \"a\"; Tu 09:00-12:00 \"b\"").unwrap()), "Mo 09:00-12:00 \"a\"; Tu 09:00-12:00 \"b\"");
        assert_eq!(period_label(&Period::Sh), "SH");
        assert_eq!(parse_period("SH"), Some(Period::Sh));
    }

    #[test]
    fn writes_seasons_after_the_rest_of_the_year() {
        for v in [
            "Mo-Fr 09:00-18:00; Jul,Aug Mo-Fr 09:00-14:00; Nov-Feb Sa off",
            "Jun-Sep Mo-Su 10:00-22:00; Oct-May Mo-Fr 09:00-18:00",
            "Mo-Sa 09:00-14:00,17:00+",
            "Jan,Mar Mo 08:00-12:00",
        ] {
            let h = parse_all(v).unwrap();
            assert_eq!(format_all(&h), v);
            assert_eq!(parse_all(&format_all(&h)).unwrap(), h);
        }
        assert_eq!(months_label(0b1000_0000_0111), "Dec-Mar");
        assert_eq!(months_label(0x0fff), "Jan-Dec");
        assert_eq!(parse_period("Nov-Feb"), Some(Period::Months(0b1100_0000_0011)));
        assert_eq!(parse_period("Jun Mo"), None);
    }

    #[test]
    fn writing_reads_back_the_same() {
        for v in ["Mo-Fr 09:00-18:00; Sa 10:00-14:00; Su,PH off", "Mo,We,Fr 08:00-12:00,13:00-17:00", "Tu-Th 10:00-02:00; PH 10:00-14:00", "24/7", "Mo-Su 09:00-21:00"] {
            let w = parse(v).unwrap();
            assert_eq!(format(&w), v);
            assert_eq!(parse(&format(&w)).unwrap(), w);
        }
    }

    #[test]
    fn a_night_isnt_cut_by_the_next_days_rule() {
        for (from, to) in [
            ("Mo-Th 18:00-01:00; Fr,Sa 18:00-03:00", "Mo-Th 18:00-01:00, Fr,Sa 18:00-03:00"),
            ("Su-Th 11:00-03:00, Fr-Sa 11:00-05:00", "Mo-Th,Su 11:00-03:00, Fr,Sa 11:00-05:00"),
            ("Fr 22:00-02:00; Sa 10:00-14:00; Su 10:00-12:00", "Fr 22:00-02:00, Sa 10:00-14:00; Su 10:00-12:00"),
            ("Mo-Fr 18:00-sunrise; Sa 20:00-23:00", "Mo-Fr 18:00-sunrise, Sa 20:00-23:00"),
            ("Fr,Sa 22:00-02:00; Su off", "Su off; Fr,Sa 22:00-02:00"),
            ("Mo-Fr 05:00-01:00; Sa,Su,PH 06:00-00:30", "Mo-Fr 05:00-01:00, Sa,Su 06:00-00:30; PH 06:00-00:30"),
            ("Tu-Sa 18:00-02:00; Su,PH off", "Su off; Tu-Sa 18:00-02:00; PH off"),
            ("Jul Mo-Th 18:00-01:00; Jul Fr 18:00-03:00", "Jul Mo-Th 18:00-01:00, Jul Fr 18:00-03:00"),
            ("Mo-Su 10:00-22:00; Jul Mo-Th 18:00-01:00; Jul Fr 18:00-03:00", "Mo-Su 10:00-22:00; Jul Fr off; Jul Mo-Th 18:00-01:00, Jul Fr 18:00-03:00"),
            ("Th 22:00-04:00; Jul Th 20:00-01:00; Jul Fr 18:00-23:00", "Th 22:00-04:00; Jul Fr off; Jul Th 20:00-01:00, Jul Fr 18:00-23:00"),
        ] {
            let h = parse_all(from).unwrap();
            assert_eq!(format_all(&h), to);
            assert_eq!(parse_all(to).unwrap(), h, "{to}");
            assert_eq!(cut_nights(to), None, "{to}");
        }
        for v in ["Mo-Fr 18:00-24:00; Sa 10:00-14:00", "Fr 18:00+; Sa 10:00-14:00", "Fr 22:00-02:00; Su 10:00-14:00", "Fr 22:00-02:00; Sa 00:00-24:00", "Mo-Th 18:00-01:00; PH off"] {
            assert_eq!(format_all(&parse_all(v).unwrap()), v);
            assert_eq!(cut_nights(v), None, "{v}");
        }
    }

    #[test]
    fn holidays_are_in_the_last_rule() {
        for (from, to) in [
            ("Mo,PH off; Tu-Su 10:00-20:00", "Tu-Su 10:00-20:00; Mo,PH off"),
            ("Mo-Fr 09:00-18:00; Sa 10:00-14:00; Su,PH off", "Mo-Fr 09:00-18:00; Sa 10:00-14:00; Su,PH off"),
            ("Su-Th,PH 12:00-23:30; Fr,Sa 12:00-24:00", "Mo-Th,Su 12:00-23:30; Fr,Sa 12:00-24:00; PH 12:00-23:30"),
            ("Mo-Fr 09:00-18:00; Sa,PH 10:00-14:00; Su off", "Mo-Fr 09:00-18:00; Sa 10:00-14:00; Su off; PH 10:00-14:00"),
            ("Mo,PH off; Tu-Su 18:00-02:00", "Mo off; Tu-Su 18:00-02:00; PH off"),
        ] {
            let h = parse_all(from).unwrap();
            assert_eq!(format_all(&h), to);
            assert_eq!(parse_all(to).unwrap(), h, "{to}");
        }
    }

    #[test]
    fn nights_a_value_cuts() {
        for (v, cut) in [
            ("Mo-Th 18:00-01:00; Fr,Sa 18:00-03:00; Su off", "Th,Sa"),
            ("Mo-Su 18:00-02:00; Fr 18:00-03:00", "Th"),
            ("Fr 22:00-02:00, Sa off", "Fr"),
            ("Aug Fr 22:00-02:00; Aug Sa 10:00-14:00", "Fr"),
            ("Su 22:00-02:00; Mo 10:00-14:00", "Su"),
        ] {
            assert_eq!(cut_nights(v).as_deref(), Some(cut), "{v}");
        }
        for v in ["Sa 10:00-14:00; Fr 22:00-02:00", "Fr 22:00-02:00; Aug Sa 10:00-14:00", "Mo 10:00-12:00 || \"call\""] {
            assert_eq!(cut_nights(v), None, "{v}");
        }
    }

    #[test]
    fn hours_added_to_another_seasons_are_not_read() {
        assert_eq!(parse_all("Mo-Fr 10:00-18:00, Jul Mo 20:00-22:00"), None);
        assert_eq!(parse_all("Jul Mo 10:00-12:00, Mo 20:00-22:00"), None);
        assert!(parse_all("Jul Mo 10:00-12:00, Aug Mo 20:00-22:00").is_some());
        let h = parse_all("Dec 24 10:00-12:00, Dec 24 14:00-16:00").unwrap();
        assert_eq!(h.seasons[0].1[3], open(&[[600, 720], [840, 960]]));
    }

    #[test]
    fn spans_merge_within_a_day() {
        let w = parse("19:30-00:15,00:00-19:30").unwrap();
        assert_eq!(w[0], open(&[[0, 1170], [1170, 1455]]));
        assert_eq!(format(&w), "Mo-Su 00:00-19:30,19:30-00:15");
        assert_eq!(parse(&format(&w)).unwrap(), w);
        assert_eq!(crate::checks::unreadable_at(&format(&w)), None);
        assert_eq!(parse("10:00-14:00,12:00-18:00").unwrap()[0], open(&[[600, 1080]]), "within a day they merge");
    }

    #[test]
    fn weeks_over_the_new_year_are_not_read() {
        assert_eq!(parse_period("week 52-02"), None);
        assert_eq!(parse_all("week 20-01 Mo 10:00-12:00"), None);
        assert_eq!(parse_period("week 20-53"), Some(Period::Weeks(vec![(20, 53, 1)])));
    }

    #[test]
    fn a_step_over_one_week_is_that_week() {
        assert_eq!(parse_period("week 21-21/2"), Some(Period::Weeks(vec![(21, 21, 1)])));
        assert_eq!(period_label(&Period::Weeks(vec![(21, 21, 2), (1, 9, 2)])), "week 21,01-09/2");
    }

    #[test]
    fn seasons_written_again_stay_as_they_are() {
        let h = parse_all("00:00-00:00; Jan PH 00:00-00:00; Feb PH,Mo 01:00-00:00").unwrap();
        let written = format_all(&h);
        assert_eq!(written, "24/7; Feb Mo 01:00-24:00; Feb PH 01:00-24:00; Jan PH 00:00-24:00");
        assert_eq!(format_all(&parse_all(&written).unwrap()), written);
        let mut ph = empty();
        ph[PH] = DayHours::CLOSED;
        let mut mo = empty();
        mo[0] = open(&[H9_18]);
        let aug = Period::Months(1 << 7);
        let twice = Hours { base: empty(), seasons: vec![(aug.clone(), ph), (aug, mo)] };
        assert_eq!(format_all(&twice), "Aug Mo 09:00-18:00; Aug PH off");
    }

    #[test]
    fn school_holidays_have_no_public_holidays_of_their_own() {
        assert_eq!(parse_all("SH PH off"), None);
        assert_eq!(parse_all("SH Mo-Fr,PH off"), None);
        let h = parse_all("SH Mo-Fr 10:00-12:00; PH off").unwrap();
        assert_eq!(h.base[PH], DayHours::CLOSED, "a rule of its own: all year");
        assert_eq!(h.seasons[0].1[PH], DayHours::Unset);
        assert_eq!(format_all(&h), "SH Mo-Fr 10:00-12:00; PH off");
    }

    #[test]
    fn a_season_that_says_nothing_is_left_out() {
        let mut base = empty();
        base[3] = DayHours::CLOSED;
        base[PH] = DayHours::CLOSED;
        let h = Hours { base, seasons: vec![(Period::Months(1), empty())] };
        assert_eq!(format_all(&h), "Th,PH off");
    }
}

#[cfg(test)]
pub(crate) mod props {
    use super::*;
    use mapache_core::testkit::props::{broken, config, text};
    use proptest::prelude::*;

    pub(crate) const PIECES: &[&str] = &[
        "Mo", "Tu", "We", "Th", "Fr", "Sa", "Su", "PH", "SH", "off", "closed", "open", "unknown", "24/7", "Jan", "Jun", "Sep",
        "Dec", "week", "01", "10", "24", "53", "2026", "09:00", "18:00", "24:00", "00:00", "25:61", "9", "sunrise", "sunset", "dawn",
        "dusk", "easter", "+", "-", ",", ";", ":", "||", " ", "[1]", "[-1]", "[", "]", "(", ")", "/", "\"note\"", "\"", "\u{a0}", "é",
    ];

    pub(crate) fn valid() -> impl Strategy<Value = String> {
        let day = prop::sample::select(&DAYS[..]);
        let range = (day.clone(), prop::option::of(day)).prop_map(|(a, b)| b.map_or(a.to_string(), |b| format!("{a}-{b}")));
        let days = prop::collection::vec(prop_oneof![5 => range, 1 => Just("PH".to_string())], 1..3).prop_map(|v| v.join(","));
        let period = period();
        let clock = prop_oneof![
            12 => (0u16..=23, prop::sample::select(&[0u16, 15, 30, 45][..])),
            2 => (24u16..=47, prop::sample::select(&[0u16, 30][..])),
            1 => Just((48u16, 0u16)),
            1 => (0u16..=99, 0u16..=99),
        ]
        .prop_map(|(h, m)| format!("{h:02}:{m:02}"));
        let sun = (prop::sample::select(&["dawn", "sunrise", "sunset", "dusk"][..]), prop::option::of((any::<bool>(), 0u16..=9, 0u16..=59)))
            .prop_map(|(e, off)| match off {
                Some((later, h, m)) => format!("({e}{}{h:02}:{m:02})", if later { '+' } else { '-' }),
                None => e.to_string(),
            });
        let time = prop_oneof![6 => clock, 1 => sun];
        let span = (time.clone(), prop_oneof![5 => time.prop_map(|t| format!("-{t}")), 1 => Just("+".to_string())]).prop_map(|(a, b)| a + &b);
        let state = prop_oneof![
            6 => prop::collection::vec(span, 1..4).prop_map(|v| v.join(",")),
            1 => Just("off".to_string()),
            1 => Just("closed".to_string()),
        ];
        let comment = prop::sample::select(&["\"by appointment\"", "\"a; b, c\"", "\"ñ é\""][..]);
        let rule = prop_oneof![
            12 => (prop::option::of(period), prop::option::of(days), state, prop::option::of(comment))
                .prop_map(|(p, d, s, c)| [p, d, Some(s), c.map(String::from)].into_iter().flatten().collect::<Vec<_>>().join(" ")),
            1 => Just("24/7".to_string()),
        ];
        let sep = prop_oneof![8 => Just("; "), 4 => Just(", "), 1 => Just(" || ")];
        (rule.clone(), prop::collection::vec((sep, rule), 0..4)).prop_map(|(first, rest)| rest.into_iter().fold(first, |v, (sep, r)| v + sep + &r))
    }

    fn period() -> impl Strategy<Value = String> {
        let month = prop::sample::select(&MONTHS[..]);
        let date = (month.clone(), 1u8..=31).prop_map(|(m, d)| format!("{m} {d:02}"));
        prop_oneof![
            3 => (month.clone(), prop::option::of(month.clone())).prop_map(|(a, b)| b.map_or(a.to_string(), |b| format!("{a}-{b}"))),
            1 => prop::collection::vec(month, 2..4).prop_map(|v| v.join(",")),
            2 => (date.clone(), prop::option::of(date)).prop_map(|(a, b)| b.map_or(a.clone(), |b| format!("{a}-{b}"))),
            1 => (1u8..=53, 1u8..=53, prop::option::of(2u8..=4))
                .prop_map(|(a, b, n)| format!("week {a:02}-{b:02}{}", n.map_or(String::new(), |n| format!("/{n}")))),
            1 => Just("SH".to_string()),
        ]
    }

    pub(crate) fn hours() -> impl Strategy<Value = Hours> {
        let sun = || (0usize..4, -499i16..=499).prop_map(|(w, off)| sun(w, off).expect("in range"));
        let start = prop_oneof![5 => 0u16..1440, 1 => sun()];
        let span = start
            .prop_flat_map(move |a| {
                let clock = if is_event(a) { (0u16..=2880).boxed() } else { (a + 1..=(a + 1440).min(2880)).boxed() };
                prop_oneof![5 => clock, 1 => sun(), 1 => Just(OPEN_END)].prop_map(move |b| [a, b])
            })
            .prop_filter("a span hours_set takes", |s| valid_span(*s));
        let comment = prop::option::of(prop::sample::select(&["by appointment", "a; b, c", "ñ é", "24/7"][..]).prop_map(String::from));
        let day = prop_oneof![
            2 => Just(DayHours::Unset),
            1 => comment.clone().prop_map(|comment| DayHours::Closed { comment }),
            4 => (prop::collection::vec(span, 1..4), comment).prop_map(|(spans, comment)| DayHours::Open { spans, comment }),
        ];
        let week = (prop::collection::vec(day, 8), prop::option::of(0..PH)).prop_map(|(mut d, as_day)| -> Week {
            if let Some(i) = as_day {
                d[PH] = d[i].clone();
            }
            d.try_into().expect("8 days")
        });
        let season = (period().prop_filter_map("a period", |p| parse_period(&p)), week.clone());
        (week, prop::collection::vec(season, 0..3)).prop_map(|(base, mut seasons)| {
            for (p, w) in &mut seasons {
                if *p == Period::Sh {
                    w[PH] = DayHours::Unset;
                }
            }
            Hours { base, seasons }
        })
    }

    pub(crate) fn value() -> impl Strategy<Value = String> {
        broken(valid(), PIECES)
    }

    fn within(d: &DayHours, m: u16) -> bool {
        let DayHours::Open { spans, .. } = d else { return false };
        spans.iter().any(|&[a, b]| {
            let end = match (is_event(a), is_event(b)) {
                (false, false) => b,
                _ if b == OPEN_END || approx(b) > approx(a) => approx(b),
                _ => approx(b) + 1440,
            };
            (approx(a)..end).contains(&m)
        })
    }

    type Alone = (Option<usize>, (Vec<usize>, bool), DayHours);

    fn read_spans(written: &str) -> (Hours, Vec<Alone>) {
        let (h, rules) = read(written).expect("written");
        let (mut texts, mut from, mut quoted, mut said) = (Vec::new(), 0, false, false);
        let b = written.as_bytes();
        for i in 0..b.len() {
            match b[i] {
                b'\x22' => quoted = !quoted,
                _ if quoted => {}
                b':' => said = true,
                b'f' if written[..=i].ends_with(" off") => said = true,
                b';' | b',' if b.get(i + 1) == Some(&b' ') && (b[i] == b';' || said) => {
                    texts.push(&written[from..i]);
                    (from, said) = (i + 2, false);
                }
                _ => {}
            }
        }
        texts.push(&written[from..]);
        assert_eq!(texts.len(), rules.len(), "{written}");
        let alone = texts.iter().zip(rules).map(|(t, r)| {
            let one = parse_all(t).expect("a rule alone");
            let week = one.seasons.first().map_or(one.base, |s| s.1.clone());
            let days: Vec<usize> = (0..=PH).filter(|&d| week[d] != DayHours::Unset).collect();
            let hours = days.first().map_or(DayHours::Unset, |&d| week[d].clone());
            (r.season, (days, r.added), hours)
        });
        let alone = alone.collect();
        (h, alone)
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn any_hours_value_parses_without_panicking(s in prop_oneof![text(PIECES, 24), value()]) {
            let _ = parse_all(&s);
            let _ = parse(&s);
        }

        #[test]
        fn any_period_parses_without_panicking(s in text(PIECES, 8)) {
            let _ = parse_period(&s);
        }

        #[test]
        fn hours_written_read_back_the_same(s in prop_oneof![valid(), value()]) {
            if let Some(h) = parse_all(&s) {
                let written = format_all(&h);
                let back = parse_all(&written);
                prop_assert!(back.is_some(), "{} -> {} can't be read", s, written);
                let back = back.unwrap();
                prop_assert_eq!(&back.base, &h.base, "{} -> {}", s, written);
                prop_assert!(
                    back.seasons.len() == h.seasons.len()
                        && h.seasons.iter().all(|x| back.seasons.contains(x))
                        && back.seasons.iter().all(|x| h.seasons.contains(x)),
                    "{} -> {}: {:?} became {:?}", s, written, h.seasons, back.seasons
                );
                prop_assert_eq!(format_all(&back), written.clone(), "{} -> {}", s, written);
            }
        }

        #[test]
        fn hours_the_panel_makes_are_written_stably(h in hours()) {
            let written = format_all(&h);
            prop_assume!(!written.is_empty());
            let back = parse_all(&written);
            prop_assert!(back.is_some(), "{:?} -> {} can't be read", h, written);
            prop_assert_eq!(format_all(&back.unwrap()), written.clone(), "{:?}", h);
        }

        #[test]
        fn hours_written_mean_the_same(h in hours()) {
            let written = format_all(&h);
            prop_assume!(!written.is_empty());
            prop_assert_eq!(cut_nights(&written), None, "{}", written);
            let (h, rules) = read_spans(&written);
            for now in std::iter::once(None).chain((0..h.seasons.len()).map(Some)) {
                let of = |d: usize| match now {
                    Some(s) if h.seasons[s].1[d] != DayHours::Unset => (now, &h.seasons[s].1[d]),
                    _ => (None, &h.base[d]),
                };
                let holiday = now.map(|s| &h.seasons[s].1[PH]).filter(|x| **x != DayHours::Unset).unwrap_or(&h.base[PH]);
                for d in (0..7).filter(|_| *holiday != DayHours::Unset) {
                    for m in (0..1440).step_by(5) {
                        let mut open = false;
                        for (_, (days, added), hours) in rules.iter().filter(|r| r.0.is_none() || r.0 == now) {
                            if days.contains(&d) || days.contains(&PH) {
                                open = within(hours, m) || (*added && open && !matches!(hours, DayHours::Closed { .. }));
                            }
                        }
                        prop_assert_eq!(open, within(holiday, m), "{}: a holiday on day {} at {}, season {:?}", written, d, m, now);
                    }
                }
                for d in 0..7 {
                    let ((here, today), (there, before)) = (of(d), of((d + 6) % 7));
                    if here != there {
                        continue;
                    }
                    for m in (0..1440).step_by(5) {
                        let meant = within(today, m) || within(before, m + 1440);
                        let mut open = false;
                        for (_, (days, added), hours) in rules.iter().filter(|r| r.0.is_none() || r.0 == now) {
                            if days.contains(&d) {
                                match hours {
                                    DayHours::Closed { .. } => open = false,
                                    _ if !added => open = within(hours, m),
                                    _ => open |= within(hours, m),
                                }
                            }
                            open |= days.contains(&((d + 6) % 7)) && within(hours, m + 1440);
                        }
                        prop_assert_eq!(open, meant, "{}: day {} at {}, season {:?}", written, d, m, now);
                    }
                }
            }
        }

        #[test]
        fn a_week_written_reads_back_the_same(s in prop_oneof![valid(), value()]) {
            if let Some(w) = parse(&s) {
                let written = format(&w);
                prop_assert_eq!(parse(&written), Some(w), "{} -> {}", s, written);
            }
        }
    }
}
