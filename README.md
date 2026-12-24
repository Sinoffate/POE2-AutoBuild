# POE2 AutoBuild

A live Path of Exile 2 build guide and in-game overlay. It follows your character while you play and always shows the exact next step: which passive node to take, which gem to cut, and which campaign reward to pick up.

It works with any build for any class. A Whirling Blades Infiltrator is included as a sample.

> Its main features have been tried with the real game on Windows. On Linux it has only been tested with simulated game sessions, and [you can help](https://github.com/Sinoffate/POE2-AutoBuild/issues/12). The [roadmap](docs/ROADMAP.md) shows what comes next.

![The guide window: the next step, the nodes to take in order, and a close-up of the tree](docs/guide.png)

![The overlay's cards: the next step, and what a copied ring would change](docs/cards.png)

![The overlay on a stand-in for the game's passive tree: a box around the next node](docs/overlay.jpg)

## What it does

- **Guide window and overlay at the same time.** Both show the same step and change together.
- **Follows you live.** Level, zone, passive points and campaign rewards come from the log file the game already writes. It knows the words for level-ups and rewards in every language the game has on Steam, but other languages than English were only tried with made-up lines. The app itself is in English, and so are the texts it needs for copied items and searches.
- **Any build.** Builds are pulled from build sites when the app opens, at most every six hours, and whenever you press Check now. You can also add one yourself from a link, an export code or a saved file.
- **Tells you what a build needs before you follow it.** The list says which levels each build is for and what its uniques cost at least. Its Details page has the stages the author made and every unique with its price. What the author does not say is shown as not known.
- **Tells you about a newer version of your build.** When its author lists one, the Builds page and the next steps say so, and you can compare the two. The app never switches by itself, and says nothing when it is not sure that it is the same build.
- **Uses the gems and gear for your level.** When an author made several sets for different levels, the gem steps, the Gear page, item comparison and search text use the one named for your level. You can choose another on the Builds page, and the app remembers it.
- **Says what a passive does for you.** Rest the pointer on a passive on the map, and its tooltip shows how your damage, life and defences would change with it, in percent. For one further away it counts the way there and says how many points that is. For one you have, it shows what you would lose. It uses the character you last saved in Path of Building, and says how old that save is.
- **Compares two builds.** A build's Details page puts it next to the one you follow. It says how many refunds a switch takes, what they cost in gold at your level, and in which order to refund and take passives so that you refund as few as possible.
- **Lets you change a build.** Click a passive of the route on the Passive tree page to skip it. The app makes your own copy, with the author still named, and the original stays as it is. If that cuts off other passives, the app names them and offers the way around that costs the fewest points. On the Gems page, press Change a gem to use another skill or support. On an item's page, press Change this item to wear a unique or another base. Every change can be undone by itself, or all at once.
- **Shows your build in the game's own Build Planner.** One click saves the build you follow as a file the game can open, so the game outlines its nodes on the real tree.
- **Makes a loot filter for your build.** It highlights the bases, uncut gems and runes your build needs at your level, on top of the filter you already use. It hides nothing and never changes your own filter. Save it once, and it keeps up with your level, your build and the gems you still need. The game loads a new version when you type `/reloaditemfilter` in its chat. The overlay says when there is one, and Alt+Shift+F copies the command.
- **Warns quietly.** A line in the list says when a zone is so far from your level that you get less experience, and when your next gem or item needs more Strength, Dexterity or Intelligence than you have. The attributes need a character saved in Path of Building.
- **Shows where the time went.** The Run history page has your time and deaths in each act and area, and compares them with your last character. Time with the game closed or in the character selection does not count. Deaths are only counted when the game is in English.
- **Says what your build was missing when you die.** One quiet line shows for a while on the overlay and the Next steps page: how many levels you were below the zone, fire, cold or lightning resistance under 75% from level 45 on (33 in hardcore), or a gem you could already use. It shows nothing when nothing is missing. Resistances come from your character in Path of Building, and the line says how old that is. Gems need that too, or the ones you ticked in the app. It needs the game in English.
- **Keeps your own notes.** Write one for a zone, a level or a gear slot. It shows in the guide and on the overlay when you are in that zone, at that level, or compare an item for that slot. Your notes stay on your computer.
- **Remembers the build of each character.** Play another character and its build comes back, with the gems and gear you chose there. Save characters and their builds as a group, and switch all of them with one click. If you delete a build that one of them has, it shows as missing until you pick another.
- **Picks up where you left off.** It opens on the page, character and map view you had, shows your character right away and reads only what is new in the log. Your character stays even if the game's log is deleted.
- **Helps you find gear.** Click a gear slot to see what your build wants there. One button opens the official trade site in your browser with the search filled in, for your league. You can also search for any unique, base or stat. The flasks and charms a build uses have slots too.
- **Helps you craft.** The page of a gear slot names the base to start from, the modifiers to aim for at your level, and the steps and currency to get there. It uses alloys and Perfect Essences where nothing else gives what your build asks for, and warns when your saved character lacks the attributes for the base. It also says when to stop and buy one instead. Under Going further it explains locking, swapping and removing modifiers, corrupting, and which runes give what your build asks for. It never shows odds, because the game data does not have them. The steps have not been tried in the real game yet.
- **Stays out of the way of menus.** The card on the overlay sits between the game's side menus. If you put it elsewhere, or your screen is too narrow for that, it moves aside while your pointer rests where a menu opens.
- **Goes away with the game.** The overlay leaves the screen when you close the game and comes back when you start it. Its switch stays as you set it.
- **Compares items.** Press Ctrl+C on an item in the game, and a small card next to it says whether to swap it in and what it does to your damage and defences. This works with the overlay off too. Copy several for the same slot, and the card names the one with the most damage. To tell the app what you wear, open your inventory and press Ctrl+C on each worn item once. The app knows the slot from where the pointer is. The Gear page has the full list. The damage is that of the whole rotation the build tells you to use, with your flasks: the build's own steps, or else the skills its author marked for Full DPS in Path of Building. "What counts for damage" on the Gear page names every skill, and lets you change the skills, how often each is used, the flasks and the conditions. A bar beside each change shows how large it is, to the right for better and to the left for worse. A switch in Settings leaves the bars out.
- **Works with a controller, through Steam.** Turn on "I play with a controller" in Settings. It lists the keys to give to buttons in Steam's controller settings, to hide the overlay, mark a step done or compare an item. The answer about an item then shows low in the middle of the screen, because the mouse pointer is not at the item. To tell the app what you wear, give Alt+Shift+W to a button too. The app itself does not read the controller, so this needs Steam. It has not been tried with a real controller yet.
- **Checks a gem.** Press Ctrl+C on a skill or support gem, and the card says whether your build uses it, from which level or in which gem set, and whether it is better than yours in level and quality. Yours comes from your character saved in Path of Building. The supports in a gem are not counted, because the game's text does not name them. It needs the game in English, and has not been tried in the real game yet.
- **Checks a waystone.** Press Ctrl+C on a waystone and the card next to it lists the modifiers that are dangerous for your build, and why, such as a low resistance. It goes by your character saved in Path of Building, or else by the numbers of the build you follow. It also names the modifiers it does not know, and those your build does not show the danger of. It needs the game in English, and has not been tried in the real game yet.
- **Checks a tablet.** Press Ctrl+C on a tablet and the card says what it adds, how many maps it is still good for, which modifiers make the map harder, and which do less than they seem to. It also names the modifiers it does not know. It needs the game in English, and has not been tried in the real game yet.
- **Says what currency and runes are worth.** Press Ctrl+C on currency, a rune, an essence or anything else in a stack, and the card next to it gives the price of one and of the whole stack. It uses the prices the app loads from this repository, and says how old they are. It works in every language of the game that the app reads. Solo self-found hides it. It has not been tried in the real game yet.
- **Helps you see what an item is worth.** Press F7 while the overlay shows a copied item. The official trade site opens in your browser with similar items filled in. The app says what it looks for, and leaves the prices to the site.
- **Finds what to improve next.** Open What to improve next from the Next steps page and press the button. The app tries one change at a time on your character as saved in Path of Building: the gear, gem levels and supports your build wants, and its next passives. The changes that help most are on top, each with what to do and what it does to your damage and defences. Low resistances and empty slots come first. It takes a minute or two, shows results as they come, and you can stop it. It only runs when you press the button.
- **Finds what you need at vendors and in your stash.** A button on the Gear page copies a search text for your build, or for one slot. You paste it into the game's own search box, and matching items light up. It needs the game in English.
- **Lists what to buy.** The shopping list, which opens from the Gear page, has the uniques, runes and other items your build still needs, the cheapest first, with a button for each that opens its search on the official trade site. What your Path of Building save shows you wearing is not on it, and you can tick off the rest. The app buys nothing.
- **Links the apps of a party.** This is new. Up to six friends see each other's level, zone, next step and what their builds still need, and your loot filter can mark what the others need, each in a colour of their own. One of you runs [a small server](docs/PARTY-SERVER.md) on Linux or in a container, and the others only need the party code. What you share is encrypted, so the server cannot read it. So far it has only been tried on one computer, not between homes over the internet and not in the real game.
- **Fits how you play.** Settings has two switches. Solo self-found hides the market and prices, and shows how to craft an item instead. Hardcore warns earlier: about a zone 3 levels above you, and about low resistances from level 33 instead of 45. Those two numbers are our own judgement. They have not been tried in the real game yet.
- **Leads you through Act 1.** It says what to do in the zone you are in and where to go next, and marks what is optional. The game's log only names the zone, so press Done when you have done it. The other acts follow later. This has not been tried in the real game yet.
- **Leads you through the Fortress.** After the campaign it names the next map to run, up to your first Atlas points and then to the Arbiter of Ash and the Arbiter of Divinity. It says what to do in each map, which waystone tier it needs, and which keys open the bosses. The game's log names the map, but not whether you finished it, so press Done if the app is behind. This has not been tried in the real game yet.
- **Prepares you for bosses.** Before the boss at the end of each act, it says which damage to expect, which resistance to raise and what to avoid. The advice comes from guides and game data, and has not been tried against the bosses.
- **One search for everything.** Press Ctrl+F in the app's window, or click the magnifier next to your build. It finds gems, passives, uniques, campaign zones, builds and pages by name, forgives small typing mistakes, and puts what your build uses first. Enter goes there, or shows what it is when no page does. Nothing you type is sent anywhere.
- **Prepares you for ascendancy trials.** Before each one it names the key you need and where to get it, what ends a run, and what to bring, going by the character you saved in Path of Building. It warns that a key of too low a level starts a run but gives no points. The advice comes from guides and game data, and has not been tried in the real game yet.
- **Hides your names for streams.** One switch in Settings, or Alt+Shift+S, calls your characters by their class in the app and on the overlay. Files and backups keep the real names, and so does what you typed yourself.
- **Easy to read.** Settings has a text size, a stronger contrast, and colours and shapes that colour-blind players can tell apart.
- **Opens with the game, if you want.** Turn it on in Settings, and the app opens by itself when Path of Exile 2 starts.
- **Ready in three steps.** The first start finds the game's log, lets you pick a build and shows the overlay so you can place it. You can skip any step, and open it again from Settings.
- **Moves with you.** Settings can save your builds, ticked steps, worn items and settings as one file, and load it on another computer.
- **Says what draws it.** Settings names your graphics card. If your processor has to draw instead, which can slow the game, it says so and what usually fixes it.
- **Updates itself** from this repository's releases.
- **Patch notes in one place.** One page lists what each version of the app changed, and Grinding Gear Games' posts about the game by title and date. Clicking a post opens it in your browser. The list comes from Steam, which does not have every patch, so a button opens the official patch notes.
- **Takes your feedback.** Write an idea or a problem on the Feedback page, and your browser opens a filled-in issue on GitHub for you to send. You need a GitHub account.

## Principles

1. **Native on every system.** One Rust program that compiles for Windows, macOS and Linux. No Electron, no bundled browser and no web view. Windows and Linux are built and tested automatically. macOS is supported in the code, but you build it yourself.
2. **Any build.** Nothing in the app depends on one class or skill. The sample build is data, like every other build.
3. **Safe for your account.** It never reads the game's memory, looks at the screen, changes the game's own files or sends input to the game. [What it reads and writes](#what-the-app-reads-and-writes) is listed below.
4. **Yours alone.** No account, no tracking and no ads, ever. No server either, unless you join a party, and then it is one that you or a friend runs. It does not need Claude or any other service to run.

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
- **A copy of these** from the save before, used if a file is damaged.
- **`notes.json`:** the app's patch notes, and a copy of Steam's list with titles, dates and links only.
- **`prices.json`:** the prices it loaded last.
- **`crash.json`:** only if the app stopped because of a mistake in it: when, where in its code, and the problems it showed before that. The next start offers a report with it, and the file is deleted once you save that or decline.
- **`update.json` and the folder `before-update`:** after an update, the version you had before, its checksum, and your `state.json` and `log.json` as that version left them. An earlier version uses those if it cannot read what a later one saved. When a version did not start, what it had saved is set aside there too, as `left-state.json` and `left-log.json`. The next update replaces them.
- **`party.json`:** only while you are in a party: its keys, who is in it, what the others shared last, the name and colour you chose, and the server's address and start key if you entered them. On Linux only you can read it. Whoever has this file can read what is shared with you and pose as you, so don't pass it on. Its keys and addresses are never in another file, and none of it is in a backup or a problem report. If you have saved a loot filter, it gets the members' names in its comments and what they need in its rules as you play, unless you turn off marking for the party. Think of that before you pass the filter on. What is written while names are hidden has "Member 1" instead, but a filter from before keeps the names until something else in it changes. Leaving the party deletes it once the server knows.
- **`before-backup.json`:** only after you load a backup: what you had before it, so that you can swap back.

To clear `log.json`, the character you chose, the items you marked as worn, and the page and map view, press Forget on the Settings page. That also deletes `crash.json`, `before-backup.json` and the saved data in `before-update`. It also clears which build each character follows. Your groups stay, with the names of the characters in them. Your notes stay. Steps you ticked stay too, and they are saved under your character's name.

When you ask for it, it also saves one file, `POE2 AutoBuild.build`, in the `BuildPlanner` folder that the game provides for builds from other apps.

A loot filter is saved the first time only when you ask for one too, as `POE2 AutoBuild.filter` next to your other filters. After that the app brings this one file up to date while you play, at most once a minute, until you delete it or turn off "Keep it up to date as I play" on the Builds page. To put it on top of the filter you use, the Builds page lists the names of your filters. The app reads the one you choose and never changes it.

Open when the game starts is off until you turn it on, and needs no administrator rights. It adds one entry, POE2 AutoBuild, to the programs that start when you sign in: in Task Manager under Startup apps on Windows, and in `~/.config/autostart/poe2-autobuild.desktop` on Linux. Turning it off removes the entry, and the helper ends within 10 seconds. Turn it off before you delete the app. Window managers without autostart of their own, such as Hyprland and Sway, need `dex -a` or a line that runs `poe2-autobuild --wait-for-game`.

**A backup** is also written only when you ask for one, to a file you choose. It holds your settings, added builds, the sets you chose for them, what you set for the damage, ticked steps, worn items, your own notes, the build of each character and your groups, to keep or to load on another computer. Ticked steps, worn items and groups are kept by character, so the names of your characters are in it. It never has anything else the log said, characters from Path of Building, or a path on your computer. A backup is checked before it is loaded, and the app asks before it replaces anything.

**A problem report** is written only when you ask for one, to a file you choose. Settings and the Feedback page have a button for it. It holds the app's version, your system, graphics card and monitors, a few settings, where the game's files were found and the last problems the app showed. It has no names of characters, accounts or party members, no chat, none of your notes and no lines from the game's log, and your home folder is written as `~`. You see the text first and can change it. The app does not send it anywhere.

All of it stays on your computer, except what you share in a party. Without one, the app goes online only to load shared builds, to check for updates and their notes, to load prices from this project on GitHub, and to ask Steam's news service for the posts about Path of Exile 2. It sends Steam nothing about you. It never contacts the trade site itself: a market search is a link that opens in your browser. The prices come from [poe.ninja](https://poe.ninja/poe2/economy). A job in this repository collects them every six hours, so your computer never contacts poe.ninja either. Feedback is a link too. It carries what you wrote, the app's version, the name of your system and the name of your graphics card, and nothing else.

**In a party** the app also keeps one connection open, to the server that the party's owner chose. It shares the name and colour you picked, your level, your zone, your next step, and the gems, uniques, runes and base items your build still needs. It does not share the name of your character, your build, your log or your notes. Only the members can read it, because it is encrypted before it leaves your computer. The server sees your internet address, when you are connected, and which connections belong to one party. The other members do not see your address. The server's address is in every party code, so whoever runs one at home shows theirs to everyone who has the code. [How a party stays secure](docs/PARTY-SECURITY.md) has all of it, and [how to run a server](docs/PARTY-SERVER.md) is written down too.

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
