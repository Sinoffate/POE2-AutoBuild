# Feature ideas

Ideas waiting for Sinoffate's decision. Nothing here is planned or built until it is approved. Approved features are in the [roadmap](ROADMAP.md).

## How to approve an idea

Tell Claude in the project, by number: "Approve 1 and 4, no to 9, 6 later."

- **Approve:** it gets a version number and moves to the roadmap.
- **Later:** it stays here and is marked as later.
- **No:** it moves to the decided list below, so it is not suggested again.

New ideas of your own can go in the same way. Numbers never change or get used again. Updates to this file are merged without a review and make no release.

## Waiting for a decision

In the order Claude would pick them. Size is the work: S is one small pull request, M is one large one, L is several.

| No. | Idea | What you would get | Size | Limits and first checks |
| --- | --- | --- | --- | --- |
| 1 | Search text for vendors and your stash | A button copies a search text for what your build needs. You paste it into the game's search box, and matching items light up. | S | The search box [holds 250 characters](https://poe2dex.com/regex). It searches the text in your game's language, so English comes first. |
| 2 | What is this item worth? | Press a key on an item you copied, and the official trade site opens with similar items filled in. | S | Comes after the item comparison (0.8.0). One clipboard reading for each key press. Prices show in the browser, not in the app. |
| 3 | Check a build before you follow it | A short summary: level range, uniques it depends on, stages the author made, and later what it costs. | M | Only as good as what the author saved. The cost part needs prices (0.12.0). |
| 4 | Compare two builds, or switch with the fewest refunds | Two builds side by side, and which points to refund first when you change. | M | The app already lists points that are off your route. Gold costs need checking against the current patch. |
| 5 | Flasks and charms | The Gear page shows the flasks and charms your build uses. Today the app skips them. | S | Not every shared build lists them. |
| 6 | Easier to read | Text size, stronger contrast, and map colours that work for colour-blind players. | S | Could be part of the new interface (0.7.0). |
| 7 | Open with the game | The app opens by itself when you start the game. | S | Something small has to run while you are not playing, so its cost gets measured first. Off by default. |
| 8 | Your own notes | Write a note for a zone, a level or a gear slot. It shows when you get there. | S | None known. |
| 9 | Steam Deck | A layout for the small screen, with the overlay working in Gaming Mode. | M | The game is Steam Deck Verified. First check: whether an overlay can show there at all. Needs a real Steam Deck to test. |
| 10 | Solo and hardcore modes | Solo self-found hides the market and shows crafting instead. Hardcore warns earlier about low resistances and zones above your level. | S | Builds on the warnings (0.10.0) and crafting help (0.11.0). |
| 11 | Check a waystone | Copy a waystone, and the app points out modifiers that are dangerous for your build. | M | Which modifiers are dangerous is a judgement written by hand and checked after each patch. |
| 12 | After a death | One line on what might help: your level against the zone, low resistances, or a gem upgrade you skipped. | S | The game has its own Death Recap since 1.0, which shows what killed you. This would only add what your build is missing. |
| 13 | Back up and move your data | One file with your settings, builds and ticked steps, to use on another computer. | S | The update key is never in the file. |
| 14 | The app in other languages | The app's own text translated. | M | Needs people to translate and keep it current. Different from reading the game's log in any language, which is 0.17.0. |
| 15 | More build sites | More shared builds in the popular list. | S for each site | Only sites whose rules allow it. poe.ninja and Maxroll do not. |

## Decided

| Idea | Decision | When |
| --- | --- | --- |
| A sound for a new step | No. Players should not be bugged about unspent points. | December 22, 2026 |

## Rules every idea has to meet

It follows Grinding Gear Games' rules, works for any build and any class, runs as a native app, and does not slow the game or the app down.
