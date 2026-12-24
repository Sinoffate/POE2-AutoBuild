//! Writes the player's own copy of a build as a Path of Building code, to send to a friend or to open there.
//!
//! Where the author's export is at hand, only what the player changed is written into it, and all the rest stays as it was to
//! the last letter: other trees, gem levels, quality, settings. Without it, the code has what the app knows about the build.

use crate::build::{Build, GemRow, Set};
use crate::data::{GameData, GemKind};
use crate::gear::slot_name;
use crate::own_copy::{Change, OwnCopy, What, base_worn};
use crate::pob::{self, Item, all, at, find, ids};
use roxmltree::Node;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::ops::Range;

pub struct Shared {
    pub code: String,
    /// It was written into the author's own export, so nothing of that is missing.
    pub whole: bool,
}

/// The copy as a code. `export` is the XML of what the author shared, if the app still has it.
pub fn share(copy: &Build, own: &OwnCopy, export: Option<&str>, data: &GameData) -> Shared {
    let sample = own.original().is_none().then(Build::sample);
    let from = own.original().or(sample.as_ref()).unwrap_or(copy);
    let about = about(from, &own.changes, data);
    let whole = export.and_then(|xml| patched(xml, from, copy, &about, data)).filter(|xml| is_like(xml, copy, data));
    Shared { whole: whole.is_some(), code: pob::encode(&whole.unwrap_or_else(|| plain(copy, &about, data))) }
}

/// Who made the build and what the player changed, for the notes.
fn about(from: &Build, changes: &[Change], data: &GameData) -> String {
    let mut out = format!("This is a changed copy of \"{}\"", from.name);
    if let Some(author) = from.author() {
        out += &format!(" by {author}");
    }
    let links = [&from.url, &from.credit.as_ref().and_then(|c| c.guide.clone())];
    links.into_iter().flatten().for_each(|l| out += &format!("\n{l}"));
    for (author, link) in from.guide.iter().flat_map(|g| &g.sources) {
        out += &format!("\nFollows a guide by {author}: {link}");
    }
    out += "\n\nChanged with POE2 AutoBuild:";
    let names = |ids: &[u32]| ids.iter().filter_map(|i| Some(data.node(*i)?.name.as_str())).collect::<Vec<_>>().join(", ");
    for c in changes {
        out += "\n- ";
        out += &match &c.what {
            What::Skip { node, .. } => format!("Without {}", names(&[&[*node], &c.also[..]].concat())),
            What::Gem { skill, support: None, new } => format!("{new} instead of {skill}"),
            What::Gem { skill, support: Some(old), new } => format!("{new} instead of {old}, with {skill}"),
            What::Item { slot, name, base } => format!("{}: {}", slot_name(slot), if name.is_empty() { base } else { name }),
        };
        if !c.instead.is_empty() {
            out += &format!(". Taken instead: {}", names(&c.instead));
        }
        if let Some(off) = &c.without {
            out += &format!(", without {off}");
        }
    }
    out
}

/// Text for XML. Path of Building reads these five marks and no others.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '<' => out += "&lt;",
            '>' => out += "&gt;",
            '&' => out += "&amp;",
            '"' => out += "&quot;",
            '\'' => out += "&apos;",
            // XML allows no others.
            c if c.is_control() && !matches!(c, '\n' | '\t') => {}
            '\u{fffe}' | '\u{ffff}' => {}
            c => out.push(c),
        }
    }
    out
}
fn list<'a>(ids: impl IntoIterator<Item = &'a u32>) -> String {
    ids.into_iter().map(u32::to_string).collect::<Vec<_>>().join(",")
}

/// Parts of a text to replace.
struct Edits<'a> {
    text: &'a str,
    all: Vec<(Range<usize>, String)>,
}
impl Edits<'_> {
    fn put(&mut self, at: Range<usize>, new: impl Into<String>) {
        self.all.push((at, new.into()));
    }
    fn attribute(&mut self, n: Node, key: &str, value: &str) {
        match n.attribute_node(key) {
            Some(a) => self.put(a.range_value(), escape(value)),
            None => {
                let end = n.range().start + 1 + n.tag_name().name().len();
                self.put(end..end, format!(" {key}=\"{}\"", escape(value)));
            }
        }
    }
    /// Adds an element as the last one in another.
    fn child(&mut self, n: Node, new: &str) {
        let r = n.range();
        if self.text[r.clone()].ends_with("/>") {
            self.put(r.end - 2..r.end, format!(">{new}</{}>", n.tag_name().name()));
        } else if let Some(end) = self.text[r.clone()].rfind("</") {
            self.put(r.start + end..r.start + end, new);
        }
    }
    /// None when two of them are at the same place, as in an odd file with a slot twice in one set.
    fn done(mut self) -> Option<String> {
        self.all.sort_by_key(|e| (e.0.start, e.0.end));
        let (mut out, mut from) = (String::with_capacity(self.text.len()), 0);
        for (at, new) in self.all {
            out += self.text.get(from..at.start)?;
            out += &new;
            from = at.end;
        }
        Some(out + self.text.get(from..)?)
    }
}

/// The author's export with the changes in it.
fn patched(xml: &str, from: &Build, copy: &Build, about: &str, data: &GameData) -> Option<String> {
    let doc = pob::open(xml).ok()?;
    let root = doc.root_element();
    let mut e = Edits { text: xml, all: vec![] };
    tree(&mut e, root, from, copy);
    gems(&mut e, root, from, copy, data);
    items(&mut e, root, from, copy);
    // Worked out for the build as it was. Path of Building does that again when it opens the code.
    let old = find(root, "Build")?.children().filter(|n| ["PlayerStat", "MinionStat", "FullDPSSkill", "Buffs"].contains(&n.tag_name().name()));
    // Which character it came from, and who was in the party.
    let own = root.children().filter(|n| ["Import", "Party"].contains(&n.tag_name().name()));
    old.chain(own).for_each(|n| e.put(n.range(), ""));
    match root.children().find(|n| n.has_tag_name("Notes")) {
        Some(n) => {
            let theirs: String = n.descendants().filter(|t| t.is_text()).filter_map(|t| t.text()).collect();
            e.put(n.range(), notes(about, &theirs));
        }
        None => e.child(root, &notes(about, "")),
    }
    e.done()
}
fn notes(about: &str, theirs: &str) -> String {
    let theirs = theirs.trim();
    let all = if theirs.is_empty() { about.to_owned() } else { format!("{about}\n\nNotes from its author:\n{theirs}") };
    format!("<Notes>\n{}\n</Notes>", escape(&all))
}

fn tree(e: &mut Edits, root: Node, from: &Build, copy: &Build) {
    let gone: BTreeSet<u32> = from.route.keys().filter(|i| !copy.route.contains_key(i)).copied().collect();
    let new: Vec<(u32, Set)> = copy.route.iter().filter(|(i, _)| !from.route.contains_key(i)).map(|(i, r)| (*i, r.0)).collect();
    let Some(tree) = find(root, "Tree").filter(|_| !gone.is_empty() || !new.is_empty()) else { return };
    let active = at(tree, "activeSpec").parse().unwrap_or(1_usize).max(1) - 1;
    // The app follows another tree than the open one when that is nearly empty.
    let pick = copy.check.as_ref().map_or(active, |c| c.tree);
    let Some(spec) = all(tree, "Spec").nth(pick) else { return };
    if pick != active {
        e.attribute(tree, "activeSpec", &(pick + 1).to_string());
    }
    let mut change = |n: Node, set: Option<Set>, mine: bool| {
        let mut now = ids(at(n, "nodes"));
        now.retain(|i| !gone.contains(i));
        now.extend(new.iter().filter(|(_, s)| mine && set.is_none_or(|set| set == *s)).map(|n| n.0));
        e.attribute(n, "nodes", &list(&now));
    };
    change(spec, None, true);
    let mut missing = vec![];
    for (tag, set) in [("WeaponSet1", Some(Set::One)), ("WeaponSet2", Some(Set::Two)), ("WeaponSet3", None)] {
        match spec.children().find(|c| c.tag_name().name() == tag) {
            Some(n) => change(n, set, set.is_some()),
            None => missing.extend(set.map(|s| (tag, new.iter().filter(|n| n.1 == s).map(|n| n.0).collect::<Vec<_>>()))),
        }
    }
    for (tag, ids) in missing.into_iter().filter(|m| !m.1.is_empty()) {
        e.child(spec, &format!("<{tag} nodes=\"{}\"/>", list(&ids)));
    }
    // The same tree once more, as a link, which still has the passives that are left out now.
    spec.children().filter(|c| c.has_tag_name("URL")).for_each(|n| e.put(n.range(), ""));
    for n in all(spec, "AttributeOverride") {
        for key in ["strNodes", "dexNodes", "intNodes"] {
            let mut now = ids(at(n, key));
            now.retain(|i| !gone.contains(i));
            e.attribute(n, key, &list(&now));
        }
    }
}

/// The same place in two lists of sets. A build with a single set has it apart.
fn pairs<'a, T>(from: (&'a [Vec<T>], &'a Vec<T>), copy: (&'a [Vec<T>], &'a Vec<T>)) -> Vec<(&'a Vec<T>, &'a Vec<T>)> {
    if from.0.is_empty() { vec![(from.1, copy.1)] } else { from.0.iter().zip(copy.0).collect() }
}

fn gems(e: &mut Edits, root: Node, from: &Build, copy: &Build, data: &GameData) {
    let Some(skills) = find(root, "Skills") else { return };
    let mut sets: Vec<Node> = all(skills, "SkillSet").collect();
    if from.gem_sets.is_empty() {
        let open = sets.iter().find(|s| at(**s, "id") == at(skills, "activeSkillSet")).or(sets.first());
        sets = vec![open.copied().unwrap_or(skills)];
    }
    let on = |n: &Node| at(*n, "enabled") != "false";
    let is_support = |n: &Node| data.gem(at(*n, "nameSpec")).is_some_and(|g| g.kind == GemKind::Support);
    for (set, (old, new)) in sets.into_iter().zip(pairs((&from.gem_sets, &from.gems), (&copy.gem_sets, &copy.gems))) {
        for (old, new) in old.iter().zip(new).filter(|(o, n)| o != n) {
            for group in all(set, "Skill").filter(on) {
                let gems: Vec<Node> = all(group, "Gem").filter(on).collect();
                let supports = || old.supports.iter().zip(&new.supports).filter(|(o, n)| o != n);
                let first = gems.iter().find(|g| !is_support(g)).is_some_and(|g| at(*g, "nameSpec") == old.skill);
                let given = old.skill != new.skill && gems.first().is_some_and(|g| at(*g, "nameSpec") == old.skill);
                for g in &gems {
                    let name = at(*g, "nameSpec");
                    if name == old.skill && old.skill != new.skill {
                        e.put(g.range(), other_gem(*g, &new.skill, data));
                    } else if let Some((_, new)) = supports().find(|(o, _)| first && *o == name) {
                        e.put(g.range(), other_gem(*g, new, data));
                    }
                }
                // The first gem of such a group comes from an item or a passive, and Path of Building would put it back.
                for a in group.attributes().filter(|a| given && ["source", "slot"].contains(&a.name())) {
                    e.put(a.range(), "");
                }
            }
        }
    }
}
/// Another gem with the same level and quality. The rest is about the one that was there.
fn other_gem(old: Node, name: &str, data: &GameData) -> String {
    const SAME: [&str; 8] = ["level", "quality", "enabled", "count", "enableGlobal1", "enableGlobal2", "corrupted", "corruptLevel"];
    let same: String = old.attributes().filter(|a| SAME.contains(&a.name())).map(|a| format!(" {}=\"{}\"", a.name(), escape(a.value()))).collect();
    format!("<Gem {}{same}/>", which(name, data))
}

/// Path of Building knows the skills that items and passives give only by the game's own id, and can take the name for another one.
fn which(gem: &str, data: &GameData) -> String {
    let id = data.gem(gem).and_then(|g| g.item.as_deref()).map(|i| format!(" gemId=\"{}\"", escape(i)));
    format!("nameSpec=\"{}\"{}", escape(gem), id.unwrap_or_default())
}

fn items(e: &mut Edits, root: Node, from: &Build, copy: &Build) {
    let Some(items) = find(root, "Items") else { return };
    let mut sets: Vec<Node> = all(items, "ItemSet").collect();
    if from.item_sets.is_empty() {
        let open = sets.iter().find(|s| at(**s, "id") == at(items, "activeItemSet")).or(sets.first());
        sets = open.copied().into_iter().collect();
    }
    let mut last = all(items, "Item").filter_map(|i| at(i, "id").parse::<u32>().ok()).max().unwrap_or(0);
    let mut added: Vec<(u32, String)> = vec![];
    for (set, (old, new)) in sets.iter().zip(pairs((&from.item_sets, &from.items), (&copy.item_sets, &copy.items))) {
        for old in old {
            let now = new.iter().find(|i| i.slot == old.slot);
            let Some(slot) = all(*set, "Slot").find(|s| at(*s, "name") == old.slot).filter(|_| now != Some(old)) else { continue };
            let id = now.map_or(0, |i| {
                let text = text(i);
                added.iter().find(|a| a.1 == text).map(|a| a.0).unwrap_or_else(|| {
                    last += 1;
                    added.push((last, text));
                    last
                })
            });
            e.attribute(slot, "itemId", &id.to_string());
            if slot.has_attribute("itemPbURL") {
                e.attribute(slot, "itemPbURL", "");
            }
        }
    }
    let Some(start) = sets.first().map(|s| s.range().start) else { return };
    added.iter().for_each(|(id, text)| e.put(start..start, item(*id, text)));
}
fn item(id: u32, text: &str) -> String {
    format!("<Item id=\"{id}\">\n{}\n</Item>\n", escape(text))
}
/// An item as Path of Building writes it.
fn text(i: &Item) -> String {
    let line = |s: &str| s.replace(char::is_control, " ").trim().to_owned();
    let (name, base, more) = (line(&i.name), line(&i.base), i.mods.len() > i.implicits);
    let head = match (i.unique, base.is_empty()) {
        (true, _) => format!("UNIQUE\n{name}\n{base}"),
        (_, true) => format!("{}\n{name}", if more { "MAGIC" } else { "NORMAL" }),
        _ if more || name != base => format!("RARE\n{name}\n{base}"),
        _ => format!("NORMAL\n{base}"),
    };
    let mods: String = i.mods.iter().map(|m| format!("\n{}", line(m))).collect();
    format!("Rarity: {head}\nImplicits: {}{mods}", i.implicits)
}

/// Whether a build that is read back is the copy.
fn is_like(xml: &str, copy: &Build, data: &GameData) -> bool {
    let Ok(b) = pob::read_export(xml).and_then(|e| Build::from_export(e, data)) else { return false };
    let tree = |b: &Build| b.route.iter().map(|(i, r)| (*i, r.0)).collect::<BTreeMap<_, _>>();
    // Not the gems and items in use, because those go by the level. The order in a set goes by the main skill, which can
    // differ after a swap.
    let gems = |b: &Build| {
        let of = |rows: &[GemRow]| rows.iter().map(|r| (r.skill.clone(), r.supports.clone())).collect::<BTreeSet<_>>();
        one_or_more(if copy.gem_sets.is_empty() { &[] } else { &b.gem_sets }, &b.gems).map(|g| of(g)).collect::<Vec<_>>()
    };
    let items = |b: &Build| {
        let of = |all: &[Item]| all.iter().map(|i| (i.slot.clone(), i.name.clone())).collect::<BTreeSet<_>>();
        one_or_more(if copy.item_sets.is_empty() { &[] } else { &b.item_sets }, &b.items).map(|i| of(i)).collect::<Vec<_>>()
    };
    b.class == copy.class && tree(&b) == tree(copy) && gems(&b) == gems(copy) && items(&b) == items(copy)
}

/// Path of Building's own numbers for the classes.
const CLASSES: [(&str, u8); 10] = [("Witch", 1), ("Ranger", 2), ("Duelist", 3), ("Shadow", 4), ("Warrior", 6), ("Sorceress", 7), ("Huntress", 8), ("Mercenary", 9), ("Monk", 10), ("Druid", 11)];

/// The copy from what the app knows about it.
fn plain(b: &Build, about: &str, data: &GameData) -> String {
    let level = b.check.as_ref().and_then(|c| c.level).unwrap_or_else(|| b.route.values().map(|r| r.1).max().unwrap_or(1));
    let class = CLASSES.iter().find(|c| c.0 == b.class).map_or(0, |c| c.1);
    let patch: Vec<&str> = data.source.patch.split('.').take(2).collect();
    let of = |set| list(b.route.iter().filter(|(_, r)| r.0 == set).map(|(i, _)| i));
    let picks = |what| list(b.attributes.iter().filter(|(_, a)| *a == what).map(|(i, _)| i));
    let nodes: Vec<u32> = b.route.keys().copied().chain(ascendancy(b, data)).chain(b.starts_at).collect();
    let [gems, worn] = b.open_sets();
    // Only what names a base can be worn. The rest says what to look for.
    let (mut texts, mut wishes): (Vec<String>, _) = (vec![], String::new());
    let mut sets = String::new();
    for (n, set) in one_or_more(&b.item_sets, &b.items).enumerate() {
        sets += &format!("<ItemSet id=\"{}\" title=\"{}\">", n + 1, title(b.check.as_ref().map(|c| &c.items), n));
        for i in set {
            if base_worn(i).is_none() {
                wishes += &format!("\n- {}: {}", if i.slot.is_empty() { &i.name } else { &i.slot }, i.mods.join(", "));
                continue;
            }
            let text = text(i);
            let id = texts.iter().position(|t| *t == text).unwrap_or_else(|| {
                texts.push(text);
                texts.len() - 1
            });
            sets += &format!("<Slot name=\"{}\" itemId=\"{}\"/>", escape(&i.slot), id + 1);
        }
        sets += "</ItemSet>\n";
    }
    let items: String = texts.iter().enumerate().map(|(n, t)| item(n as u32 + 1, t)).collect();
    let skill = |g: &GemRow| {
        let one = |name: &str| {
            let support = data.gem(name).is_some_and(|g| g.kind == GemKind::Support);
            format!("<Gem {} level=\"{}\" quality=\"0\" enabled=\"true\" count=\"1\"/>", which(name, data), if support { 1 } else { data.gem_level(level) })
        };
        format!("<Skill enabled=\"true\" label=\"\" mainActiveSkill=\"1\">{}{}</Skill>\n", one(&g.skill), g.supports.iter().map(|s| one(s)).collect::<String>())
    };
    let skills: String = one_or_more(&b.gem_sets, &b.gems)
        .enumerate()
        .map(|(n, set)| format!("<SkillSet id=\"{}\" title=\"{}\">\n{}</SkillSet>\n", n + 1, title(b.check.as_ref().map(|c| &c.gems), n), set.iter().map(skill).collect::<String>()))
        .collect();
    let mut about = about.to_owned();
    if !wishes.is_empty() {
        about += &format!("\n\nGear to look for:{wishes}");
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<PathOfBuilding2>
<Build level="{level}" className="{}" ascendClassName="{}" mainSocketGroup="1" characterLevelAutoMode="false" targetVersion="0_1" viewMode="TREE"/>
<Items activeItemSet="{}">
{items}{sets}</Items>
{}
<Skills activeSkillSet="{}">
{skills}</Skills>
<Tree activeSpec="1">
<Spec treeVersion="{}" classId="{class}" classInternalId="{class}" ascendClassId="0" ascendancyInternalId="{}" nodes="{}">
<WeaponSet1 nodes="{}"/>
<WeaponSet2 nodes="{}"/>
<Overrides><AttributeOverride strNodes="{}" dexNodes="{}" intNodes="{}"/></Overrides>
</Spec>
</Tree>
</PathOfBuilding2>
"#,
        escape(&b.class),
        if b.ascendancy.is_empty() { "None".into() } else { escape(&b.ascendancy) },
        worn + 1,
        notes(&about, &b.notes),
        gems + 1,
        patch.join("_"),
        data.ascendancy_id(&b.ascendancy).unwrap_or(""),
        list(&nodes),
        of(Set::One),
        of(Set::Two),
        picks("Strength"),
        picks("Dexterity"),
        picks("Intelligence"),
    )
}
fn one_or_more<'a, T>(sets: &'a [Vec<T>], one: &'a Vec<T>) -> impl Iterator<Item = &'a Vec<T>> {
    sets.iter().chain(sets.is_empty().then_some(one))
}
fn title(all: Option<&Vec<crate::check::Stage>>, n: usize) -> String {
    all.and_then(|a| a.get(n)).map(|s| escape(&s.name)).filter(|n| !n.is_empty()).unwrap_or_else(|| "Default".into())
}
/// The build's ascendancy notables, with the passives on the way to them.
fn ascendancy(b: &Build, data: &GameData) -> Vec<u32> {
    let mut have: Vec<u32> = data.ascendancy_start(&b.ascendancy).into_iter().collect();
    for goal in &b.ascendancy_nodes {
        let (mut from, mut queue) = (HashMap::from([(*goal, None)]), VecDeque::from([*goal]));
        while let Some(i) = queue.pop_front() {
            if have.contains(&i) {
                have.extend(std::iter::successors(from[&i], |k| from[k]));
                break;
            }
            for j in data.ascendancy_links(i) {
                if !from.contains_key(j) {
                    from.insert(*j, Some(i));
                    queue.push_back(*j);
                }
            }
        }
    }
    have
}
