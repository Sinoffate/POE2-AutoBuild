# Roadmap

Where the app is going, and what has to be true before a public 1.0. Several features can be built at once, each on its own branch and pull request, and they are merged in the order below. The order can change after each merge. This is a plan, not a promise. A feature gets its version number when it is ready to merge, so the list gives an order and no numbers. Only versions that end in `.0` are released; the smaller ones reach players with the next release, unless they fix a major bug or a security problem.

**Now:** every feature planned for 1.0 is built. What is left is the list under [Ready for the public](#ready-for-the-public), starting with Linux on a real computer and the steps for going public. The [releases page](https://github.com/Sinoffate/POE2-AutoBuild/releases) lists what each version added.
**Game data:** Path of Exile 2 1.0. On December 23, 2026 the nodes and every connection in the tree matched the newest Path of Building data.

## Before 1.0

| Order | Feature | Why it matters | Done when |
| --- | --- | --- | --- |
| 1 | Release candidate | Everything in the list below is finished, and only fixes go in after this. | The list below is complete. |

### Speed comes first

Sinoffate cares about performance most, because the app runs beside the game. Every feature is held to this:

- **Measured, not guessed.** The [first measurements](SPEED.md) were made on December 23, 2026, before the interface work. These are measured on a release build: time to the first window, time to read a large log, processor use while nothing changes, memory use, and the time to draw each page and the overlay. The numbers and the computer they came from go in the repository.
- **No slower without a reason.** A pull request that changes drawing, start-up or the log compares itself with those numbers and says what changed.
- **Quiet when nothing happens.** The windows redraw only when something changed or while a short animation runs. Nothing slow, such as files, downloads or damage figures, runs on the thread that draws.
- **Large parts load when used.** The damage engine is not loaded at start.
- **The real game decides.** Its frame rate with and without the overlay has to be checked on a real computer before 1.0.

### How the app remembers where you were

- **Already kept today:** settings, the builds you added, the build you follow, shared builds that were loaded, steps ticked by hand, characters read from Path of Building, the two weapons you copied, the window's size, and the overlay's scale and where its card sits. They are in a folder of their own, so updates leave them alone.
- **New:** the page you were on, the character you chose, the map's position, what the log has said so far and how far it was read.
- **Only what is new is read.** The log continues from the last line read. Build sites are still checked at launch, unless that was done in the last ten minutes, but a shared build that was loaded before is not loaded again, which is already so.
- **When the log is not the same file.** The app checks that the log still matches the place it stopped. If the game's log was deleted or started over, it keeps your character and reads the new file from the start. If a different log was chosen, it starts fresh.
- **When an update reads more from the log than before,** it reads the whole log once more, so nothing is missed.
- **When the saved file is damaged.** Today the app sets it aside and starts empty. It should keep the last good copy and use that. The log's part goes in a file of its own, so that a problem there cannot cost you your settings.
- **Names in the file.** The log's level-up lines name your characters and party members, so the saved file will too. Steps ticked by hand are already saved under the character's name. The file stays on your computer, chat is never in it, and the Readme has to say so. A button clears it.

### How the patch notes page works

- **The app's own notes** come from this repository's releases, which the app already checks. They are kept, so the page also works offline. After an update the page is marked as new, without a pop-up. While the repository is private, new ones need the update key.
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
- **What you wear** comes from your character saved in Path of Building, or from copying each worn item once.
- **How right the DPS is.** Tried on December 23, 2026 with 63 shared builds that carry saved numbers: 56 matched Path of Building within 1% when the engine was the version that saved them, but only 14 did with the newest version. So the app first compares the engine's totals with the saved ones, and shows no damage if they are more than 2% apart. Only the change in percent is shown, not a total. Some skills have no DPS there, and the app says so. How well Path of Building matches the game itself was not tested.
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

## Ready for the public

- [x] Played through with the real game on Windows: the log, the next step, the overlay, and clicks passing through it (Sinoffate, December 23, 2026)
- [ ] The same on Linux, with KDE, GNOME and Steam's Gamescope
- [x] The game runs as smoothly with the app and overlay open as without them (Sinoffate, December 23, 2026)
- [x] The game's Build Planner opens the file the app saves (Sinoffate, December 23, 2026)
- [x] The game loads the loot filter the app saves, with the player's own filter under it (Sinoffate, December 23, 2026)
- [x] Ctrl+C on an item and then F7 opens the trade site with similar items (Sinoffate, December 23, 2026)
- [ ] One release updated itself to the next, on both systems. Windows is done (Sinoffate, December 23, 2026)
- [x] A way back from a bad release
- [x] A licence for the code (MIT, chosen by Sinoffate on December 23, 2026), and the licences of everything the app includes
- [x] Windows files signed, or the warning explained. The Readme explains it, and free signing for open source can follow once the code is public
- [ ] The update key step gone, which happens once the repository is public
- [ ] No private details anywhere in the repository's history, which needs a fresh public repository: this one stays private
- [x] A page for reporting bugs and one for reporting security problems
- [ ] Once the repository is public: the Feedback page and the Readme no longer say that sending feedback needs access
- [x] The rules of the build sites allow what the app loads from them, as read on December 24, 2026 ([below](#what-the-build-sites-say))

## Decisions for the owner


1. **The final yes for going public.** Sinoffate chose on December 23, 2026 to prepare it, step by step. It ends the update key step and makes GitHub Actions free. This repository is not made public itself: a new one with a cleaned history takes its name. On that day no pull request is open and no release is building.
2. **Whether to pay for Windows signing.** Without it, Windows warns people the first time they open the app.

## After 1.0

Ideas that are not approved yet are in [the ideas list](IDEAS.md).

- DirectX 12 and Vulkan measured against today's OpenGL on a real computer, and the faster one used. It is not needed for 1.0, because the game ran as smoothly with the app as without it.
- More build sites. None of the sites checked on December 23, 2026 allows it without asking, so this waits for an owner's yes.
- A step-by-step campaign route: what to do in every zone and where to go next. Written by hand and checked after each patch.
- Boss preparation: each act boss's damage types, the resistances to have and what to avoid. Also written by hand.
- Your own notes: write one for a zone, a level or a gear slot, and it shows when you get there.
- After a death, one line on what your build is missing: levels, resistances or a gem upgrade. The game's own Death Recap already shows what killed you.
- Solo self-found and hardcore modes. The first shows crafting in place of the market, and the second warns earlier.
- Check a waystone: copy one, and the app points out modifiers that are dangerous for your build. Written by hand and checked after each patch.
- The next endgame atlas node, if the game's log turns out to name them.
- A Mac download. The game has run on macOS since its 1.0, and the app's code supports it, but releases leave it out for now.

## Rules every feature follows

- Native on every system, with no Electron and no web view.
- Works for any build and any class.
- Never reads the game's memory, changes the game or sends it input.
- Stays fast. Speed is measured, and a feature that slows the app down is fixed or left out.
- Stays quiet. The app shows the next step but never pushes the player to spend points.
- Says what was tested with the real game and what was only simulated.
