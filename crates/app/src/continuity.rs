use eframe::egui::{self, pos2, Color32, Stroke};
use mapache_core::{DataSet, Member, NodeIdx, Prim};

use crate::i18n::{tr, trf, trn};

pub use mapache_core::continuity::*;

#[derive(Default)]
pub struct CellOut {
    pub hover: Vec<Prim>,
    pub gap: Option<(NodeIdx, NodeIdx)>,
    pub fit: Option<Vec<Prim>>,
    pub fix: Option<Fix>,
    pub fill: bool,
    pub keep_gap: Option<(NodeIdx, NodeIdx)>,
    pub open: Option<Prim>,
}

pub fn cell(ui: &mut egui::Ui, ds: &DataSet, members: &[Member], links: &[Link], i: usize, wide: bool, can_fill: bool) -> CellOut {
    let l = &links[i];
    let mut out = CellOut::default();
    let w = if wide { 22.0 } else { 12.0 };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, crate::theme::ROW), egui::Sense::click());
    let marked = l.marked() || l.inner > 0;
    if !marked && ds.is_live(members[i].prim) {
        if resp.clicked() {
            out.fit = Some(vec![members[i].prim]);
        }
        resp.clone().on_hover_text(tr("Show it on the map"));
    }
    if marked && resp.hovered() {
        ui.painter().rect_filled(rect.expand(1.0), 3.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    if resp.hovered() {
        let below = links[i + 1..].iter().find(|b| b.way && !b.side).filter(|_| !l.side);
        out.gap = [Some(l), below].into_iter().flatten().find_map(|l| match l.brk {
            Break::Gap { from, to, .. } => Some((from, to)),
            _ => None,
        });
    }
    let p = ui.painter();
    let ink = ui.visuals().text_color().gamma_multiply(0.7);
    let stroke = Stroke::new(1.5, ink);
    let (x0, x1, mid) = (rect.left() + 6.0, rect.left() + 16.0, rect.center().y);
    let reach = ui.spacing().item_spacing.y / 2.0 + 0.5;
    let (top, bottom) = (rect.top() - reach, rect.bottom() + reach);
    if !l.way {
        if l.pass {
            p.line_segment([pos2(x0, top), pos2(x0, bottom)], stroke);
        }
        if l.pass_right {
            let branch = links[..i].iter().rev().find(|a| a.way).is_some_and(|a| a.branch);
            p.line_segment([pos2(x1, top), pos2(x1, bottom)], if branch { Stroke::new(1.5, crate::theme::warning(ui)) } else { stroke });
        }
        if l.ring == Some(RingPart::Middle) {
            p.line_segment([pos2(x1, top), pos2(x1, bottom)], stroke);
        }
        return out;
    }
    let orange = crate::theme::warning(ui);
    let red = crate::theme::error(ui);
    let arrow = |x: f32, dir: i8, color: Color32| {
        let s = dir as f32 * 3.5;
        egui::Shape::convex_polygon(vec![pos2(x - 3.5, mid - s / 2.0), pos2(x + 3.5, mid - s / 2.0), pos2(x, mid + s / 2.0 + dir as f32)], color, Stroke::NONE)
    };
    let alone = |x: f32| p.line_segment([pos2(x, mid - 7.0), pos2(x, mid + 7.0)], stroke);
    let own = if l.side { x1 } else { x0 };
    if l.side {
        if l.pass {
            p.line_segment([pos2(x0, top), pos2(x0, bottom)], stroke);
        }
        if l.up {
            p.line_segment([pos2(x1, top), pos2(x1, mid)], stroke);
        }
        if l.down {
            p.line_segment([pos2(x1, mid), pos2(x1, bottom)], stroke);
        }
        if l.closed {
            p.circle_stroke(pos2(x1, mid), 3.5, stroke);
        } else if l.dir == 0 {
            alone(x1);
        } else {
            p.add(arrow(x1, l.dir, ink));
        }
    } else if l.lane != Lane::None {
        let line = |x: f32, from: f32, to: f32| p.line_segment([pos2(x, from), pos2(x, to)], stroke);
        let curve = |pts: [egui::Pos2; 4]| p.add(egui::epaint::CubicBezierShape::from_points_stroke(pts, false, Color32::TRANSPARENT, stroke));
        line(x0, if l.parts && !l.up { mid } else { top }, if l.meets && !l.down { mid } else { bottom });
        line(x1, if l.parts { mid } else { top }, if l.meets { mid } else { bottom });
        if l.parts {
            let from = pos2(x0, if l.up { top } else { mid });
            curve([from, pos2(x0, mid), pos2(x1, top), pos2(x1, mid)]);
        }
        if l.meets && l.down {
            curve([pos2(x1, mid), pos2(x1, bottom), pos2(x0, mid), pos2(x0, bottom)]);
        }
        let color = if matches!(l.brk, Break::AgainstRole { .. }) { orange } else { ink };
        p.add(arrow(if l.lane == Lane::Out { x0 } else { x1 }, l.dir, color));
    } else if l.branch {
        if l.pass {
            p.line_segment([pos2(x0, top), pos2(x0, bottom)], stroke);
        }
        let branch = Stroke::new(1.5, orange);
        if l.branch_out.is_some() {
            let from = pos2(x0, top);
            let to = pos2(x1, mid);
            p.add(egui::epaint::CubicBezierShape::from_points_stroke([from, pos2(x0, mid), pos2(x1, top), to], false, Color32::TRANSPARENT, branch));
            p.circle_filled(from, 2.5, orange);
        } else {
            p.line_segment([pos2(x1, top), pos2(x1, mid)], branch);
        }
        if l.dead_end {
            p.line_segment([pos2(x1 - 3.5, mid + 6.0), pos2(x1 + 3.5, mid + 6.0)], Stroke::new(2.0, orange));
        } else {
            p.line_segment([pos2(x1, mid), pos2(x1, bottom)], branch);
        }
        if l.dir != 0 {
            p.add(arrow(x1, l.dir, orange));
        }
    } else {
        if l.up {
            let color = if matches!(l.brk, Break::Fork { .. }) { orange } else { ink };
            p.line_segment([pos2(x0, top), pos2(x0, mid)], Stroke::new(1.5, color));
        }
        if l.down {
            p.line_segment([pos2(x0, mid), pos2(x0, bottom)], stroke);
        }
        if l.closed {
            p.circle_stroke(pos2(x0, mid), 3.5, stroke);
        } else if l.dir == 0 {
            alone(x0);
        } else {
            p.add(arrow(x0, l.dir, if matches!(l.brk, Break::AgainstRole { .. }) { orange } else { ink }));
        }
    }
    if let Some(part) = l.ring {
        let r = 4.0;
        let corner = |from: egui::Pos2, bend: egui::Pos2, to: egui::Pos2| p.add(egui::epaint::QuadraticBezierShape::from_points_stroke([from, bend, to], false, Color32::TRANSPARENT, stroke));
        match part {
            RingPart::First => {
                p.line_segment([pos2(x0 + 3.0, mid), pos2(x1 - r, mid)], stroke);
                corner(pos2(x1 - r, mid), pos2(x1, mid), pos2(x1, mid + r));
                p.line_segment([pos2(x1, mid + r), pos2(x1, bottom)], stroke);
            }
            RingPart::Middle => {
                p.line_segment([pos2(x1, top), pos2(x1, bottom)], stroke);
            }
            RingPart::Last => {
                p.line_segment([pos2(x1, top), pos2(x1, mid - r)], stroke);
                corner(pos2(x1, mid - r), pos2(x1, mid), pos2(x1 - r, mid));
                p.line_segment([pos2(x1 - r, mid), pos2(x0 + 3.0, mid)], stroke);
            }
        }
    }
    if l.inner > 0 && l.lane == Lane::None && !l.branch {
        p.circle_stroke(pos2(own, mid), 5.0, Stroke::new(1.5, orange));
    }
    match l.brk {
        Break::Gap { .. } => {
            p.line_segment([pos2(own - 5.0, top), pos2(own + 5.0, top)], Stroke::new(2.0, red));
        }
        Break::Loose { .. } => {
            p.line_segment([pos2(own - 4.0, top), pos2(own + 4.0, top)], stroke);
        }
        Break::Fork { .. } => {
            p.circle_filled(pos2(x0, top), 2.5, orange);
        }
        Break::Midway { .. } => {
            p.line_segment([pos2(x0 - 5.0, top), pos2(x0 + 5.0, top)], Stroke::new(2.0, orange));
        }
        Break::AgainstRole { .. } => {}
        Break::UTurn { .. } => {
            p.text(pos2(x0 + 0.5, top + 1.0), egui::Align2::CENTER_CENTER, crate::icons::icon("undo-2"), egui::FontId::proportional(9.0), orange);
        }
        Break::None => {}
    }
    if !marked {
        return out;
    }
    let prims = about_row(members, links, i);
    let mut text = describe(members, links, i);
    if l.inner > 0 {
        let inner = trn("{n} break inside this route. Open it to see it", "{n} breaks inside this route. Open it to see them", l.inner);
        text = if text.is_empty() { inner } else { format!("{text}\n{inner}") };
    }
    if resp.hovered() && !matches!(l.brk, Break::Gap { .. }) {
        out.hover = prims.clone();
    }
    let name = |j: usize| ds.label(members[j].prim);
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_max_width(crate::ui::width::INPUT_MD);
        if ui.button(crate::icons::with("scan-search", tr("Zoom here"))).clicked() {
            out.fit = Some(prims.clone());
            if let Break::Gap { from, to, .. } = l.brk {
                out.keep_gap = Some((from, to));
            }
        }
        if let Some((icon, label)) = fix_label(ds, members, l)
            && ui.button(crate::icons::with(icon, &label)).clicked()
        {
            out.fix = l.fix.clone();
        }
        if matches!(l.brk, Break::Gap { .. }) && can_fill && ui.button(crate::icons::with("wand-sparkles", tr("Fill this gap (shortest path)"))).clicked() {
            out.fill = true;
        }
        if l.inner > 0 && ui.button(crate::icons::with("square-arrow-out-up-right", &trf("Open {name}", &[("name", &name(i))]))).clicked() {
            out.open = Some(members[i].prim);
        }
        if !text.is_empty() {
            ui.separator();
            ui.label(crate::theme::hint(&text));
        }
    });
    if !text.is_empty() {
        resp.on_hover_text(text);
    }
    out
}

fn fix_label(ds: &DataSet, members: &[Member], l: &Link) -> Option<(&'static str, String)> {
    let name = |j: usize| ds.label(members[j].prim);
    Some(match l.fix.as_ref()? {
        Fix::Remove(ix) if routes(members, ix) => ("x", trn("Remove this member from the relation", "Remove these {n} members from the relation", ix.len())),
        Fix::Remove(ix) => ("x", trn("Remove this way from the relation", "Remove these {n} ways from the relation", ix.len())),
        Fix::MoveHere(m) => ("arrow-up", trf("Move {name} here", &[("name", &name(*m))])),
        Fix::Split { way, .. } => ("scissors", trf("Split {name} here", &[("name", &name(*way))])),
        Fix::SetRole { role, .. } => ("arrow-left-right", trf("Change its role to {role}", &[("role", role)])),
    })
}

pub fn gap_row(ui: &mut egui::Ui, ds: &DataSet, members: &[Member], links: &[Link], i: usize, wide: bool, can_fill: bool) -> CellOut {
    let mut out = CellOut::default();
    let l = &links[i];
    let Break::Gap { from, to, meters } = l.brk else {
        return out;
    };
    let row = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), crate::theme::ROW));
    let resp = ui.interact(row, ui.scope_id().with(("gap-row", i)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr("Zoom here"));
    if ui.rect_contains_pointer(row) {
        ui.painter().rect_filled(row, crate::theme::ROW_RADIUS, ui.visuals().widgets.hovered.weak_bg_fill);
        out.gap = Some((from, to));
    }
    if resp.clicked() {
        out.fit = Some(vec![Prim::Node(from), Prim::Node(to)]);
        out.keep_gap = Some((from, to));
    }
    let red = crate::theme::error(ui);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(if wide { 22.0 } else { 12.0 }, crate::theme::ROW), egui::Sense::hover());
        let reach = ui.spacing().item_spacing.y / 2.0 + 0.5;
        if l.side && l.pass {
            let x = rect.left() + 6.0;
            ui.painter().line_segment([pos2(x, rect.top() - reach), pos2(x, rect.bottom() + reach)], Stroke::new(1.5, ui.visuals().text_color().gamma_multiply(0.7)));
        }
        let x = rect.left() + if l.side { 16.0 } else { 6.0 };
        ui.painter().extend(egui::Shape::dashed_line(&[pos2(x, rect.top() - reach), pos2(x, rect.bottom() + reach)], Stroke::new(1.5, red), 3.0, 2.5));
        ui.add(egui::Label::new(egui::RichText::new(trf("Gap of {m} m", &[("m", &format!("{meters:.0}"))])).color(red)).selectable(false));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if can_fill && crate::theme::icon_button(ui, "wand-sparkles").on_hover_text(tr("Fill this gap (shortest path)")).clicked() {
                out.fill = true;
            }
            if let Some((icon, label)) = fix_label(ds, members, l)
                && crate::theme::icon_button(ui, icon).on_hover_text(label).clicked()
            {
                out.fix = l.fix.clone();
            }
        });
    });
    out
}

fn routes(members: &[Member], rows: &[usize]) -> bool {
    rows.iter().any(|&j| matches!(members[j].prim, Prim::Relation(_)))
}

fn describe(members: &[Member], links: &[Link], i: usize) -> String {
    let l = &links[i];
    let above = (0..i).rev().find(|&k| links[k].way);
    match l.brk {
        Break::Gap { meters, .. } if l.side => trf("Doesn't join the route, whose nearest point is {m} m away", &[("m", &format!("{meters:.0}"))]),
        Break::Loose { meters, .. } => trf("Joins the route at one end only. The other end is {m} m from it", &[("m", &format!("{meters:.0}"))]),
        Break::Gap { meters, .. } if routes(members, &[i]) || above.is_some_and(|k| routes(members, &[k])) => trf("Gap: {m} m between the member above and this one", &[("m", &format!("{meters:.0}"))]),
        Break::Gap { meters, .. } => trf("Gap: {m} m between the way above and this one", &[("m", &format!("{meters:.0}"))]),
        Break::Fork { .. } => tr("Fork. This way starts in the middle of a way above, so split that way there").to_string(),
        Break::Midway { .. } => tr("No gap. The route goes on along a way of the relation that passes here without ending, so split that way here").to_string(),
        Break::UTurn { .. } => tr("Turns back (this way goes back over the one above)").to_string(),
        Break::AgainstRole { .. } => tr("Against its role (the route goes along this way the other way from what its role says)").to_string(),
        Break::None => match &l.fix {
            Some(Fix::Remove(ix)) if routes(members, ix) => trn("Branch that leads nowhere, since the route goes on from where it leaves, not from its end ({n} member)", "Branch that leads nowhere, since the route goes on from where it leaves, not from its end ({n} members)", ix.len()),
            Some(Fix::Remove(ix)) => trn("Branch that leads nowhere, since the route goes on from where it leaves, not from its end ({n} way)", "Branch that leads nowhere, since the route goes on from where it leaves, not from its end ({n} ways)", ix.len()),
            _ => String::new(),
        },
    }
}
