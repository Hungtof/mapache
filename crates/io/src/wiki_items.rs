use std::collections::{BTreeMap, HashMap};
use std::io::BufRead;

const SOURCE: &str = "https://wiki.openstreetmap.org/dump/wikibase-rdf.ttl.gz";

pub fn download_requires(progress: &dyn Fn(u64, Option<u64>)) -> Result<BTreeMap<String, Vec<String>>, String> {
    let reader = crate::http::counted(SOURCE, 200 << 20, progress)?;
    let found = requires(std::io::BufReader::with_capacity(1 << 16, flate2::read::MultiGzDecoder::new(reader)))?;
    if found.is_empty() {
        return Err("no required tags in the wiki's data items".into());
    }
    Ok(found)
}

pub fn requires(r: impl BufRead) -> Result<BTreeMap<String, Vec<String>>, String> {
    let mut names: HashMap<String, String> = HashMap::new();
    let mut needs: Vec<(String, String)> = Vec::new();
    let (mut item, mut predicate) = (None::<String>, String::new());
    for line in r.lines() {
        let line = line.map_err(|e| format!("bad wiki data items: {e}"))?;
        let mut rest = line.trim();
        if rest.is_empty() {
            item = None;
            continue;
        }
        if !line.starts_with(['\t', ' ']) {
            let (subject, tail) = rest.split_once(' ').unwrap_or((rest, ""));
            item = subject.strip_prefix("wd:").filter(|q| q.starts_with('Q')).map(str::to_string);
            predicate.clear();
            rest = tail;
        }
        let Some(q) = &item else { continue };
        if let Some((p, tail)) = rest.split_once(' ').filter(|(p, _)| !p.starts_with(['"', '<', '_']) && !p.starts_with("wd:")) {
            predicate = p.to_string();
            rest = tail;
        }
        let object = rest.trim_end_matches([' ', ',', ';', '.']);
        match predicate.as_str() {
            "wdt:P19" => drop(text(object).map(|t| names.insert(q.clone(), t))),
            "wdt:P16" => drop(text(object).map(|t| names.entry(q.clone()).or_insert(t))),
            "wdt:P22" => needs.extend(object.strip_prefix("wd:").map(|o| (q.clone(), o.to_string()))),
            _ => {}
        }
    }
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (q, o) in needs {
        if let (Some(tag), Some(needed)) = (names.get(&q), names.get(&o)) {
            let list = out.entry(tag.clone()).or_default();
            if !list.contains(needed) {
                list.push(needed.clone());
            }
        }
    }
    Ok(out)
}

fn text(object: &str) -> Option<String> {
    serde_json::from_str::<String>(object).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn required_tags_of_the_dump() {
        let ttl = r#"@prefix wd: <https://wiki.openstreetmap.org/entity/> .

data:Q1 a schema:Dataset ;
	schema:about wd:Q1 .

wd:Q1 a wikibase:Item .

wd:Q1 wdt:P2 wd:Q7 ;
	wdt:P16 "crossing" ;
	wdt:P22 wd:Q2,
		wd:Q3,
		wd:Q9 ;
	wdt:P31 "Key:crossing"@en,
		"ES:Key:crossing"@es ;
	p:P22 wds:Q1-aa .

wds:Q1-aa a wikibase:Statement ;
	ps:P22 wd:Q4 .

wd:Q2 wdt:P16 "highway" ;
	wdt:P19 "highway=crossing" .

wd:Q3 wdt:P19 "railway=crossing" .

wd:Q4 wdt:P16 "odd\"key" ;
	wdt:P22 wd:Q2 .
"#;
        let r = requires(ttl.as_bytes()).unwrap();
        assert_eq!(r["crossing"], ["highway=crossing", "railway=crossing"], "an item without a key or tag is left out");
        assert_eq!(r["odd\"key"], ["highway=crossing"]);
        assert_eq!(r.len(), 2);
    }
}
