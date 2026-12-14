use std::path::{Path, PathBuf};

use crate::i18n::tr;

const START: &str = "<!-- actions: written by a test from the actions themselves -->";
const END: &str = "<!-- actions end -->";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn actions_markdown() -> String {
    let mut ed = mapache_editor::Editor::new();
    mapache_modules::register(&mut ed, &Default::default(), |_| true);
    let specs = ed.actions();
    let mut categories: Vec<&str> = Vec::new();
    for a in &specs {
        if !categories.contains(&a.category.as_str()) {
            categories.push(&a.category);
        }
    }
    let reach = |x: &str| match x {
        "files" => tr("files").to_string(),
        "network" => tr("network").to_string(),
        // TRANSLATORS: noun in the "Reaches" column of the actions table ("files, network, upload").
        "upload" => crate::i18n::trc("access", "upload").to_string(),
        other => other.to_string(),
    };
    let cell = |s: &str| s.replace('|', "\\|");
    let mut out = String::new();
    for c in categories {
        out.push_str(&format!("\n### {}\n\n| {} | {} | {} | {} |\n| --- | --- | --- | --- |\n", tr(c), tr("Action"), "id", tr("Params"), tr("Reaches")));
        for a in specs.iter().filter(|a| a.category == c) {
            let params: Vec<String> = a.params.iter().map(|p| if p.required { format!("`{}`", p.name) } else { format!("[`{}`]", p.name) }).collect();
            let mut reaches: Vec<String> = a.access.iter().map(|x| reach(x)).collect();
            reaches.extend(a.access_if.iter().map(|(p, x)| format!("{} ({} `{p}`)", reach(x), tr("with"))));
            out.push_str(&format!("| {} | `{}` | {} | {} |\n", cell(tr(&a.name)), a.id, params.join(" "), reaches.join(", ")));
        }
    }
    out
}

#[test]
fn the_actions_page_is_current() {
    let update = std::env::var_os("MAPACHE_UPDATE_DOCS").is_some();
    for (lang, page) in [("en", "docs/guide/actions-and-mcp.md"), ("es", "docs/guide/es/actions-and-mcp.md")] {
        crate::i18n::set(lang);
        let path = root().join(page);
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{page}: {e}"));
        let (a, b) = (text.find(START).unwrap_or_else(|| panic!("{page}: no {START}")), text.find(END).unwrap_or_else(|| panic!("{page}: no {END}")));
        let want = format!("{}{START}\n{}\n{}", &text[..a], actions_markdown(), &text[b..]);
        if update {
            std::fs::write(&path, &want).unwrap();
        } else {
            assert!(text == want, "{page} lists the actions as they were: run MAPACHE_UPDATE_DOCS=1 cargo test -p mapache-app actions_page");
        }
        for t in mapache_mcp::tool_names() {
            assert!(text.contains(&format!("`{t}`")), "{page} doesn't name the MCP tool {t}");
        }
    }
    crate::i18n::set("en");
}
