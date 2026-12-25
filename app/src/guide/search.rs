//! The search over everything: a box over the page, opened with a shortcut or the button next to the build picker.
//! It leads to what it finds, or shows it here when no page does.

use super::*;
use autobuild_core::bosses::Bosses;
use autobuild_core::data::{act_of, family};
use autobuild_core::history::area_name;
use autobuild_core::search::{Entry, Goal, Index, zone_level};
use autobuild_core::tips;
use eframe::egui::{Align2, Button, Key, KeyboardShortcut, Modal, Modifiers};

const SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::F);
/// The most results that are listed.
const MOST: usize = 12;

/// Other words for what is on a page.
fn words(p: Page) -> &'static str {
    match p {
        Page::Next => "now what to do",
        Page::Tree => "map route nodes points",
        Page::Improve => "upgrade stronger better damage",
        Page::Ready => "endgame campaign resistances flasks charms spirit missing",
        Page::Party => "friends group members server code link",
        Page::Gems => "skills supports spirit",
        Page::Gear => "items equipment flasks charms jewels craft market trade prices compare damage vendor stash search text",
        Page::Jewels => "socket sockets ruby emerald sapphire diamond time-lost stats slot",
        Page::Shopping => "buy missing need runes uniques market trade prices",
        Page::Campaign => "acts rewards bosses zones ascendancy trials keys",
        Page::Ascendancy => "points",
        Page::Own => "own notes reminders",
        Page::History => "time deaths maps",
        Page::Builds => "popular add import compare loot filter build planner sets author share copy export path of building code",
        Page::Characters => "groups",
        Page::OverTime => "progress graph chart damage dps life resistances changed helped path of building saves",
        Page::Play => "rotation",
        Page::Fixes => "problems",
        Page::Connect => {
            "options overlay shortcuts keys backup game log path of building import text size contrast colour color blind controller gamepad steam solo self found ssf hardcore graphics monitor setup problem report character hide names stream race speed"
        }
        Page::Updates => "version",
        Page::Notes => "changes news",
        Page::Feedback => "idea bug problem",
    }
}

pub(super) struct Search {
    index: Index,
    text: String,
    hits: Vec<Entry>,
    /// The result that Enter opens.
    at: usize,
    card: Option<Card>,
}

/// A result that no page shows, or only among many others.
struct Card {
    entry: Entry,
    /// What it says, worked out once.
    lines: Vec<String>,
    /// What the button does, if there is more to see or do.
    more: Option<&'static str>,
}

enum Answer {
    Close,
    Go(Entry),
    /// What the button of a card does.
    More(Entry),
}

/// Draws the build picker with the search's button on its right. Says whether that was clicked.
pub(super) fn beside(ui: &mut Ui, picker: impl FnOnce(&mut Ui)) -> bool {
    ui.horizontal_top(|ui| {
        let size = ui.spacing().interact_size.y;
        ui.vertical(|ui| {
            ui.set_width(ui.available_width() - size - 6.0);
            picker(ui);
        });
        button(ui, egui::Vec2::splat(size), true)
    })
    .inner
}
/// The button with a magnifier, on a tile of its own when it is `raised`.
pub(super) fn button(ui: &mut Ui, size: egui::Vec2, raised: bool) -> bool {
    let (at, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Search"));
    let on = r.hovered() || r.has_focus();
    if on || raised {
        ui.painter().rect(at, 8.0, if on { look().hover } else { look().raised }, Stroke::new(1.0, look().edge), egui::StrokeKind::Inside);
    }
    let (c, line) = (at.center() - vec2(2.0, 2.0), Stroke::new(1.8, if on || raised { look().ink } else { look().dim }));
    ui.painter().circle_stroke(c, 5.5, line);
    ui.painter().line_segment([c + vec2(4.0, 4.0), c + vec2(9.0, 9.0)], line);
    let keys = ui.ctx().format_shortcut(&SHORTCUT);
    r.on_hover_text(format!("Search ({keys})")).clicked()
}

impl Guide {
    pub(super) fn open_search(&mut self, s: &State) {
        let pages: Vec<_> = pages().filter(|(p, _)| page_fits(*p, s)).map(|(p, name)| (name, words(p))).collect();
        let index = Index::new(&s.tracker, &pages, &s.builds.popular.builds);
        self.search = Some(Search { index, text: String::new(), hits: vec![], at: 0, card: None });
    }

    /// Before the page is drawn, so that a key which is meant for the search does nothing on it.
    pub(super) fn search(&mut self, ui: &Ui, s: &mut State) {
        if ui.input_mut(|i| i.consume_shortcut(&SHORTCUT)) {
            match &mut self.search {
                Some(open) => open.card = None,
                None => self.open_search(s),
            }
        }
        match self.search.as_mut().and_then(|open| open.ui(ui, s)) {
            None => return,
            Some(Answer::Close) => {}
            Some(Answer::Go(e)) => self.go(e, s),
            Some(Answer::More(e)) => match e.goal {
                Goal::Build(id) => {
                    s.tracker.pick(&id);
                    s.recentre = true;
                    s.touch();
                    self.page = Page::Next;
                }
                _ => self.page = Page::Campaign,
            },
        }
        // The list goes with it.
        self.search = None;
    }

    fn go(&mut self, e: Entry, s: &mut State) {
        self.page = match e.goal {
            Goal::Page(name) => pages().find(|p| p.1 == name).map_or(self.page, |p| p.0),
            Goal::Node(id) => {
                self.map.find(&s.tracker, id, (e.places > 1).then_some(&e.name));
                s.recentre = false;
                Page::Tree
            }
            Goal::Ascendancy(_) => Page::Ascendancy,
            Goal::Gem(name) => {
                // Some gems are only for bosses or only for maps, and the page shows one of the two.
                let t = &mut s.tracker;
                let shown = |boss: bool| t.gem_rows().iter().any(|r| r.supports(boss).iter().chain([&r.skill]).any(|g| family(g) == family(&name)));
                if !shown(t.boss) && shown(!t.boss) {
                    t.boss = !t.boss;
                    t.refresh();
                }
                Page::Gems
            }
            Goal::Unique { name, .. } => {
                self.gear.show(s, &name);
                Page::Gear
            }
            Goal::Zone(_) => Page::Campaign,
            Goal::Build(id) => {
                self.opened = Some(id).filter(|id| *id != s.tracker.build().id);
                Page::Builds
            }
        };
    }
}

impl Search {
    #[cfg(test)]
    pub(super) fn at(&self) -> usize {
        self.at
    }
    #[cfg(test)]
    pub(super) fn hits(&self) -> &[Entry] {
        &self.hits
    }
    fn ui(&mut self, ui: &Ui, s: &State) -> Option<Answer> {
        let key = |k| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        let room = ui.ctx().content_rect().size();
        // On a card, Enter belongs to the button that Tab has reached.
        let reached = self.card.is_some() && ui.memory(|m| m.focused().is_some());
        let enter = !reached && key(Key::Enter);
        let mut answer = None;
        if self.card.is_some() && key(Key::Escape) {
            self.card = None;
        }
        let id = ui.scope_id().with("search");
        let area = Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0.0, (room.y * 0.1).min(90.0)));
        let modal = Modal::new(id).area(area).frame(Frame::popup(ui.style()).inner_margin(12)).show(ui.ctx(), |ui| {
            ui.set_width((room.x - 48.0).min(580.0));
            let height = room.y * 0.8 - 90.0;
            if self.card.is_some() {
                self.card(ui, &s.tracker, enter, height, &mut answer);
            } else {
                self.list(ui, s, enter, height, &mut answer);
            }
        });
        if answer.is_none() && modal.should_close() {
            answer = Some(Answer::Close);
        }
        answer
    }

    fn list(&mut self, ui: &mut Ui, s: &State, enter: bool, height: f32, answer: &mut Option<Answer>) {
        let mut moved = false;
        for (k, by) in [(Key::ArrowDown, 1), (Key::ArrowUp, self.hits.len().saturating_sub(1))] {
            if !self.hits.is_empty() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, k)) {
                self.at = (self.at + by) % self.hits.len();
                moved = true;
            }
        }
        let field = ui.add(TextEdit::singleline(&mut self.text).hint_text("Gem, passive, unique, zone, build or page").char_limit(80).desired_width(f32::INFINITY).font(FontId::proportional(18.0)));
        if !field.has_focus() {
            field.request_focus();
        }
        if field.changed() {
            (self.hits, self.at) = (self.index.find(&self.text, MOST).into_iter().cloned().collect(), 0);
        }
        if self.hits.is_empty() {
            ui.label(dim(if self.text.trim().is_empty() { "Type a part of its name. The arrow keys choose, and Enter opens." } else { "Nothing has that name. Try one word of it." }).size(14.0));
            return;
        }
        let mut opened = enter.then_some(self.at);
        ScrollArea::vertical().id_salt("hits").max_height(height).min_scrolled_height(height).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (i, e) in self.hits.iter().enumerate() {
                let on = i == self.at;
                let mut name = LayoutJob::default();
                // Room for the picture, which is drawn over it.
                name.append(&e.name, 32.0, egui::TextFormat::simple(FontId::proportional(15.0), if matches!(e.goal, Goal::Unique { .. }) { theme::GOLD } else { look().ink }));
                let kind = RichText::new(about(e, s)).size(13.0).color(look().dim);
                let r = ui.add(Button::new(name).right_text(kind).truncate().fill(if on { look().hover } else { Color32::TRANSPARENT }).stroke(Stroke::NONE).min_size(vec2(ui.available_width(), 34.0)));
                pictures::of(ui.ctx()).draw(ui.painter(), picture(e, &s.tracker), r.rect.left_center() + vec2(24.0, 0.0), 26.0, false);
                if on && moved {
                    r.scroll_to_me(None);
                }
                if r.clicked() {
                    opened = Some(i);
                }
            }
        });
        if let Some(e) = opened.and_then(|i| self.hits.get(i)) {
            self.at = opened.unwrap_or_default();
            match Card::of(e, &s.tracker) {
                Some(c) => self.card = Some(c),
                None => *answer = Some(Answer::Go(e.clone())),
            }
            ui.ctx().request_repaint();
        }
    }

    fn card(&mut self, ui: &mut Ui, t: &Tracker, enter: bool, height: f32, answer: &mut Option<Answer>) {
        let Some(c) = &self.card else { return };
        ScrollArea::vertical().id_salt("card").max_height(height).min_scrolled_height(height).show(ui, |ui| match &c.entry.goal {
            Goal::Gem(name) => gems::gem_tip(ui, t, name),
            _ => tip(ui, picture(&c.entry, t), &c.entry.name, &c.kind(), &c.lines, ""),
        });
        ui.add_space(6.0);
        let mut back = false;
        ui.horizontal_wrapped(|ui| {
            if let Some(more) = c.more
                && (ui.button(more).clicked() || enter)
            {
                *answer = Some(Answer::More(c.entry.clone()));
            }
            back = ui.button("Back").clicked() || enter && c.more.is_none();
        });
        if back {
            self.card = None;
            ui.ctx().request_repaint();
        }
    }
}

fn picture<'a>(e: &Entry, t: &'a Tracker) -> Pic<'a> {
    match &e.goal {
        Goal::Page(name) => Pic::Symbol(pages().find(|p| p.1 == *name).map_or("next", |p| symbol(p.0))),
        Goal::Node(id) => t.data.node(*id).map_or(Pic::Symbol("tree"), Pic::node),
        Goal::Ascendancy(id) => Pic::Node(*id, NodeKind::Notable),
        Goal::Gem(name) => t.data.gem(name).map_or(Pic::Symbol("gems"), Pic::Gem),
        Goal::Unique { base, .. } => Pic::Item(pictures::item_symbol(base).unwrap_or("gear"), true),
        Goal::Zone(_) => Pic::Symbol("campaign"),
        Goal::Build(_) => Pic::Symbol("builds"),
    }
}

/// What a result is, and what the player has to do with it.
fn about(e: &Entry, s: &State) -> String {
    let places = if e.places > 1 { format!(", {} places", e.places) } else { String::new() };
    let mine = match &e.goal {
        _ if !e.mine => "",
        Goal::Page(_) => "",
        Goal::Build(id) if *id == s.tracker.build().id => ", following",
        Goal::Build(_) => ", yours",
        Goal::Node(_) => ", on your route",
        _ => ", in your build",
    };
    format!("{}{places}{mine}", e.kind)
}

impl Card {
    /// None when a page of the app shows this.
    fn of(e: &Entry, t: &Tracker) -> Option<Card> {
        let (mut lines, mut more) = (vec![], None);
        match &e.goal {
            Goal::Page(_) | Goal::Node(_) => return None,
            Goal::Gem(_) | Goal::Unique { .. } | Goal::Ascendancy(_) if e.mine => return None,
            Goal::Gem(_) => {}
            Goal::Ascendancy(id) => lines.clone_from(&t.data.ascendancy_node(*id)?.stats),
            Goal::Unique { name, base } => {
                let u = tips::unique(name, base)?;
                lines.extend(u.implicit);
                lines.extend(u.lines);
                if !u.some_of.is_empty() {
                    lines.push(format!("And some of {} others, such as:", u.some_of.len()));
                    lines.extend(u.some_of.into_iter().take(4));
                }
            }
            Goal::Zone(id) => {
                let here = |area: &str| act_of(area) == act_of(id) && area_name(area) == e.name;
                for r in t.data.rewards.iter().filter(|r| here(&r.area)) {
                    lines.push(format!("{}{}\n{}", r.reward, if t.me.is_some() && t.has_reward(r) { " (you have it)" } else { "" }, r.task));
                }
                for b in Bosses::get().bosses.iter().filter(|b| here(&b.area)) {
                    let own = |r: &str| t.me.as_ref()?.stats.get(&format!("{r}Resist")).copied();
                    lines.push(format!("Boss: {}\n{}", b.name, b.damage_line(own)));
                }
                if lines.is_empty() {
                    lines.push("No permanent reward and no act boss.".into());
                } else {
                    more = Some("Open Campaign");
                }
            }
            Goal::Build(id) => {
                // The sample has no page of its own among the builds.
                let b = t.builds().find(|b| b.id == *id && b.is_sample() && t.build().id != *id)?;
                lines.extend(b.guide.as_ref().map(|g| g.summary.clone()));
                more = Some("Follow this build");
            }
        }
        Some(Card { entry: e.clone(), lines, more })
    }
    fn kind(&self) -> String {
        match &self.entry.goal {
            Goal::Zone(id) => zone_level(id).map_or(self.entry.kind.clone(), |l| format!("{}, area level {l}", self.entry.kind)),
            _ => self.entry.kind.clone(),
        }
    }
}
