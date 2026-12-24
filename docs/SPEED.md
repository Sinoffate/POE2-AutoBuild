# Speed

The app runs beside the game, so every feature is compared with the numbers here. The rules are in the [roadmap](ROADMAP.md#speed-comes-first).

## Measure it

On Linux, with Xvfb, xfwm4 and xdotool installed:

```
tools/measure.sh
```

It builds a release, makes up a home folder with a level 70 character and a 100 MB game log, and runs the app on a screen that is not shown. It takes about a minute after the build. The app is kept offline and your own files are not used.

On Windows, the first two tables below can be measured alone. Set `AUTOBUILD_HOME` to an empty folder, then:

```
cargo test --release -p poe2-autobuild speed -- --ignored --nocapture
```

Compare two versions on the same computer, one after the other. Numbers from different computers do not compare. Run it two or three times: on the computer below, the passive tree took between 1.7 and 3.5 ms from one run to the next, and the other pages varied by up to half.

## Everything together, 2.8.0, December 24, 2026

1.0.0, 2.0.0 and 2.8.0 took turns, three runs each, on the same computer (Linux, no graphics card, so the processor draws). Then 2.8.0 took turns with the version after it, which has the two fixes below. The time while nothing happens was measured again after one more change. The middle run is shown, and for the start the middle of 15.

| The app running | 1.0.0 | 2.0.0 | Now | Limit against 1.0.0 |
| --- | --- | --- | --- | --- |
| Time to the first window | 95 ms | 102 ms | 102 ms | 50 ms more |
| Processor time in a minute while nothing happens, two runs | 30, 40 ms | 70, 80 ms | 36 ms, see below | the same |
| Memory of its own | 46 MB | 53 MB | 53 MB | 25 MB more |
| The app's file, zipped | 16.8 MB | 18.4 MB | 19.4 MB | 8 MB more |
| Processor time when the next step changes | 80 ms | 130 ms | 140 ms | none |

**Doing nothing costs as little as in 1.0.0 again, on Linux.** 2.8.0 took 80 to 100 ms a minute, because it asked 5 times a second which window is in front, so that an item copied in the game can be compared with the overlay off. Now the app sleeps until the X server says that another window came to the front, and looks at the size of the game's log without opening the file. Beside 2.8.0 with only the two fixes below, at the same time and for almost three minutes each:

| Processor time in a minute, three runs | Before | Now |
| --- | --- | --- |
| Looking whether the game is in front, or runs at all | 69, 55, 56 ms | 9, 9, 9 ms |
| Looking at the game's log | 26, 25, 27 ms | 22, 22, 22 ms |
| The whole app | 101, 87, 89 ms | 36, 36, 37 ms |

It also notices the game sooner. With Ctrl+C pressed up to 0.3 s after switching to a stand-in for the game, the card came 15 out of 15 times, after about 0.2 s. Before, it came 10 out of 15 times, because the app had not seen the switch yet when the keys were pressed.

On Windows the app still asks 5 times a second. That was not measured. There the system answers by itself, without asking another program as on Linux.

| Drawn at 1180 by 860, middle, ms, quickest of three runs | 1.0.0 | 2.0.0 | 2.8.0 | Now |
| --- | --- | --- | --- | --- |
| Next steps | 0.62 | 0.69 | 0.72 | 0.76 |
| Passive tree | 1.84 | 1.99 | 2.07 | 2.02 |
| Gems | 0.23 | 0.21 | 0.22 | 0.24 |
| Gear | 0.16 | 0.16 | 0.20 | 0.20 |
| Campaign | 0.33 | 0.52 | 0.82 | 0.41 |
| Ascendancy | 0.11 | 0.15 | 0.16 | 0.17 |
| Settings | 0.21 | 0.23 | 0.27 | 0.28 |
| Shopping list | | | 0.33 | 0.35 |
| Party of six | | | 0.23 | 0.30 |
| The other pages | 0.06 to 0.14 | 0.08 to 0.16 | 0.08 to 0.18 | 0.09 to 0.18 |
| Working out the next steps after a line of the log | 0.15 | 0.08 | 0.19 | 0.08 |

Every page stays under the limit of 2.5 ms. The overlay takes as long as before.

Two things had become slower without a reason, and are fixed:

- **An open search drew the whole window twice a second,** because the line in its box blinked. The same went for every other text box while the player was in it. The line no longer blinks.
- **Counting the ascendancy points** went through all ascendancies and their hundreds of nodes, several times for each line of the log and for each picture of the Campaign page. Now it looks only at the nodes that the character has.

| Two minutes in which the player does nothing | Processor time | Memory |
| --- | --- | --- |
| The guide alone | 160 ms | 54 MB |
| With the search open, 2.8.0 | 14,490 ms | 55 MB |
| With the search open, now | 150 ms | 56 MB |
| With the filter that updates itself, which it did once | 200 ms | 59 MB |
| In a party of six | 460 ms | 58 MB |
| In a party of six, on the Party page | 560 ms | 56 MB |
| In a party of six, with the overlay and the filter | 560 ms | 58 MB |

In a party, the others' apps say about once a minute that they are there, and the window is drawn again each time. That is 0.4% of one core here. When a member levels up it takes 70 to 80 ms, and 140 ms with the overlay and the filter. These are single runs, with the server and the five other apps on the same computer.

## One search for everything, December 24, 2026

The list of about 3,700 names is made when the search opens and dropped when it closes. Before the first time, the app holds nothing of it. Measured with 100 popular builds, on Linux.

| | Middle | Slowest of 50 |
| --- | --- | --- |
| Opening it | 3.4 ms | 4.6 ms, the first time |
| One letter | 0.7 ms | 0.8 ms |
| `ice nova` | 1.2 ms | 1.6 ms |
| `headhuntr`, with a letter missing | 3.4 ms | 5.7 ms |
| Three words | 3.2 ms | 4.4 ms |

It searches again only when the text changes. In the running app, memory went from 49.9 to 50.8 MB while it was open and empty, and was 54.2 MB after three searches and closing it. To measure it again: `cargo test --release -p autobuild-core --test search speed -- --ignored --nocapture`.

## What to improve next, December 24, 2026

The page What to improve next, measured in the running app on Linux with 4 cores and no graphics card, with a shared level 96 Assassin that follows the built-in build. That gives 27 changes to try. Nothing of it runs before the button is pressed.

| One run | |
| --- | --- |
| From the button to the last change | 64 s, about 2.4 s for each change |
| Processor time of the calculation, in a process of its own on one core | 64 s |
| Its memory at most | 395 MB |
| Processor time of the app itself, with the page open | 3 s |
| From the Stop button until that process is gone | 20 ms |
| Processor time in 15 seconds afterwards, while nothing happens | 20 ms |

- Before the faster weapons of 1.9.5 it took 82 s. Two other shared characters had 13 and 14 changes, and took 36 and 33 s then.
- The process for comparing items ends before this one starts, so normally only one of them holds memory. It starts again with the next copied item.
- The page has no turning wheel. With one, the app drew the page all the time and used 179 s of processor time in one run.

## The new look, 2.0.0, December 24, 2026

Every page with pictures, the new side panel, the larger tooltips and the bars. 1.9.4 and 2.0.0 took turns, three runs each, on the same computer (Linux, no graphics card, so the processor draws). The middle run is shown.

| The app running | 1.9.4 | 2.0.0 | With the overlay, 1.9.4 | With the overlay, 2.0.0 |
| --- | --- | --- | --- | --- |
| Time to the first window | 144 ms | 126 ms | 546 ms | 536 ms |
| Processor time in 15 seconds while nothing happens | 10 ms | 20 ms | 20 ms | 30 ms |
| Memory of its own | 48 MB | 55 MB | 48 MB | 56 MB |
| Processor time when the next step changes | 100 ms | 160 ms | 130 ms | 190 ms |

- One idle reading is a step of 10 ms, so 10 and 20 are the same within what a run varies. Both versions had runs of 10 and of 20 ms.
- It is not the pictures that take longer when the step changes: without them the new look takes as long. The guide is drawn about three times then, and the rest is the processor filling in the cards. A graphics card does that part instead, but that was not measured.
- The app's file is 40.0 MB (1.9.4: 37.7 MB), and zipped 18.5 MB (17.5 MB). The pictures are 0.9 MB of that. All 603 passive pictures, 37 classes and ascendancies and 66 symbols are in it, and only the 25 or so of the chosen build are unpacked, beside the page, after the first window shows.
- Against 1.0.0, measured the same day: 7 MB more memory, 1.5 MB more download, the same idle time and no slower start.

| Drawn at 1180 by 860, middle, ms, quickest of three runs | 1.9.4 | 2.0.0 |
| --- | --- | --- |
| Next steps | 0.62 | 0.69 |
| Passive tree | 2.02 | 2.10 |
| Gems | 0.28 | 0.27 |
| Gear | 0.20 | 0.21 |
| Campaign | 0.49 | 0.63 |
| Ascendancy | 0.13 | 0.19 |
| Builds | 0.18 | 0.21 |
| Settings | 0.26 | 0.30 |
| The other pages | 0.08 to 0.13 | 0.09 to 0.19 |

The overlay takes 0.02 ms for its card and 0.11 ms while the step changes (1.3.0: 0.01 and 0.11 ms).

## Gem numbers and uniques for tooltips, December 24, 2026

The text for 1,228 gems and 499 uniques is inside the app's file, and nothing reads it at the start. A tooltip reads only the row it needs. Both versions were built from the same code on the same computer (Linux, no graphics card) and took turns, 20 starts each.

| | Without | With |
| --- | --- | --- |
| Size of the app's file | 36.8 MB | 37.8 MB |
| The same, zipped | 16.92 MB | 17.15 MB |
| Time to the first window, middle of 20 | 104 ms | 109 ms |
| Memory of its own | 43 MB | 43 MB |

One tooltip took 0.5 to 1.1 ms, so the pages keep the text while it is shown. Five of them added 0.06 MB of memory, and 0.8 MB of the app's file that the system can drop again.

## A long history of the game's log, December 24, 2026

The app keeps what the log said, so that history only grows. It used to work out every character again from all of it after each new line. Now it looks at what is new, and at the older events only when a new line changes whose they are, such as when a party member turns up. Both versions ran on the same computer, one after the other, on made-up histories. 16,000 events are about eight characters with 1,500 areas each after the campaign.

| Events in the history | Names that levelled up | A new area, before | A new area, now | A level-up, now | Slowest line, now |
| --- | --- | --- | --- | --- | --- |
| 1,433 | 1 | 0.39 ms | 0.01 ms | 0.01 ms | 0.12 ms |
| 4,485 | 66 | 3.0 ms | 0.01 ms | 0.04 ms | 0.4 ms |
| 15,928 | 176 | 20 ms | 0.03 ms | 0.2 ms | 1.4 ms |
| 52,185 | 330 | 109 ms | 0.25 ms | 0.9 ms | 4.7 ms |

Working out the Run history page still goes through all of it, about 8 ms with 56,000 events. That now happens only while that page is open. To measure it again: `cargo test --release -p autobuild-core --test long_log speed -- --ignored --nocapture`.

## Comparing with the overlay off, December 24, 2026

The app now also watches for Ctrl+C while the overlay is off, unless comparing items is turned off. Measured on Linux without a graphics card, with the guide minimised and a stand-in for the game in front.

| | Comparing off | Comparing on |
| --- | --- | --- |
| Processor time in 20 s | 0 ms | 90 ms, about 0.5% of one core |
| Memory | 127 MB | 128 MB |

Another window in front lowers it further, as the app then looks only 5 times a second. The card's window exists only while an answer shows.

## Passives, December 24, 2026

The damage engine can say what a passive changes, with the way to it, or without it and all that hangs on it. It uses Path of Building's own comparison, so nothing is loaded again. On Linux, with four builds worked out at once and up to four skills each, half of 300 questions about 23 shared builds took under 0.11 s, and the slowest took 0.31 s. That is after the build is loaded.

The map's tooltip asks once the pointer has rested on a passive for 0.3 s, and not while it moves. Only the newest question waits, and an answer is kept until the character, its save or the build changes. 2.0.0 and the version with this tooltip took turns on the same computer (Linux, no graphics card), with a level 24 character:

| | 2.0.0 | With the tooltip |
| --- | --- | --- |
| Drawing the Passive tree page, middle of three runs | 1.58 ms | 1.57 ms |
| Processor time for 100 pointer moves over the map | 5810 ms | 6020 ms |
| Calculation parts started by those moves | none | none |
| Memory of the app's own | 72 MB | 72 MB |

- The first answer after the app starts took 5.0 to 6.0 s, because the calculation part has to start and load the character. The tooltip shows the passive's text at once, and "Working out what it does for you" below it.
- Each one after that took 0.41 to 0.44 s from pointing to reading, and 0.3 s of it is the wait.
- The calculation part then holds 370 to 385 MB. It is the same one that compares items, and it does not start before the first question.

## Weapons and belts, December 24, 2026

Weapons and belts are really put on, and Path of Building then worked out three things nobody asked for: its Calcs page, its own comparison, and every other skill of the build, to warn about costs. The app now leaves that out while it tries an item, and in the passes that are not the last while it loads a build.

Every answer was the same as before to the last digit: 622 answers with numbers from 58 shared builds, with up to eight skills. Middle and slowest time on Linux, with three builds worked out at once:

| | Before | Now |
| --- | --- | --- |
| Weapon, up to eight skills | 0.84 s, 2.2 s | 0.25 s, 0.58 s |
| Weapon, one skill | 0.84 s, 2.1 s | 0.14 s, 0.26 s |
| Belt | 0.72 s, 3.1 s | 0.23 s, 0.72 s |
| Loading a build with copied gear | 3.0 s, 7.5 s | 1.5 s, 3.1 s |
| Loading a build | 2.2 s, 5.8 s | 1.7 s, 3.6 s |

Rings, gloves and amulets take as long as before, about 0.2 s.

## Damage with the whole rotation, December 24, 2026

The damage of an item now counts every skill of the rotation. Nothing new runs until an item is copied. Both versions took turns on the same computer, with one level 96 character and the four skills that the sample build uses against bosses, two of which this character has.

| Processor time of the second process | One skill (1.3.0) | The rotation |
| --- | --- | --- |
| First copied item | 5.5 to 6.1 s | 7.2 to 7.7 s |
| Each ring after that | 10 to 30 ms | 40 to 90 ms |

With eight skills, on five heavy shared builds: a ring takes 0.1 s, gloves and amulets just under 0.2 s, and weapons 1.1 s. Weapons are really put on, and took 0.8 s with one skill. The most memory, with eight of 72 shared builds that include the four heaviest, went from 570 MB to 472 MB, because the process now clears up sooner.

## Reading the log in other languages, December 23, 2026

Reading a 100 MB log, in four runs of each that took turns: 1164 to 1301 ms before (0.16.0), and 1118 to 1253 ms with the other languages. A line that the game itself writes, and that is neither a level-up nor a reward, takes about 2 microseconds.

## Version 0.9.0, December 23, 2026

This version can work out damage with Path of Building's own calculation. It runs in a second process, which only exists after the first copied item and ends 10 minutes after the last one. Until then nothing changes. One run of each version, one after the other, on the same computer as below.

| The app running, with the overlay | 0.8.0 | 0.9.0 |
| --- | --- | --- |
| Time to the first window | 561 ms | 596 ms |
| Processor time in 15 seconds while nothing happens | 60 ms | 60 ms |
| Memory of its own | 46 MB | 46 MB |
| Processor time when the next step changes | 180 ms | 190 ms |
| Size of the app's file | 28.0 MB | 34.4 MB |

Drawing the pages took the same within what one run varies.

| The second process, with one level 96 character | 0.9.0 |
| --- | --- |
| Processor time for the first copied item | 5.1 s, one core |
| Processor time for each item after that | 20 to 30 ms |
| Processor time in 15 seconds while nothing happens | 0 ms |
| Memory of its own | 380 MB |

With 60 shared builds, a ring or other plain item took 23 ms in the middle and 827 ms at most. Belts and weapons are really put on, which took about 400 ms in the middle. The most memory was 525 MB. On Windows the process runs below normal priority, so that the game goes first.

## Version 0.7.6, December 23, 2026

When the processor draws, the light around the overlay's card no longer fades out. On the same computer as below, with the overlay on, the processor time when the next step changes went from 150 to 180 ms (0.7.4) to 90 to 100 ms, in three runs that took turns. With a graphics card the light still fades. Page times did not change.

## Version 0.7.0, December 23, 2026

The new look, on the same computer as below. The page times are the quickest of three runs that took turns with 0.4.0, because this computer switches between a fast and a slow state. The rest is one run.

- Reading a 100 MB log at the start: 1376 ms (0.4.0: 1409 ms)
- Work out the next steps after one log line: 0.16 ms (0.4.0: 0.10 ms)

| Drawn at 1180 by 860, middle, ms | 0.4.0 | 0.7.0 |
| --- | --- | --- |
| Next steps | 0.50 | 0.53 |
| Passive tree | 1.62 | 1.76 |
| Gems | 0.45 | 0.59 |
| Gear | 0.15 | 0.16 |
| Campaign | 0.18 | 0.19 |
| Ascendancy | 0.10 | 0.11 |
| Builds | 0.15 | 0.14 |
| How to play | 0.10 | 0.13 |
| Fixes | 0.08 | 0.10 |
| Settings | 0.11 | 0.16 |
| Updates | 0.06 | 0.07 |
| Patch notes | new | 0.09 |
| Overlay, card and boxes, at 2560 by 1440 | 0.09 | 0.10 |

| The app running | Guide alone | With the overlay |
| --- | --- | --- |
| Time to the first window | 159 ms | 507 ms |
| Processor time in 15 seconds while nothing happens | 0 ms | 30 ms |
| Memory of its own | 45 MB | 45 MB |
| Processor time for 100 pointer moves over the guide | 6740 ms | 7100 ms |
| Processor time when the next step changes | 80 ms | 180 ms |

A change of step with the overlay on took 1520 ms in 0.4.0. The overlay no longer lights up the edge of the screen. Only the edge of its card brightens.

## Version 0.2.1, December 23, 2026

Intel Xeon at 2.1 GHz, 4 cores, Ubuntu 24.04, no graphics card.

- Reading a 100 MB log at the start: 1837 ms
- Work out the next steps after one log line: 0.19 ms

"Middle" is the time half of the frames stay under, for working out and preparing what to draw. "Corners" is how much the graphics card is then given.

| Drawn at 1180 by 860 | Middle, ms | Slowest 1%, ms | Corners |
| --- | --- | --- | --- |
| Next steps | 0.57 | 1.07 | 9968 |
| Passive tree | 1.69 | 2.58 | 50256 |
| Gems | 0.55 | 0.97 | 7086 |
| Ascendancy | 0.11 | 0.15 | 5066 |
| Campaign | 0.19 | 0.25 | 5178 |
| Gear | 0.14 | 0.19 | 6162 |
| How to play | 0.11 | 0.19 | 3642 |
| Fixes | 0.09 | 0.15 | 4934 |
| Builds | 0.17 | 0.28 | 6240 |
| Game and overlay | 0.12 | 0.22 | 6114 |
| Updates | 0.06 | 0.12 | 1962 |

| Drawn at 2560 by 1440 | Middle, ms | Slowest 1%, ms | Corners |
| --- | --- | --- | --- |
| Overlay, card only | 0.02 | 0.05 | 844 |
| Overlay, card and boxes | 0.09 | 0.13 | 10156 |
| Overlay, while the step changes | 0.10 | 0.31 | 10164 |

| The app running | Guide alone | With the overlay |
| --- | --- | --- |
| Time to the first window | 185 ms | 483 ms |
| Processor time in 15 seconds while nothing happens | 0 ms | 20 ms |
| Memory of its own | 46 MB | 47 MB |
| Processor time for 100 pointer moves over the guide | 6520 ms | 6870 ms |
| Processor time when the next step changes | 100 ms | 1900 ms |

## Your character over time, December 24, 2026

With 60 saves, the most there can be, the page takes 0.32 ms to draw at 1180 by 860 (slowest 1%: 0.52 ms). Nothing of it is worked out while it is closed. After a line of the log, the app only checks whether a level or a save is new. Working out the next steps takes 0.12 ms with that.

## What the numbers say

- **Nothing happens when nothing changes.** The app does not redraw by itself. The overlay's own 20 ms in 15 seconds is its check of which window is in front.
- **Preparing a page is quick.** At 60 frames a second there are 16.7 ms for each, and the slowest page takes under 4.
- **The change of step used to cost the most while playing.** The glow around the edge of the screen redrew the whole overlay about 30 times a second for 2.6 seconds. Since 0.7.0 only the card changes, and less often.
- **The two processor times for drawing are far too high for a real computer.** The test has no graphics card, so the processor fills in every pixel. They are only useful for comparing versions.

## Not measured

- The game's frame rate with and without the overlay, on a real computer. That decides more than anything here.
- Windows, where the system puts the overlay on screen in another way.
- The app with the game in front, when it also checks three keys 40 times a second.
