# POE2 AutoBuild

A live Path of Exile 2 build guide and in-game overlay. It follows your character while you play and always shows the exact next step: which passive node to take, which gem to cut, and which campaign reward to pick up.

It works with any build for any class. A Whirling Blades Infiltrator is included as a sample.

> Its main features have been tried with the real game on Windows. On Linux it has only been tested with simulated game sessions, and [you can help](https://github.com/Sinoffate/POE2-AutoBuild/issues/12). The [roadmap](docs/ROADMAP.md) shows what comes next.

![The guide window: the next step, the nodes to take in order, and a close-up of the tree](docs/guide.png)

![The Gear page: what the build wants in each slot, and the shopping list](docs/gear.png)

![The overlay's cards: the next step, and what a copied ring would change](docs/cards.png)

![The overlay on a stand-in for the game's passive tree: a box around the next node](docs/overlay.jpg)

## What it does

What has not been tried with the real game yet is marked with a star (\*). It was tested with made-up game sessions.

**While you play**

- **Always shows the next step**, in a window and in an overlay over the game, both at once. Level, zone, passive points and rewards come from the log file the game already writes.
- **Leads you through Act 1\*** zone by zone and marks what is optional. The log only names the zone, so you press Done yourself. The other acts follow.
- **Leads you to your first Atlas points\*** after the campaign: the next map to run, what to do in it and the waystone tier it needs. The log names the map, not whether you finished it, so press Done if the app is behind.
- **Prepares you** for the boss of each act\*, for the ascendancy trials\* and for maps\*: what to expect, what to bring and what you still lack.
- **Warns quietly** when a zone is far from your level, when your next gem or item needs more attributes, and after a death\* says what your build was missing.
- **Stays out of the way.** Clicks go through the overlay, its card keeps clear of the game's menus, and it leaves the screen when you close the game.

**Your build**

- **Any build for any class.** Popular builds come from build sites. You can add your own from a link, an export code or a file. The authors are always named.
- **Says what a build needs before you follow it:** its levels, what its uniques cost, and what switching to it would refund.
- **Uses the gems and gear for your level** when the author made several sets, and tells you when the author has a newer version.
- **Lets you change a build.** Skip a passive, swap a gem or an item. That makes your own copy, and every change can be undone. One button copies it as a Path of Building code for a friend, with the author named.
- **Shows it in the game.** One click puts the build into the game's own Build Planner. Another makes a loot filter on top of yours, which keeps up with your level.
- **Remembers the build of each character,** and saves groups of characters to switch all at once.

**Gear and gems**

- **Press Ctrl+C on something in the game,** and a card next to it answers:
  - Gear: whether to swap it in, and what it does to your damage and defences.
  - A gem\*: whether your build uses it, and whether it is better than yours.
  - A waystone\* or a tablet\*: which modifiers are dangerous or do less than they seem to.
  - Currency, runes and other stacks\*: what they are worth.
  - In a party\*: which friend's build still needs it, in their colour.
- **What to improve next\*** tries changes to your gear, gems and passives, and puts the ones that help most on top. It runs only when you press the button, for a minute or two.
- **What a passive does for you\*** shows when you rest the pointer on it.
- **Finding gear.** A shopping list\* with the cheapest first and what got cheaper or dearer in the last week, searches on the official trade site filled in for you, and a search text for vendors and your stash. The app buys nothing.
- **Crafting steps\*** for each slot, with the base, the modifiers to aim for and when to stop.

**With others and for you**

- **Parties of up to six.** Friends see each other's level, zone, next step and needs, and your loot filter can mark what the others need. One of you hosts it with a click in the app, on Windows or Linux, or runs [a small server](docs/PARTY-SERVER.md) that is always on. Neither can read what is shared between the others. It has only been tried on one computer so far, not between homes over the internet and not in the real game.
- **One search for everything:** press Ctrl+F.
- **Your character over time\*.** Your damage, life and resistances at each save in Path of Building as small graphs, and what you changed in between, so you see what helped.
- **Notes and history.** Your own notes for a zone, a level or a slot\*, and your time and deaths in each area\* and each map\*. The overlay can race you against your last character through the campaign\*.
- **Fits how you play:** solo self-found, hardcore\*, a controller through Steam\*, hidden names for streams, larger text, stronger contrast, and colours for colour-blind players.
- **Looks after itself.** It updates itself and can go back a version, opens with the game if you want, and saves everything as one backup file.

**Good to know**

- Damage, attributes and resistances come from the character you save in [Path of Building](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2). The app says how old that save is.
- The app is in English. It reads the game's log in every language the game has on Steam, but other languages were only tried with made-up lines. Checking gems, waystones and tablets, search texts and counting deaths need the game in English.
- When the app does not know something, such as a modifier or a price, it says so.

## Principles

1. **Native on every system.** One Rust program that compiles for Windows, macOS and Linux. No Electron, no bundled browser and no web view. Windows and Linux are built and tested automatically. macOS is supported in the code, but you build it yourself.
2. **Any build.** Nothing in the app depends on one class or skill. The sample build is data, like every other build.
3. **Safe for your account.** It never reads the game's memory, looks at the screen, changes the game's own files or sends input to the game. [What it reads and writes](#what-the-app-reads-and-writes) is listed below.
4. **Yours alone.** No account, no tracking and no ads, ever. No server either, unless you join a party, and then it runs in the app of the friend who hosts, or on a server that one of you runs. It does not need Claude or any other service to run.

## What the app reads and writes

- **The game's log file**, `Client.txt`, for your level, zone, passive points and rewards. Chat lines are thrown away as they are read.
- **Characters you save in Path of Building**, if you use it. The app holds a copy of its calculation, which works out what a copied item does to your damage and defences. That part runs on its own and can reach neither your files nor the network.
- **Steam's list of library folders**, to find where the game and its log are.
- **While the overlay or the comparing of items is on:** the title of the window in front, where the pointer is when you copy an item, spend a point or use a shortcut, whether it is still near the copied item, and whether a few keys are down or were pressed a moment ago (your passive tree key, the key for an item's worth, Esc, Enter, C and Ctrl). With the overlay on, also on which side of the screen the pointer rests, if the card has to move aside for menus. The keys and the pointer are only checked while the game is in front. While another window is, the app looks at the names of the running programs instead, every 10 seconds on Windows and every 5 on Linux and a few times more often right after the game was in front, so that the overlay goes away when you close the game. Comparing is on until you turn it off on the Settings page.
- **The clipboard, once each time you press Ctrl+C in the game**, with the overlay on or off. The game puts the item under your pointer there, and the app compares it with what you wear, checks it if it is a waystone, a tablet or a gem, or says what it is worth if it is currency or a rune. Text that is not an item is dropped at once. You can turn this off on the Settings page.
- **The names of the running programs, also if you turn on Open when the game starts.** A small helper then starts when you sign in. It looks at the names every 10 seconds on Windows and every 5 on Linux, and opens the app when the game is there. It never opens the game's process. It has no window, does not go online and takes about 0.002% of one processor core on Linux. Path of Exile 1 has the same name, so the app opens for it too.

It writes to a folder of its own, which updates leave alone:

- **`state.json`:** your settings, your builds, the page and map view you had open, the size and place of the window, the character you chose, steps you ticked, items you marked as worn, characters from Path of Building and which of yours each one is.
- **`log.json`:** what it read from the game's log, so that it can go on from there. These are level-ups, zones, deaths, passive points, rewards, and when nobody was playing. Lines about level-ups and deaths have the names of your characters and of people you play with in them, so this file does too. The Run history page is made from it. Chat is never in it.
- **`my-notes.json`:** the notes you write yourself. They have a file of their own, so that going back to an earlier version of the app does not lose them.
- **`characters.json`:** which build each of your characters follows, and your groups. It has the names of your characters in it. It is a file of its own for the same reason.
- **`copies.json`:** what your own copies of builds were made from, and what you changed in them. It is a file of its own for the same reason.
- **`exports.json`:** the Path of Building codes that you added builds from, so that a copy you share has all that the author put in. It goes when you remove the build and your copies of it, and it is not in a backup.
- **`over-time.json`:** the numbers of each character at each save in Path of Building, and its passives, gems and the names of its gear at that time, at most 60 saves for each. It has the names of your characters in it, but no path to a save. It is a file of its own for the same reason.
- **A copy of these** from the save before, used if a file is damaged.
- **`notes.json`:** the app's patch notes, and a copy of Steam's list with titles, dates and links only.
- **`prices.json`:** the prices it loaded last.
- **`crash.json`:** only if the app stopped because of a mistake in it: when, where in its code, and the problems it showed before that. The next start offers a report with it, and the file is deleted once you save that or decline.
- **`update.json` and the folder `before-update`:** after an update, the version you had before, its checksum, and your `state.json` and `log.json` as that version left them. An earlier version uses those if it cannot read what a later one saved. When a version did not start, what it had saved is set aside there too, as `left-state.json` and `left-log.json`. The next update replaces them.
- **`party.json`:** only while you are in a party: its keys, who is in it, what the others shared last, the name and colour you chose, and the server's address and start key if you entered them. On Linux only you can read it. Whoever has this file can read what is shared with you and pose as you, so don't pass it on. Its keys and addresses are never in another file, and none of it is in a backup or a problem report. If you have saved a loot filter, it gets the members' names in its comments and what they need in its rules as you play, unless you turn off marking for the party. Think of that before you pass the filter on. What is written while names are hidden has "Member 1" instead, but a filter from before keeps the names until something else in it changes. Leaving the party deletes it once the server knows.
- **The folder `party-server`:** only while you host a party: the server's keys, the list of members and the sealed messages that wait for them. On Linux only you can read it. It is never in a backup or a problem report, and it goes when the party ends.
- **`before-backup.json`:** only after you load a backup: what you had before it, so that you can swap back.

To clear `log.json`, the character you chose, the items you marked as worn, and the page and map view, press Forget on the Settings page. That also deletes `crash.json`, `before-backup.json` and the saved data in `before-update`. It also clears which build each character follows, and their numbers over time. Your groups stay, with the names of the characters in them. Your notes stay. Steps you ticked stay too, and they are saved under your character's name.

When you ask for it, it also saves one file, `POE2 AutoBuild.build`, in the `BuildPlanner` folder that the game provides for builds from other apps.

A loot filter is saved the first time only when you ask for one too, as `POE2 AutoBuild.filter` next to your other filters. After that the app brings this one file up to date while you play, at most once a minute, until you delete it or turn off "Keep it up to date as I play" on the Builds page. To put it on top of the filter you use, the Builds page lists the names of your filters. The app reads the one you choose and never changes it.

Open when the game starts is off until you turn it on, and needs no administrator rights. It adds one entry, POE2 AutoBuild, to the programs that start when you sign in: in Task Manager under Startup apps on Windows, and in `~/.config/autostart/poe2-autobuild.desktop` on Linux. Turning it off removes the entry, and the helper ends within 10 seconds. Turn it off before you delete the app. Window managers without autostart of their own, such as Hyprland and Sway, need `dex -a` or a line that runs `poe2-autobuild --wait-for-game`.

**A backup** is also written only when you ask for one, to a file you choose. It holds your settings, added builds, the sets you chose for them, what you set for the damage, ticked steps, worn items, your own notes, the build of each character, your groups and the numbers of your characters over time, to keep or to load on another computer. Ticked steps, worn items, groups and numbers are kept by character, so the names of your characters are in it. It never has anything else the log said, your saves from Path of Building themselves, or a path on your computer. A backup is checked before it is loaded, and the app asks before it replaces anything.

**A problem report** is written only when you ask for one, to a file you choose. Settings and the Feedback page have a button for it. It holds the app's version, your system, graphics card and monitors, a few settings, where the game's files were found and the last problems the app showed. It has no names of characters, accounts or party members, no chat, none of your notes and no lines from the game's log, and your home folder is written as `~`. You see the text first and can change it. The app does not send it anywhere.

All of it stays on your computer, except what you share in a party. Without one, the app goes online only to load shared builds, to check for updates and their notes, to load prices from this project on GitHub, and to ask Steam's news service for the posts about Path of Exile 2. It sends Steam nothing about you. It never contacts the trade site itself: a market search is a link that opens in your browser. The prices come from [poe.ninja](https://poe.ninja/poe2/economy). A job in this repository collects them every six hours, so your computer never contacts poe.ninja either. Feedback is a link too. It carries what you wrote, the app's version, the name of your system and the name of your graphics card, and nothing else.

**In a party** the app also keeps one connection open, to the server that the party's owner chose. It shares the name and colour you picked, your level, your zone, your next step, and the gems, uniques, runes and base items your build still needs. It does not share the name of your character, your build, your log or your notes. Only the members can read it, because it is encrypted before it leaves your computer. The server sees your internet address, when you are connected, and which connections belong to one party. The other members do not see your address. The server's address is in every party code, so whoever runs one at home shows theirs to everyone who has the code.

**If you host a party,** the app takes connections from the network on one port, 7777 unless you choose another, while it is open and until you turn hosting off or end the party. Without that it takes none. Your address is in the party code, so everyone who has the code knows it. It never changes your firewall. Only when you click "Ask my router", it asks the router in your home network to open that port to the internet, for as long as you host. It does that again without a click only if you turn that on, and only with the same router. [How a party stays secure](docs/PARTY-SECURITY.md) has all of it, and [how to run a server](docs/PARTY-SERVER.md) is written down too.

## Install it

Download the file for your system from the [newest release](https://github.com/Sinoffate/POE2-AutoBuild/releases/latest) and take the app out of it. The app is one file with nothing to install. Keep it in a folder of your own, not in Program Files, so that it can update itself.

- **Windows:** the download ends in `windows-x64.zip`. Open `poe2-autobuild.exe`. The app is not signed, so Windows may warn you the first time. Choose More info, then Run anyway.
- **Linux:** the download ends in `linux-x64.zip`. Run `poe2-autobuild`. On a Wayland desktop it needs XWayland, which KDE and GNOME already have. See [Arch Linux](#arch-linux) for what a system you put together yourself may lack.
- **macOS:** build it yourself, as below. It does not update itself.

The download's name has the version in it, such as `poe2-autobuild-v0.2.0-windows-x64.zip`. The app itself does not, because it updates in place and your shortcuts keep working. It shows its version at the bottom of the side panel and, on Windows, in the file's Properties under Details.

### Arch Linux

A computer that already runs the game has most of what the app needs. This adds the rest, and skips what is there:

```
sudo pacman -S --needed libx11 libxcursor libxi libxkbcommon-x11 libglvnd
```

With only a window manager, such as Hyprland or Sway, you may also need these. KDE and GNOME have them.

| Package | For |
| --- | --- |
| `xorg-xwayland` | Starting the app on a Wayland desktop |
| `xdg-desktop-portal-gtk` or `zenity` | Choosing a file. You can do without it when the game's log is found by itself |

The app finds the game in any Steam library, also with Steam from Flatpak, and in the usual folders of Wine, Lutris and Bottles. If it does not, choose `Client.txt` yourself in Settings. The overlay needs the game to run through XWayland, so do not turn on Proton's own Wayland mode (`PROTON_ENABLE_WAYLAND=1`).

### Updates

The app checks this repository's releases when it opens and every four hours. It downloads a new version, compares it with the checksum GitHub publishes, checks the signature that shows this project made it, makes sure it starts, and puts it in place. You get the new version the next time you open the app, or right away with the Restart button. Your builds and settings stay.

The app keeps the version it replaced, and only that one. If the new one gives you trouble, press Go back on the Updates page. The version you left is not installed again by itself, but the next one is. If a new version closes within 10 seconds of opening, or never shows its window, twice in a row, the third time you open the app the version before it comes back by itself and says so. Going back only uses the copy that the app made and compares it with its checksum first.

## Build and run it

You need [Rust](https://rustup.rs) 1.95 or newer. Then, in this folder:

```
cargo run --release
```

On Linux the app uses X11, which also works on a Wayland desktop through XWayland, where the game itself runs. Without XWayland it does not start, and says so in the terminal. It needs `libxkbcommon-x11`, which most desktops already have.

Run the tests with `cargo test`.

Rebuild the game data after a patch with `cargo run -p game-data`, which takes it from Path of Building. Add `-- --check` to only compare, and `-- --patch 1.0.1` for a patch without a new tree version of its own. The project does that check once a day, and opens an issue labelled `game-data` when the data is out of date. After a new patch, that issue also names what is typed by hand, such as the current league. The damage calculation is updated on its own, with `cargo run -p game-data -- --engine` and a release of Path of Building such as `v0.27.0`. The same daily check opens an issue labelled `engine` when there is a newer one.

| Folder | What is in it |
| --- | --- |
| `core/` | Everything that decides the next step: game data, log reading, Path of Building import, route planning and overlay placement. It has no window code, so all of it can be tested. |
| `app/` | The guide window and the overlay. The few things that differ between systems are in `app/src/platform.rs`. |
| `tools/data/` | The program that rebuilds the game data in `core/data/`. |
| `tools/pictures/` | The program that rebuilds `app/pictures.bin`, the pictures the app shows, from Grinding Gear Games' official tree export and `assets/symbols/`. |
| `docs/` | The [roadmap](docs/ROADMAP.md), the [ideas list](docs/IDEAS.md) and the [speed measurements](docs/SPEED.md). |
| `assets/` | The Inter font, under the SIL Open Font License, and the app's own symbols for gems, pages and steps. |

`builds/sources.json` lists the pages the app checks for builds. It finds the shared builds linked there and loads them from pobb.in and pob.codes, each one only once. It does not load anything from poe.ninja or Maxroll, because their rules do not allow it. For those, copy the export code and paste it.

## Thanks to the build authors

The builds are the work of the people who made them. The app names the author of each build it lists and links to their guide or video. When it does not know who made a build, it says so.

- [PoE Builds](https://www.poebuilds.cc/poe2) lists the builds and names their authors.
- [pobb.in](https://pobb.in) and [pob.codes](https://pob.codes) host the shared builds.
- The built-in sample follows guides by [Conquest Capped](https://conquestcapped.com/guides/path-of-exile-2/whirling-blades-infiltrator-build/), [Waggle](https://mobalytics.gg/poe-2/builds/waggle-whirling-blades-infiltrator) and [9SKY](https://ninthskygames.com/en/poe2/guides/whirling-blades-infiltrator).
- [Path of Building](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2) is where the game data comes from.

If you made a build and want it left out, open an [issue](https://github.com/Sinoffate/POE2-AutoBuild/issues) with its link, or with your author page to leave out all of yours. It goes in `left_out` in `builds/sources.json`, and the next version no longer lists it.

Set `AUTOBUILD_HOME` to a folder to try the app without touching your own files. It then looks for the game and keeps its settings there.

## Report a bug or a security problem

- **A bug:** fill in the [bug form](https://github.com/Sinoffate/POE2-AutoBuild/issues/new?template=bug.yml). It asks for the problem report that the app can save. Take names out first.
- **A security problem:** do not open an issue. [SECURITY.md](SECURITY.md) says how to report it privately.

## How changes are made

Work is tracked as [issues](https://github.com/Sinoffate/POE2-AutoBuild/issues), so each thing is written down in one place:

| Where | What it holds |
| --- | --- |
| [Ideas list](docs/IDEAS.md) | Ideas that are not approved yet |
| [Roadmap](docs/ROADMAP.md) | The order of approved features, and why |
| Issues | Who is working on what, and what still needs doing |

To take an issue, check that it has no `in-progress` label, add that label, and write in the issue who is working on it. Open a draft pull request early, with `Closes #12` (the issue's number) in its description. Merging it closes the issue. A bug gets a new issue with the `bug` label, which the bug form sets. Feedback sent from the app arrives with the `feedback` label, and is either added to the roadmap or closed with the reason. `needs-owner` marks what waits for a decision or a hands-on try.

Every feature has its own branch and pull request, and is reviewed before it is merged. The pull request says what it does, how it was implemented, its impact on the project and any potential bugs. Nothing is pushed straight to `main`.

Only versions that end in `.0` are released, because each release takes a while to build. Smaller changes are merged as soon as they are ready and reach players with the next release. The branch name says which it is:

| Branch | For | When it is merged |
| --- | --- | --- |
| `feature/v0.2.0-short-name` | A version of its own | Released as 0.2.0, with everything merged since the last release |
| `fix/v0.1.1-short-name`, `feature/v0.1.2-short-name` | A correction or a small addition | Waits for the next release |
| `hotfix/v0.1.1-short-name` | A major bug or a security problem | Released right away |
| `docs/short-name`, `chore/short-name` | Changes players do not notice | No release |

The checks fail if a branch has no version, or if it makes a release and its version is not newer than the last one. If another pull request takes the version first, the next free one is used.

A release lists the titles of the pull requests in it, except `docs/` and `chore/` ones. The app shows that list to players on its Patch notes page, so a title has to say what changed for them. You can also start a release by hand from Actions, Release, Run workflow. The first one in a repository only starts that way, with the version in `Cargo.toml` and the notes in `.github/first-release.md`. A copy you build yourself does not update itself.

---

POE2 AutoBuild is under the [MIT License](LICENSE): you may use, change and share it if you keep the licence text with it.

This product isn't affiliated with or endorsed by Grinding Gear Games in any way. Tree and gem data come from [Path of Building](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2), which is under the MIT License.

The pictures of passives, classes and ascendancies come from Grinding Gear Games' [official tree export](https://github.com/grindinggear/poe2-skilltree-export) and are its property. They are not under this project's licence.
