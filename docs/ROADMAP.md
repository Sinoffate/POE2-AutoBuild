# Roadmap

Where the app is going, and what has to be true before a public 1.0. One feature is worked on at a time, each on its own branch and pull request. The order can change after each merge. Versions are plans, not promises.

**Now:** 0.1.0 is out, with the guide window, the overlay, builds from build sites and automatic updates.
**Game data:** Path of Exile 2 1.0. On December 23, 2026 the nodes and every connection in the tree matched the newest Path of Building data.

## Before 1.0

| Version | Feature | Why it matters | Done when |
| --- | --- | --- | --- |
| 0.1.1 | Stop reading the game's settings file | Grinding Gear Games allows apps to read the log, but forbids apps that interact with game files. The app only reads this file to find the passive tree key, so choosing the key in the app is the safer way. | The app opens no game file except the log. |
| 0.2.0 | Show the build in the game's own Build Planner | The game can outline a build's nodes on its own tree, from a file in a folder it provides for this. That needs no lining up, and it should not depend on the window mode the way the overlay does. | One click puts the followed build in that folder, and the real game loads it. |
| 0.3.0 | Keep up with game patches | Tree, gem and reward data is built into the app, and nothing in the repository can rebuild it yet. A patch that changes the tree would make the next step wrong. | One command rebuilds the data, a scheduled check reports when it is out of date, and the app shows which patch it is for. |
| 0.4.0 | First start and problem reports | A new player should get from download to a live next step without the Readme. If the app fails, there is nothing to send with a report today. | A short setup finds the log, picks a build and checks the overlay. The app can save a report with no names or chat in it. |
| 0.5.0 | Gems and gear for each stage | Shared builds often hold several gem and item sets for different levels. The app only uses the one the author left open, so early gem steps can come from the endgame setup. | The sets an author made for a level are used at that level. |
| 0.6.0 | Play in any language | Level-ups and rewards are recognised by their English text, so the app cannot follow those in another language. | Tested log samples in every language the game has, or a clear message where one is not supported. |
| 0.7.0 | After the campaign | Reward steps end with the campaign and the second ascendancy trial. | The third and fourth trials and the last passive points are steps too. |
| 0.9.0 | Release candidate | Everything in the list below is finished, and only fixes go in after this. | The list below is complete. |

## Ready for the public

- [ ] Played through with the real game on Windows: the log, the next step, the overlay, and clicks passing through it
- [ ] The same on Linux
- [ ] One release updated itself to the next, on both systems
- [ ] A way back from a bad release
- [ ] A licence for the code, and the licences of everything the app includes
- [ ] Windows files signed, or the warning explained with a picture
- [ ] The update key step gone, which happens once the repository is public
- [ ] No private details anywhere in the repository's history
- [ ] A page for reporting bugs and one for reporting security problems
- [ ] Build sites are fine with the app loading from them

## Decisions for Sinoffate

None of these block the next features.

1. **When to make the repository public.** It ends the update key step and makes GitHub Actions free, but everyone can see the code and its history.
2. **Which licence.** MIT is the simplest and matches Path of Building.
3. **Whether to pay for Windows signing.** Without it, Windows warns people the first time they open the app.

## After 1.0

- A Mac download. The game has run on macOS since its 1.0, and the app's code supports it, but releases leave it out for now.
- More build sites, where their rules allow it.
- Comparing two builds, or moving from one to another with the fewest refunds.
- Gear checks for every slot, not only weapons.

## Rules every feature follows

- Native on every system, with no Electron and no web view.
- Works for any build and any class.
- Never reads the game's memory, changes the game or sends it input.
- Says what was tested with the real game and what was only simulated.
