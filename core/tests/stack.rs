//! What currency, runes and other things in a stack are worth when they are copied.
//! The Regal Orb and the essence are real texts: one from the game's forum, one from another open source tool's tests.
//! The other languages have the game's names, but their other lines were never seen in a copied text.

use autobuild_core::gear::Gear;
use autobuild_core::prices::{Prices, read};
use autobuild_core::stack::{Names, Stack, Worth};

const REGAL: &str = "Item Class: Stackable Currency\r\nRarity: Currency\r\nRegal Orb\r\n--------\r\nStack Size: 3/20\r\n--------\r\nUpgrades a Magic item to a Rare item, adding 1 modifier\r\n--------\r\nRight click this item then left click a magic item to apply it.\r\nCurrent modifiers are retained and a new one is added.\r\nShift click to unstack.\r\n";
const ESSENCE: &str = "Item Class: Stackable Currency\nRarity: Currency\nEssence of Enhancement\n--------\nStack Size: 1/10\n--------\nUpgrades a normal item to Magic with one Defence modifier\n--------\nRight click this item then left click a normal item to apply it.";
const AT: i64 = 1_798_051_375;
const NOW: i64 = AT + 2 * 3600;

fn prices() -> Prices {
    read(
        format!(
            r#"{{"league":"Conquerors of Wraeclast","at":{AT},"divine":307,"uniques":[],
            "other":[["Regal Orb","Currency",12.01],["Exalted Orb","Currency",1],["Divine Orb","Currency",307],["Adept Rune","Runes",4.69],["Essence of Enhancement","Essences",0.02]]}}"#
        )
        .as_bytes(),
    )
    .unwrap()
}
fn stack(text: &str) -> (String, u32) {
    let s = Stack::copied(text).unwrap_or_else(|| panic!("not read: {text}"));
    (s.name, s.count)
}
fn worth(name: &str, count: u32) -> Worth {
    Stack { name: name.into(), count }.worth(&prices(), "", NOW)
}

#[test]
fn a_stack_and_a_single_one_are_read() {
    assert_eq!(stack(REGAL), ("Regal Orb".into(), 3));
    assert_eq!(stack(ESSENCE), ("Essence of Enhancement".into(), 1));
    assert_eq!(stack(&REGAL.replace("Stack Size: 3/20", "Stack Size: 1,234/5,000")), ("Regal Orb".into(), 1234), "from a stash tab for currency");
    // Without a size there is one of it.
    assert_eq!(stack("Item Class: Omen\nRarity: Currency\nOmen of Light\n--------\nWhile active"), ("Omen of Light".into(), 1));
}

#[test]
fn it_says_what_one_is_worth_and_all_of_them() {
    let w = worth("Regal Orb", 3);
    assert_eq!((w.title.as_str(), w.old), ("About 36 exalted", false));
    assert_eq!(w.lines, ["For all 3, at about 12 exalted each", "From poe.ninja, 2 hours ago"]);
    let w = worth("Adept Rune", 1);
    assert_eq!((w.title.as_str(), w.lines.len()), ("About 4.7 exalted", 1));
    assert_eq!(worth("Regal Orb", 100).title, "About 3.9 divine");
    // Many cheap ones add up, and the small price is not rounded first.
    let w = worth("Essence of Enhancement", 100);
    assert_eq!((w.title.as_str(), w.lines[0].as_str()), ("About 2 exalted", "For all 100, at under 1 exalted each"));
    assert_eq!(worth("Essence of Enhancement", 1).title, "Under 1 exalted");
    assert_eq!(worth("Divine Orb", 2).title, "About 614 exalted", "not 2 divine");
}

#[test]
fn an_unknown_one_old_prices_and_none_are_said_so() {
    let s = Stack { name: "Regal Orb".into(), count: 3 };
    let w = worth("Orb of Tomorrow", 3);
    assert_eq!((w.title.as_str(), w.lines), ("No price", vec!["The app has no price for this.".to_owned()]));
    let w = s.worth(&prices(), "", AT + 72 * 3600);
    assert!(w.old && w.lines[1] == "From poe.ninja, 3 days ago", "{w:?}");
    let w = s.worth(&Prices::default(), "", NOW);
    assert!(w.title == "No price" && w.lines[0].starts_with("The app has no prices yet"), "{w:?}");
    let w = s.worth(&prices(), "Standard", NOW);
    assert_eq!((w.title.as_str(), w.lines[0].as_str()), ("No price", "The prices are for Conquerors of Wraeclast, and you search in Standard."));
}

#[test]
fn it_reads_the_other_languages_of_the_game() {
    for (text, count) in [
        ("Gegenstandsklasse: Stapelbare Währung\nSeltenheit: Währung\nErhabene Sphäre\n--------\nStapelgröße: 3/20\n--------\n", 3),
        ("Classe d'objet: Objets monétaires empilables\nRareté: Objet monétaire\nOrbe exalté\n--------\nTaille de l'ensemble: 1\u{a0}234/5\u{a0}000\n", 1234),
        ("Clase de objeto: Objetos monetarios\nRareza: Objetos monetarios\nOrbe exaltado\n--------\nTamaño de la pila: 1.234/5.000\n", 1234),
        ("Classe do Item: Moeda\nRaridade: Moeda\nOrbe Exaltado\n--------\nTamanho da Pilha: 2/20\n", 2),
        ("Класс предмета: Валюта\nРедкость: Валюта\nСфера возвышения\n--------\nРазмер стопки: 7/20\n", 7),
        ("Eşya Sınıfı: Para\nNadirlik: Para\nYüce Küresi\n--------\nYığın: 4/20\n", 4),
        ("아이템 종류: 화폐\n아이템 희귀도: 화폐\n엑잘티드 오브\n--------\n중첩 개수: 5/20\n", 5),
        ("アイテムクラス: カレンシー\nレアリティ: カレンシー\n高貴なオーブ\n--------\nスタック数: 6/20\n", 6),
        ("ชนิดไอเทม: Stackable Currency\nRarity: เคอเรนซี่\nExalted Orb\n--------\nStack Size: 8/20\n", 8),
    ] {
        assert_eq!(stack(text), ("Exalted Orb".into(), count), "{text}");
    }
    // One that the app has no English name for is still known to be in a stack.
    let new = "Gegenstandsklasse: Stapelbare Währung\nSeltenheit: Währung\nSphäre von morgen\n--------\nStapelgröße: 3/20\n";
    assert_eq!(stack(new).0, "Sphäre von morgen");
}

#[test]
fn anything_else_is_not_a_stack() {
    let ring = "Item Class: Rings\nRarity: Rare\nDoom Loop\nSapphire Ring\n--------\nRequires: Level 20\n--------\n+30 to maximum Life";
    let plain = "Item Class: Rings\nRarity: Normal\nSapphire Ring\n--------\nItem Level: 20";
    let german = "Gegenstandsklasse: Ringe\nSeltenheit: Normal\nSaphirring\n--------\nGegenstandsstufe: 20";
    for text in [ring, plain, german, "", "Regal Orb", "3/20", "--------", "a: b\nc: d\ne\n--------\n12:30 3/20", &REGAL.replace("3/20", "99999999999/20"), &REGAL.replace("3/20", "0/20"), &REGAL.repeat(40)] {
        assert_eq!(Stack::copied(text), None, "{text:.80}");
    }
    assert!(Gear::copied(ring).is_some() && Gear::copied(REGAL).is_none());
}

#[test]
fn every_name_is_clean_and_means_one_thing() {
    let all = Names::get();
    let mut seen = std::collections::HashSet::new();
    for (english, others) in &all.names {
        assert!((7..=9).contains(&others.len()), "{english}: {others:?}");
        for n in others {
            assert!(!n.is_empty() && n.trim() == n && !n.contains(['<', '>', '&', '\t']), "{n}");
            assert!(seen.insert(n), "{n} is there twice");
            assert!(!all.names.contains_key(n), "{n} is also an English name");
        }
    }
    assert!(all.names.len() > 400);
}
