//! The Party page: starting, joining and leaving one, and how the others in it are doing.

use super::*;
use crate::state::{Act, Gateway, Hosted, LOAD, Linked, Linkup, Now, PORT, Reach, hidden, router_says};
use autobuild_core::items::ItemData;
use autobuild_core::loot::{COLOURS, Kind, Want};
use autobuild_core::party::{Key, Member, NAME, Shared, is_name};
use eframe::egui::text::TextWrapping;
use eframe::egui::{Painter, Pos2, Rect, Shape, StrokeKind, UiBuilder};

/// Between the cards, inside their edge, and how high their lines are.
const GAP: f32 = 10.0;
const EDGE: f32 = 12.0;
const TOP: f32 = 46.0;
const BUTTONS: f32 = 36.0;
const LINE: f32 = 26.0;
/// From this width on there are two columns.
const WIDE: f32 = 720.0;
/// How many needs a card has before it is opened.
const FEW: usize = 3;
/// How old something is before the card says so.
const OLD: u64 = 60_000;
/// The name of each colour with its shape.
const MARKS: [&str; 6] = ["Orange circle", "Purple square", "Green triangle", "Red diamond", "Pink ring", "Yellow cross"];

/// Something that is asked once more before it is done.
#[derive(Clone, Copy, PartialEq)]
enum Sure {
    Leave,
    NewCode,
    Remove(Key),
}
/// How friends get to a host.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Home,
    Router,
    Typed,
}
#[derive(Default)]
pub(super) struct Form {
    name: String,
    colour: u8,
    address: String,
    key: String,
    /// The port to host on, and what friends connect to, as they are typed.
    port: Option<String>,
    reach: Option<String>,
    /// What the host looks at, before it is in use.
    way: Option<Way>,
    sure: Option<Sure>,
    /// Whose needs are all shown.
    open: Option<Key>,
    /// No name of anyone in the party shows, for streams and screenshots.
    hide: bool,
    /// The player wants to see the server's address all the same.
    bare: bool,
    /// The last click was on the host's card, so its answer goes there.
    at_host: bool,
}

/// What the last click led to.
fn answer(ui: &mut Ui, p: &Linkup) {
    let (said, bad) = &p.said;
    if !said.is_empty() {
        ui.label(RichText::new(said).color(if *bad { BAD } else { look().dim }));
    }
}
/// Whether friends get in the way that the host chose, as far as the app knows.
fn lets_in(h: &Hosted) -> bool {
    !h.set.router || matches!(h.gateway, Gateway::Open | Gateway::Shaky(_))
}

impl Form {
    pub(super) fn ui(&mut self, ui: &mut Ui, s: &mut State) {
        let mut act = None;
        self.hide = s.tracker.hide_names;
        self.bare &= self.hide;
        match &s.party.now {
            Now::In(l) => {
                title(ui, "Party", "");
                self.party(ui, l, &s.party, &mut act);
                filter(ui, s, &mut act);
            }
            Now::Asking { digits } => {
                title(ui, "Party", "");
                card(ui, |ui| {
                    ui.label(head("Waiting to be let in", 17.0));
                    ui.label("Read these numbers to the person who gave you the code. They let you in when theirs are the same.");
                    ui.label(head(fours(digits), 28.0));
                    ui.label(dim("They need not be there now. Your request waits for up to 7 days, also while this app is closed.").size(14.0));
                    status(ui, &s.party, &mut act);
                    if ui.button("Take the request back").clicked() {
                        act = Some(Act::TakeBack);
                    }
                });
            }
            now => {
                title(ui, "Party", "See how your friends are doing, and mark what they need in your loot filter.");
                status(ui, &s.party, &mut act);
                if s.party.host.is_none() {
                    self.outside(ui, now, s.party.ask_port, &mut act);
                }
            }
        }
        if !matches!(s.party.now, Now::In(_)) {
            answer(ui, &s.party);
        }
        // The code never shows, because people stream. It is only read here, and not as a build.
        let takes = match &s.party.now {
            Now::None | Now::Invited(_) => s.party.host.is_none(),
            Now::In(l) => !l.owner,
            Now::Asking { .. } => false,
        };
        if act.is_none() && takes && !ui.ctx().egui_wants_keyboard_input() {
            act = ui.input(|i| i.events.iter().find_map(|e| if let Event::Paste(t) = e { Some(Act::Code(t.trim().to_owned())) } else { None }));
        }
        if let Some(a) = act {
            self.sure = None;
            self.at_host = matches!(a, Act::Reach(_) | Act::SameRouter(_) | Act::Port(_) | Act::Hosting(_));
            let starts = matches!(a, Act::Start { .. });
            // What was typed is in use now. The next look at it shows what the app made of it.
            let typed = matches!(a, Act::Reach(_) | Act::Port(_) | Act::Host { .. });
            s.party_act(a);
            if starts && !s.party.said.1 {
                self.key.clear();
            }
            if typed && !s.party.said.1 {
                (self.port, self.reach, self.way) = (None, None, None);
            }
        }
    }

    fn outside(&mut self, ui: &mut Ui, now: &Now, ask_port: bool, act: &mut Option<Act>) {
        let named = is_name(self.name.trim());
        card(ui, |ui| {
            ui.label(head("Join a party", 17.0));
            ui.label("The others see the name you choose, your level, zone, next step and what your build needs, until you pause or leave. Only join people you trust.");
            egui::CollapsingHeader::new("What is shared").id_salt("shared").show(ui, |ui| {
                ui.label("The others in the party see the name you choose, your level, zone, next step, what your build needs, and when your app was last open. This goes on until you pause or leave.");
                ui.label("Whoever runs the server cannot read it. They can see your IP address and when the app is open.");
                ui.label("The owner of the party decides who gets in.");
                ui.label("Never shared: chat, the names of your characters or account, your builds, notes, settings and files.");
            });
            ui.horizontal_wrapped(|ui| {
                let label = ui.label("Your name in the party");
                ui.add(TextEdit::singleline(&mut self.name).password(self.hide).char_limit(NAME).desired_width(200.0)).labelled_by(label.id);
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Your colour");
                for c in 0..COLOURS.len() as u8 {
                    if swatch(ui, c, self.colour == c) {
                        self.colour = c;
                    }
                }
            });
            ui.add_space(4.0);
            if let Now::Invited(to) = now {
                if self.hide && !self.bare {
                    ui.label("The address of this party's server is hidden. Your app connects to it when you ask to join.");
                    self.show_address(ui);
                } else {
                    ui.label(format!("This party is on the server {}. Your app connects to it when you ask to join.", to.address));
                }
                if to.near {
                    ui.label(RichText::new("This address is inside your own network. Only go on if the server is there too.").color(BAD));
                }
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(named, egui::Button::new("Ask to join")).clicked() {
                        *act = Some(Act::Join { name: self.name.trim().to_owned(), colour: self.colour });
                    }
                    if ui.button("Cancel").clicked() {
                        *act = Some(Act::TakeBack);
                    }
                    if !named {
                        ui.label(dim("Choose a name first.").size(14.0));
                    }
                });
            } else {
                if ui.button("Paste the party code").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                }
                ui.label(dim("The owner of the party copies it for you. It is never shown here.").size(14.0));
            }
        });
        card(ui, |ui| {
            ui.label(head("Start your own", 17.0));
            ui.label("Your friends connect to this computer while your app is open. Your name and colour are the ones above.");
            let port = self.port.as_deref().map_or(Some(PORT), |p| p.trim().parse().ok());
            theme::note(
                ui,
                format!(
                    "The app then takes connections on port {}. Usually only your home network can reach it until you choose more, and only people you let in get into the party. You can turn it off here at any time.",
                    port.unwrap_or(PORT)
                ),
            );
            ui.label(dim("Every party code holds the address of your home, so send it only to people you trust. If Windows asks whether others may reach the app, allow it.").size(14.0));
            if ask_port {
                self.port(ui, PORT);
            }
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(named && port.is_some(), egui::Button::new("Host on this computer")).clicked()
                    && let Some(port) = port
                {
                    *act = Some(Act::Host { name: self.name.trim().to_owned(), colour: self.colour, port });
                }
                if !named {
                    ui.label(dim("Choose a name first.").size(14.0));
                }
            });
            egui::CollapsingHeader::new("Use a server that is always on").id_salt("start").show(ui, |ui| {
                ui.label("You or a friend can run one on another computer. Whoever runs it gives you its address and the start key.");
                let wide = 420.0_f32.min(ui.available_width() - 10.0);
                let label = ui.label("Server address");
                ui.add(TextEdit::singleline(&mut self.address).password(self.hide && !self.bare).char_limit(400).desired_width(wide)).labelled_by(label.id);
                if self.hide && !self.bare {
                    self.show_address(ui);
                }
                let label = ui.label("Start key");
                ui.add(TextEdit::singleline(&mut self.key).password(true).char_limit(100).desired_width(wide)).labelled_by(label.id);
                let ready = named && !self.address.trim().is_empty() && !self.key.trim().is_empty();
                if ui.add_enabled(ready, egui::Button::new("Start a party")).clicked() {
                    *act = Some(Act::Start { name: self.name.trim().to_owned(), colour: self.colour, address: self.address.trim().to_owned(), key: self.key.trim().to_owned() });
                }
            });
        });
    }

    #[cfg(test)]
    pub(super) fn type_port(&mut self, port: &str) {
        self.port = Some(port.into());
    }

    /// Which port to host on.
    fn port(&mut self, ui: &mut Ui, now: u16) {
        ui.horizontal_wrapped(|ui| {
            let label = ui.label("Port");
            let text = self.port.get_or_insert_with(|| now.to_string());
            ui.add(TextEdit::singleline(text).char_limit(5).desired_width(70.0)).labelled_by(label.id);
        });
    }
    /// What the host of a party decides.
    fn host(&mut self, ui: &mut Ui, h: &Hosted, alone: bool, ready: bool, act: &mut Option<Act>) {
        ui.label(head("You host this party", 17.0));
        let mut on = h.set.on;
        if theme::tick_row(ui, "Host while this app is open", &mut on).changed() {
            *act = Some(Act::Hosting(on));
        }
        let back = match on {
            true if h.set.router && h.set.again.is_some() => "Turn this off or close the app, and nobody can connect. When you host again, your friends reconnect by themselves.",
            true if h.set.router => "Turn this off or close the app, and nobody can connect. After you open the app again, ask your router again. Your friends then reconnect by themselves.",
            true => "Turn this off or close the app, and nobody can connect. Your friends reconnect by themselves when you open the app again.",
            false => "Nobody can connect to this computer now. The party stays.",
        };
        theme::note(ui, back);
        let trouble = h.trouble().filter(|_| on);
        if let Some((text, _)) = trouble {
            ui.label(RichText::new(text).color(BAD));
            if ui.button("Try again").clicked() {
                *act = Some(Act::Hosting(true));
            }
        }
        ui.add_space(4.0);
        if self.hide && !self.bare {
            ui.label("The address that your friends connect to is hidden.");
            self.show_address(ui);
            return;
        }
        let at = h.set.address();
        ui.label(if !on {
            format!("Your friends connect to {at} when you host again.")
        } else if lets_in(h) {
            format!("Your friends connect to {at}.")
        } else {
            format!("Friends from outside your home cannot connect yet. The party code says {at}.")
        });
        let now = if h.set.router {
            Way::Router
        } else if h.set.typed.is_some() {
            Way::Typed
        } else {
            Way::Home
        };
        let mut way = self.way.unwrap_or(now);
        ui.horizontal_wrapped(|ui| {
            for (which, name) in [(Way::Home, "In your home network"), (Way::Router, "Through your router"), (Way::Typed, "At another address")] {
                if ui.radio_value(&mut way, which, name).clicked() {
                    self.way = Some(which);
                    if which == Way::Home && now != Way::Home {
                        *act = Some(Act::Reach(Reach::Home));
                    }
                }
            }
        });
        let port = h.set.port;
        match way {
            Way::Home => theme::note(ui, "This is for friends in the same home. For all others, choose one of the other two before you send the party code."),
            Way::Router => {
                self.router(ui, h, ready, act);
                let mut again = h.set.again.is_some();
                if h.set.router && (again || h.known.is_some() && h.gateway == Gateway::Open) {
                    if theme::tick_row(ui, "Ask my router again each time I host", &mut again).changed() {
                        *act = Some(Act::SameRouter(again));
                    }
                    theme::note(
                        ui,
                        "The app then opens the port to the internet by itself whenever you host, so your friends come back without a click from you. It only asks the router that you had when you turned this on.",
                    );
                }
            }
            Way::Typed => {
                ui.horizontal_wrapped(|ui| {
                    let label = ui.label("Your address");
                    let text = self.reach.get_or_insert_with(|| if now == Way::Typed { h.set.address() } else { String::new() });
                    ui.add(TextEdit::singleline(text).char_limit(260).desired_width(260.0)).labelled_by(label.id);
                    if ui.add_enabled(!text.trim().is_empty(), egui::Button::new("Use it")).clicked() {
                        *act = Some(Act::Reach(Reach::Typed(text.clone())));
                    }
                });
                theme::note(
                    ui,
                    format!(
                        "Either your internet address, if you forward TCP port {port} to this computer in your router's settings. Or the address from a private network such as Tailscale, which your friends need too."
                    ),
                );
            }
        }
        if h.left_open {
            theme::note(ui, "Your router did not say that it closed the port. It closes by itself within an hour, unless you opened it by hand.");
        }
        if h.set.resend && !alone {
            ui.label("Your address has changed. Copy the party code and send it to everyone. They paste it on their Party page.");
        }
        let ports = |ui: &mut Ui| {
            self.port(ui, h.set.port);
            let port = self.port.as_deref().and_then(|p| p.trim().parse().ok());
            if ui.add_enabled(port.is_some_and(|p| p != h.set.port), egui::Button::new("Use this port")).clicked() {
                *act = port.map(Act::Port);
            }
        };
        egui::CollapsingHeader::new("Port").id_salt("port").open(trouble.is_some_and(|(_, port)| port).then_some(true)).show(ui, ports);
    }

    /// Letting friends in through the router. Nothing is asked of it before the click.
    fn router(&mut self, ui: &mut Ui, h: &Hosted, ready: bool, act: &mut Option<Act>) {
        let gateway = if h.set.router { h.gateway } else { Gateway::Shut };
        let bad = |ui: &mut Ui, text: &str| _ = ui.label(RichText::new(text).color(BAD));
        match gateway {
            Gateway::Open => return theme::note(ui, "Your router says that friends can use this address, so the port is open to the internet. It closes when you stop hosting or close the app."),
            Gateway::Asking => {
                ui.label("Asking your router. This can take 20 seconds.");
                return;
            }
            Gateway::Shaky(why) => {
                bad(ui, router_says(why));
                return theme::note(ui, "Friends may still get in for a while. The app tries again every minute.");
            }
            Gateway::Waiting(why) => {
                bad(ui, router_says(why));
                return theme::note(ui, "The app looks for your router again in a minute.");
            }
            Gateway::Failed(why) => {
                bad(ui, router_says(why));
                theme::note(ui, "A private network such as Tailscale works without the router. Choose At another address for it.");
            }
            Gateway::Shut if h.set.router && h.set.again.is_some() => {
                ui.label("The app asks your router again once your party's server runs.");
                return;
            }
            Gateway::Shut if h.set.router => _ = ui.label("Friends get in after you ask your router. That takes a click each time you open the app or host again."),
            Gateway::Shut => {}
        }
        ui.label(
            dim(format!(
                "When you ask it, your router opens TCP port {} to the whole internet and leads it to this computer, until you stop hosting or close the app. Only people you let in get into the party.",
                h.set.port
            ))
            .size(14.0),
        );
        if ui.add_enabled(ready, egui::Button::new("Ask my router")).clicked() {
            *act = Some(Act::Reach(Reach::Router));
        }
    }

    fn show_address(&mut self, ui: &mut Ui) {
        if ui.button("Show the address").on_hover_text("It can be somebody's home.").clicked() {
            self.bare = true;
        }
    }

    fn party(&mut self, ui: &mut Ui, l: &Linked, p: &Linkup, act: &mut Option<Act>) {
        ui.horizontal_wrapped(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(18.0, 32.0), Sense::hover());
            mark(ui.painter(), r.center(), 7.0, l.colour);
            ui.label(if self.hide { "You are in a party.".into() } else { format!("You are {}.", l.party.name()) });
            if l.leaving {
                return;
            }
            if l.owner && ui.button("Copy party code").clicked() {
                *act = Some(Act::Copy);
            }
            if ui.button(if l.paused { "Go on" } else { "Pause" }).on_hover_text("While it is paused, the app does not connect.").clicked() {
                *act = Some(Act::Pause(!l.paused));
            }
            if ui.button("Leave").clicked() {
                self.ask(Sure::Leave);
            }
            if l.owner && ui.button("Make a new code").clicked() {
                self.ask(Sure::NewCode);
            }
        });
        if l.paused && !l.leaving {
            ui.label(dim("Paused. Nobody sees changes from you, and you see none from them."));
            if p.host.as_ref().is_some_and(|h| h.set.on) {
                ui.label(dim("Your friends can still connect to this computer. To stop that, turn off hosting."));
            }
        }
        status(ui, p, act);
        // Close to the buttons, because the list of members can be long.
        let at_host = self.at_host && p.host.is_some() && !l.leaving;
        if !at_host {
            answer(ui, p);
        }
        if l.leaving {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Leave without waiting").clicked() {
                    *act = Some(Act::Forget);
                }
                ui.label(dim("The others then see you in the party until its owner removes you.").size(14.0));
            });
            // Nothing else can be done in this party any more.
            self.sure = None;
            return;
        }
        if let Some(to) = &l.moves {
            card(ui, |ui| {
                if self.hide && !self.bare {
                    ui.label("The party's server is at another address now, says this code. The address is hidden.");
                    self.show_address(ui);
                } else {
                    ui.label(format!("The party's server is at {} now, says this code. Connect there?", to.address));
                }
                if to.near {
                    ui.label(RichText::new("This address is inside your own network. Only go on if the server is there too.").color(BAD));
                }
                ui.horizontal(|ui| {
                    if ui.button("Connect there").clicked() {
                        *act = Some(Act::Move(true));
                    }
                    if ui.button("Cancel").clicked() {
                        *act = Some(Act::Move(false));
                    }
                });
            });
        } else if !l.owner && p.again {
            ui.label("If the server has a new address, ask the owner of the party for the code again and paste it here.");
            if ui.button("Paste the party code").clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
        }
        if let Some(old) = &l.old_server {
            ui.label(old);
        }
        for n in &l.notes {
            ui.label(if self.hide { &n.hidden } else { &n.named });
        }
        if self.sure == Some(Sure::Leave) {
            card(ui, |ui| self.leave(ui, l, p.host.is_some(), act));
        }
        if l.owner && self.sure == Some(Sure::NewCode) {
            card(ui, |ui| {
                ui.label("Make a new code? The old one stops working, and whoever waits with it is turned away. Everyone in the party stays.");
                ui.horizontal(|ui| {
                    if ui.button("Make it").clicked() {
                        *act = Some(Act::NewCode);
                    }
                    if ui.button("Keep the old one").clicked() {
                        self.sure = None;
                    }
                });
            });
        }
        for r in &l.requests {
            theme::panel(look().now).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(head(format!("{} asks to join", if self.hide { "Someone" } else { &r.name }), 15.5));
                ui.label("Ask them for the numbers they see. Let them in only when they are these:");
                ui.label(head(fours(&r.digits), 20.0));
                ui.horizontal(|ui| {
                    if ui.button("Let in").clicked() {
                        *act = Some(Act::LetIn(r.key));
                    }
                    if ui.button("No").clicked() {
                        *act = Some(Act::Refuse(r.key));
                    }
                });
            });
        }
        let members = l.party.members();
        // It is at the top while there is something to do in it.
        let host = |it: &mut Self, ui: &mut Ui, act: &mut Option<Act>, top: bool| {
            if let Some(h) = &p.host
                && top == (members.is_empty() || h.set.resend || !h.set.on || h.trouble().is_some() || (h.set.router && h.gateway != Gateway::Open))
            {
                card(ui, |ui| {
                    it.host(ui, h, members.is_empty(), p.can_ask_router(), act);
                    if at_host {
                        answer(ui, p);
                    }
                });
            }
        };
        host(self, ui, act, true);
        if members.is_empty() {
            ui.label(match &p.host {
                Some(h) if !h.set.on || h.trouble().is_some() || !lets_in(h) => "Nobody else is here yet. Send the party code once your friends can connect.",
                _ if l.owner => "Nobody else is here yet. Copy the party code and send it to your friends.",
                _ => "Nobody else is here yet.",
            });
        }
        self.members(ui, members, l.owner, act);
        host(self, ui, act, false);
    }

    /// The name of the member at this place in the list, or only the place while names are hidden.
    fn called(&self, i: usize, who: &Shared) -> String {
        if self.hide { hidden(i) } else { who.name.clone() }
    }
    /// Asks once more, or takes the question away again.
    fn ask(&mut self, sure: Sure) {
        self.sure = if self.sure == Some(sure) { None } else { Some(sure) };
    }

    fn leave(&mut self, ui: &mut Ui, l: &Linked, hosts: bool, act: &mut Option<Act>) {
        if !l.owner {
            ui.label("Leave the party? You need a new code to come back.");
            ui.horizontal(|ui| {
                if ui.button("Leave the party").clicked() {
                    *act = Some(Act::Leave);
                }
                if ui.button("Stay").clicked() {
                    self.sure = None;
                }
            });
            return;
        }
        ui.label(if hosts { "The party runs on this computer, so it ends for everyone when you leave." } else { "The party is yours. Hand it over before you leave, or end it for everyone." });
        ui.horizontal_wrapped(|ui| {
            for (i, m) in l.party.members().iter().enumerate().filter(|_| !hosts) {
                if let Some(who) = &m.said
                    && ui.button(format!("Hand it to {}", self.called(i, who))).clicked()
                {
                    *act = Some(Act::HandOver(m.key));
                }
            }
            if ui.button("End the party").clicked() {
                *act = Some(Act::End);
            }
            if ui.button("Stay").clicked() {
                self.sure = None;
            }
        });
    }

    fn members(&mut self, ui: &mut Ui, all: &[Member], owner: bool, act: &mut Option<Act>) {
        let now = time::now() as u64 * 1000;
        // The ages go on while nothing else changes.
        ui.ctx().request_repaint_after(Duration::from_secs(30));
        let columns = if ui.available_width() < WIDE { 1 } else { 2 };
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = vec2(GAP, GAP);
            let full = ui.available_width();
            let width = (full - GAP * (columns - 1) as f32) / columns as f32;
            let mut rest = all;
            while let [first, after @ ..] = rest {
                // An open one has the whole width to itself.
                let open = |m: &Member| self.open == Some(m.key);
                let n = if columns == 2 && !open(first) && after.first().is_some_and(|m| !open(m)) { 2 } else { 1 };
                let (line, left) = rest.split_at(n);
                let before = all.len() - rest.len();
                rest = left;
                let width = if open(first) { full } else { width };
                let high = line.iter().map(|m| height(m, open(m), width)).fold(0.0, f32::max);
                let (at, _) = ui.allocate_exact_size(vec2(full, high), Sense::hover());
                for (i, m) in line.iter().enumerate() {
                    let at = Rect::from_min_size(at.min + vec2(i as f32 * (width + GAP), 0.0), vec2(width, high));
                    if ui.is_rect_visible(at) {
                        self.member(&mut ui.new_child(UiBuilder::new().max_rect(at.shrink(EDGE)).id_salt(m.key)), at, (before + i, m), now, owner, act);
                    }
                }
            }
        });
    }

    /// A member with their next step and what they need, on a card of their own.
    fn member(&mut self, ui: &mut Ui, at: Rect, (place, m): (usize, &Member), now: u64, owner: bool, act: &mut Option<Act>) {
        ui.painter().rect(at.shrink(0.5), 11.0, look().panel, Stroke::new(1.0, look().edge), StrokeKind::Middle);
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        // While their app is connected, what they said last still holds.
        let (area, old) = (ui.max_rect(), Some(m.age(now)).filter(|a| *a >= OLD && !m.is_online(now)));
        let quiet = m.muted || old.is_some() || m.said.is_none();
        let ink = if quiet { look().dim } else { look().ink };
        let mut top = Rect::from_min_size(area.min, vec2(area.width(), TOP - 4.0));
        let below = narrow(at.width());
        let buttons = if below { Rect::from_min_size(area.min + vec2(0.0, TOP), vec2(area.width(), BUTTONS - 6.0)) } else { top };
        let r = ui.scope_builder(UiBuilder::new().max_rect(buttons).layout(Layout::right_to_left(Align::Center)), |ui| self.buttons(ui, m, owner, act)).response.rect;
        if !below {
            top.max.x = r.left() - 10.0;
        }

        let picture = pos2(top.left() + 21.0, top.top() + 21.0);
        pictures::of(ui.ctx()).draw(ui.painter(), Pic::Symbol("characters"), picture, 42.0, quiet);
        if let Some(who) = &m.said {
            mark(ui.painter(), picture + vec2(17.0, 17.0), 7.5, who.colour);
        }
        let text = |ui: &Ui, at: Pos2, text: &str, font: FontId, colour: Color32, width: f32| {
            let mut job = LayoutJob::simple_singleline(text.to_owned(), font, colour);
            job.wrap = TextWrapping::truncate_at_width(width);
            let g = ui.painter().layout_job(job);
            let space = Rect::from_min_size(at, vec2(width, g.size().y));
            let r = ui.interact(space, ui.scope_id().with((at.x as i32, at.y as i32)), Sense::hover());
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
            if g.elided {
                r.on_hover_text(text);
            }
            ui.painter().galley(at, g, colour);
        };
        let (x, wide) = (top.left() + 52.0, top.right() - top.left() - 52.0);
        let (name, line) = match &m.said {
            None => ("No word yet".into(), "Their app has not been open yet.".into()),
            Some(who) => (self.called(place, who), about(who, m.muted, old)),
        };
        text(ui, pos2(x, top.top() + 1.0), &name, FontId::new(15.5, theme::bold()), ink, wide);
        text(ui, pos2(x, top.top() + 23.0), &line, FontId::proportional(14.0), look().dim, wide);
        let Some(who) = m.said.as_ref().filter(|_| !m.muted) else { return };

        let mut y = area.top() + TOP + if below { BUTTONS } else { 0.0 } + 4.0;
        let next = who.next.as_ref().and_then(|n| n.says()).map_or("No next step known".into(), |n| format!("Next: {n}"));
        text(ui, pos2(area.left(), y), &next, FontId::proportional(15.0), ink, area.width());
        y += LINE;
        if who.needs.is_empty() {
            text(ui, pos2(area.left(), y), "Needs nothing now", FontId::proportional(14.0), look().dim, area.width());
            return;
        }
        let open = self.open == Some(m.key);
        let (lines, columns) = lines(who.needs.len(), open, at.width());
        let wide = (area.width() - GAP * (columns - 1) as f32) / columns as f32;
        for (i, w) in who.needs.iter().take(lines * columns).enumerate() {
            let at = pos2(area.left() + (i / lines) as f32 * (wide + GAP), y + (i % lines) as f32 * LINE);
            pictures::of(ui.ctx()).draw(ui.painter(), need(w), at + vec2(11.0, 10.0), 22.0, quiet);
            text(ui, at + vec2(30.0, 0.0), &w.text, FontId::proportional(14.5), ink, wide - 30.0);
        }
        y += lines as f32 * LINE;
        if who.needs.len() > FEW {
            let at = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), LINE + 2.0));
            ui.scope_builder(UiBuilder::new().max_rect(at).layout(Layout::left_to_right(Align::Center)), |ui| {
                small(ui);
                if ui.button(if open { "Show less".into() } else { format!("Show all {}", who.needs.len()) }).clicked() {
                    self.open = (!open).then_some(m.key);
                }
            });
            y += LINE + 8.0;
        }
        if who.unknown > 0 {
            text(ui, pos2(area.left(), y), &unknown(who.unknown), FontId::proportional(13.5), look().dim, area.width());
        }
    }

    /// From the right. Removing asks once more in the same place.
    fn buttons(&mut self, ui: &mut Ui, m: &Member, owner: bool, act: &mut Option<Act>) {
        small(ui);
        if owner && self.sure == Some(Sure::Remove(m.key)) {
            if ui.button("Keep").clicked() {
                self.sure = None;
            }
            if ui.button("Remove for good").clicked() {
                *act = Some(Act::Remove(m.key));
            }
            return;
        }
        if owner && ui.button("Remove").clicked() {
            self.sure = Some(Sure::Remove(m.key));
        }
        if m.said.is_some() && ui.button(if m.muted { "Unmute" } else { "Mute" }).on_hover_text("Only for you: nothing from them shows here or goes into your loot filter.").clicked() {
            *act = Some(Act::Mute(m.key, !m.muted));
        }
    }
}

/// How the connection is, when there is something to say.
fn status(ui: &mut Ui, p: &Linkup, act: &mut Option<Act>) {
    let (text, bad, again) = p.how();
    if text.is_empty() {
        return;
    }
    ui.label(RichText::new(text).color(if bad { BAD } else { look().dim }));
    if again && ui.button("Try now").clicked() {
        *act = Some(Act::Again);
    }
}
fn small(ui: &mut Ui) {
    ui.spacing_mut().button_padding = vec2(9.0, 3.0);
    ui.spacing_mut().interact_size.y = 26.0;
    ui.style_mut().text_styles.insert(egui::TextStyle::Button, FontId::proportional(13.5));
}
/// Whether the buttons of a card go under its name.
fn narrow(width: f32) -> bool {
    width < 370.0
}
/// How many lines and columns the needs take. An open card on a wide window has two columns.
fn lines(needs: usize, open: bool, width: f32) -> (usize, usize) {
    match (open, width >= WIDE) {
        (false, _) => (needs.clamp(1, FEW), 1),
        (true, false) => (needs.max(1), 1),
        (true, true) => (needs.div_ceil(2).max(1), 2),
    }
}
/// How high a member's card has to be.
fn height(m: &Member, open: bool, width: f32) -> f32 {
    let top = 2.0 * EDGE + TOP - 4.0 + if narrow(width) { BUTTONS } else { 0.0 };
    let Some(who) = m.said.as_ref().filter(|_| !m.muted) else { return top };
    let lines = lines(who.needs.len(), open, width).0;
    let more = if who.needs.len() > FEW { LINE + 8.0 } else { 0.0 };
    top + 8.0 + (lines + 1) as f32 * LINE - 6.0 + more + if who.unknown > 0 { LINE - 4.0 } else { 0.0 }
}
/// Such as "Level 42, Keth", with the age in front, so that it is never what is cut off.
fn about(who: &Shared, muted: bool, age: Option<u64>) -> String {
    if muted {
        return "Muted".into();
    }
    let mut out = age.map_or(String::new(), |a| format!("{}: ", ago(a)));
    out += &who.level.map_or("no character yet".into(), |l| format!("level {l}"));
    if let Some(p) = who.place() {
        out += &format!(", {p}");
    }
    out[..1].to_uppercase() + &out[1..]
}
fn ago(age: u64) -> String {
    let (n, one) = match age / 60_000 {
        m @ ..60 => return format!("{m} min ago"),
        m @ ..1440 => (m / 60, "hour"),
        m => (m / 1440, "day"),
    };
    format!("{n} {one}{} ago", if n == 1 { "" } else { "s" })
}
fn unknown(n: usize) -> String {
    format!("{n} more {} not known to this version of the app", if n == 1 { "thing is" } else { "things are" })
}
/// Twelve digits in groups that are easy to read out.
fn fours(digits: &str) -> String {
    digits.as_bytes().chunks(4).map(|c| String::from_utf8_lossy(c)).collect::<Vec<_>>().join("  ")
}
fn need(w: &Want) -> Pic<'static> {
    let kind = || w.names().first().and_then(|n| ItemData::get().base(n)).and_then(|b| pictures::item_symbol(&b.kind));
    match w.kind {
        Kind::Gem => Pic::Symbol("gems"),
        Kind::Rune => Pic::Item("item-charm", false),
        Kind::Base | Kind::Unique => kind().map_or(Pic::Symbol("gear"), |k| Pic::Item(k, w.kind == Kind::Unique)),
    }
}

/// The colour of a member, with a shape of its own so that it can be told without the colour.
pub(super) fn mark(p: &Painter, c: Pos2, r: f32, colour: u8) {
    let i = usize::from(colour) % COLOURS.len();
    let [red, green, blue] = COLOURS[i].rgb;
    let ink = Color32::from_rgb(red, green, blue);
    // A dark edge keeps it apart from the picture under it.
    p.circle_filled(c, r + 2.5, look().bg);
    let shape = |points: &[(f32, f32)]| Shape::convex_polygon(points.iter().map(|(x, y)| c + vec2(*x, *y) * r).collect(), ink, Stroke::NONE);
    match i {
        0 => _ = p.circle_filled(c, r, ink),
        1 => _ = p.rect_filled(Rect::from_center_size(c, Vec2::splat(r * 1.7)), 1.0, ink),
        2 => _ = p.add(shape(&[(0.0, -1.0), (1.0, 0.8), (-1.0, 0.8)])),
        3 => _ = p.add(shape(&[(0.0, -1.1), (1.1, 0.0), (0.0, 1.1), (-1.1, 0.0)])),
        4 => _ = p.circle_stroke(c, r * 0.72, Stroke::new(r * 0.5, ink)),
        _ => {
            for size in [vec2(2.0, 0.7), vec2(0.7, 2.0)] {
                p.rect_filled(Rect::from_center_size(c, size * r), 0.0, ink);
            }
        }
    }
}
/// One colour to choose. Gives back whether it was.
fn swatch(ui: &mut Ui, colour: u8, on: bool) -> bool {
    let (r, b) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    b.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, MARKS[usize::from(colour)]));
    let edge = if on || b.has_focus() { look().ink } else { look().edge };
    ui.painter().rect(r.shrink(1.0), 8.0, if on || b.hovered() { look().raised } else { look().panel }, Stroke::new(if on { 2.0 } else { 1.0 }, edge), StrokeKind::Inside);
    mark(ui.painter(), r.center(), 7.5, colour);
    b.on_hover_text(MARKS[usize::from(colour)]).clicked()
}

fn filter(ui: &mut Ui, s: &State, act: &mut Option<Act>) {
    card(ui, |ui| {
        let mut on = !s.settings.no_party_marks;
        if theme::tick_row(ui, "Mark what they need in my loot filter", &mut on).changed() {
            *act = Some(Act::Mark(on));
        }
        ui.label(dim("Each one has their colour there, after your own items. Nothing is hidden.").size(14.0));
        let (said, bad) = &s.loot.said;
        if s.party_marks_changed() {
            let by_itself = !s.settings.loot.wants.is_empty() && !s.settings.loot.by_hand;
            ui.label(if by_itself { "What the filter marks for the party has changed. The app updates it by itself in about a minute." } else { "What the filter marks for the party has changed since you saved it." });
            if ui.button("Save the filter").clicked() {
                *act = Some(Act::Filter);
            }
        } else if said.is_empty() && on {
            ui.label(dim(format!("After saving, type {} in the game's chat.", LOAD)).size(14.0));
        }
        if !said.is_empty() {
            ui.label(RichText::new(said).color(if *bad { BAD } else { look().dim }));
        }
    });
}
