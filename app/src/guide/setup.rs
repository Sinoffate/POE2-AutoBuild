//! The short setup on the very first start: the game's log, a build and the overlay. Every step can be passed over.

use super::*;

/// The steps, as they are kept in the settings.
pub const LOG: u8 = 0;
const BUILD: u8 = 1;
pub const OVERLAY: u8 = 2;

/// Goes to a step, or ends the setup.
fn go(s: &mut State, step: Option<u8>) {
    s.settings.setup = step;
    if step == Some(OVERLAY) && !s.settings.overlay {
        s.set_overlay(true); // so that there is something to place
    }
    s.touch();
}
/// Opens the setup again, from its first step.
pub(super) fn again(s: &mut State) {
    go(s, Some(LOG));
}

impl Guide {
    pub(super) fn setup(&mut self, ui: &mut Ui, s: &mut State, step: u8) {
        const WIDE: f32 = 720.0;
        let edge = if ui.available_width() < 540.0 { 12 } else { 24 };
        egui::CentralPanel::default().frame(Frame::new().fill(look().bg).inner_margin(egui::Margin::symmetric(edge, 24))).show(ui, |ui| {
            let page = ui.max_rect();
            let middle = page.shrink2(vec2(((page.width() - WIDE) / 2.0).max(0.0), 0.0));
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(middle));
            ScrollArea::vertical().id_salt(("setup", step)).auto_shrink(false).content_margin(egui::Margin { right: 14, ..Default::default() }).show(ui, |ui| {
                if step == BUILD && self.build_page(ui, s) {
                    return;
                }
                title(ui, "Welcome", "Three short steps. You can change all of it later in Settings.");
                let mut next = Some(step);
                theme::panel(look().now).corner_radius(14).inner_margin(24).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(format!("Step {} of 3", step.min(OVERLAY) + 1)).size(14.0).color(NEXT));
                    match step {
                        LOG => log(ui, s),
                        BUILD => build(ui, s),
                        _ => overlay(ui, s),
                    }
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| next = buttons(ui, s, step));
                });
                if step == BUILD {
                    ui.add_space(8.0);
                    self.popular(ui, s);
                    ui.add_space(8.0);
                    card(ui, |ui| self.add(ui, s));
                }
                ui.add_space(24.0);
                if next != Some(step) {
                    go(s, next);
                    self.page = Page::Next;
                }
            });
        });
    }
}

/// The buttons that every step ends with. Gives back the step to show now.
fn buttons(ui: &mut Ui, s: &mut State, step: u8) -> Option<u8> {
    let mut next = Some(step);
    if step >= OVERLAY {
        if ui.button("Keep the overlay").clicked() {
            next = None;
        }
        if ui.button("Turn it off").clicked() {
            s.set_overlay(false);
            next = None;
        }
    } else if ui.button(if step == LOG && s.log.path.is_none() { "Go on without it" } else { "Next" }).clicked() {
        next = Some(step + 1);
    }
    if step > LOG && ui.button("Back").clicked() {
        next = Some(step.min(OVERLAY) - 1);
    }
    if step < OVERLAY && ui.button("Skip the setup").clicked() {
        next = None;
    }
    next
}

fn log(ui: &mut Ui, s: &mut State) {
    let found = s.log.path.is_some();
    ui.label(head(if found { "Your game's log was found" } else { "Find your game's log" }, 24.0));
    ui.label("The app reads this file to know your level, your zone and the points you spend. Chat in it is thrown away.");
    if let Some(p) = &s.log.path {
        let path = p.display().to_string();
        ui.add(egui::Label::new(dim(&path).size(14.0)).truncate()).on_hover_text(path);
        ui.label(match (&s.tracker.me, s.tracker.live) {
            _ if s.say.1 => RichText::new(&s.say.0).color(BAD),
            (Some(m), true) => RichText::new(format!("{}, level {} {}.", s.tracker.shown(&m.name), m.level, m.class)),
            (None, true) => RichText::new("There is no character in it yet. One shows up when it next levels up."),
            (_, false) => dim("Reading it…"),
        });
    } else {
        ui.label("It is not in the usual places. If the game is new here, start it once and look again. Otherwise choose Client.txt in the logs folder, where Path of Exile 2 is installed.");
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button(if found { "Choose another" } else { "Choose the file" }).clicked() {
            s.choose_log();
        }
        if !found && ui.button("Look again").clicked() {
            s.start_log();
        }
    });
}

fn build(ui: &mut Ui, s: &mut State) {
    ui.label(head("Choose a build", 24.0));
    ui.label("The app tells you the next step for the build you follow. Pick a popular one below, or add your own. You can switch at any time.");
    let b = s.tracker.build();
    ui.label(head(format!("Following {}{}", b.name, if b.is_sample() { ", the sample build" } else { "" }), 15.0));
}

fn overlay(ui: &mut Ui, s: &mut State) {
    ui.label(head("Place the overlay", 24.0));
    ui.label("The card on your screen now shows your next step over the game. Clicks pass through it. Run the game in Windowed Fullscreen.");
    settings::card_place(ui, s);
    settings::monitor(ui, s);
    settings::tree_key(ui, s);
    ui.label(dim("A box can also mark the next node on the game's passive tree. The card says how to set that up.").size(14.0));
}
