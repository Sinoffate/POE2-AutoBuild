//! The Settings page.

use super::*;
use crate::with_game;
use autobuild_core::check::ACTS;
use autobuild_core::overlay::{PLACES, place};

impl Guide {
    pub(super) fn connect(&mut self, ui: &mut Ui, s: &mut State) {
        title(ui, "Settings", "");
        card(ui, |ui| self.character(ui, s));
        card(ui, |ui| modes(ui, s));
        if with_game::CAN {
            card(ui, |ui| open_with_game(ui, s));
        }
        card(ui, |ui| reading(ui, s));
        card(ui, |ui| overlay(ui, s));
        card(ui, shortcuts);
        card(ui, |ui| controller::draw(ui, s));
        card(ui, |ui| backup(ui, s));
        card(ui, |ui| help(ui, s));
        card(ui, |ui| {
            ui.label(head("What the app reads", 17.0));
            for line in [
                "From the game: only its log file. Chat lines are thrown away.",
                "While the overlay is on: which window is in front, and where the pointer is when you spend a point or use a shortcut. While the game is in front, also on which side of the screen the pointer rests, if the card has to move aside for menus, and whether your passive tree key, the key for an item's worth, Esc, Enter or Ctrl+C is down, and no other keys. While another window is in front, the names of the running programs, to see whether the game is still open.",
                "When you press Ctrl+C on an item in the game: the clipboard, once. Text that is not an item is dropped at once. You can turn this off above.",
                "All of it stays on this computer.",
            ] {
                ui.label(dim(line).size(14.0));
            }
        });
    }

    fn character(&mut self, ui: &mut Ui, s: &mut State) {
        ui.label(head("Character", 17.0));
        let names: Vec<_> = s.tracker.characters.all.iter().map(|c| (c.name.clone(), format!("{}, level {} {}", s.tracker.shown(&c.name), c.level, c.class))).collect();
        if names.len() > 1 {
            row(ui, "Following", |ui| {
                let now = s.tracker.me.as_ref().map(|m| m.name.clone()).unwrap_or_default();
                ComboBox::from_id_salt("character").width(ui.available_width().min(260.0)).truncate().selected_text(names.iter().find(|n| n.0 == now).map_or("Character", |n| &n.1)).show_ui(ui, |ui| {
                    for (n, label) in &names {
                        if ui.selectable_label(*n == now, label).clicked() {
                            s.tracker.choose_character(n);
                            s.recentre = true;
                            s.touch();
                        }
                    }
                });
            });
        }
        let mut hide = s.settings.hide_names;
        if tick_row(ui, "Hide character names", &mut hide).changed() {
            s.hide_names(hide);
        }
        ui.label(dim("Characters are called by their class, here and on the overlay. Files and backups keep the real names, and what you typed yourself stays as it is.").size(14.0));
        row(ui, "Game log", |ui| {
            if ui.button(if s.log.path.is_some() { "Change" } else { "Choose" }).clicked() {
                s.choose_log();
            }
            let path = s.log.path.as_ref().map_or("Not found yet".into(), |p| p.display().to_string());
            ui.add(egui::Label::new(dim(&path).size(14.0)).truncate()).on_hover_text(path);
        });
        row(ui, "Path of Building", |ui| {
            if ui.add_enabled(!self.code.trim().is_empty(), egui::Button::new("Import")).clicked() {
                s.import_character(&self.code);
                if !s.say.1 {
                    self.code.clear();
                }
            }
            ui.add(TextEdit::singleline(&mut self.code).hint_text("Paste an export code").desired_width(ui.available_width().min(260.0)));
        });
        ui.label(dim("Characters you save in Path of Building load by themselves, with their gear, gems and full tree.").size(14.0));
        let d = s.tracker.diagnosis();
        if !d.is_empty() {
            ui.label(dim(d).size(14.0));
        }
        row(ui, "Remembered from the log", |ui| {
            if !self.forget && ui.button("Forget").clicked() {
                self.forget = true;
            }
        });
        ui.label(dim("Your character stays even if the log is deleted. This includes the names of your characters and of people you play with who levelled up or died.").size(14.0));
        if self.forget {
            ui.label("Forget your characters, the one you chose, the build each one follows, whose each Path of Building save is, the items you marked as worn, what you had before you loaded a backup, and the page and map you were on? The app then reads the current log again. What was only in an older log is lost. Builds, settings, imports, your notes, groups and steps you ticked stay. The groups and steps have the names of your characters in them.");
            ui.horizontal(|ui| {
                if ui.button("Forget it").clicked() {
                    (self.forget, self.map) = (false, MapView::default());
                    s.forget();
                }
                if ui.button("Keep it").clicked() {
                    self.forget = false;
                }
            });
        }
    }
}

/// Solo self-found and hardcore.
fn modes(ui: &mut Ui, s: &mut State) {
    ui.label(head("How you play", 17.0));
    let mut m = s.settings.modes;
    tick_row(ui, "Solo self-found", &mut m.solo);
    ui.label(dim("Hides the market and prices, and shows how to craft an item instead.").size(14.0));
    tick_row(ui, "Hardcore", &mut m.hardcore);
    ui.label(dim(format!("Warns earlier: about a zone 3 levels above you, and about low resistances from level {}, where Act 3 begins, instead of 45.", ACTS[2])).size(14.0));
    if m != s.settings.modes {
        s.set_modes(m);
    }
}

fn open_with_game(ui: &mut Ui, s: &mut State) {
    ui.label(head("Start", 17.0));
    let mut on = s.with_game.on;
    if tick_row(ui, "Open when the game starts", &mut on).changed() {
        s.with_game.turn(on);
    }
    ui.label(dim("A small helper then starts when you sign in to your computer. Every few seconds it looks at the names of the running programs, and nothing else. Path of Exile 1 has the same name, so the app opens for it too.").size(14.0));
    if !s.with_game.wrong.is_empty() {
        ui.label(RichText::new(format!("This could not be changed: {}.", s.with_game.wrong)).color(BAD));
    }
}

/// What makes the app easier to read.
fn reading(ui: &mut Ui, s: &mut State) {
    ui.label(head("Easier to read", 17.0));
    row(ui, "Text size", |ui| {
        let now = ui.ctx().zoom_factor();
        let name = |z: f32| format!("{:.0}%", z * 100.0);
        ComboBox::from_id_salt("zoom").width(100.0).selected_text(name(now)).show_ui(ui, |ui| {
            for z in [0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0] {
                if ui.selectable_label((now - z).abs() < 0.001, name(z)).clicked() {
                    ui.ctx().set_zoom_factor(z);
                }
            }
        });
    });
    ui.label(dim("For this window and the overlay. Ctrl and plus or minus change it too.").size(14.0));
    let look = &mut s.settings;
    let changed = ui.checkbox(&mut look.contrast, "Stronger contrast").changed() | ui.checkbox(&mut look.clear, "Colours and shapes for colour-blind players").changed();
    if changed {
        theme::colours(ui.ctx(), look.contrast, look.clear);
        s.touch();
    }
    let mut bars = !s.settings.no_bars;
    if ui.checkbox(&mut bars, "Bars for what an item changes").changed() {
        s.settings.no_bars = !bars;
        s.touch();
    }
    ui.label(dim("To the right is better, to the left is worse. The numbers stay either way.").size(14.0));
}

fn overlay(ui: &mut Ui, s: &mut State) {
    ui.label(head("Overlay", 17.0));
    ui.label(dim("Run the game in Windowed Fullscreen. Clicks pass through the overlay to the game. It goes away when you close the game, and comes back when you start it.").size(14.0));
    card_place(ui, s);
    monitor(ui, s);
    tree_key(ui, s);
    ui.label(dim("The box around the next node shows only while the tree is open. If it does not appear, choose the key you use in the game.").size(14.0));
    let mut on = !s.settings.no_compare;
    if tick_row(ui, "Compare items I copy in the game", &mut on).changed() {
        s.settings.no_compare = !on;
        s.watch_keys();
        s.touch();
    }
    ui.label(dim("Point at an item and press Ctrl+C. The answer shows next to it, also while the overlay is off. For this the app watches a few keys while the game is in front.").size(14.0));
    if !s.settings.modes.solo {
        worth_key(ui, s);
    }
    row(ui, "Graphics", |ui| {
        ui.add(egui::Label::new(dim(&s.graphics.name)).truncate()).on_hover_text(&s.graphics.full);
    });
    if s.graphics.processor {
        ui.label(dim("Your processor draws the app, which can slow the game. Installing the newest driver for your graphics card usually fixes this.").size(14.0));
    }
}

/// The key that looks up what a copied item sells for.
fn worth_key(ui: &mut Ui, s: &mut State) {
    row(ui, "See what the item is worth", |ui| {
        let (now, tree) = (s.worth_key(), s.tree_key());
        ComboBox::from_id_salt("worth").width(80.0).selected_text(platform::key_name(now)).show_ui(ui, |ui| {
            for k in platform::WORTH_KEYS.into_iter().filter(|k| *k != tree) {
                if ui.selectable_label(k == now, platform::key_name(k)).clicked() {
                    s.choose_worth_key(k);
                }
            }
        });
    });
    ui.label(dim("While the overlay shows a copied item, this key opens the trade site in your browser with similar ones.").size(14.0));
}

/// Where on the screen the card is, and whether it makes room for the game's menus.
pub(super) fn card_place(ui: &mut Ui, s: &mut State) {
    row(ui, "Place of the card", |ui| {
        let now = place(s.settings.card_place);
        let name = PLACES.iter().find(|p| p.0 == now).map_or("", |p| p.1);
        ComboBox::from_id_salt("place").width(110.0).selected_text(name).show_ui(ui, |ui| {
            for (i, name) in PLACES {
                if ui.selectable_label(i == now, name).clicked() {
                    s.settings.card_place = i;
                    s.touch();
                }
            }
        });
    });
    let mut on = !s.settings.card_stays;
    if tick_row(ui, "Move aside for the game's menus", &mut on).changed() {
        s.settings.card_stays = !on;
        s.touch();
    }
    ui.label(dim("At the top, the card is clear of the menus on both sides. Elsewhere, and on narrow screens, it moves aside while your pointer rests where a menu opens.").size(14.0));
}
pub(super) fn monitor(ui: &mut Ui, s: &mut State) {
    row(ui, "Monitor", |ui| {
        let label = |m: &crate::state::Monitor| format!("{}, {} by {}", m.name, m.size.0, m.size.1);
        let now = s.monitor().cloned();
        ComboBox::from_id_salt("monitor").width(ui.available_width().min(260.0)).truncate().selected_text(now.as_ref().map(label).unwrap_or_default()).show_ui(ui, |ui| {
            for m in s.monitors.clone() {
                if ui.selectable_label(now.as_ref() == Some(&m), label(&m)).clicked() {
                    s.settings.monitor = Some(m.name);
                    s.touch();
                }
            }
        });
    });
}
/// The key that opens the passive tree in the game.
pub(super) fn tree_key(ui: &mut Ui, s: &mut State) {
    row(ui, "Your passive tree key", |ui| {
        let now = s.tree_key();
        ComboBox::from_id_salt("key").width(80.0).selected_text(platform::key_name(now)).show_ui(ui, |ui| {
            for (k, n) in platform::TREE_KEYS {
                if ui.selectable_label(*k == now, *n).clicked() {
                    s.choose_tree_key(*k);
                }
            }
        });
    });
}

/// Saving and loading a backup, and taking that back.
fn backup(ui: &mut Ui, s: &mut State) {
    ui.label(head("Backup", 17.0));
    ui.label(dim("One file with your settings, added builds, ticked steps, worn items, notes and groups, to keep or to move to another computer. The names of your characters are in it.").size(14.0));
    if let Some(ask) = &s.backup.ask {
        ui.label(ask);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Replace mine").clicked() {
                s.load_backup();
            }
            if ui.button("Keep mine").clicked() {
                s.backup.keep_mine();
            }
        });
        return;
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button("Save a backup").clicked() {
            s.save_backup();
        }
        if ui.button("Load a backup").clicked() {
            s.choose_backup();
        }
    });
    let (said, bad) = &s.backup.said;
    if !said.is_empty() {
        ui.label(RichText::new(said).color(if *bad { BAD } else { look().ink }));
    }
    if let Some(at) = s.backup.earlier {
        row(ui, "Before you loaded a backup", |ui| {
            if ui.button("Swap back").clicked() {
                s.swap_back();
            }
        });
        ui.label(dim(format!("Your data from {} is kept. Swapping puts it back and keeps the present data in its place.", time::moment(at).unwrap_or_default())).size(14.0));
    }
}

/// The setup again, and a report for when something goes wrong.
fn help(ui: &mut Ui, s: &mut State) {
    ui.label(head("Help", 17.0));
    row(ui, "The setup from the first start", |ui| {
        if ui.button("Open again").clicked() {
            setup::again(s);
        }
    });
    row(ui, "Something went wrong", |ui| {
        if ui.button("Save a report").clicked() {
            s.open_report();
        }
    });
    ui.label(dim("One text file about the app and your system, without names or chat. You see it before it is saved.").size(14.0));
}

fn shortcuts(ui: &mut Ui) {
    ui.label(head("Shortcuts, with Alt+Shift", 17.0));
    ui.label(dim("They work while the overlay is on.").size(14.0));
    let list = [
        ("D", "Mark the step done"),
        ("N", "Copy the next node's name, for the game's tree search"),
        ("O", "Bring up this window"),
        ("H", "Hide or show the overlay"),
        ("P", "Move the card"),
        ("W", "Wear the item you just copied"),
        ("F", "Copy the chat command that loads an updated loot filter"),
        ("S", "Hide or show the names of your characters, also without the overlay while this window is in front"),
        ("K", "Set up the box, or redo it after zooming the tree"),
        ("A", "Point at your last node to draw the box from there"),
        ("T", "Show or hide the box, if it gets out of step"),
    ];
    for (k, what) in list {
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = 26.0;
            Frame::new().fill(look().raised).corner_radius(6).show(ui, |ui| ui.add_sized([28.0, 24.0], egui::Label::new(head(k, 13.5)).selectable(false)));
            ui.add(egui::Label::new(RichText::new(what).size(14.5)).wrap());
        });
    }
}
