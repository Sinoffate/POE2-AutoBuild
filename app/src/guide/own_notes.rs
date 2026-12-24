//! The Your notes page: what the player writes for a zone, a level or a gear slot.

use super::*;
use autobuild_core::gear::{SLOTS, slot_name};
use autobuild_core::history::area_name;
use autobuild_core::own_notes::{LONGEST, MOST_NOTES, Note, When, zones};
use eframe::egui::DragValue;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Kind {
    #[default]
    Zone,
    Level,
    Slot,
}

#[derive(Default)]
pub(super) struct Form {
    kind: Kind,
    /// Nothing until the player types one, and until then it is where they are.
    zone: Option<String>,
    level: Option<u8>,
    slot: Option<&'static str>,
    text: String,
    /// The note that is being changed.
    changing: Option<(usize, Note)>,
}

impl Form {
    pub(super) fn ui(&mut self, ui: &mut Ui, s: &mut State) {
        title(ui, "Your notes", "They show on the Next steps page and the overlay when you get there. They stay on this computer.");
        // Loading a backup replaces the notes, and another one can have this number now. What is being written stays.
        if self.changing.as_ref().is_some_and(|(i, n)| s.own.notes.all().get(*i) != Some(n)) {
            self.changing = None;
        }
        card(ui, |ui| self.form(ui, s));
        if s.own.deleted.is_some() {
            ui.horizontal(|ui| {
                ui.label(dim("The note is deleted."));
                if ui.button("Undo").clicked() {
                    let at = s.own.deleted.as_ref().map_or(0, |d| d.0);
                    s.undo_delete();
                    if let Some((c, _)) = self.changing.as_mut().filter(|c| c.0 >= at) {
                        *c += 1;
                    }
                }
            });
        }
        ui.spacing_mut().item_spacing.y = 6.0;
        let mut delete = None;
        for (i, n) in s.own.notes.all().iter().enumerate() {
            let r = theme::panel(if self.changing.as_ref().is_some_and(|c| c.0 == i) { look().now } else { look().panel }).inner_margin(egui::Margin::symmetric(16, 10));
            r.show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(head(name(&n.when), 15.5));
                    if ui.button("Change").clicked() {
                        self.change(i, n);
                    }
                    if ui.button("Delete").clicked() {
                        delete = Some(i);
                    }
                });
                ui.label(&n.text);
            });
        }
        if let Some(i) = delete {
            s.delete_note(i);
            // What is being written stays, and the numbers of the notes after this one have changed.
            match &mut self.changing {
                Some((c, _)) if *c == i => *self = Form::default(),
                Some((c, _)) if *c > i => *c -= 1,
                _ => {}
            }
        }
    }

    fn form(&mut self, ui: &mut Ui, s: &mut State) {
        let full = self.changing.is_none() && s.own.notes.all().len() >= MOST_NOTES;
        if full {
            ui.label(format!("You have {MOST_NOTES} notes, which is the most. Delete one to write another."));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("For a");
            for (kind, name) in [(Kind::Zone, "Zone"), (Kind::Level, "Level"), (Kind::Slot, "Gear slot")] {
                ui.selectable_value(&mut self.kind, kind, name);
            }
        });
        let when = match self.kind {
            Kind::Zone => When::Zone(self.zone(ui, s)),
            Kind::Level => {
                let mut level = self.level.unwrap_or_else(|| s.tracker.me.as_ref().map_or(2, |m| (m.level + 1).min(100)));
                ui.horizontal(|ui| {
                    let label = ui.label("Level").id;
                    if ui.add(DragValue::new(&mut level).range(1..=100)).labelled_by(label).changed() {
                        self.level = Some(level);
                    }
                    ui.label(dim("It shows while you are at this level.").size(14.0));
                });
                When::Level(level)
            }
            Kind::Slot => {
                let slot = self.slot.get_or_insert(SLOTS[0]);
                ui.horizontal_wrapped(|ui| {
                    ComboBox::from_id_salt("slot").width(200.0).selected_text(slot_name(slot)).show_ui(ui, |ui| {
                        for x in SLOTS {
                            ui.selectable_value(slot, x, slot_name(x));
                        }
                    });
                    ui.label(dim("It shows with the slot on the Gear page, and when you compare an item for it.").size(14.0));
                });
                When::Slot((*slot).into())
            }
        };
        let label = ui.label("Your note").id;
        ui.add(TextEdit::multiline(&mut self.text).char_limit(LONGEST).desired_rows(3).desired_width(f32::INFINITY)).labelled_by(label);
        // Playing on while a note is half written must not move it to the next zone or level.
        if !self.text.is_empty() {
            match &when {
                When::Zone(z) if !z.is_empty() && self.zone.is_none() => self.zone = Some(z.clone()),
                When::Level(l) => self.level = Some(*l),
                _ => {}
            }
        }
        let ready = !self.text.trim().is_empty() && when != When::Zone(String::new());
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(ready, egui::Button::new("Save the note")).clicked() {
                let n = Note { when, text: self.text.clone() };
                let kept = match &self.changing {
                    Some((i, _)) => s.own.notes.change(*i, n),
                    None => s.own.notes.add(n),
                };
                if kept {
                    s.own.deleted = None;
                    s.save_own();
                    *self = Form { kind: self.kind, ..Default::default() };
                }
            }
            if self.changing.is_some() && ui.button("Cancel").clicked() {
                *self = Form::default();
            }
        });
    }

    /// The name of a zone: where the player is, or one they type or pick.
    fn zone(&mut self, ui: &mut Ui, s: &State) -> String {
        let here = s.tracker.here().map(|a| a.name.clone().unwrap_or_else(|| area_name(&a.id)));
        let mut zone = self.zone.clone().or(here).unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("Zone").id;
            if ui.add(TextEdit::singleline(&mut zone).hint_text("Such as Freythorn").char_limit(80).desired_width(260.0)).labelled_by(label).changed() {
                self.zone = Some(zone.clone());
            }
            ui.label(dim("Write a map the way the game shows its name.").size(14.0));
        });
        let found = if self.zone.is_some() { zones(&zone, 6) } else { vec![] };
        if !found.is_empty() && !found.contains(&zone.as_str()) {
            ui.horizontal_wrapped(|ui| {
                for z in found {
                    if ui.button(z).clicked() {
                        zone = z.to_owned();
                        self.zone = Some(zone.clone());
                    }
                }
            });
        }
        zone.trim().to_owned()
    }

    fn change(&mut self, i: usize, n: &Note) {
        *self = Form { changing: Some((i, n.clone())), text: n.text.clone(), ..Default::default() };
        match &n.when {
            When::Zone(z) => (self.kind, self.zone) = (Kind::Zone, Some(z.clone())),
            When::Level(l) => (self.kind, self.level) = (Kind::Level, Some(*l)),
            When::Slot(x) => (self.kind, self.slot) = (Kind::Slot, SLOTS.into_iter().find(|s| s == x)),
        }
    }
}

fn name(when: &When) -> String {
    match when {
        When::Zone(z) => z.clone(),
        When::Level(l) => format!("Level {l}"),
        When::Slot(s) => slot_name(s),
    }
}
