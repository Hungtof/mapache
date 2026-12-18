use eframe::egui;
use mapache_core::{DataSet, Prim};
use mapache_editor::ActionCall;

use crate::i18n::tr;

#[allow(clippy::too_many_arguments)]
pub(crate) fn count(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>, tip: &str, framed: bool, prims: &[Prim], ds: &DataSet, calls: &mut Vec<ActionCall>, hover: &mut Vec<Prim>) -> bool {
    let text = text.into();
    let text = if framed { text } else { text.color(ui.visuals().hyperlink_color) };
    let r = ui.add(egui::Button::new(text).small().frame(framed)).on_hover_text(tip);
    if r.hovered() {
        *hover = prims.to_vec();
    }
    if r.clicked() {
        calls.push(crate::map::select(ds, prims));
    }
    r.clicked()
}

pub fn expected(ds: &DataSet, p: Prim) -> Vec<(String, Vec<String>)> {
    let packs = mapache_mod_ontology::enabled();
    let lang = mapache_mod_ontology::language();
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for (i, f) in mapache_mod_ontology::checks::findings_of(ds, p, &packs, &lang) {
        let name = packs[i].name(&lang);
        let what = match f.key {
            Some(k) => k,
            None => {
                let m = crate::i18n::tr_msg(&f.message);
                m.strip_prefix(&format!("{name}: ")).map_or_else(|| m.clone(), str::to_string)
            }
        };
        match out.iter_mut().find(|(n, _)| *n == name) {
            Some((_, v)) if !v.contains(&what) => v.push(what),
            Some(_) => {}
            None => out.push((name, vec![what])),
        }
    }
    out
}

pub fn colour(s: &str) -> egui::Color32 {
    crate::theme::parse_hex(s).unwrap_or(egui::Color32::from_gray(0x80))
}

pub fn rating_picker(ui: &mut egui::Ui, rating: &mut Option<(String, String)>) {
    let packs = mapache_mod_ontology::enabled();
    let lang = mapache_mod_ontology::language();
    let lang_ref = lang.as_str();
    let choices: Vec<(String, String, String)> = packs
        .iter()
        .filter_map(|c| c.assessment.as_ref().map(|a| (c, a)))
        .flat_map(|(c, a)| a.profiles.iter().map(move |p| (c.id().to_string(), p.id.clone(), format!("{} · {}", c.name(lang_ref), p.label.get(lang_ref).unwrap_or(&p.id)))))
        .collect();
    if choices.is_empty() {
        *rating = None;
        return;
    }
    static FROM_ENV: std::sync::Once = std::sync::Once::new();
    FROM_ENV.call_once(|| {
        if let Some((pk, pr)) = std::env::var("MAPACHE_RATING").ok().as_deref().and_then(|v| v.split_once(':')) {
            *rating = Some((pk.to_string(), pr.to_string()));
        }
    });
    if rating.as_ref().is_some_and(|(pk, pr)| !choices.iter().any(|(a, b, _)| a == pk && b == pr)) {
        *rating = None;
    }
    let current = rating.as_ref().and_then(|(pk, pr)| choices.iter().find(|(a, b, _)| a == pk && b == pr)).map(|x| x.2.clone()).unwrap_or_else(|| tr("Nobody").to_string());
    ui.horizontal(|ui| {
        ui.label(crate::ui::field_label(tr("Accessibility for")));
        crate::ui::select("onto_rating").selected_text(current).width(ui.available_width()).truncate().show_ui(ui, |ui| {
            if ui.selectable_label(rating.is_none(), tr("Nobody")).clicked() {
                *rating = None;
            }
            for (pk, pr, label) in &choices {
                let on = rating.as_ref().is_some_and(|(a, b)| a == pk && b == pr);
                if ui.selectable_label(on, label).clicked() {
                    *rating = Some((pk.clone(), pr.clone()));
                }
            }
        });
    })
    .response
    .on_hover_text(tr("When zoomed in, ways and points are colored by their rating for this profile (dashed where impassable). Where no rule matches what is mapped, nothing is drawn, which isn't proof that it's fine."));
    let Some((pk, _)) = rating.as_ref() else { return };
    let Some(a) = packs.iter().find(|c| c.id() == pk).and_then(|c| c.assessment.as_ref()) else { return };
    ui.indent("rating_legend", |ui| {
        crate::ui::legend(ui, a.levels.iter().filter(|l| l.level > 0).map(|l| (colour(&l.colour), l.label.get(&lang).unwrap_or_default().to_string())));
    });
}
