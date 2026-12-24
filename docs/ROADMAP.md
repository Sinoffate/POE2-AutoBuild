# Roadmap

Where the app is going, and why. Several features can be built at once, each on its own branch and pull request, and they are merged in the order below. The order can change after each merge. This is a plan, not a promise. Version numbers are given out ahead only for what is nearly built, and [are listed below](#planned-version-numbers). Only versions that end in `.0` are released; the smaller ones reach players with the next release, unless they fix a major bug or a security problem.

**Now:** 1.9.4 came out on December 24, 2026, the same day as 1.0.0, the first public version. Since 1.0.0 the app checks waystones, says what your build was missing when you die, keeps your own notes, has switches for solo self-found and hardcore, prepares you for act bosses, leads you through Act 1, remembers the build of each character, helps with every crafting method, works out item damage with the build's whole rotation, and answers Ctrl+C on an item inside the game. These were tested with simulated sessions, and [the checks with the real game](https://github.com/Sinoffate/POE2-AutoBuild/issues/22) are still open. The [releases page](https://github.com/Sinoffate/POE2-AutoBuild/releases) lists what each version added.
**Game data:** Path of Exile 2 patch 1.0.1, from Path of Building. A check every day looks for newer data.

## What comes next

Problems that players report come before new features. Ideas that are not approved yet are in [the ideas list](IDEAS.md).

| Order | Feature | Why it matters |
| --- | --- | --- |
| 1 | [A loot filter that keeps up by itself](https://github.com/Sinoffate/POE2-AutoBuild/issues/76): the app rewrites its own filter when your level, build or gems change, and says so | Saving it by hand after each level is easy to forget |
| 2 | [Weapons compared faster](https://github.com/Sinoffate/POE2-AutoBuild/issues/34) | A weapon takes about a second today, other items much less |
| 3 | [What to improve next](https://github.com/Sinoffate/POE2-AutoBuild/issues/77): your gear, gems and next passives, ranked by what they would gain you | It answers what to fix first |
| 4 | [Ready for maps](https://github.com/Sinoffate/POE2-AutoBuild/issues/78): what is still missing when the campaign ends | Entering maps unprepared is a common mistake |
| 5 | [Currency, runes, tablets and gems with Ctrl+C](https://github.com/Sinoffate/POE2-AutoBuild/issues/89): the price of currency and runes, then [what a tablet does](https://github.com/Sinoffate/POE2-AutoBuild/issues/88) and [whether a gem is better than yours](https://github.com/Sinoffate/POE2-AutoBuild/issues/90) | One key answers for everything you pick up |
| 6 | [Shopping list](https://github.com/Sinoffate/POE2-AutoBuild/issues/86): everything the build still needs, cheapest first | It shows the real gaps before money is spent |
| 7 | [What a passive does for you](https://github.com/Sinoffate/POE2-AutoBuild/issues/87): how your damage, life and defences would change with a node | Points feel costly to undo |
| 8 | [A newer version of your build](https://github.com/Sinoffate/POE2-AutoBuild/issues/81): the app says when its author lists one, and compares the two | Builds change with every patch |
| 9 | [Trial preparation](https://github.com/Sinoffate/POE2-AutoBuild/issues/80): the key, the rules and what to bring for each ascendancy trial | A key that is too low gives no points |
| 10 | [One search for everything](https://github.com/Sinoffate/POE2-AutoBuild/issues/92) in the app | Less looking for the right page |
| 11 | [Change a build to suit you](https://github.com/Sinoffate/POE2-AutoBuild/issues/91): your own copy, with passives, gems and items changed | No build fits everyone |
| 12 | [The campaign route after Act 1](https://github.com/Sinoffate/POE2-AutoBuild/issues/11): what to do in every zone and where to go next. Written, and waits until Act 1 was tried in the real game | It completes the next step |
| 13 | [Endgame route](https://github.com/Sinoffate/POE2-AutoBuild/issues/79): the next step goes on after the campaign, up to the main bosses | The way to Atlas points is hard to see |
| 14 | [Play with a controller](https://github.com/Sinoffate/POE2-AutoBuild/issues/93): starts with checks of what the game allows | Not everyone plays with a keyboard |

Most of these are built at the same time, so one can overtake another. They come after version 2.0 and are made in its new look, and so does [hiding character names](https://github.com/Sinoffate/POE2-AutoBuild/issues/94).

### Version 2.0

The next release. It brings **[a new look with pictures](https://github.com/Sinoffate/POE2-AutoBuild/issues/25)** on every page: real pictures for passives and classes, a clearer layout, a tooltip with stats and a description on gems, passives and items, and bars that show what an item changes. It is [built](https://github.com/Sinoffate/POE2-AutoBuild/pull/32) and in review. On December 24, 2026 the owner chose to release it by itself instead of waiting for the linked apps, because the features above change the same pages.

The new look must not make the app slower. It is measured against 1.0 like every other feature.

### After 2.0: linked apps for a party

[See how far your party members are](https://github.com/Sinoffate/POE2-AutoBuild/issues/42), and let your loot filter mark in their colour what their builds need. The apps meet on a server that players can host themselves, and nothing connects unless you join a party. [How it stays secure](PARTY-SECURITY.md). It is built beside the features above, and is planned for 2.1.

### Planned version numbers

| Version | What |
| --- | --- |
| 2.0.0 | The new look |
| 2.1.0 | Linked apps for a party |
| 2.2.0 | [Ready for maps](https://github.com/Sinoffate/POE2-AutoBuild/issues/78) |
| 2.3.0 | [Trial preparation](https://github.com/Sinoffate/POE2-AutoBuild/issues/80) |
| 2.4.0 | [Endgame route](https://github.com/Sinoffate/POE2-AutoBuild/issues/79) |
| 2.5.0 | [Currency, runes](https://github.com/Sinoffate/POE2-AutoBuild/issues/89), [tablets](https://github.com/Sinoffate/POE2-AutoBuild/issues/88) and [gems](https://github.com/Sinoffate/POE2-AutoBuild/issues/90) with Ctrl+C |
| 2.6.0 | [One search for everything](https://github.com/Sinoffate/POE2-AutoBuild/issues/92) |
| 2.7.0 | [A newer version of your build](https://github.com/Sinoffate/POE2-AutoBuild/issues/81) |

Whatever is ready first is merged first, and the numbers are swapped then. The loot filter that keeps up by itself, faster weapon comparison, hidden names and the campaign after Act 1 have no release of their own. They come with the next one after they are merged. The other features get a number when they are nearly built.

Beside the features:

- [Trying the app on Linux with the real game](https://github.com/Sinoffate/POE2-AutoBuild/issues/12). Anyone who plays there can help.
- [Security steps](https://github.com/Sinoffate/POE2-AutoBuild/issues/5) that were only possible once the repository was public.

Waiting for something:

- [DirectX 12 and Vulkan](https://github.com/Sinoffate/POE2-AutoBuild/issues/4) measured against today's OpenGL on a real computer, and the faster one used.
- [More build sites](https://github.com/Sinoffate/POE2-AutoBuild/issues/1). None of the sites checked on December 23, 2026 allows it without asking, so this waits for an owner's yes.
- The next endgame atlas node, if the game's log turns out to name them.
- A Mac download. The game has run on macOS since its 1.0, and the app's code supports it, but releases leave it out for now.

## How things work, and why

### Speed comes first

Sinoffate cares about performance most, because the app runs beside the game. Every feature is held to this:

- **Measured, not guessed.** The [first measurements](SPEED.md) were made on December 23, 2026, before the interface work. These are measured on a release build: time to the first window, time to read a large log, processor use while nothing changes, memory use, and the time to draw each page and the overlay. The numbers and the computer they came from go in the repository.
- **No slower without a reason.** A pull request that changes drawing, start-up or the log compares itself with those numbers and says what changed.
- **Quiet when nothing happens.** The windows redraw only when something changed or while a short animation runs. Nothing slow, such as files, downloads or damage figures, runs on the thread that draws.
- **Large parts load when used.** The damage engine is not loaded at start.
- **The real game decides.** On December 23, 2026 it ran as smoothly on Windows with the app and overlay open as without them.

### How the app remembers where you were

- **Already kept today:** settings, the builds you added, the build you follow, shared builds that were loaded, steps ticked by hand, characters read from Path of Building, the two weapons you copied, the window's size, and the overlay's scale and where its card sits. They are in a folder of their own, so updates leave them alone.
- **New:** the page you were on, the character you chose, the map's position, what the log has said so far and how far it was read.
- **Only what is new is read.** The log continues from the last line read. Build sites are still checked at launch, unless that was done in the last six hours, but a shared build that was loaded before is not loaded again, which is already so.
- **When the log is not the same file.** The app checks that the log still matches the place it stopped. If the game's log was deleted or started over, it keeps your character and reads the new file from the start. If a different log was chosen, it starts fresh.
- **When an update reads more from the log than before,** it reads the whole log once more, so nothing is missed.
- **When the saved file is damaged.** Today the app sets it aside and starts empty. It should keep the last good copy and use that. The log's part goes in a file of its own, so that a problem there cannot cost you your settings.
- **Names in the file.** The log's level-up lines name your characters and party members, so the saved file will too. Steps ticked by hand are already saved under the character's name. The file stays on your computer, chat is never in it, and the Readme has to say so. A button clears it.

### How the patch notes page works

- **The app's own notes** come from this repository's releases, which the app already checks. They are kept, so the page also works offline. After an update the page is marked as new, without a pop-up.
- **Notes people can read.** Release notes are the titles of the merged pull requests, so those titles have to say what changed for the player. Changes to documents only are left out.
- **The game's notes are titles, dates and links, not the full text.** The terms of Grinding Gear Games' website do not allow copying its text or reading the site with a program. The app therefore never loads that site itself. Your browser does, when you click.
- **Where the list comes from.** Steam's official news service for apps needs no key and carries Grinding Gear Games' own posts. The page shows those and leaves out the articles by other sites that come with them.
- **The list will have gaps.** On December 23, 2026 it had posts for 0.5.2 to 0.5.4b, but none for the 1.0 hotfixes or 1.0.0c. So the page says that the list is not complete, and a button beside it opens the [official patch notes forum](https://www.pathofexile.com/forum/view-forum/2212), which has them. A full list inside the app would need permission from Grinding Gear Games.
- **What Steam asks.** The app has to say that it keeps a copy of the list, and the Readme has to say that it contacts Steam.

### How the gear features stay within the rules

- **Market search opens in the browser.** Grinding Gear Games does not offer apps an interface for the trade site, and its terms forbid working out the hidden ones. So the app builds a filled-in link and opens it, as Path of Building does, and the results show on the trade site instead of in the app.
- **Prices come from poe.ninja's economy data**, which it allows other apps to use. It asks that apps do not contact it from every player's computer, so a scheduled job in this repository would collect the prices and the app would load that one file.
- **Rare items have no list price.** For those, the app opens a market search for similar items.
- **Crafting steps do not promise odds.** The item data the app can use says which modifiers are possible, not how likely each one is.

### How the item comparison works

- **You press Ctrl+C, not only Shift.** Shift shows the game's own comparison, but the app cannot see that. Ctrl+C makes the game copy the item's text, and the app then reads the clipboard once. Grinding Gear Games allows one clipboard or screen reading for each key you press yourself.
- **The app does not press Ctrl+C for you**, because it never sends input to the game.
- **The answer shows next to the item**, with the overlay on or off, and goes when the pointer leaves the item. It takes no clicks and never brings itself in front of the game.
- **What you wear** comes from your character saved in Path of Building, or from copying each worn item once. In the inventory, the app knows the slot from where the pointer is when you press Ctrl+C. The places were measured on one picture of the game at 3440x1440 and worked out from that for other screens from 16:10 to 21:9. On other shapes, or when it is not clear which weapon set shows, you say it yourself.
- **How right the DPS is.** Tried on December 23, 2026 with 63 shared builds that carry saved numbers: 56 matched Path of Building within 1% when the engine was the version that saved them, but only 14 did with the newest version. So the app first compares the engine's totals with the saved ones, and shows no damage if they are more than 2% apart. Only the change in percent is shown, not a total. Some skills have no DPS there, and the app says so. How well Path of Building matches the game itself was not tested.
- **What the damage counts.** Today it is the one skill chosen in your Path of Building save, with your own passives, gear and supports. Flasks and conditions count only if they are switched on in that save. [Counting the whole rotation](https://github.com/Sinoffate/POE2-AutoBuild/issues/29) is planned. The rotation will come from the build or from you, and the app will say which. It will never make one up.
- **What the engine costs.** About 4 seconds the first time you copy an item and well under a second after that, about 150 MB of memory with peaks up to 525 MB, and about 5 MB more to download. It runs as a separate process that starts only when it is needed and closes when it is idle, so the rest of the app stays as fast as it is.

### What the build sites say

Read on December 24, 2026. No site was asked, so this is what each one publishes, not a promise from its owner.

| Site | What the app loads | What the site says |
| --- | --- | --- |
| [poebuilds.cc](https://www.poebuilds.cc/about) | Its twelve class pages for Path of Exile 2, only for the links to shared builds and the authors' names | [robots.txt](https://www.poebuilds.cc/robots.txt) allows these pages. It has no terms of use, and its About and privacy pages say nothing about apps |
| [pobb.in](https://pobb.in) | A shared build, once | Its [developer notes](https://github.com/Dav1dde/pasteofexile#public-api) offer the address to other apps. They ask for the app's name and a contact in each request, which the app sends. robots.txt closes that address to crawlers |
| [pob.codes](https://pob.codes) | A shared build, once | [robots.txt](https://pob.codes/robots.txt) allows it, apart from named AI crawlers. Its [terms](https://pob.codes/content/terms) allow lawful build sharing and forbid abuse and getting around safeguards. Path of Building loads builds from the same address |
| [poe2db](https://poe2db.tw/us/pob) | A build whose link you paste | The page offers the address to other apps, with a name and contact in each request |

If an owner objects, the site comes out of the app. If a site changes its rules, this is checked again.

### Not possible within the rules today

- **Loading your character straight from your account.** Grinding Gear Games is not accepting new apps for that at the moment. When it does, this app should apply, because that is the way to get gear and gems without a manual import. Until then, saving the character in Path of Building stays the way to do it.
- **Making Path of Building import by itself.** Only its own buttons start an import. Using it to fetch characters for this app would go against the rule of one product for each registered app.
- **Seeing your gear or stash as you play.** The log does not hold it, and reading it from the game is forbidden.

## What was tried before 1.0

- [x] Played through with the real game on Windows: the log, the next step, the overlay, and clicks passing through it (Sinoffate, December 23, 2026)
- [ ] The same on Linux, with KDE, GNOME and Steam's Gamescope. Not done, and [still open](https://github.com/Sinoffate/POE2-AutoBuild/issues/12)
- [x] The game runs as smoothly with the app and overlay open as without them (Sinoffate, December 23, 2026)
- [x] The game's Build Planner opens the file the app saves (Sinoffate, December 23, 2026)
- [x] The game loads the loot filter the app saves, with the player's own filter under it (Sinoffate, December 23, 2026)
- [x] Ctrl+C on an item and then F7 opens the trade site with similar items (Sinoffate, December 23, 2026)
- [x] One release updated itself to the next on Windows (Sinoffate, December 23, 2026). On Linux this was only simulated
- [x] A way back from a bad release
- [x] A licence for the code (MIT, chosen by Sinoffate on December 23, 2026), and the licences of everything the app includes
- [x] Windows files signed, or the warning explained. The Readme explains it, and free signing for open source can follow once the code is public
- [x] No key needed for updates
- [x] No private details anywhere in the repository's history
- [x] A page for reporting bugs and one for reporting security problems
- [x] Sending feedback needs nothing but a GitHub account
- [x] The rules of the build sites allow what the app loads from them, as read on December 24, 2026 ([above](#what-the-build-sites-say))

## Decisions for the owner

1. **Whether to pay for Windows signing.** Without it, Windows warns people the first time they open the app.

## Rules every feature follows

- Native on every system, with no Electron and no web view.
- Works for any build and any class.
- Never reads the game's memory, changes the game or sends it input.
- Never shows ads.
- Stays fast. Speed is measured, and a feature that slows the app down is fixed or left out.
- Stays quiet. The app shows the next step but never pushes the player to spend points.
- Says what was tested with the real game and what was only simulated.
