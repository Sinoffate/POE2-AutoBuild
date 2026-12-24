//! The Builds page: the build being followed, adding one, and popular ones from the build sites.

use super::*;
use autobuild_core::check::Report;
use autobuild_core::loot::{Kind, Theirs};

impl Guide {
    pub(super) fn builds(&mut self, ui: &mut Ui, s: &mut State) {
        if self.build_page(ui, s) {
            return;
        }
        title(ui, "Builds", "");
        if self.narrow {
            // Otherwise it is in the side panel.
            pick_build(ui, s);
        }
        let remove = card(ui, |ui| {
            let remove = followed(ui, s, &mut self.opened);
            share(ui, s);
            remove
        });
        self.newer(ui, s);
        if s.tracker.set_names().iter().any(|n| !n.is_empty()) {
            card(ui, |ui| choose_sets(ui, s));
        }
        let game = card(ui, |ui| in_game(ui, s));
        match game {
            Some(InGame::Show) => s.show_in_game(),
            Some(InGame::TakeOut) => s.take_out_of_game(),
            None => {}
        }
        card(ui, |ui| loot_filter(ui, s));
        if remove {
            let id = s.tracker.build().id.clone();
            s.tracker.remove(&id);
            s.recentre = true;
            s.touch();
        }
        ui.add_space(8.0);
        self.popular(ui, s);
        ui.add_space(8.0);
        card(ui, |ui| self.add(ui, s));
        card(ui, |ui| about(ui, s));
    }

    /// The page of one build, to read before following it. False when none is open.
    pub(super) fn build_page(&mut self, ui: &mut Ui, s: &mut State) -> bool {
        // Before anything on the page or in the list reads them.
        s.check_builds();
        let (popular, own) = (&s.builds.popular, &s.tracker.saved.builds);
        let all = popular.builds.iter().zip(&popular.reports).chain(own.iter().zip(&s.builds.saved));
        let Some((b, r)) = self.opened.as_ref().and_then(|id| all.into_iter().find(|(b, _)| b.id == *id)).map(|(b, r)| (b.clone(), r.clone())) else { return false };
        let (b, r) = (&b, &r);
        let on = s.tracker.build().id == b.id;
        let (mut back, mut follow) = (false, false);
        title(ui, &b.name, "");
        ui.horizontal_wrapped(|ui| {
            back = ui.button("Back to all builds").clicked();
            if on {
                ui.label(RichText::new("Following").color(NEXT));
            } else {
                follow = ui.button("Follow").clicked();
            }
        });
        card(ui, |ui| {
            credit(ui, b);
            ui.label(format!("{} build.", b.title()));
            if !b.gems.is_empty() {
                let skills: Vec<&str> = b.gems.iter().map(|g| g.skill.as_str()).collect();
                ui.label(dim(format!("Skills: {}.", skills.join(", "))));
            }
            needs(ui, s, b, r);
        });
        if on && s.tracker.set_names().iter().any(|n| !n.is_empty()) {
            card(ui, |ui| choose_sets(ui, s));
        } else if !on {
            card(ui, |ui| compared(ui, s, b, r));
        }
        if !b.notes.is_empty() {
            card(ui, |ui| {
                ui.label(head("Notes from its author", 17.0));
                ui.label(&b.notes);
            });
        }
        if back || follow {
            self.opened = None;
        }
        if follow {
            s.follow_build(b.clone());
        }
        true
    }

    /// The form for adding a build by hand.
    pub(super) fn add(&mut self, ui: &mut Ui, s: &mut State) {
        ui.label(head("Add a build", 17.0));
        ui.label(dim("A pobb.in, pob.codes or poe2db link, or a Path of Building export code. Any class.").size(14.0));
        if std::mem::take(&mut s.builds.added) {
            self.new_code.clear();
            self.new_name.clear();
            self.new_author.clear();
        }
        ScrollArea::vertical().id_salt("code").max_height(110.0).show(ui, |ui| ui.add(TextEdit::multiline(&mut self.new_code).hint_text("Link or export code").desired_rows(2).desired_width(f32::INFINITY)));
        ui.horizontal_wrapped(|ui| {
            ui.add(TextEdit::singleline(&mut self.new_name).hint_text("Name (optional)").char_limit(60).desired_width(220.0));
            ui.add(TextEdit::singleline(&mut self.new_author).hint_text("Author (optional)").char_limit(40).desired_width(160.0));
            if ui.add_enabled(!self.new_code.trim().is_empty(), egui::Button::new("Add")).clicked() {
                s.add_build(&self.new_code, [self.new_name.clone(), self.new_author.clone()]);
            }
            if ui.button("Open a saved file").clicked() {
                s.choose_build_file();
            }
        });
        if !s.builds.adding.0.is_empty() {
            ui.label(RichText::new(&s.builds.adding.0).color(if s.builds.adding.1 { BAD } else { look().dim }));
        }
    }

    /// Builds from the build sites.
    pub(super) fn popular(&mut self, ui: &mut Ui, s: &mut State) {
        let p = &s.builds.popular;
        ui.label(head("Popular builds", 17.0));
        let mut classes: Vec<&str> = p.builds.iter().map(|b| b.class.as_str()).collect();
        classes.sort_unstable();
        classes.dedup();
        let mine = s.tracker.me.as_ref().and_then(|m| s.tracker.data.class(&m.class)).map(|c| c.name.as_str()).filter(|c| classes.contains(c));
        let class = self.class.as_deref().unwrap_or(mine.unwrap_or("")).to_owned();
        let (mut check, mut pick, mut open) = (false, None, None);
        ui.horizontal_wrapped(|ui| {
            check = ui.add_enabled(!p.busy, egui::Button::new("Check now")).clicked();
            let name = |c: &str| if c.is_empty() { "All classes".to_owned() } else { c.to_owned() };
            ComboBox::from_id_salt("class").width(150.0).selected_text(name(&class)).show_ui(ui, |ui| {
                for c in std::iter::once("").chain(classes.iter().copied()) {
                    if ui.selectable_label(c == class, name(c)).clicked() {
                        self.class = Some(c.to_owned());
                    }
                }
            });
            ui.add(TextEdit::singleline(&mut self.find).hint_text("Find a skill or ascendancy").desired_width(220.0));
        });
        let when = time::moment(p.at as i64).filter(|_| p.at > 0);
        let mut say = match (p.busy, when) {
            (true, _) => "Checking the build sites…".to_owned(),
            (_, Some(t)) => {
                let mut from: Vec<&str> = p.builds.iter().map(|b| b.found_on.as_str()).filter(|f| !f.is_empty()).collect();
                from.sort_unstable();
                from.dedup();
                format!("{} builds{}{}, checked {t}.", p.builds.len(), if from.is_empty() { "" } else { " from " }, from.join(" and "))
            }
            _ => String::new(),
        };
        if p.skipped > 0 && !p.busy {
            say += &format!(" {} left out: made for an older patch, or not readable.", p.skipped);
        }
        ui.label(dim(say).small());
        for w in &p.wrong {
            ui.label(RichText::new(w).small().color(if p.builds.is_empty() { BAD } else { look().dim }));
        }
        let find = self.find.trim().to_lowercase();
        let hit = |b: &&Build| (class.is_empty() || b.class == class) && (find.is_empty() || b.name.to_lowercase().contains(&find) || b.gems.iter().any(|g| g.skill.to_lowercase().contains(&find)));
        let list: Vec<(&Build, &Report)> = p.builds.iter().zip(&p.reports).filter(|(b, _)| hit(b)).collect();
        if list.is_empty() && !p.builds.is_empty() {
            ui.label("No builds match. Try another class or skill.");
        }
        ui.spacing_mut().item_spacing.y = 6.0;
        let height = theme::entry_height(ui);
        ScrollArea::vertical().id_salt("popular").max_height(380.0).auto_shrink([false, true]).content_margin(egui::Margin { right: 14, ..Default::default() }).show_rows(ui, height, list.len(), |ui, seen| {
            for (b, r) in &list[seen] {
                let on = s.tracker.build().id == b.id;
                let skill = b.gems.iter().find_map(|g| s.tracker.data.gem(&g.skill));
                theme::entry(
                    ui,
                    if on { look().now } else { look().panel },
                    skill.map_or(Pic::Symbol("builds"), Pic::Gem),
                    &b.name,
                    &format!("{}. {}. {}, {}", r.range, r.cost, b.author().map_or("Author not named".into(), |a| format!("By {a}")), b.class),
                    |ui| {
                        if on {
                            ui.label(RichText::new("Following").color(NEXT));
                        } else if ui.button("Follow").clicked() {
                            pick = Some((*b).clone());
                        }
                        if ui.button("Details").clicked() {
                            open = Some(b.id.clone());
                        }
                    },
                );
            }
        });
        if check {
            s.find_builds(true);
        }
        if open.is_some() {
            self.opened = open;
        }
        if let Some(b) = pick {
            s.follow_build(b);
        }
    }
}

/// The build that every page follows. Gives back whether to remove it.
fn followed(ui: &mut Ui, s: &State, open: &mut Option<String>) -> bool {
    let t = &s.tracker;
    let b = t.build();
    let mut remove = false;
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            remove = !b.is_sample() && ui.button("Remove").clicked();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(head(&b.name, 17.0)).truncate()));
        });
    });
    credit(ui, b);
    if let Some(c) = t.own_copy() {
        let n = c.changes.len();
        ui.label(format!("This is your own copy, with {n} {}. You can undo them on the Passive tree, Gems and Gear pages.", if n == 1 { "change" } else { "changes" }));
    }
    ui.label(match &b.guide {
        Some(g) => g.summary.clone(),
        None => format!("{} build, from a shared Path of Building export.", b.title()),
    });
    let r = &s.builds.report;
    ui.label(format!("{}. {}.", r.range, r.cost));
    egui::CollapsingHeader::new("Details").id_salt("needs").show(ui, |ui| needs(ui, s, b, r));
    let others: Vec<&Build> = t.saved.builds.iter().filter(|o| o.id != b.id).collect();
    if !others.is_empty() {
        ComboBox::from_id_salt("compare").width(220.0).truncate().selected_text("Compare with another").show_ui(ui, |ui| {
            for o in others {
                if ui.selectable_label(false, &o.name).clicked() {
                    *open = Some(o.id.clone());
                }
            }
        });
    }
    if b.is_sample() {
        return remove;
    }
    let shared = b.route.values().filter(|r| r.0 == Set::Shared).count();
    let how = match b.stages {
        0 => "The author included only one tree, so the order is the closest named node each time.".to_owned(),
        1 => "The order follows the earlier tree its author included.".to_owned(),
        n => format!("The order follows the {n} earlier trees its author included."),
    };
    let off = if b.unconnected > 0 { format!(" {} nodes that do not connect to the rest were left out.", b.unconnected) } else { String::new() };
    ui.label(dim(format!("{shared} shared passive points. {how}{off}")).size(14.0));
    if b.gone > 0 {
        let (n, are) = if b.gone == 1 { ("One of its nodes is", "it is") } else { (&*format!("{} of its nodes are", b.gone), "they are") };
        ui.label(format!("This build was made for another version of the passive tree. {n} not on the one in this app, so {are} left out here. Look for a newer version of the build."));
    }
    if let Some(c) = b.starts_at.and_then(|i| t.data.classes.iter().find(|c| c.start == i)) {
        ui.label(format!("This tree begins at the {} start, not at the {} one. Check the guide it came from for what that needs before you follow it.", c.name, b.class));
    }
    remove
}

/// The player's own copy as a code for a friend. Nothing when nothing is changed.
fn share(ui: &mut Ui, s: &mut State) {
    if s.tracker.own_copy().is_none_or(|c| c.changes.is_empty()) {
        return;
    }
    ui.add_space(4.0);
    if ui.add_enabled(!s.sharing.busy, egui::Button::new("Copy as a Path of Building code")).clicked() {
        s.share_copy();
    }
    let said = if s.sharing.busy { "Making the code…" } else { s.share_said().unwrap_or("To send to a friend, or to open there. The author and your changes are in its notes.") };
    ui.label(dim(said).size(14.0));
}

/// Which of the author's gem and item sets to use. By itself it is the one for the player's level.
fn choose_sets(ui: &mut Ui, s: &mut State) {
    let t = &s.tracker;
    ui.label(head("Gems and gear for your level", 17.0));
    let (names, now, mut chosen) = (t.set_names(), t.using(), t.chosen_sets());
    let by_level = t.build().sets_for(t.level());
    let before = chosen;
    for (k, what) in ["Gems", "Gear"].into_iter().enumerate() {
        let names = &names[k];
        if names.is_empty() {
            continue;
        }
        let auto = if by_level[k].is_some() { "By level" } else { "Left open by the author" };
        // The one the author left open can be past the last one that the app keeps.
        let name = names.get(now[k]).map_or("not in this list", String::as_str);
        let text = if chosen[k].is_some() { name.to_owned() } else { format!("{auto}: {name}") };
        ui.horizontal_wrapped(|ui| {
            ui.label(what);
            ComboBox::from_id_salt(("set", k)).width(320.0_f32.min(ui.available_width() - 10.0)).truncate().selected_text(text).show_ui(ui, |ui| {
                ui.selectable_value(&mut chosen[k], None, auto);
                for (i, n) in names.iter().enumerate() {
                    ui.selectable_value(&mut chosen[k], Some(i), n);
                }
            });
        });
    }
    if by_level.iter().zip(&names).any(|(l, n)| l.is_none() && !n.is_empty()) {
        ui.label(dim("The author's names do not say which set is for your level, so you can choose one here.").size(14.0));
    }
    if chosen != before {
        s.tracker.choose_sets(chosen);
        s.touch();
    }
}

/// The levels a build is for, its stages and its uniques. The report has all of it in words.
fn needs(ui: &mut Ui, s: &State, b: &Build, r: &Report) {
    let part = |ui: &mut Ui, name: &str| {
        ui.add_space(4.0);
        ui.label(head(name, 15.5));
    };
    part(ui, "Made for");
    ui.label(&r.range);
    if let Some(late) = &r.late {
        ui.label(RichText::new(late).color(BAD));
        ui.label(dim("Before that, the app works out the passives itself. The gems and gear are for later.").size(14.0));
    }
    if b.check.is_some() {
        part(ui, "Stages");
    }
    if b.check.is_some() && r.stages.is_empty() {
        ui.label("The author made only one tree, with one set of gems and gear.");
    } else {
        for (name, about) in &r.stages {
            ui.label(two(name, about, look().dim));
        }
    }
    part(ui, "Uniques");
    if r.sets.is_empty() {
        ui.label("None.");
    }
    for set in &r.sets {
        if !set.name.is_empty() {
            let shown = if set.shown && !r.stages.is_empty() { " (the one its author left open)" } else { "" };
            ui.label(RichText::new(format!("{}{shown}", set.name)).strong());
        }
        ui.label(format!("{}.", set.cost));
        ui.scope(|ui| {
            // Text only, so the lines need no room for buttons.
            (ui.spacing_mut().item_spacing, ui.spacing_mut().interact_size.y) = (vec2(14.0, 4.0), 18.0);
            ui.horizontal_wrapped(|ui| {
                for (name, price) in &set.uniques {
                    if s.settings.modes.solo {
                        ui.add(egui::Label::new(name).extend());
                        continue;
                    }
                    let (text, colour) = price.as_ref().map_or(("no price", look().dim), |p| (p.as_str(), theme::GOLD));
                    ui.add(egui::Label::new(two(name, text, colour)).extend());
                }
            });
        });
        ui.add_space(4.0);
    }
    if !r.missing.is_empty() {
        ui.label(dim(&r.missing).size(14.0));
    }
    if r.priced {
        let (p, now) = (&s.prices.list, time::now());
        ui.label(dim(format!("Prices from poe.ninja, {}.", autobuild_core::prices::age(p.at, now))).size(14.0));
        if p.old(now) {
            ui.label(RichText::new("These prices are old.").size(14.0).color(BAD));
        }
    }
}

/// A build next to the followed one, and how to switch to it.
fn compared(ui: &mut Ui, s: &mut State, b: &Build, r: &Report) {
    let a = s.tracker.build();
    ui.label(head("Next to the build you follow", 17.0));
    let names = [a.name.clone(), b.name.clone()];
    let mine = &s.builds.report;
    let more = [("Made for", [mine.range.clone(), r.range.clone()]), ("Uniques", [mine.cost.clone(), r.cost.clone()])];
    let Some(c) = s.compare_builds(b) else {
        ui.label(dim("Comparing…"));
        return;
    };
    let pair = |ui: &mut Ui, [a, b]: [RichText; 2]| {
        ui.columns(2, |side| {
            for (side, text) in side.iter_mut().zip([a, b]) {
                // Columns would stretch the words of a line that wraps.
                side.with_layout(Layout::top_down(Align::LEFT), |ui| ui.label(text));
            }
        });
    };
    pair(ui, names.map(|n| head(n, 15.0)));
    for (what, both) in c.rows.iter().chain(&more) {
        ui.label(dim(*what).size(13.0));
        pair(ui, both.clone().map(RichText::new));
    }
    ui.add_space(6.0);
    ui.label(head("Switching to it", 15.5));
    ui.label(&c.switch);
    for (i, t) in c.steps.iter().enumerate() {
        ui.label(format!("{}. {t}", i + 1));
    }
    if c.steps.iter().any(|t| t.starts_with("Refund")) {
        ui.label(dim("In each step, refund from the outer ends inwards and take from the inside out. Then the tree stays joined.").size(14.0));
    }
    for n in &c.notes {
        ui.label(dim(n).size(14.0));
    }
}

/// A name, and something about it in another colour.
fn two(name: &str, about: &str, colour: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (text, space, colour) in [(name, 0.0, look().ink), (about, 8.0, colour)] {
        job.append(text, space, egui::TextFormat::simple(FontId::proportional(14.0), colour));
    }
    job
}

/// Who made the build, with links to their page, their guide and the build they shared.
fn credit(ui: &mut Ui, b: &Build) {
    ui.horizontal_wrapped(|ui| {
        if let Some(g) = &b.guide {
            ui.label("Follows guides by");
            for (n, u) in &g.sources {
                ui.hyperlink_to(n, u);
            }
            return;
        }
        match &b.credit {
            Some(c) => {
                ui.label("By");
                match &c.page {
                    Some(p) => _ = ui.hyperlink_to(&c.author, p),
                    None => _ = ui.label(&c.author),
                }
            }
            None => _ = ui.label(dim("Author not known.")),
        }
        if let Some(g) = b.credit.as_ref().and_then(|c| c.guide.as_ref()) {
            ui.hyperlink_to("Their guide", g);
        }
        if let Some(u) = &b.url {
            ui.hyperlink_to("Shared build", u);
        }
        if !b.found_on.is_empty() {
            ui.label(dim(format!("Found on {}", b.found_on)));
        }
    });
}

/// Where the build and the game data come from.
fn about(ui: &mut Ui, s: &State) {
    let b = s.tracker.build();
    ui.label(head(if b.is_sample() { "Where this comes from" } else { "Notes from its author" }, 17.0));
    match &b.guide {
        Some(g) => {
            ui.horizontal_wrapped(|ui| {
                ui.label("Skills, gear and ascendancy follow these guides:");
                for (n, u) in &g.sources {
                    ui.hyperlink_to(n, u);
                }
            });
            ui.label(&g.caveat);
        }
        None => _ = ui.label(if b.notes.is_empty() { "The author left no notes." } else { &b.notes }),
    }
    ui.horizontal_wrapped(|ui| {
        let from = &s.tracker.data.source;
        ui.label(dim(format!("Game data for patch {}, from", from.patch)));
        ui.hyperlink_to("Path of Building", "https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2");
        let date = time::date(&from.date).unwrap_or_else(|| from.date.clone());
        ui.label(dim(format!("of {date}. Fan-made, and not affiliated with Grinding Gear Games.")));
    });
    let missing = &s.tracker.data.source.missing;
    if !missing.is_empty() {
        ui.label(dim(format!("Path of Building does not have all of the patch yet. Still missing here: {}.", missing.join("; "))));
    }
}

/// A loot filter for the followed build: what it highlights, the player's own filter under it, and saving it.
fn loot_filter(ui: &mut Ui, s: &mut State) {
    s.check_loot();
    ui.label(head("Loot filter", 17.0));
    ui.label(dim("Highlights what this build needs when it drops, on top of the filter you use. It hides nothing and never changes your own filter.").size(14.0));
    let wants = &s.loot.wants;
    if wants.is_empty() {
        ui.label("This build needs nothing at your level that a filter can find.");
        return;
    }
    ui.collapsing(format!("What it highlights at level {}", s.tracker.level()), |ui| {
        for (kind, name) in [(Kind::Unique, "Uniques"), (Kind::Gem, "Gems"), (Kind::Rune, "Runes"), (Kind::Base, "Gear, flasks and charms")] {
            let mut of = wants.iter().filter(|w| w.kind == kind).peekable();
            if of.peek().is_some() {
                ui.label(RichText::new(name).strong());
                of.for_each(|w| _ = ui.label(dim(&w.text)));
            }
        }
    });
    let Some(found) = &s.loot.found else { return };
    let now = s.own_filter().map(str::to_owned);
    let own = |file: &str| found.iter().find(|t| t.file == file);
    let mut pick = now.clone();
    if !found.is_empty() {
        const NONE: &str = "None";
        let text = now.as_deref().map_or("Choose one", |n| own(n).map_or(NONE, |t| &t.name));
        ui.horizontal_wrapped(|ui| {
            ui.label("The filter you use now");
            ComboBox::from_id_salt("filter").width(280.0_f32.min(ui.available_width() - 10.0)).truncate().selected_text(text).show_ui(ui, |ui| {
                for t in found {
                    let name = if t.is_copied() { format!("{} (followed)", t.name) } else { t.name.clone() };
                    ui.selectable_value(&mut pick, Some(t.file.clone()), name);
                }
                ui.selectable_value(&mut pick, Some(String::new()), NONE);
            });
        });
        if now.as_deref().and_then(own).is_some_and(Theirs::is_copied) {
            let then = if s.settings.loot.by_hand { "Save again after its author updates it." } else { "The app looks for its author's updates while you play." };
            ui.label(dim(format!("You follow this one on the website, so its text is copied. {then}")).size(14.0));
        }
    }
    let saved = !s.settings.loot.wants.is_empty();
    let ask = ui.add_enabled(now.is_some(), egui::Button::new(if saved { "Save the filter again" } else { "Save the filter" })).clicked();
    let mut keeps = !s.settings.loot.by_hand;
    let turned = ui.checkbox(&mut keeps, "Keep it up to date as I play").changed();
    ui.label(dim("The overlay says when there is a new version. Load it with /reloaditemfilter in the game's chat (Alt+Shift+F copies that), or restart the game.").size(14.0));
    if s.loot_changed() && !keeps {
        ui.label(format!("Your build needs other things now than at level {}, when you saved the filter. Save it again to highlight those.", s.settings.loot.level));
    }
    if !s.loot.said.0.is_empty() {
        ui.label(RichText::new(&s.loot.said.0).color(if s.loot.said.1 { BAD } else { look().ink }));
    }
    ui.label(dim("If the game shows an error, choose your own filter again.").size(14.0));
    if pick != now {
        s.settings.loot.under = pick;
        s.touch();
    }
    if turned {
        s.settings.loot.by_hand = !keeps;
        s.touch();
    }
    if ask {
        s.save_filter();
    }
}

enum InGame {
    Show,
    TakeOut,
}
/// The followed build in the game's own Build Planner. Gives back what to do there.
fn in_game(ui: &mut Ui, s: &State) -> Option<InGame> {
    let b = s.tracker.build();
    let mut ask = None;
    ui.label(head("On the game's own tree", 17.0));
    ui.label(dim("The game's Build Planner can mark this build on your passive tree, also without the overlay.").size(14.0));
    let now = s.settings.planned.as_deref();
    let mine = now == Some(&b.id);
    ui.horizontal_wrapped(|ui| {
        if ui.button(if mine { "Put it in the game again" } else { "Put it in the game" }).clicked() {
            ask = Some(InGame::Show);
        }
        if now.is_some() && ui.button("Take it out").clicked() {
            ask = Some(InGame::TakeOut);
        }
    });
    if !s.builds.planning.0.is_empty() && (mine || now.is_none() || s.builds.planning.1) {
        ui.label(RichText::new(&s.builds.planning.0).color(if s.builds.planning.1 { BAD } else { look().ink }));
    }
    if now.is_some() && !mine {
        ui.label("The game still has the build you put there before.");
    }
    let out = autobuild_core::planner::left_out(b, s.tracker.data);
    if !out.is_empty() {
        ui.label(dim(format!("The game's planner cannot show gems that hold other skills, so {} will be missing there.", out.join(", "))));
    }
    ask
}
