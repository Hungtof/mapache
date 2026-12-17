use eframe::egui::{self, RichText};

use crate::i18n::tr;

pub(crate) const GROUPS: &[(&str, &[(&str, &str)])] = &[
    (
        "Combining terms",
        &[
            ("highway name", "All terms must match"),
            ("shop | amenity", "Either side (OR also works). There are no parentheses, so a b | c is (a and b) or c"),
        ],
    ),
    (
        "Keys and values",
        &[
            ("building", "Has the key"),
            ("-name", "Lacks the key"),
            ("highway=residential", "That value"),
            ("highway=*", "Any value"),
            ("highway=footway|path", "One of these values"),
            ("name!=Main", "Another value, or no value"),
            ("surface!=asphalt|concrete", "None of these values, or no value"),
        ],
    ),
    (
        "Text in values",
        &[
            ("name~main", "A value containing it, in any case"),
            ("name!~main", "No value containing it, or no value"),
            ("ref~/^A\\d+$/", "A value matching a regular expression"),
            ("ref~/^a/i", "The same in any case"),
            ("ref!~/^A/", "No value matching it, or no value"),
            ("name~/  /", "A regular expression can have spaces. It ends at a / before a space or the end"),
        ],
    ),
    (
        "Numbers",
        &[
            ("maxspeed>100", "A number compared (>, >=, <, <=). A value that isn't one doesn't match"),
            ("width<=1.2m", "Read in the unit written (m, km/h, t, %, °), no space before it"),
            ("|incline|>8%", "Its absolute value"),
        ],
    ),
    (
        "Key patterns",
        &[
            ("name:*", "A key that fits (* is any text, or none)"),
            ("*:lanes", "A key ending in :lanes"),
            ("*name", "name, old_name, alt_name…"),
            ("-name:*", "No key that fits"),
            ("name:*=Paris", "A key that fits, with that value"),
            ("*=FIXME", "Any key with that value"),
            ("name:*!=Paris", "No key that fits has that value"),
        ],
    ),
    (
        "Objects",
        &[
            ("type:way", "Object type (node, way, relation)"),
            ("n123", "That object, by its id (also w45, r6; n-1 is one not uploaded yet)"),
            ("closed", "A closed way"),
            ("untagged", "No tags at all"),
            ("only:type,name", "No keys other than these"),
            ("in:way", "A node of a way"),
            ("in:relation", "A member of a relation"),
            ("in:type=route", "A member of a relation where that term holds"),
            ("-in:way", "Not so (also -in:relation…)"),
            ("nodes:>500", "A way with that many nodes (a closed way counts its first twice)"),
            ("ways:>2", "A node in that many ways"),
        ],
    ),
    (
        "Edits",
        &[
            ("modified", "Edited here (new, changed, or a way whose nodes moved)"),
            ("new", "Created here, not uploaded yet"),
            ("user:name", "Last edited by that user (user:\"Some Name\" with spaces)"),
            ("changeset:123", "Last edited in that changeset"),
            ("version:1", "That version (also version:>3, version:<=2)"),
            ("timestamp:2020", "Last edited that year (2020-05, 2020-05-17 too, UTC)"),
            ("timestamp:<2015", "Before then (also >, >=, <=)"),
            ("-user:name", "Not so, or not known (also -version:1…)"),
        ],
    ),
    (
        "Quotes",
        &[
            ("name=\"Main Street\"", "A value with spaces"),
            ("turn:lanes=\"left|through\"", "A quoted value is taken as it is (one value, not two)"),
            ("\"a*b\"", "A quoted key too (no pattern)"),
        ],
    ),
];

#[derive(Default)]
pub struct QueryHelp {
    pub open: bool,
}

fn request_id() -> egui::Id {
    egui::Id::unique("query_help_request")
}

pub fn request(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(request_id(), true));
}

pub fn button(ui: &mut egui::Ui) -> egui::Response {
    let r = crate::ui::icon_button(ui, "circle-help").on_hover_text(tr("Tag query reference"));
    if r.clicked() {
        request(ui.ctx());
    }
    r
}

impl QueryHelp {
    pub fn ui(&mut self, ctx: &egui::Context) {
        let id = egui::Id::unique("query_help_window");
        if ctx.data_mut(|d| d.remove_temp::<bool>(request_id())).unwrap_or(false) {
            self.open = true;
            ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, id));
        }
        if !self.open {
            return;
        }
        crate::theme::window(ctx, "circle-help", tr("Tag query reference"), id).open(&mut self.open).default_size([560.0, 600.0]).show(ctx, |ui| {
            ui.label(crate::theme::hint(tr("The same queries work in the command bar (after ?), view filters, Find and replace, Download with a query, My rules, point icons and packs.")));
            ui.add_space(crate::theme::space::S);
            let font = egui::TextStyle::Monospace.resolve(ui.style());
            let color = ui.visuals().text_color();
            let examples = GROUPS.iter().flat_map(|(_, terms)| terms.iter().map(|(ex, _)| *ex));
            let width = examples.map(|ex| ui.fonts_mut(|f| f.layout_no_wrap(ex.to_string(), font.clone(), color).size().x)).fold(0.0, f32::max);
            crate::theme::scroll(ui, |ui| {
                for (i, (group, terms)) in GROUPS.iter().enumerate() {
                    if i > 0 {
                        crate::theme::group_gap(ui);
                    }
                    crate::theme::group_title(ui, tr(group), None);
                    egui::Grid::new(("query_help", i)).num_columns(2).min_col_width(width).spacing([crate::theme::space::L, crate::theme::space::S]).show(ui, |ui| {
                        for (example, what) in terms.iter() {
                            ui.add(egui::Label::new(RichText::new(*example).monospace()).selectable(true));
                            ui.add(egui::Label::new(tr(what)).wrap());
                            ui.end_row();
                        }
                    });
                }
            });
        });
    }
}
