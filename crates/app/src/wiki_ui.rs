use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};

use eframe::egui::{self, Pos2, RichText, Sense, Stroke, TextureHandle, Vec2};
use mapache_io::wiki::TagWiki;

use crate::i18n::{tr, trf};
use crate::icons;

enum State {
    Loading,
    Ready(Box<TagWiki>),
    Failed(String),
}

enum Msg {
    Info(String, Result<Box<TagWiki>, String>),
    Image(String, Result<egui::ColorImage, String>),
}

pub struct Wiki {
    entries: HashMap<String, State>,
    images: crate::cache::Recent<String, Option<Result<TextureHandle, String>>, 16>,
    open: Option<(String, Option<String>)>,
    back: Vec<(String, Option<String>)>,
    disk: Option<HashMap<String, (u64, TagWiki)>>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

impl Default for Wiki {
    fn default() -> Self {
        let (tx, rx) = channel();
        Wiki { entries: HashMap::new(), images: Default::default(), open: None, back: Vec::new(), disk: None, tx, rx }
    }
}

use crate::cache::now;

const CACHE: &str = "wiki-3.json";

fn id(lang: &str, key: &str, value: Option<&str>) -> String {
    format!("{lang}\t{key}\t{}", value.unwrap_or(""))
}

fn thousands(n: u64) -> String {
    let sep = if crate::i18n::current() == "es" { '.' } else { ',' };
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

fn percent(n: u64, all: u64) -> String {
    let s = format!("{:.2}%", n as f64 * 100.0 / all.max(1) as f64);
    if crate::i18n::current() == "es" { s.replace('.', ",") } else { s }
}

#[derive(Clone, Copy)]
enum Element {
    All,
    Node,
    Way,
    Area,
    Relation,
}

fn element_icon(ui: &mut egui::Ui, e: Element, no: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(ICON), Sense::hover());
    let p = ui.painter_at(rect);
    let (ink, edge) = (ui.visuals().text_color(), ui.visuals().weak_text_color());
    let green = crate::theme::good(ui).gamma_multiply(0.55);
    let r = rect.shrink(1.0);
    let at = |x: f32, y: f32| Pos2::new(r.min.x + x * r.width(), r.min.y + y * r.height());
    let line = |a: Pos2, b: Pos2| {
        p.line_segment([a, b], Stroke::new(1.5, edge));
    };
    let dot = |q: Pos2| {
        p.circle_filled(q, 1.8, ink);
    };
    let node = |q: Pos2, radius: f32| {
        p.circle(q, radius, green, Stroke::new(1.2, ink));
    };
    p.rect_stroke(r, 4.0, Stroke::new(1.3, ink), egui::StrokeKind::Inside);
    match e {
        Element::Node => node(at(0.5, 0.5), r.width() * 0.13),
        Element::Way => {
            let q = [at(0.24, 0.62), at(0.55, 0.3), at(0.76, 0.72)];
            q.windows(2).for_each(|w| line(w[0], w[1]));
            q.into_iter().for_each(dot);
        }
        Element::Area => {
            let q = vec![at(0.24, 0.6), at(0.7, 0.26), at(0.72, 0.76)];
            p.add(egui::Shape::convex_polygon(q.clone(), green, Stroke::new(1.2, edge)));
            q.into_iter().for_each(dot);
        }
        Element::Relation => {
            let hub = at(0.32, 0.32);
            let q = [at(0.76, 0.27), at(0.26, 0.74), at(0.56, 0.76), at(0.78, 0.6)];
            q.iter().for_each(|&m| line(hub, m));
            q.into_iter().for_each(dot);
            node(hub, r.width() * 0.11);
        }
        Element::All => {
            let (c, arm) = (at(0.5, 0.52), r.width() * 0.3);
            for deg in [90.0f32, 30.0, 150.0] {
                let d = Vec2::angled(-deg.to_radians()) * arm;
                p.line_segment([c - d, c + d], Stroke::new(r.width() * 0.08, ink));
                for end in [c - d, c + d] {
                    p.circle_filled(end, r.width() * 0.08, ink);
                }
            }
        }
    }
    if no {
        p.line_segment([at(0.06, 0.94), at(0.94, 0.06)], Stroke::new(2.0, crate::theme::error(ui)));
    }
    resp
}

const ICON: f32 = 22.0;

impl Wiki {
    pub fn show(&mut self, ctx: &egui::Context, key: &str, value: Option<&str>) {
        self.back.clear();
        self.go(ctx, key, value);
    }

    fn go(&mut self, ctx: &egui::Context, key: &str, value: Option<&str>) {
        let key = key.trim().to_string();
        if key.is_empty() {
            return;
        }
        let value = value.map(str::trim).filter(|v| !v.is_empty() && *v != "*").map(str::to_string);
        self.fetch(ctx, &key, value.as_deref());
        self.open = Some((key, value));
    }

    fn fetch(&mut self, ctx: &egui::Context, key: &str, value: Option<&str>) {
        let lang = crate::i18n::current();
        let k = id(lang, key, value);
        if matches!(self.entries.get(&k), Some(State::Ready(_) | State::Loading)) {
            return;
        }
        if let Some(w) = crate::tag_hints::pack().and_then(|p| p.lookup(key, value, lang)) {
            self.entries.insert(k.clone(), State::Ready(Box::new(w.clone())));
            let (tx, ctx) = (self.tx.clone(), ctx.clone());
            std::thread::spawn(move || {
                let mut w = w;
                w.count = mapache_io::taginfo::usage(&w.key, w.value.as_deref());
                if w.count.is_some() {
                    let _ = tx.send(Msg::Info(k, Ok(Box::new(w))));
                    ctx.request_repaint();
                }
            });
            return;
        }
        let disk = self.disk.get_or_insert_with(|| {
            crate::cache::drop_earlier(CACHE);
            let mut disk = crate::cache::load(CACHE);
            crate::cache::drop_stale(&mut disk);
            disk
        });
        if let Some((at, w)) = disk.get(&k)
            && crate::cache::fresh(*at)
        {
            self.entries.insert(k, State::Ready(Box::new(w.clone())));
            return;
        }
        self.entries.insert(k.clone(), State::Loading);
        let (key, value) = (key.to_string(), value.map(str::to_string));
        crate::loader::reply(&self.tx, ctx, move || Msg::Info(k, mapache_io::wiki::lookup(&key, value.as_deref(), lang).map(Box::new)));
    }

    fn fetch_image(&mut self, ctx: &egui::Context, url: &str) {
        if self.images.contains(url) {
            self.images.touch(url);
            return;
        }
        self.images.insert(url.to_string(), None);
        let url = url.to_string();
        let max_side = crate::pictures::max_side(ctx);
        crate::loader::reply(&self.tx, ctx, move || {
            let r = mapache_io::http::get_bytes(&url, 8 << 20, "image").and_then(|bytes| crate::pictures::texture_image(&bytes, max_side));
            Msg::Image(url, r)
        });
    }

    fn receive(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Info(k, Ok(w)) => {
                    if let Some(disk) = &mut self.disk {
                        disk.insert(k.clone(), (now(), (*w).clone()));
                        crate::cache::save(CACHE, disk);
                    }
                    self.entries.insert(k, State::Ready(w));
                }
                Msg::Info(k, Err(e)) => {
                    self.entries.insert(k, State::Failed(e));
                }
                Msg::Image(url, r) => {
                    let tex = r.map(|img| ctx.load_texture(format!("wiki:{url}"), img, egui::TextureOptions::LINEAR));
                    self.images.insert(url, Some(tex));
                }
            }
        }
    }

    pub fn ui(&mut self, ctx: &egui::Context) {
        self.receive(ctx);
        let Some((key, value)) = self.open.clone() else { return };
        let lang = crate::i18n::current();
        let k = id(lang, &key, value.as_deref());
        let mut open = true;
        let mut go: Option<(String, Option<String>)> = None;
        let (mut back, mut retry) = (false, false);
        let mut want_image = None;
        crate::theme::window(ctx, icons::with("book-open", tr("Wiki")), egui::Id::unique("wiki_card")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some((k, v)) = self.back.last() {
                    back = ui.button(icons::icon("arrow-left")).on_hover_text(trf("Back to {tag}", &[("tag", &tag_text(k, v.as_deref()))])).clicked();
                }
                ui.label(RichText::new(tag_text(&key, value.as_deref())).monospace().strong().size(crate::theme::size::TITLE));
            });
            match self.entries.get(&k) {
                None | Some(State::Loading) => {
                    ui.set_width(COLUMN);
                    crate::ui::loading_row(ui, tr("Asking the OSM wiki…"));
                }
                Some(State::Failed(e)) => {
                    ui.set_width(COLUMN);
                    crate::ui::notice_with(ui, crate::ui::Status::Error, &crate::i18n::tr_msg(e), |ui| {
                        retry = ui.button(icons::with("rotate-cw", tr("Try again"))).clicked();
                    });
                }
                Some(State::Ready(w)) => {
                    let right = w.on.is_some() || w.count.is_some() || !w.implies.is_empty() || !w.combination.is_empty();
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(COLUMN);
                            about(ui, w, &self.images, &mut go, &mut want_image);
                        });
                        if right {
                            ui.add_space(crate::theme::space::L);
                            ui.vertical(|ui| {
                                ui.set_width(COLUMN);
                                usage(ui, w, &mut go);
                            });
                        }
                    });
                    ui.add_space(crate::theme::space::S);
                    ui.horizontal(|ui| {
                        if ui.button(icons::with("external-link", tr("Open in the wiki"))).on_hover_text(&w.page).clicked() {
                            let _ = webbrowser::open(&w.page);
                        }
                        if w.value.is_some() && ui.button(icons::with("key", &trf("Key {key}", &[("key", &w.key)]))).clicked() {
                            go = Some((w.key.clone(), None));
                        }
                    });
                    if w.page_lang == "en" && lang != "en" {
                        ui.label(crate::theme::hint(tr("No page in your language yet, so it opens in English.")));
                    }
                }
            }
        });
        if let Some(url) = want_image {
            self.fetch_image(ctx, &url);
        }
        if retry {
            self.entries.remove(&k);
            self.fetch(ctx, &key, value.as_deref());
        }
        if back {
            if let Some((k, v)) = self.back.pop() {
                self.go(ctx, &k, v.as_deref());
            }
        } else if let Some((k, v)) = go {
            self.back.push((key, value));
            if self.back.len() > MAX_BACK {
                self.back.remove(0);
            }
            self.go(ctx, &k, v.as_deref());
        } else if !open {
            self.open = None;
            self.back.clear();
        }
    }
}

const COLUMN: f32 = 320.0;
const MAX_BACK: usize = 50;

fn tag_text(key: &str, value: Option<&str>) -> String {
    match value {
        Some(v) => format!("{key}={v}"),
        None => key.to_string(),
    }
}

fn split_tag(t: &str) -> (String, Option<String>) {
    t.split_once('=').map_or((t.to_string(), None), |(k, v)| (k.to_string(), Some(v.to_string())))
}

fn status_meaning(s: &str) -> String {
    match s {
        "approved" => tr("Accepted by a vote on its proposal"),
        "de facto" => tr("The accepted way to map it, in wide use without a vote"),
        "in use" => tr("Used by many mappers, without a vote"),
        "proposed" => tr("Proposed, not voted on yet"),
        "voting" => tr("Its proposal is being voted on"),
        "draft" => tr("A proposal still being written"),
        "deprecated" => tr("Not to be used any more (there is a better way to map it)"),
        "obsolete" => tr("Out of use (what it describes no longer applies)"),
        "rejected" => tr("Its proposal was voted down"),
        "abandoned" => tr("Its proposal was given up"),
        _ => return String::new(),
    }
    .to_string()
}

fn about(ui: &mut egui::Ui, w: &TagWiki, images: &crate::cache::Recent<String, Option<Result<TextureHandle, String>>, 16>, go: &mut Option<(String, Option<String>)>, want_image: &mut Option<String>) {
    if let Some(s) = &w.status {
        let color = match s.as_str() {
            "approved" | "de facto" | "in use" => crate::theme::good(ui),
            _ if w.deprecated() => crate::theme::error(ui),
            _ => crate::theme::warning(ui),
        };
        ui.horizontal(|ui| {
            ui.label(crate::theme::hint(tr("Status:")));
            let text = |t: String| RichText::new(t).color(color).strong().size(crate::theme::size::SMALL);
            let mut tip = status_meaning(s);
            let r = match &w.status_link {
                Some(url) => {
                    let r = ui.link(text(format!("{} {}", tr(s), icons::icon("external-link"))));
                    if r.clicked() {
                        let _ = webbrowser::open(url);
                    }
                    tip = format!("{tip}\n{}", tr("Click to read why on the wiki"));
                    r
                }
                None => ui.label(text(tr(s).to_string())),
            };
            if !tip.trim().is_empty() {
                r.on_hover_text(tip.trim());
            }
        });
    }
    if w.deprecated() && !w.replaced_by.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(tr("Use instead:")).color(crate::theme::error(ui)));
            for t in &w.replaced_by {
                for (i, t) in t.split(" + ").enumerate() {
                    if i > 0 {
                        ui.label("+");
                    }
                    if ui.link(RichText::new(t).monospace()).clicked() {
                        *go = Some(split_tag(t));
                    }
                }
            }
        });
    }
    if w.from_key {
        ui.label(crate::theme::hint(trf("No page for this value; about the key {key}:", &[("key", &w.key)])));
    }
    match &w.description {
        Some(d) => ui.label(d),
        None => ui.label(crate::theme::hint(tr("The wiki has no description for it."))),
    };
    if let Some(url) = &w.image {
        *want_image = Some(url.clone());
        match images.get(url) {
            Some(Some(Ok(tex))) => {
                let size = tex.size_vec2();
                let scale = (ui.available_width() / size.x).min(240.0 / size.y).min(1.0);
                ui.add(egui::Image::new(tex).fit_to_exact_size(size * scale).corner_radius(4.0));
            }
            Some(Some(Err(_))) => {}
            _ => {
                ui.spinner();
            }
        }
    }
}

fn usage(ui: &mut egui::Ui, w: &TagWiki, go: &mut Option<(String, Option<String>)>) {
    let gap = |ui: &mut egui::Ui| ui.add_space(crate::theme::space::M);
    if let Some(on) = w.on {
        ui.label(crate::theme::hint(tr("Used on these elements:")));
        ui.horizontal(|ui| {
            let kinds = [
                (Element::Node, tr("May be used on nodes"), tr("Should not be used on nodes")),
                (Element::Way, tr("May be used on ways"), tr("Should not be used on ways")),
                (Element::Area, tr("May be used on areas"), tr("Should not be used on areas")),
                (Element::Relation, tr("May be used on relations"), tr("Should not be used on relations")),
            ];
            for (yes, (e, may, not)) in on.into_iter().zip(kinds) {
                element_icon(ui, e, !yes).on_hover_text(if yes { may } else { not });
            }
        });
        gap(ui);
    }
    if let Some([all, nodes, ways, rels]) = w.count {
        ui.label(crate::theme::hint(tr("Used on OSM (taginfo):")));
        egui::Grid::new("wiki_usage").spacing([crate::theme::space::M, crate::theme::space::XS]).show(ui, |ui| {
            for (e, n, name) in [(Element::All, all, tr("All")), (Element::Node, nodes, tr("Nodes")), (Element::Way, ways, tr("Ways")), (Element::Relation, rels, tr("Relations"))] {
                element_icon(ui, e, false).on_hover_text(name);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(thousands(n)));
                if matches!(e, Element::All) {
                    ui.label("");
                } else {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(crate::theme::hint(percent(n, all))));
                }
                ui.end_row();
            }
        });
        gap(ui);
    }
    for (title, list) in [(tr("Implies:"), &w.implies), (tr("Often with:"), &w.combination)] {
        if list.is_empty() {
            continue;
        }
        ui.label(crate::theme::hint(title));
        ui.horizontal_wrapped(|ui| {
            for t in list {
                if ui.link(RichText::new(t).monospace().size(crate::theme::size::SMALL)).clicked() {
                    *go = Some(split_tag(t));
                }
            }
        });
        gap(ui);
    }
}
