# Security of linked apps

How the apps of a party share progress without giving anything else away. Written on December 24, 2026, before the server and the app's part were built ([issue 48](https://github.com/Sinoffate/POE2-AutoBuild/issues/48)). A change to what is decided here needs a new look at its security. The numbers for sizes, rates and times are first choices that nobody has measured yet.

## In short

- Apps meet on a **server that players host themselves**. It passes on sealed messages and cannot read them. It stores none of them.
- One player starts the party and lets each other player in by hand. That player's app passes on what the others share.
- **The only text a person can write is a name.** Everything else is a number, or an id that the receiving app looks up in its own game data.
- Nothing connects unless you start or join a party, and the app comes with no server address in it.

## Who could do harm

| Who | What they can do | What stops the rest |
| --- | --- | --- |
| Someone who listens on the way | See which addresses talk to the server, when, and how much | Both layers of encryption below |
| Whoever runs the server | See the same, and which connections belong to one party and which one started it. Hold messages back or cut the party off | They cannot read a message, join, or pose as someone. A changed or repeated message is refused and ends that connection |
| A stranger with the code | Ask to join, and see the server's address | Someone has to let them in. A new code shuts them out |
| A member with a changed app | Lie about their own level or needs, and keep what others shared | Limits, checks and Mute. They cannot speak for others |
| The one who started the party, with a changed app | Also change or make up what other members share | Nothing. You trust whoever's party you join, and the page says so |
| Someone who finds the server's address | Try to connect, and send a flood | Limits. No program can stop a flood that fills the host's own line |

## What is shared

The name you choose, a colour, your level, your zone, your next step and what your build still needs.

Never shared: chat, the names of characters or accounts, other characters, build names and links, notes, settings, paths, or anything from Path of Building.

The name starts empty. It is not filled in with the character's name.

## Two layers of encryption

Both use the [Noise protocol](https://noiseprotocol.org/noise.html) through the [`snow`](https://github.com/mcginty/snow) library, which had an outside audit in 2024. We make up no encryption of our own.

**Between members, so that the server cannot read it.** Each member's app has a connection of its own to the starter's app, through the server: `Noise_XKpsk3_25519_ChaChaPoly_BLAKE2s`. The code holds the starter's public key, so a server cannot pose as the starter. It also holds a secret that both sides need, so nobody can ask to join without the code. Every app makes a new key for each party, which cannot be linked to an earlier one.

**Between an app and the server:** `Noise_NK_25519_ChaChaPoly_BLAKE2s`, over plain TCP. The server's public key is part of its address.

**It is practical.** In a small trial with `snow` 0.10.3 on Linux, without a network, both layers together took about 0.03 ms for a message of 8 KiB and added 32 bytes. A wrong secret, someone posing as the starter, a repeated message and a changed one were all refused. The trial program was 0.5 MB. `snow` would bring about 14 new libraries, all for encryption.

Why not one secret for the whole party, taken from the code: anyone who ever had the code could read everything and speak for anyone, and removing a member would mean a new key for all. The price of our way is that **a party needs the starter's app to be running**. When it closes, the others see the last state with its age.

Why not TLS: at home it needs a domain and a certificate that is renewed, and people who cannot get one switch the check off. With the key in the address, an encrypted connection works at home, on a rented server and in a private network, with nothing to renew. The app then only accepts the server it was told about. The price is that the server cannot sit behind an ordinary web proxy.

## The server's address and the party code

When it first starts, the server makes its key and shows two lines:

- **Its address:** host, port and public key.
- **The start key:** 32 random bytes. The server lets only someone with this key start a party. The host gives it to those who may, and it is never in a party code.

**A party code** holds a format number, the server's address, the starter's public key, a secret of 32 random bytes, and a checksum for typing mistakes. It holds no name. It is too long to type, so it is copied and pasted. The server only gets a number worked out from the secret with SHA-256 and a fixed text, to know which party is meant. The secret cannot be worked out from that.

- **It is not shown on the screen,** because people stream. There is a button that copies it.
- **It lets new people in for one hour,** and until the party is full. The starter can make a new one, and the old one stops at once.
- **It is only read when pasted into the app.** There are no links that open the app and join.
- **Before connecting,** the page shows the server's address and waits for a click. Ports below 1024 are refused, so that a code cannot aim the app at common services in your home network.

## Joining, leaving and removing

1. The newcomer pastes the code. The starter sees the name they chose and picks Let in or No. The page advises asking them, because anyone can choose any name. At most 3 wait at a time, for 60 seconds each.
2. From then on that app is known by its key. It can come back after a lost connection without being asked again.
3. **Leaving** closes the connection and forgets the others at once.
4. **Removing** closes the connection, refuses that key and makes a new code. The remaining apps get the new code through their own encrypted connections, the server moves the party to the new number, and they notice nothing. Refusing the key alone is not enough, because a new key costs nothing.
5. Anyone can **mute** a member for themselves. Nothing from that member shows or goes into the loot filter.
6. The party ends when the starter ends it, 10 minutes after the starter's app is gone, or after 12 hours.

What someone already received cannot be taken back.

## Reading what others send

A message comes from a stranger's computer. This applies in every app, also to what the starter's app passes on.

| What | Limit |
| --- | --- |
| A message | 8 KiB, checked before it is read. One that is damaged, has a number out of range or a list that is too long is refused as a whole |
| Name | 24 characters and 96 bytes, on one line, without marks that are hidden or turn the direction of text. A taken name gets a number behind it |
| Colour | 0 to 5, from our own colours |
| Level | 1 to 100 |
| Zone | The game's id, 64 bytes |
| Next step | A kind from a fixed list, and an id from the game data. The receiving app writes the sentence |
| Needs | 60. Each is a kind, a name of 80 bytes that has to be in the receiver's game data, and a gem level |
| Members | 6 with yourself |

- An unknown name is left out and counted, because the other app may have newer game data. A higher format number gives "This needs a newer version of the app".
- **Who sent it** comes from the connection, never from the message.
- An app sends only when something changed, at most once every 2 seconds, and a sign of life every 30. Someone who sends more than 60 messages in a minute is disconnected.
- **The loot filter** gets names from our own game data only. Members' marks come after your own and never hide anything. A member could still mark many common items, which is what Mute is for.

## The app's side

- **It has no way to reach files.** The part that talks to the server is a crate of its own, with `#![forbid(unsafe_code)]`, that takes and returns only checked values. It never opens a file, starts a program or opens a link, and a test looks for that in its code. It runs in the app's own process. A separate process with fewer rights was considered for the direct connection, which needs a large library and takes connections from strangers. This needs one outgoing connection and little code, so it would cost memory and gain little. **This is a rule for the code and not a wall made by the system,** so the Readme must not claim one.
- **It runs only while in a party.** When the server does not answer, it tries again after 2 seconds, then at growing intervals of up to 5 minutes.
- **Nothing about a party is saved.** The app keeps only your chosen name and colour, and the server's address and start key if you entered them. Keys, codes, members and addresses never go into backups, problem reports, `crash.json` or messages about problems, and neither does the start key.

## The server's side

- **It keeps nothing about people.** Parties are in memory only. The one file it writes holds its own keys, readable only by its user. It writes no addresses, party numbers or times of single connections to its log, only totals and its own problems.
- **Limits,** which the host can change:

| What | Limit |
| --- | --- |
| Parties | 20, with 6 members each |
| Connections that have not said which party they want | 32 in all, 10 seconds each |
| Wrong tries from one address | 10 a minute, then a pause of 10 minutes |
| One frame | 9 KiB, checked before any memory is set aside |
| Frames | 2 a second from a member, 20 from the starter |
| Waiting for a slow receiver | 4 frames, then it is disconnected |

- The answer to a wrong try does not say whether the party exists.
- Some container setups hide where a connection comes from, so everyone seems to have one address. The host then has to turn the limit for one address off, and the instructions say how to tell.
- It opens one TCP port above 1024. It never opens a port on the router by itself, and has no page or command that can be reached from outside.
- `#![forbid(unsafe_code)]`, and no crash from any input: the frame reader and the message reader each get a test with random and cut-off input.

## The container and its updates

**The image** is built from nothing (`FROM scratch`) and holds the server and its licences: no shell, no package manager and no system libraries to keep up to date. The program is linked statically, for x86-64 and 64-bit ARM. It runs as user 10001, never as root.

The instructions start it like this, and work the same with rootless Podman:

```
docker run -d --name party --restart on-failure:5 \
  --read-only --cap-drop ALL --security-opt no-new-privileges \
  --memory 64m --pids-limit 32 \
  -v party-key:/data -p 7777:7777 \
  ghcr.io/sinoffate/poe2-autobuild-party:2.0.0
```

Only `/data` can be written to, for the server's keys. Without the container, the instructions come with a systemd service that has the same limits (`DynamicUser`, `ProtectSystem=strict`, `NoNewPrivileges`).

**Publishing**

- `release.yml` builds and publishes it together with the app, from main, and signs the image by its digest and the Linux binaries by their checksum with the same kind of proof as the app. The job that publishes the image gets `packages: write`, and the jobs that build get nothing more than they have today.
- The host can check it with `gh attestation verify oci://ghcr.io/sinoffate/poe2-autobuild-party:2.0.0 --repo Sinoffate/POE2-AutoBuild --signer-workflow Sinoffate/POE2-AutoBuild/.github/workflows/release.yml`.
- **The server's files have names of their own.** The app only installs a file with the app's own name, and a test has to show that it refuses the server's file, although both have a valid signature.
- The base images and tools of the build are pinned by digest, like the actions.

**Updates**

- The server does not update itself, because that would need the right to replace its own program.
- App and server tell each other their versions when they connect. The starter's page says when the server is older than the newest one. After a security fix, a new app refuses servers without it and says what the host has to do.
- Restarting the server interrupts a party for a moment. The starter's app opens it again, and the others come back by their keys.

## One server for each group, or one for everyone

The protocol is the same. What differs:

| | One for each group | One for everyone |
| --- | --- | --- |
| Who may start a party | Those with the start key | Anyone, so the start key protects nothing |
| Who sees addresses and times | A friend | Whoever runs it, for all players, with duties under privacy laws |
| Abuse | Strangers rarely find it | Needs watching, stricter limits and someone who reacts |
| An outage or a flood | One group | Everyone |
| Address in the app | None | Built in, so the app gains a fixed place it talks to |

**Recommended: one for each group.** It keeps the promise that nobody collects anything about players, and nobody has to run a service for strangers.

## If a party lasts until you leave it

Whether a party lasts one evening, as described above, or until you leave it is still open. This is the lasting version. What is not named here stays the same: the server's address and key, the limits for what is shared, the container and the updates.

**In short:** you join once. Your app remembers the party, the server keeps the last state of each member, sealed, and nobody else's app has to be running. **Nobody needs new keys when a member is removed,** because there is no key for the whole party.

### How it works

- **Each state is sealed for each member separately.** An app seals its state once for every other member, up to 5 times, with `Noise_K_25519_ChaChaPoly_BLAKE2s`. Only that member can open it, and it proves who sent it. The server keeps the last one for each pair and hands it over when that member's app connects.
- **The owner keeps the list of members.** That is the one who started the party. Their app seals the list, with a number that goes up, for each member. An app takes a list only from the owner, and seals only for those on it.
- **Joining:** the code holds the server's address, the owner's public key and a secret, as before. The request is sealed for the owner (`Noise_Xpsk1_25519_ChaChaPoly_BLAKE2s`) and waits on the server for up to 7 days, so the owner need not be there at the same time. A code lets people ask for 24 hours. A newcomer sees each of the others once that person's app has been open again.
- **Removing:** the owner's app sends a list without that member and makes a new code. The server refuses the removed key at once and deletes what waited for it. Members who are offline need nothing: their app gets the new list before it sends anything.
- **Leaving:** the server refuses your key, deletes what you sent and what waited for you, and the owner's app takes you off the list when it next runs.
- **The server knows its members** by a second key that each app makes only for signing in to it (`Noise_XK_25519_ChaChaPoly_BLAKE2s`), so a stranger with the address reaches nothing.

### Who can let people in

**Only the owner.** They can hand this over to another member. If the owner is gone for good, the party goes on, but nobody can be added or removed until a new one is made.

If every member could, one changed app could let strangers in for all, someone removed by one member could be let in again by another, and two changes at the same time would need a rule for which one counts. All of that is more code in the most delicate place.

### What a dishonest server could try

| Try | Answer |
| --- | --- |
| Show an old state as new | Each state has a counter and its time sealed inside. An app never goes back to a lower counter, and shows the age |
| Hide from someone that a member was removed | Each state names the newest list its sender knows. An app that hears of a newer one stops sharing until it has it. Until it hears, it may go on sealing for the removed member, who also needs the server's help to get it |
| Hold everything back | Cannot be prevented. The states grow old, and the page shows that |

### What it costs

**In security and privacy**

- **Keys are saved on your computer,** in a file of their own, `party.json`, with the last states and counters. Someone who can read your files can read the party and pose as you in it until you are removed. The file is never in a backup or a report. On another computer you join again.
- **Past states are less protected.** Whoever kept the sealed states, such as the server's host, and later gets a member's file can open what was sent to that member. In the evening version the keys are gone when the party ends.
- **The server keeps files:** party numbers, the members' sign-in keys, sealed states and requests, and the day a party was last used. It keeps no addresses. A party that nobody used for 60 days is deleted.
- **The host can tell the same member from day to day,** and so when somebody usually plays. Members see it too, from the age of the state.
- **The app connects every time it runs,** and not only when you decide to play together. The page has a Pause switch, and says so before you join.

**In code**

- No longer needed: a live connection between each member and the starter, passing on what others share, and the rules for a starter who disappears.
- New in the app: the saved keys and counters, sealing for each member, the numbered list, and handing the party over.
- New in the server: a store on disk that survives a restart and a damaged file, waiting requests, and the check of who may read what. This is the larger part of the work, and the server is no longer a program that only forwards.
- More data: at most 30 sealed states for a full party, which is 250 KB, and 5 MB for 20 parties. A trial on Linux took 0.2 ms to seal 8 KiB for one member, so 1 ms for a full party. It also showed that an old message opens again, so the counter is needed.

**Judgement:** both versions are safe enough for what is shared, which is a level, a zone and a list of items. The lasting one gives up a little privacy and asks more of the server. In return it needs no code every evening, no app that has to stay open, and it does not have to trust one player to pass on what the others share.

## What people are told

**Before joining or starting,** on the page:

> The others in the party see the name you choose, your level, zone, next step and what your build needs. Whoever runs the server cannot read this. They can see your IP address and when you are connected. Whoever started the party passes on what everyone shares. Only join people you trust.

**The host,** in the instructions:

- The server's address is in every party code. At home, that is your home's address on the internet. If you don't want to share it, use a rented server or a private network such as Tailscale or WireGuard.
- Forward only the one port, and don't run it as root.
- Docker opens published ports past some firewalls, such as `ufw`.
- Delete the key file and start again if the start key got out. Everyone then needs the new address.

**The Readme** has to change with the feature:

- "No account, no server, no tracking" becomes: no account, no tracking, and no server unless you join a party, which is then one that you or a friend runs.
- "All of it stays on your computer" gets the exception, with the list of what is shared.
- [SECURITY.md](../SECURITY.md) adds: reading or changing what a party shares without being in it, and a member or server that makes an app do anything but show progress and mark items.

## Before it is released

- The limits above are covered by tests, with six members, a member who is removed and tries the old code, a server that changes, repeats and drops messages, and a server with another key.
- The Security Engineer reads the server, the app's part and the change to `release.yml`.
- Two people try it over the internet with a server at home.
