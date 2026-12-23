# POE2 AutoBuild

A live Path of Exile 2 build guide and in-game overlay. It follows your character while you play and always shows the exact next step: which passive node to take, which gem to cut, and which campaign reward to pick up.

It works with any build for any class. A Whirling Blades Infiltrator is included as a sample.

> This project is being built. Features arrive one pull request at a time, so not everything below is on `main` yet.

![The guide window: the next step, the nodes to take in order, and a close-up of the tree](docs/guide.png)

![The overlay on a stand-in for the game: the same step, with a box around the next node](docs/overlay.jpg)

## What it does

- **Guide window and overlay at the same time.** Both show the same step and change together.
- **Follows you live.** Level, zone, passive points and campaign rewards come from the log file the game already writes.
- **Any build.** Builds are pulled from build sites when the app opens, and whenever you press Check for new builds. You can also add one yourself from a link, an export code or a saved file.
- **Updates itself** from this repository's releases.

## Principles

1. **Native on every system.** One Rust program that compiles for Windows, macOS and Linux. No Electron, no bundled browser and no web view. Windows and Linux are built and tested automatically. macOS is supported in the code, but you build it yourself.
2. **Any build.** Nothing in the app depends on one class or skill. The sample build is data, like every other build.
3. **Safe for your account.** The app reads the game's log file. It never reads the game's memory, looks at the screen, changes game files or sends input to the game.
4. **Yours alone.** No account, no server and no tracking. It does not need Claude or any other service to run.

## Install it

Download the file for your system from the [newest release](https://github.com/Sinoffate/POE2-AutoBuild/releases/latest). It is one file with nothing to install. Keep it in a folder of your own, not in Program Files, so that it can update itself.

- **Windows:** `poe2-autobuild-windows-x64.exe`. The file is not signed, so Windows may warn you the first time. Choose More info, then Run anyway.
- **Linux:** `poe2-autobuild-linux-x64`. Make it executable first with `chmod +x poe2-autobuild-linux-x64`.
- **macOS:** build it yourself, as below. It does not update itself.

### Updates

The app checks this repository's releases when it opens and every four hours. It downloads a new version, compares it with the checksum GitHub publishes, makes sure it starts, and puts it in place. You get the new version the next time you open the app, or right away with the Restart button. Your builds and settings stay.

While this repository is private, the app needs a key to see the releases. You do this once:

1. Open Updates in the app and follow the link to GitHub.
2. Under Repository access, choose Only select repositories, then POE2-AutoBuild.
3. Check that the only permission is Contents, Read-only, and generate the key.
4. Paste it into the app.

The key is kept in your system's password store (Credential Manager on Windows, the Secret Service on Linux) and is only sent to GitHub. It lasts up to a year, and the app tells you when GitHub stops accepting it.

## Build and run it

You need [Rust](https://rustup.rs) 1.95 or newer. Then, in this folder:

```
cargo run --release
```

On Linux the app uses X11, which also works on a Wayland desktop through XWayland, where the game itself runs. It needs `libxkbcommon-x11`, which most desktops already have.

Run the tests with `cargo test`.

| Folder | What is in it |
| --- | --- |
| `core/` | Everything that decides the next step: game data, log reading, Path of Building import, route planning and overlay placement. It has no window code, so all of it can be tested. |
| `app/` | The guide window and the overlay. The few things that differ between systems are in `app/src/platform.rs`. |
| `assets/` | The Inter font, under the SIL Open Font License. |

`builds/sources.json` lists the pages the app checks for builds. It finds the shared builds linked there and loads them from pobb.in and pob.codes, each one only once. It does not load anything from poe.ninja or Maxroll, because their rules do not allow it. For those, copy the export code and paste it.

Set `AUTOBUILD_HOME` to a folder to try the app without touching your own files. It then looks for the game and keeps its settings there.

## How changes are made

Every feature has its own branch and pull request, and is reviewed before it is merged. The pull request says what it does, how it was implemented, its impact on the project and any potential bugs. Nothing is pushed straight to `main`.

Merging a pull request makes a release by itself. The branch name decides the version:

| Branch | Example | Version |
| --- | --- | --- |
| `feature/…` | `feature/auto-update` | 0.1.0 to 0.2.0 |
| `major/…` | `major/new-guide` | 0.2.0 to 1.0.0 |
| `docs/…`, `chore/…` | `docs/readme` | No release |
| Anything else | `fix/overlay-position` | 0.2.0 to 0.2.1 |

The release lists the pull requests in it. You can also start one by hand from Actions, Release, Run workflow. A copy you build yourself does not update itself.

---

Fan-made. Not affiliated with or endorsed by Grinding Gear Games. Tree and gem data come from [Path of Building](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2), which is under the MIT License.
