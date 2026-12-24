//! The Passive tree page: the map, and the route as a list next to it.

use super::*;

impl Guide {
    pub(super) fn tree(&mut self, ui: &mut Ui, s: &mut State, todo: &mut Vec<Do>) {
        let mut level = s.tracker.level();
        ui.horizontal_wrapped(|ui| {
            if ui.button("Next node").clicked()
                && let Some(id) = s.tracker.next_path.first()
            {
                self.map.go_to(&s.tracker, *id);
            }
            if ui.button("My progress").clicked() {
                s.recentre = true;
            }
            if ui.button("Whole route").clicked() {
                self.map.frame_route(&s.tracker, ui.ctx().content_rect().size() - vec2(500.0, 250.0));
            }
            ui.add(TextEdit::singleline(&mut self.map.search).hint_text("Find a node or effect").desired_width(180.0));
            ui.spacing_mut().slider_width = (ui.max_rect().width() - 100.0).clamp(60.0, 180.0);
            // A slider does not go to the next line by itself.
            if ui.available_size_before_wrap().x < ui.spacing().slider_width + 100.0 {
                ui.end_row();
            }
            if ui.add(Slider::new(&mut level, 1..=100).prefix("Level ")).changed() {
                s.tracker.browse = Some(level);
                s.tracker.refresh();
            }
            if s.tracker.browse.is_some() && s.tracker.me.is_some() && ui.button("Follow my character").clicked() {
                s.tracker.browse = None;
                s.tracker.refresh();
                s.recentre = true;
            }
        });
        let wide = ui.available_width() > 760.0;
        if !wide {
            // Most of the page stays for the map.
            let most = ui.available_height() * 0.45;
            ScrollArea::vertical().id_salt("changes").max_height(most).show(ui, |ui| own_copy::panel(ui, s, self.map.picked, todo));
        }
        let side = if wide { 250.0 } else { 0.0 };
        let size = ui.available_size() - vec2(if side > 0.0 { side + 12.0 } else { 0.0 }, 0.0);
        ui.horizontal_top(|ui| {
            self.map.looks.ask(ui, s);
            self.map.ui(ui, &s.tracker, &mut s.recentre, size);
            if side > 0.0 {
                ScrollArea::vertical().id_salt("route").auto_shrink(false).content_margin(egui::Margin { right: 10, ..Default::default() }).show(ui, |ui| {
                    ui.vertical(|ui| {
                        own_copy::panel(ui, s, self.map.picked, todo);
                        route(ui, &s.tracker, todo);
                    })
                });
            }
        });
    }
}

/// The route as a list, for the side of the map.
fn route(ui: &mut Ui, t: &Tracker, todo: &mut Vec<Do>) {
    let b = t.build();
    let count = |s: Set| b.route.iter().filter(|(i, r)| r.0 == s && t.got(**i)).count();
    if let Some(p) = b.guide.as_ref().and_then(|g| g.phases.iter().rfind(|p| p.level <= t.level())) {
        ui.label(head(format!("At level {}", t.level()), 18.0));
        ui.label(&p.text);
        ui.add_space(8.0);
    }
    for (s, about) in [(Set::Shared, "Always active"), (Set::One, "Active with your first weapon set"), (Set::Two, "Active with your second weapon set")] {
        let mut list: Vec<_> = b.route.iter().filter(|(_, r)| r.0 == s).filter_map(|(i, r)| Some((r.1, t.data.node(*i)?))).filter(|(_, n)| n.kind != NodeKind::Small).collect();
        if list.is_empty() {
            continue;
        }
        list.sort_by_key(|x| x.0);
        ui.label(head(theme::set_name(s), 18.0).color(theme::set_colour(s)));
        let shape = match s {
            _ if !theme::clear() => "",
            Set::Shared => " Circles on the map.",
            Set::One => " Squares on the map.",
            Set::Two => " Triangles on the map.",
        };
        ui.label(dim(format!("{about}. {} points spent.{shape}", count(s))).small());
        for (l, n) in list {
            let got = t.got(n.id);
            const PICTURE: f32 = 26.0;
            let mut job = LayoutJob::default();
            job.append(&format!("{l:>3}"), 0.0, egui::TextFormat::simple(FontId::new(15.0, theme::bold()), theme::set_colour(s)));
            let ink = if got {
                theme::set_colour(s)
            } else if t.next_ids.contains(&n.id) {
                NEXT
            } else {
                look().ink
            };
            // Room for the picture, which is drawn over it.
            job.append(&n.name, PICTURE + 14.0, egui::TextFormat::simple(FontId::proportional(15.0), ink));
            let number = ui.painter().layout_no_wrap(format!("{l:>3}"), FontId::new(15.0, theme::bold()), ink).size().x;
            let r = ui.add(egui::Button::new(job).frame(false).truncate());
            let at = r.rect.left_center() + vec2(number + 7.0 + PICTURE / 2.0, 0.0);
            pictures::of(ui.ctx()).draw(ui.painter(), Pic::node(n), at, PICTURE, false);
            if r.clicked() {
                todo.push(Do::Show(n.id));
            }
            r.on_hover_ui(|ui| map::node_tip(ui, t, n));
        }
        ui.add_space(8.0);
    }
}
