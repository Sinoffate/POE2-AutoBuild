# Roadmap

Where the app is going, and what has to be true before a public 1.0. Several features can be built at once, each on its own branch and pull request, and they are merged in the order below. The order can change after each merge. Versions are plans, not promises. Only versions that end in `.0` are released; the smaller ones reach players with the next release, unless they fix a major bug or a security problem.

**Now:** the app has the guide window, the overlay, builds from build sites and automatic updates. The [releases page](https://github.com/Sinoffate/POE2-AutoBuild/releases) lists what each version added.
**Game data:** Path of Exile 2 1.0. On December 23, 2026 the nodes and every connection in the tree matched the newest Path of Building data.

## Before 1.0

| Version | Feature | Why it matters | Done when |
| --- | --- | --- | --- |
| 0.5.1 | Reopen the window where it was | The window forgets its size and place. | It opens at the size and place you left it. If that monitor is gone, it still opens where you can reach it. |
| 0.5.2 | Start on Wayland desktops | On Linux with Wayland, the default for KDE and GNOME, the app closes at once. | It starts there through XWayland. |
| 0.6.0 | Patch notes page | You cannot see in the app what an update changed, or that the game had a patch. | One page has two lists: what each version of the app changed, and Grinding Gear Games' news and patch posts by title and date. Clicking one opens the official post, and a button opens the official patch notes. |
| 0.7.0 | A clearer, more modern interface | Pages have grown one feature at a time, and some say more than you need while playing. | Every page and the overlay share one calm look with shorter text, the next step is the first thing you see, text size and contrast can be changed, the map's colours work for colour-blind players, and the app is no slower than before by the measurements below. |
| 0.7.3 | Send feedback from the app | An idea or a problem comes to you while playing, and there is nowhere to put it. | A short form opens a filled-in GitHub issue in the browser. It adds only the app's version and your system. |
| 0.7.4 | Credit the author of every build | The app names the site a build came from, but not the person who made it. | Every build says who made it and links to their guide or video, in the list and on the build's page. |
| 0.7.5 | Works on Arch Linux | Parts of the app expect what Ubuntu installs by itself. | The app says what to install when something is missing, and finds the game and Path of Building in more places. |
| 0.7.6 | Make sure the graphics card does the drawing | The app asks the graphics card to draw, but can fall back to the processor without telling you, which takes speed from the game. | The app shows what draws it, says what to do when that is the processor, and shows a message if it cannot draw at all. DirectX 12 and Vulkan are measured against today's OpenGL on a real computer ([#98](https://github.com/Sinoffate/POE2-AutoBuild/issues/98)). |
| 0.8.0 | Compare an item with what you wear | The game shows two items side by side, but not which one suits your build. | You point at an item in game and press Ctrl+C. The overlay and the window both say whether to swap, what you gain and what you lose. |
| 0.9.0 | Damage and defence in the comparison | Matching modifiers does not show how much stronger you get. | The comparison shows the change in DPS, life, defences and the largest hit you survive in percent, worked out by Path of Building's own engine inside the app. It names the skill, and shows no damage when the engine does not match your saved character. |
| 0.10.0 | Search text for vendors and your stash | You read every item at a vendor yourself, because the game does not know your build. | A button copies a search text for what your build needs now. You paste it into the game's search box, and matching items light up. It always fits the box's 250 characters. |
| 0.11.0 | What is this item worth? | You find something your build does not need and cannot tell if it is worth selling. | After you copy an item, one more key opens the official trade site with similar items filled in. |
| 0.12.0 | Flasks and charms | The Gear page leaves out the flasks and charms your build uses. | They have slots like the rest of your gear, with the same market search. |
| 0.13.0 | Level and attribute warnings | Playing far above or below a zone's level costs experience, and a new gem can need attributes you do not have. | A step says when either applies, and what to do about it. |
| 0.14.0 | Crafting help for a slot | The Gear page says what to look for, but not how to make it. | A slot's page names the base and item level to start from, the modifiers to aim for, and the steps and currency to get there, with a point at which to stop and buy instead. |
| 0.15.0 | What suggested items cost | You cannot tell which upgrade is worth saving for. | Uniques, runes, essences and crafting currency show a price and its age. Prices refresh by themselves and with a button. |
| 0.16.0 | Check a build before you follow it | You find out that a build needs an expensive unique, or starts at level 70, after you follow it. | Each build shows its level range, the uniques it depends on, the stages its author made and what those uniques cost. |
| 0.17.0 | Compare two builds, or switch between them | Changing build costs refunds, and nothing shows how many. | Two builds side by side, and the order to refund and take points in so that you refund the fewest. |
| 0.18.0 | More build sites | Popular builds come from only a few places. | At least one more site is in the list, and only sites whose rules allow it and that name each build's author. |
| 0.19.0 | First start and problem reports | A new player should get from download to a live next step without the Readme. If the app fails, there is nothing to send with a report today. | A short setup finds the log, picks a build and checks the overlay. The app can save a report with no names or chat in it. |
| 0.20.0 | Open with the game | You have to remember to start the app. | If you turn it on, the app opens when the game starts, and waiting for the game uses almost no processor time. |
| 0.21.0 | Back up and move your data | A new computer means starting over. | One file holds your settings, builds and ticked steps, and another copy of the app can load it. The update key is never in it. |
| 0.22.0 | Gems and gear for each stage | Shared builds often hold several gem and item sets for different levels. The app only uses the one the author left open, so early gem steps can come from the endgame setup. | The sets an author made for a level are used at that level. |
| 0.23.0 | Loot filter for your build | Good drops for your build are easy to miss. | The app saves a filter that highlights the bases, uncut gems and runes your build needs at your level. First check: whether it can sit on top of a filter you already use, which the app must never replace. |
| 0.24.0 | Run history | You cannot see where the time went. | Time in each act and zone, deaths, and a comparison with your last character. |
| 0.25.0 | Play in any language | Level-ups and rewards are recognised by their English text, so the app cannot follow those in another language. | Tested log samples in every language the game has, or a clear message where one is not supported. |
| 0.26.0 | After the campaign | Reward steps end with the campaign and the second ascendancy trial. | The third and fourth trials and the last passive points are steps too. |
| 0.27.0 | Release candidate | Everything in the list below is finished, and only fixes go in after this. | The list below is complete. |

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

### Not possible within the rules today

- **Loading your character straight from your account.** Grinding Gear Games is not accepting new apps for that at the moment. When it does, this app should apply, because that is the way to get gear and gems without a manual import. Until then, saving the character in Path of Building stays the way to do it.
- **Making Path of Building import by itself.** Only its own buttons start an import. Using it to fetch characters for this app would go against the rule of one product for each registered app.
- **Seeing your gear or stash as you play.** The log does not hold it, and reading it from the game is forbidden.

## Ready for the public

- [ ] Played through with the real game on Windows: the log, the next step, the overlay, and clicks passing through it
- [ ] The same on Linux, with KDE, GNOME and Steam's Gamescope
- [ ] The game runs as smoothly with the app and overlay open as without them
- [ ] The game's Build Planner opens the file the app saves
- [ ] One release updated itself to the next, on both systems
- [ ] A way back from a bad release
- [ ] A licence for the code, and the licences of everything the app includes
- [ ] Windows files signed, or the warning explained with a picture
- [ ] The update key step gone, which happens once the repository is public
- [ ] No private details anywhere in the repository's history, which needs a fresh public repository: this one stays private ([#86](https://github.com/Sinoffate/POE2-AutoBuild/issues/86))
- [ ] A page for reporting bugs and one for reporting security problems
- [ ] Once the repository is public: the Feedback page and the Readme no longer say that sending feedback needs access
- [ ] Build sites are fine with the app loading from them

## Decisions for Sinoffate

None of these block the next features.

1. **When to go public.** It ends the update key step and makes GitHub Actions free. This repository is not made public itself: a new one with a cleaned history takes its name, by the plan in [#86](https://github.com/Sinoffate/POE2-AutoBuild/issues/86). On that day no pull request is open and no release is building.
2. **Which licence.** MIT is the simplest and matches Path of Building.
3. **Whether to pay for Windows signing.** Without it, Windows warns people the first time they open the app.

## After 1.0

Ideas that are not approved yet are in [the ideas list](IDEAS.md).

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
