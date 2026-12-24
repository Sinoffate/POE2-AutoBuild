//! The search on the game's trade site.

use super::Open;
use crate::state::State;
use crate::theme::{self, BAD, STAT, dim, head, look};
use autobuild_core::market::{Filter, Hit, KINDS, LEAGUE, LEAGUES, find};
use eframe::egui::{self, ComboBox, DragValue, FontId, RichText, TextEdit, Ui, text::LayoutJob};

/// More stats than this rarely find anything.
const MANY: usize = 4;

/// A text field that finds items or stats. It searches only when the text changes, because that is slow for every frame.
#[derive(Default)]
pub(super) struct Find {
    text: String,
    hits: Vec<Hit>,
}
impl Find {
    pub(super) fn field(&mut self, ui: &mut Ui, hint: &str, width: f32, stats_only: bool) {
        if ui.add(TextEdit::singleline(&mut self.text).hint_text(hint).char_limit(80).desired_width(width)).changed() {
            self.hits = find(&self.text, 6);
            self.hits.retain(|h| !stats_only || matches!(h, Hit::Stat(_)));
        }
    }
    /// What the text can mean. Gives back the one that was clicked.
    pub(super) fn hits(&self, ui: &mut Ui) -> Option<Hit> {
        if self.hits.is_empty() && !self.text.trim().is_empty() {
            ui.label(dim("Nothing has that name. Try one word of it."));
        }
        let mut clicked = None;
        for h in &self.hits {
            let (kind, name, colour) = match h {
                Hit::Unique(u) => (format!("Unique {}", u.base), &u.name, theme::GOLD),
                Hit::Base(b) => (b.kind.clone(), &b.name, look().ink),
                Hit::Stat(f) => ("Stat".to_owned(), &f.text, STAT),
            };
            let mut job = LayoutJob::default();
            job.append(name, 0.0, egui::TextFormat::simple(FontId::proportional(15.0), colour));
            job.append(&kind, 10.0, egui::TextFormat::simple(FontId::proportional(13.0), look().dim));
            if ui.add(egui::Button::new(job).wrap()).clicked() {
                clicked = Some(h.clone());
            }
        }
        clicked
    }
}

impl Open {
    pub(super) fn market(&mut self, ui: &mut Ui, s: &mut State, other_league: &mut bool) {
        let q = &mut self.search;
        ui.label(head("Search the market", 17.0));
        let on = q.filters.iter().filter(|f| f.on).count();
        ui.horizontal_wrapped(|ui| {
            let link = || q.link(&s.settings.league);
            let ready = on > 0 || q.name.is_some() || q.only_base || !q.kind.is_empty();
            if ui.add_enabled(ready, egui::Button::new("Open on the trade site")).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(link()));
            }
            if ui.add_enabled(ready, egui::Button::new("Copy the link")).clicked() {
                ui.ctx().copy_text(link());
            }
        });
        ui.label(dim("Opens your browser with this search filled in. The site may ask you to sign in first."));
        league(ui, s, other_league);

        let q = &mut self.search;
        if q.name.is_none() {
            ui.horizontal_wrapped(|ui| {
                ui.label("Kind of item");
                let name = |k: &str| if k.is_empty() { "Any".to_owned() } else { k.to_owned() };
                ComboBox::from_id_salt("kind").width(170.0).selected_text(name(&q.kind)).show_ui(ui, |ui| {
                    for k in std::iter::once("").chain(KINDS.iter().map(|k| k.0)) {
                        if ui.selectable_label(q.kind == k, name(k)).clicked() {
                            // The base is of the old kind, so both together would find nothing.
                            q.only_base &= q.kind == k;
                            q.kind = k.to_owned();
                        }
                    }
                });
                if let Some(b) = &q.base {
                    ui.checkbox(&mut q.only_base, format!("Only {b}"));
                }
            });
        }
        if let Some(level) = s.tracker.me.as_ref().map(|m| m.level).filter(|l| *l < 100) {
            let mut wear = q.level.is_some();
            ui.checkbox(&mut wear, format!("Only what I can wear at level {level}"));
            q.level = wear.then_some(level);
        }
        if !q.filters.is_empty() {
            ui.label(if q.name.is_some() { "Tick a stat to look for a good roll of it." } else { "It has to have every ticked stat, with at least this much:" });
        }
        for (i, f) in q.filters.iter_mut().enumerate() {
            ui.push_id(i, |ui| filter_row(ui, f));
        }
        if on > MANY {
            ui.label(RichText::new("So many stats at once may find nothing. Untick the ones you can do without.").color(BAD));
        }
        ui.horizontal(|ui| {
            ui.label("Add a stat");
            self.find.field(ui, "Such as fire resistance", 260.0, true);
        });
        if let Some(Hit::Stat(f)) = self.find.hits(ui) {
            q.add(f);
            self.find = Find::default();
        }
        if !q.left_out.is_empty() {
            ui.add_space(4.0);
            ui.label(dim("Left out of the search:"));
            for (line, why) in &q.left_out {
                ui.label(dim(format!("{line} ({why})")).small());
            }
        }
    }
}

/// One stat, with its minimum in front.
fn filter_row(ui: &mut Ui, f: &mut Filter) {
    ui.horizontal(|ui| {
        minimum(ui, f);
        // Some stats of uniques are longer than the window is wide.
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
        ui.checkbox(&mut f.on, &f.text);
    });
}

/// The least a stat has to be. Zero is for any amount.
fn minimum(ui: &mut Ui, f: &mut Filter) {
    if !f.text.contains('#') {
        ui.add_space(64.0 + ui.spacing().item_spacing.x);
        return;
    }
    let mut v = f.min.unwrap_or(0.0);
    let field = DragValue::new(&mut v).range(0.0..=100_000.0).speed(0.5).max_decimals(2).custom_formatter(|v, _| if v == 0.0 { "any".into() } else { ((v * 100.0).round() / 100.0).to_string() });
    if ui.add_sized([64.0, ui.spacing().interact_size.y], field).on_hover_text("Drag, or click and type. Zero is for any amount.").changed() {
        f.min = Some((v * 100.0).round() / 100.0).filter(|v| *v > 0.0);
        f.on = true;
    }
}

fn league(ui: &mut Ui, s: &mut State, other: &mut bool) {
    let league = &mut s.settings.league;
    let mut changed = false;
    *other |= !league.is_empty() && !LEAGUES.contains(&league.as_str());
    ui.horizontal_wrapped(|ui| {
        ui.label("League");
        let now = if *other {
            "Another one"
        } else if league.is_empty() {
            LEAGUE
        } else {
            league.as_str()
        }
        .to_owned();
        ComboBox::from_id_salt("league").width(230.0).selected_text(&now).show_ui(ui, |ui| {
            for l in LEAGUES {
                if ui.selectable_label(now == l, l).clicked() {
                    *league = if l == LEAGUE { String::new() } else { l.to_owned() };
                    (*other, changed) = (false, true);
                }
            }
            if ui.selectable_label(*other, "Another one").clicked() {
                if LEAGUES.contains(&league.as_str()) {
                    league.clear();
                }
                (*other, changed) = (true, true);
            }
        });
        if *other {
            changed |= ui.add(TextEdit::singleline(league).hint_text("Its name, as on the trade site").char_limit(80).desired_width(230.0)).changed();
        }
    });
    if changed {
        s.touch();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use autobuild_core::market::Market;

    #[test]
    fn a_long_stat_stays_inside_the_window() {
        let text = Market::get().stats.iter().map(|s| &s.text).max_by_key(|t| t.len()).unwrap().clone();
        let mut f = Filter { text, ids: vec![1], min: None, on: true };
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500.0, 700.0))), ..Default::default() };
        let mut right = 0.0;
        egui::Context::default()
            .run_ui(input, |ui| {
                filter_row(ui, &mut f);
                right = ui.min_rect().right();
            })
            .textures_delta
            .clear();
        assert!(right > 0.0 && right <= 500.0, "{right}");
    }
}
