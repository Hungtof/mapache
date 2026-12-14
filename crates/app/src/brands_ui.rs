use crate::props::PanelCx;
use eframe::egui::{self, RichText};
use mapache_editor::module::{BrandChoice, BrandForm, BrandKind};
use mapache_editor::ActionCall;
use serde_json::json;

use crate::i18n::{tr, trf, trn};
use crate::icons;
use crate::theme::{self, space};

const SHOWN: usize = 30;

fn kind(k: &str) -> &'static str {
    match k {
        "operator" => tr("operator"),
        "network" => tr("network"),
        "flag" => tr("flag"),
        _ => tr("brand"),
    }
}

fn kind_title(k: &str) -> &'static str {
    match k {
        "operator" => tr("Operator"),
        "network" => tr("Network"),
        "flag" => tr("Flag"),
        _ => tr("Brand"),
    }
}

fn pick_one(k: &str) -> &'static str {
    match k {
        "operator" => tr("Pick an operator"),
        "network" => tr("Pick a network"),
        "flag" => tr("Pick a flag"),
        _ => tr("Pick a brand"),
    }
}

fn not_this(k: &str) -> &'static str {
    match k {
        "operator" => tr("Not this operator"),
        "network" => tr("Not this network"),
        "flag" => tr("Not this flag"),
        _ => tr("Not this brand"),
    }
}

fn wikidata_link(ui: &mut egui::Ui, c: &BrandChoice) {
    if let Some(q) = &c.wikidata {
        crate::ui::web_link_small(ui, q, format!("https://www.wikidata.org/wiki/{q}"));
    }
}

pub fn show(ui: &mut egui::Ui, f: &BrandForm, cx: &mut PanelCx) {
    if !f.status.is_empty() {
        ui.label(theme::hint(crate::i18n::tr_msg(&f.status)));
        return;
    }
    let titled = f.kinds.len() > 1;
    for k in &f.kinds {
        if titled {
            theme::section_title(ui, kind_title(&k.kind), None, |_| {});
        }
        kind_block(ui, k, &f.action, titled, cx);
    }
}

fn kind_block(ui: &mut egui::Ui, k: &BrandKind, action: &str, titled: bool, cx: &mut PanelCx) {
    let (out, scope) = (&mut *cx.out, cx.scope);
    let set = |id: &str| ActionCall::new(action, json!({ "id": id }));
    if let Some(m) = &k.matched {
        let name = RichText::new(icons::with("badge-check", &m.name)).strong();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = space::XS;
            ui.spacing_mut().interact_size.y = 0.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::S;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::ui::row_icon_button_if(ui, true, "x").on_hover_text(tr("Remove")).clicked() {
                        out.push(ActionCall::new(action, json!({ "id": m.id, "remove": true })));
                    }
                    wikidata_link(ui, m);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(name).truncate());
                    });
                });
            });
            if !titled {
                let font = egui::TextStyle::Body.resolve(ui.style());
                let icon_w = ui.fonts_mut(|f| f.layout_no_wrap(icons::with("badge-check", ""), font, egui::Color32::WHITE).size().x);
                ui.horizontal(|ui| {
                    ui.add_space(icon_w);
                    ui.label(theme::hint(kind(&m.kind)));
                });
            }
        });
        if !k.changes.is_empty() {
            ui.label(theme::hint(tr("Its tags would be:")));
            for c in &k.changes {
                let text = match &c.from {
                    None => format!("+ {}={}", c.key, c.to),
                    Some(from) => format!("~ {}={} → {}", c.key, from, c.to),
                };
                ui.add(egui::Label::new(RichText::new(text).monospace().size(theme::size::SMALL)).wrap());
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(icons::with("check", tr("Apply these tags"))).clicked() {
                    out.push(set(&m.id));
                }
                if let Some(q) = &m.wikidata
                    && ui.button(not_this(&k.kind)).on_hover_text(trf("Adds {tag}, so it isn't suggested here again", &[("tag", &format!("not:{}:wikidata={q}", k.kind))])).clicked()
                {
                    out.push(ActionCall::new(action, json!({ "id": m.id, "not": true })));
                }
            });
        }
    }
    let others: Vec<&BrandChoice> = k.options.iter().filter(|o| k.matched.as_ref().is_none_or(|m| m.id != o.id)).collect();
    if others.is_empty() {
        return;
    }
    let id = scope.with(("brand_search", &k.kind));
    let mut q: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let title = match (&k.matched, titled) {
        (Some(_), _) => tr("Or another"),
        (None, true) => tr("Pick one"),
        (None, false) => pick_one(&k.kind),
    };
    if titled {
        ui.add_space(space::S);
        ui.label(theme::hint(format!("{title} · {}", others.len())));
    } else {
        theme::section_title(ui, title, Some(others.len()), |_| {});
    }
    ui.add(crate::ui::TextEdit::singleline(&mut q).id(id.with("field")).hint_text(tr("Search by name")).desired_width(f32::INFINITY));
    ui.data_mut(|d| d.insert_temp(id, q.clone()));
    let needle = crate::i18n::Search::new(&q);
    let found: Vec<&BrandChoice> = others.iter().copied().filter(|o| needle.finds(&o.name)).collect();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = space::XS;
        for o in found.iter().take(SHOWN) {
            if ui.add(egui::Button::new(&o.name).frame(false).truncate()).on_hover_text(tr("Set its tags on this place")).clicked() {
                out.push(set(&o.id));
            }
        }
    });
    if found.len() > SHOWN {
        ui.label(theme::hint(trn("{n} more (type to narrow them down)", "{n} more (type to narrow them down)", found.len() - SHOWN)));
    } else if found.is_empty() {
        ui.label(theme::hint(tr("None by that name here")));
    } else if needle.is_empty() {
        ui.label(theme::hint(trn("{n} for this kind of place here", "{n} for this kind of place here", others.len())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_search_is_the_selections() {
        let option = BrandChoice { id: "x".into(), name: "Oxxo".into(), kind: "brand".into(), wikidata: None };
        let kinds = vec![BrandKind { kind: "brand".into(), matched: None, changes: Vec::new(), options: vec![option] }];
        let f = BrandForm { status: String::new(), kinds, action: "tool.brand_set".into() };
        let (one, other) = (egui::Id::unique(("selection", 1)), egui::Id::unique(("selection", 2)));
        let ctx = egui::Context::default();
        let key = |scope: egui::Id| scope.with(("brand_search", "brand"));
        ctx.data_mut(|d| d.insert_temp(key(one), "Ox".to_string()));
        for scope in [one, other] {
            ctx.run_ui(Default::default(), |ui| show(ui, &f, &mut PanelCx { out: &mut Vec::new(), hover: &mut Vec::new(), preview: &mut None, scope, issues: &[] })).textures_delta.clear();
        }
        let typed = |scope: egui::Id| ctx.data(|d| d.get_temp::<String>(key(scope)));
        assert_eq!(typed(one).as_deref(), Some("Ox"));
        assert_eq!(typed(other).as_deref(), Some(""));
    }
}
