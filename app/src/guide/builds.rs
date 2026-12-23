//! The Builds page: the build being followed, adding one, and popular ones from the build sites.

use super::*;

impl Guide {
    pub(super) fn builds(&mut self, ui: &mut Ui, s: &mut State) {
        title(ui, "Builds", "");
        let remove = card(ui, |ui| followed(ui, &s.tracker));
        let game = card(ui, |ui| in_game(ui, s));
        match game {
            Some(InGame::Show) => s.show_in_game(),
            Some(InGame::TakeOut) => s.take_out_of_game(),
            None => {}
        }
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
        let (mut check, mut pick) = (false, None);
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
        let list: Vec<&Build> = p.builds.iter().filter(hit).collect();
        if list.is_empty() && !p.builds.is_empty() {
            ui.label("No builds match. Try another class or skill.");
        }
        ui.spacing_mut().item_spacing.y = 6.0;
        let height = theme::entry_height(ui);
        ScrollArea::vertical().id_salt("popular").max_height(380.0).auto_shrink([false, true]).content_margin(egui::Margin { right: 14, ..Default::default() }).show_rows(ui, height, list.len(), |ui, seen| {
            for b in &list[seen] {
                let on = s.tracker.build().id == b.id;
                let url = b.url.as_deref().unwrap_or("");
                let skills = b.gems.iter().skip(1).take(3).map(|g| g.skill.as_str()).collect::<Vec<_>>().join(", ");
                theme::entry(
                    ui,
                    if on { look().now } else { look().panel },
                    &b.name,
                    &format!("{}. {}, {} passives. {skills}", b.author().map_or("Author not named".into(), |a| format!("By {a}")), b.class, b.route.len()),
                    |ui| {
                        if on {
                            ui.label(RichText::new("Following").color(NEXT));
                        } else if ui.button("Follow").clicked() {
                            pick = Some((*b).clone());
                        }
                        ui.hyperlink_to("View", url);
                    },
                );
            }
        });
        if check {
            s.find_builds(true);
        }
        if let Some(b) = pick {
            s.follow_build(b);
        }
    }
}

/// The build that every page follows. Gives back whether to remove it.
fn followed(ui: &mut Ui, t: &Tracker) -> bool {
    let b = t.build();
    let mut remove = false;
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            remove = !b.is_sample() && ui.button("Remove").clicked();
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(head(&b.name, 17.0)).truncate()));
        });
    });
    credit(ui, b);
    ui.label(match &b.guide {
        Some(g) => g.summary.clone(),
        None => format!("{} build, from a shared Path of Building export.", b.title()),
    });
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
        ui.label(format!("This build was made for an older passive tree. {n} no longer in the game, so {are} left out here. Look for a newer version of the build."));
    }
    if let Some(c) = b.starts_at.and_then(|i| t.data.classes.iter().find(|c| c.start == i)) {
        ui.label(format!("This tree begins at the {} start, not at the {} one. Check the guide it came from for what that needs before you follow it.", c.name, b.class));
    }
    remove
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
    ui.label(dim("The game's Build Planner can mark this build on your passive tree, with its gems and gear. It works without the overlay.").size(14.0));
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
