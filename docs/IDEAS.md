# Feature ideas

Ideas waiting for Sinoffate's decision. Nothing here is planned or built until it is approved. Approved features are in the [roadmap](ROADMAP.md).

## How to approve an idea

Tell Claude in the project, by number: "Approve 21 and 22, no to 28, 26 later."

- **Approve:** it gets a version number and moves to the roadmap.
- **Later:** it stays here and is marked as later.
- **No:** it moves to the decided list below, so it is not suggested again.

New ideas of your own can go in the same way. Numbers never change or get used again. Updates to this file are merged without a review and make no release.

## Waiting for a decision

Added on December 24, 2026, the first ones first. Size is the work: S is one small pull request, M is one large one, L is several. "Why" names what players of version 1.0 are told to do or get wrong, from the guides listed below. Ideas marked "our own" have no such source.

| No. | Idea | What you would get | Why | Size | Limits and first checks |
| --- | --- | --- | --- | --- | --- |
| 21 | Shopping list | Everything your build still needs in one place, cheapest first, with known prices and one button for each search on the trade site. | Buying random gear instead of fixing a real gap is a common mistake [7] | M | Prices exist for uniques and currency. Rare items get a search, not a price. Hidden for solo self-found. |
| 22 | What a passive does for you | Rest the pointer on a node and see how your damage, life and defences would change. | Points feel costly to undo, and the tree is hard to judge [8] | M | Uses the damage engine, only when you ask. It never reminds you of unspent points. |
| 23 | Check a tablet | Ctrl+C on a tablet says what it adds, and which modifiers do not do what they seem to. | "Increased Waystones found" no longer raises some boss key drops, and Irradiated does not raise waystone tiers [9] | S | Same way as the waystone check. First check: a tablet's copied text from the real game. |
| 24 | Price of currency and runes | Ctrl+C on currency, a rune or a similar item shows its value and the value of the stack. | Our own | S | The app already downloads these prices from poe.ninja. They are up to six hours old, and it would say so. |
| 25 | Check a gem | Ctrl+C on a gem says whether it is better than yours, and whether your build uses it. | Low gem levels are on the list for weak characters [1] | S | The game's text seems to leave out which supports are in the gem. First check: that in the real game. |
| 26 | Change a build to suit you | Skip a node, swap a gem or change an item in a build you follow, as your own copy. The author stays named. | Our own | L | The app has to keep the path through the tree connected and the steps in order. |
| 27 | One search for everything | One box finds gems, passives, uniques, zones, builds and pages of the app. | Our own | S | All of it is already on your computer. |
| 28 | Play with a controller | The overlay's actions on controller buttons, and a way to compare items without a keyboard. | Our own. Not checked how many players need it | M | First check: whether the game can copy an item without a keyboard. If not, only the overlay's own buttons can work. The app never presses a key for you. |
| 29 | Hide names | One switch hides character names in the app and the overlay, for streams and screenshots. | Our own | S | None known. |

Every idea above can be built within Grinding Gear Games' rules as we know them: no input is sent to the game, its memory is not read, and the clipboard is read only once for each Ctrl+C. Nothing new would run while you play, except a look at the log's area names for 17, 18 and 19.

**Sources**, all read on December 24, 2026. They are player guides, not Grinding Gear Games, so facts in them are checked again before anything is built. The discussions on Steam and the official forum could not be read this way, so what players write there is not in here.

1. [How to get stronger](https://conquestcapped.com/guides/path-of-exile-2/get-stronger/), ConquestCapped, December 21, 2026
2. [Early endgame mistakes](https://www.ezg.com/blog/poe-2-after-campaign-doryani-75-resists-waystones), EZG, December 21, 2026
3. [Endgame guide](https://frostyboost.com/blog/guides/poe-2-endgame-guide), FrostyBoost, December 17, 2026
4. [Atlas and waystones](https://outputlag.com/guides/path-of-exile-2-1-0-endgame-atlas-guide-waystones/), Output Lag, December 16, 2026
5. [Ascendancy trials](https://guides-factory.com/guides/poe2-ascendancy-trials-guide), Guides Factory, for 1.0.0 with key levels from 0.5
6. [Changes in 1.0](https://outputlag.com/guides/path-of-exile-2-1-0-patch-notes-changes/), Output Lag
7. [Common mistakes](https://boostroom.com/blog/path-of-exile-2-mistakes-to-avoid-common-beginner-errors-that-slow-progress), BoostRoom, June 18, 2026, before 1.0
8. [Playing Path of Exile 2 wrong](https://www.core.show/p/why-i-always-feel-like-im-playing), CORE, December 16, 2026
9. [Precursor towers and tablets](https://dving.net/guides/poe-2-precursor-towers-guide), DVING, December 16, 2026

## Later

Put off by Sinoffate on December 23, 2026.

| No. | Idea | What you would get | Size | Limits and first checks |
| --- | --- | --- | --- | --- |
| 9 | Steam Deck | A layout for the small screen, with the overlay working in Gaming Mode. | M | The game is Steam Deck Verified. First check: whether an overlay can show there at all. Needs a real Steam Deck to test. |
| 14 | The app in other languages | The app's own text translated. | M | Needs people to translate and keep it current. Different from reading the game's log in any language, which it already does. |

## Decided

| No. | Idea | Decision | When |
| --- | --- | --- | --- |
| 1 | Search text for vendors and your stash | Approved, released in 0.10.0 | December 23, 2026 |
| 2 | What is this item worth? | Approved, released in 0.24.0 | December 23, 2026 |
| 3 | Check a build before you follow it | Approved, released in 0.15.0 | December 23, 2026 |
| 4 | Compare two builds, or switch with the fewest refunds | Approved, released in 0.16.0 | December 23, 2026 |
| 5 | Flasks and charms | Approved, released in 0.12.0 | December 23, 2026 |
| 6 | Easier to read | Approved, released in 0.8.0 | December 23, 2026 |
| 7 | Open with the game | Approved, released in 0.18.0 | December 23, 2026 |
| 8 | Your own notes | Approved, released in 1.3.0 | December 23, 2026 |
| 10 | Solo and hardcore modes | Approved, released in 1.3.0 | December 23, 2026 |
| 11 | Check a waystone | Approved, released in 1.1.0 | December 23, 2026 |
| 12 | After a death | Approved, released in 1.3.0 | December 23, 2026 |
| 13 | Back up and move your data | Approved, released in 0.17.0 | December 23, 2026 |
| 15 | More build sites | Approved, waits for a site's permission | December 23, 2026 |
| 16 | What to improve next | Approved, [being built](https://github.com/Sinoffate/POE2-AutoBuild/issues/77) | December 24, 2026 |
| 17 | Ready for maps | Approved, [being built](https://github.com/Sinoffate/POE2-AutoBuild/issues/78) | December 24, 2026 |
| 18 | Endgame route | Approved, [being built](https://github.com/Sinoffate/POE2-AutoBuild/issues/79) | December 24, 2026 |
| 19 | Trial preparation | Approved, [being built](https://github.com/Sinoffate/POE2-AutoBuild/issues/80) | December 24, 2026 |
| 20 | A newer version of your build | Approved, [being built](https://github.com/Sinoffate/POE2-AutoBuild/issues/81) | December 24, 2026 |
| | A sound for a new step | No. Players should not be bugged about unspent points. | December 22, 2026 |

## Rules every idea has to meet

It follows Grinding Gear Games' rules, works for any build and any class, runs as a native app, and does not slow the game or the app down.
