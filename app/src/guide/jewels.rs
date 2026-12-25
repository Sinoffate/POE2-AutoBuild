//! The Jewels page: which jewel goes in which socket of the passive tree, when, and where that is. It opens from a row on the Gear page.

use super::*;
use autobuild_core::jewels::{DROP_FROM, Says, Socket, by_place, key, matching, name};
use autobuild_core::market::Search;
use autobuild_core::pob::Item;

pub(super) fn fits(t: &Tracker) -> bool {
    t.build().route.keys().any(|i| t.data.node(*i).is_some_and(|n| n.kind == NodeKind::Jewel))
}
fn empty(s: &Socket) -> bool {
    s.taken && !s.filled
}
fn picture(jewel: Option<&Item>) -> Pic<'static> {
    Pic::Item("item-jewel", jewel.is_some_and(|j| j.unique))
}

/// The row on the Gear page that opens the page, for a build with a socket.
pub(super) fn row(ui: &mut Ui, t: &Tracker, todo: &mut Vec<Do>) {
    if !fits(t) {
        return;
    }
    ui.add_space(6.0);
    let all = t.sockets();
    let below = match (all.iter().filter(|s| t.own() && empty(s)).count(), all.iter().find(|s| !s.taken)) {
        (1, _) => "1 socket is waiting for a jewel".into(),
        (n, _) if n > 1 => format!("{n} sockets are waiting for jewels"),
        (_, Some(s)) => format!("The next socket is planned for level {}", s.level),
        _ => "What each socket of your passive tree needs".into(),
    };
    pictured(ui, picture(None), (look().panel, false), "Jewel sockets", &below, Room { lines: 2, right: 74.0 }, |ui| {
        if ui.button("Open").clicked() {
            todo.push(Do::Open(Page::Jewels));
        }
    });
}

pub(super) fn jewels(ui: &mut Ui, s: &State, todo: &mut Vec<Do>) {
    let t = &s.tracker;
    let all = t.sockets();
    title(ui, "Jewel sockets", "Which jewel goes in which socket of your passive tree, and from which level.");
    let from = match t.save().filter(|p| p.jewels.is_some()) {
        Some(_) => s.source(None).map_or(String::new(), |from| format!("Your jewels: {from}. ")),
        None => "With no character saved in Path of Building, tick the sockets you have filled. ".into(),
    };
    ui.label(dim(format!("{from}Jewels drop in areas of level {DROP_FROM} and up.")));
    if all.iter().any(|x| x.says == Says::Unread) {
        ui.label(dim("You added this build before the app read jewels. Add it again to see its own."));
    }
    ui.spacing_mut().item_spacing.y = 6.0;
    let own = t.own();
    let groups: [(&str, Vec<&Socket>); 3] = [
        ("Waiting for a jewel", all.iter().filter(|x| own && empty(x)).collect()),
        ("Sockets to come", all.iter().filter(|x| !(own && x.taken)).collect()),
        ("Filled", all.iter().filter(|x| own && x.taken && x.filled).collect()),
    ];
    for (name, sockets) in groups.iter().filter(|g| !g.1.is_empty()) {
        ui.add_space(8.0);
        ui.label(head(*name, 17.0));
        for x in sockets {
            socket(ui, s, x, todo);
        }
    }
}

/// A socket: the jewel for it with its stats, where it is, and what the player has there.
fn socket(ui: &mut Ui, s: &State, x: &Socket, todo: &mut Vec<Do>) {
    const MAP: Vec2 = vec2(210.0, 150.0);
    let t = &s.tracker;
    card(ui, |ui| {
        let wide = ui.available_width() > 560.0;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - if wide { MAP.x + 14.0 } else { 0.0 });
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    const PICTURE: f32 = 38.0;
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(PICTURE), Sense::hover());
                    pictures::of(ui.ctx()).draw(ui.painter(), picture(x.wish), r.center(), PICTURE, false);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(head(x.wish.map_or("Any jewel", name), 17.0));
                        let when = if t.own() && x.taken { "You have this socket".into() } else { format!("Level {}", x.level) };
                        let set = if x.set == Set::Shared { String::new() } else { format!(", {}", theme::set_name(x.set).to_lowercase()) };
                        ui.label(dim(format!("{when}{set}. {}", t.socket_place(x.node))).size(14.0));
                    });
                });
                if let Some(w) = x.wish {
                    for l in &w.mods {
                        ui.label(RichText::new(l).color(theme::STAT));
                    }
                    if !w.why.is_empty() {
                        ui.label(&w.why);
                    }
                    if x.says == Says::Nothing {
                        ui.label(dim("Your build names no jewel here. This is a suggestion from its passives.").size(14.0));
                    }
                    if by_place(w) {
                        ui.label(dim("It changes the passives around this socket, so it goes in no other.").size(14.0));
                    }
                }
                if let (Some(m), Some(w)) = (x.mine, x.wish) {
                    let same = match (w.unique, w.mods.len()) {
                        (true, _) if m.name == w.name => ", the one your build uses".into(),
                        (true, _) => ", not the one your build uses".into(),
                        (_, n) => format!(", {} of these {n} stats", matching(w, m)),
                    };
                    ui.label(dim(format!("Yours: {}{same}", m.name)).size(14.0)).on_hover_text(m.mods.join("\n"));
                }
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    if t.own() && x.taken {
                        let mut on = x.filled;
                        if ui.checkbox(&mut on, "Filled").changed() {
                            todo.push(Do::Tick(key(x.node), on));
                        }
                    }
                    if !wide && ui.button("Show").clicked() {
                        todo.push(Do::Show(x.node));
                    }
                    if let Some(w) = x.wish.filter(|_| !t.modes.solo) {
                        let search = Search::like(w);
                        if ui.button("Search").on_hover_text(format!("Searches for {}", search.words())).clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(search.link(&s.settings.league)));
                        }
                    }
                });
            });
            if wide {
                let r = MapView::close_up(ui, t, &[x.node], MAP);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Show on the passive tree"));
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Show on the passive tree").clicked() {
                    todo.push(Do::Show(x.node));
                }
            }
        });
    });
}
