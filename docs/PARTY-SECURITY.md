# Security of linked apps

How the apps of a party share progress without giving anything else away. Written on December 24, 2026, before the server and the app's part were built ([issue 48](https://github.com/Sinoffate/POE2-AutoBuild/issues/48)). A change to what is decided here needs a new look at its security. The numbers for sizes, rates and times are first choices that nobody has measured yet.

A party lasts until you leave it. Each group of friends runs a server of its own: inside the app of the one who hosts, or as a program that is always on.

## In short

- Apps meet on a **server that players host themselves**. It keeps the last state of each member, sealed, and cannot read it.
- One player owns the party and lets each other player in by hand. After that nobody else's app has to be running.
- **The only text a person can write is a name.** Everything else is a number, or an id that the receiving app looks up in its own game data.
- Nothing connects unless you are in a party, and the app comes with no server address in it.

## Who could do harm

| Who | What they can do | What stops the rest |
| --- | --- | --- |
| Someone who listens on the way | See which addresses talk to the server, when, and how much | Encryption between app and server |
| Whoever runs the server | See the same, which connections belong to one party, and who owns it. Hold messages back, or shut the party out | They cannot read, make up or change a state or a list of members. [What they could try](#what-a-dishonest-server-could-try) |
| A stranger with the code | Ask to join, and see the server's address | The owner has to let them in. A new code shuts them out |
| A member with a changed app | Lie about their own level or needs, and keep what others shared | Limits, checks and Mute. They cannot speak for others or let anyone in |
| The owner, with a changed app | Let anyone in, or remove anyone | Nothing. You trust whoever's party you join, and the page says so. Everyone is told when someone joins |
| Someone who finds the server's address | Try to connect, and send a flood | Limits. No program can stop a flood that fills the host's own line |

## What is shared

The name you choose, a colour, your level, your zone, your next step and what your build still needs, with the time your app last said so. While it is open that is at most about a minute ago, so the others can see when you play.

Never shared: chat, the names of characters or accounts, other characters, build names and links, notes, settings, paths, or anything from Path of Building.

The name starts empty and is not filled in with the character's name. It is chosen when joining and stays the same in that party, so that nobody can take over another member's name later. Every app keeps the first name it got from a key and ignores another one. The owner's app also compares it with the name in the request, and says when they differ.

## Keys and encryption

Everything uses the [Noise protocol](https://noiseprotocol.org/noise.html) through the [`snow`](https://github.com/mcginty/snow) library, which had [an outside audit](https://1password.com/blog/strengthening-snow-for-the-open-source-community) in 2024, and Ed25519 signatures. We make up no encryption of our own.

- **Each app makes two new keys for each party:** one for encryption, and one for signatures in case it becomes the owner. They cannot be linked to another party.
- **Between an app and the server:** `Noise_XK_25519_ChaChaPoly_BLAKE2s` over plain TCP. The server's public key is part of its address, and the app's key shows the server which member it is. The party number, the start key and everything else are sent only after this handshake is complete, never within it.
- **Between members:** an app seals its state once for each other member with `Noise_K_25519_ChaChaPoly_BLAKE2s`. Only that member can open it, and it proves who sent it. The server keeps the last one for each pair and hands it over when that member's app connects.
- **What a sealed message is for** is part of its seal (the Noise prologue): its kind, the party and the format number. So a state can never be passed off as something else, or in another party. The format number also stands in the open in front of it, so that an older app can tell a newer message from a damaged one. A changed number does not open.

**There is no key for the whole party.** Otherwise anyone who ever had it could read everything, and removing a member would mean a new key for all, also for those who are offline.

**There is no TLS.** At home it needs a domain and a certificate that is renewed, and people who cannot get one switch the check off. With the key in the address, an encrypted connection works at home, on a rented server and in a private network, with nothing to renew. The price is that the server cannot sit behind an ordinary web proxy.

**Tried** in a small program on Linux, without a network: sealing 8 KiB took 0.2 ms for one member, so 1 ms for a full party. Another member, a sender with a wrong key and another party were refused. A signature took less than 0.1 ms to make or check. An old message opens again, which is why there is a counter.

## The list of members

The owner's app signs one list for everyone. It holds the format number, the party number, a list number and both public keys of all members, the owner first. The server and every app check the signature. It has no names in it, so the server does not learn them.

- **The party number is worked out from the first owner's public key** with SHA-256, so nobody can start another party under it. After the server lost its files, any member who has the start key can open the party again with the list they hold. This does no harm, because the newest valid list always wins, whoever brings it.
- **Each state carries the newest list its sender has.** An app that sees a newer one checks it and uses it at once, and seals nothing for those who are no longer on it. A made-up list has no valid signature and is ignored, so nobody can hold up the party by naming one that does not exist.
- **The list number** is the time in milliseconds, or one more than the last, whichever is higher. Before signing, the owner's app takes over the newest valid list it can get, from the server and from every state that waits for it. So an owner whose computer was restored from a backup neither uses a number twice nor lets someone back in.
- **Two different lists with the same number** can only come from the owner. An app that sees both stops sharing and says why.
- **Handing over:** the owner signs a next list with the new owner in the first place. From then on only the new owner's signature counts, for apps and server alike. A handover wins over any other list the old owner signs, whatever its number. Two different handovers by the same owner are treated like two lists with the same number. The end of a party wins over any other list by the same owner except for a handover, so an owner restored from a backup does not bring it back.
- **A list always travels with its proof:** the first owner's public key and every handover that leads to it. Signed is the list number, the owner and a hash of the other members, so an old handover can be passed on in short, without them. `party.json` keeps the proof. So an app that was away can check a new owner by itself, the server cannot keep a handover back without keeping back the list, and nothing is lost with the server's files. A party can be handed over 8 times, so that list and proof stay below 2 KiB.
- **They are inside the seal of each state,** so that the server cannot take them out.

**Only the owner can let people in or remove them.** If every member could, one changed app could let strangers in for all, someone removed by one member could be let in again by another, and two changes at the same time would need a rule for which one counts. If the owner is gone for good, the party goes on as it is until the members make a new one.

## The party code

It holds a format number, the server's address, the party number, the present owner's two public keys, a secret of 32 random bytes, and a checksum for copying mistakes. It holds no name. It is too long to type, so it is copied and pasted.

- **The server learns one thing from it:** a ticket, worked out from the secret with SHA-256 and a fixed text. The owner's app tells the server which one is valid, and the server takes requests only with that one. The secret cannot be worked out from it. So a removed member, who still knows the party number, cannot fill the waiting places.
- **It is not shown on the screen,** because people stream. There is a button that copies it.
- **It lets people ask to join for 24 hours,** and until the party is full. A new code stops the old one at once and turns away everyone who still waits with it.
- **It is only read when pasted into the app.** There are no links that open the app and join.
- **Before connecting,** the page shows the server's address and waits for a click. This click is what keeps a code from aiming the app at something else. The page points it out when the address is inside your own network. Ports below 1024 are refused.

## Joining, leaving and removing

1. **Asking.** The newcomer pastes the code and picks a name. The request holds the name and both public keys. It is sealed for the owner (`Noise_Xpsk1_25519_ChaChaPoly_BLAKE2s`), and only works with the secret from the code. It waits on the server for up to 7 days, so the owner need not be there. Up to 10 can wait, 3 from one address. A waiting app learns nothing about the party.
2. **Letting in.** Anyone can choose any name, so both sides show the same 12 digits, worked out from the request. The owner asks the friend for them, picks Let in or No, and signs a new list.
3. **Everyone is told** that someone joined. The newcomer sees each of the others once that person's app has been open again.
4. **Removing.** The owner signs a list without that member and makes a new code. The server refuses the key at once and deletes what waited for it. The others need nothing new.
5. **Leaving.** The app seals a message for the owner that says so, and tells the server, which deletes what you sent and what waited for you. The owner's app takes you off the list only because of that sealed message, never because the server says so. An owner hands the party over or ends it, which is a last signed list with nobody on it. If someone is handed the party after they chose to leave, their app hands it back first, so their leaving does not end it.
6. **Muting.** Anyone can mute a member for themselves. Nothing from that member shows or goes into the loot filter.
7. **Pausing.** A switch stops the app from connecting until you turn it off.

What someone already received cannot be taken back.

## What a dishonest server could try

| Try | Answer |
| --- | --- |
| Show an old state as new | Each state has a counter and its time sealed inside. An app never goes back to a lower counter, and shows the age |
| Hide from someone that a member was removed | They find out from the next state of anyone who knows, because it carries the list. Until then they may still seal for the removed member, who needs the server's help to get it |
| Say that someone left, or was removed | Only the member's own sealed message or the owner's signature counts. An app that only the server tells that it is no longer a member shows that and keeps its keys. It asks again every 5 minutes for an hour, then once an hour, and stops after 7 days until you try again. It stops for good once a signed list shows it |
| Hold everything back | Cannot be prevented. The states grow old, and the page shows that |

The counter is the time in milliseconds, or one more than the last, whichever is higher. So it also goes up after a crash, or when a computer was restored from an older backup. The age comes from the sender's clock, and a time in the future is shown as now.

## Reading what others send

A message comes from a stranger's computer. This applies in every app. The list that travels with a state is checked first and apart from it.

| What | Limit |
| --- | --- |
| A message | 8 KiB, checked before it is read. One that is damaged, has a number out of range or a list that is too long is refused as a whole |
| Name | 24 characters and 96 bytes, on one line, without marks that are hidden or turn the direction of text. A taken name gets a number behind it |
| Colour | 0 to 5, from our own colours |
| Level | 1 to 100 |
| Zone | The game's id, up to 64 bytes. One that is not in the game data is left out. Maps are not in it, so any id that begins with "Map" shows as "A map", and nothing of the id |
| Next step | A kind from a fixed list, and an id from the game data. The receiving app writes the sentence |
| Needs | 60. Each is a kind, a name of up to 80 bytes that has to be in the receiver's game data, and a gem level. For a unique also the names of up to 8 that will do, with the same limits. When one of them is not in the receiver's data, none of them counts |
| Members | 6 with yourself |

- An unknown name or id is never shown. It is left out and counted, because the other app may have newer game data. A higher format number gives "This needs a newer version of the app".
- **Who sent it** comes from the key that opened it, never from the message.
- An app sends when something changed, at most once every 2 seconds, and the same state again once a minute, so that the others can tell who is online without the server saying so. It also sends a sign of life to the server every 30 seconds.
- **The loot filter** gets names from our own game data only. Members' marks come after your own and never hide anything. A member could still mark many common items, which is what Mute is for.

## The app's side

- **It has no way to reach files.** The part that talks to the server is a crate of its own, with `#![forbid(unsafe_code)]`, that takes and returns only checked values. It never opens a file, starts a program or opens a link, and a test looks for that in its code. It runs in the app's own process, because one outgoing connection and little code do not justify the memory of a second one. **This is a rule for the code and not a wall made by the system,** so the Readme must not claim one.
- **It runs only while you are in a party.** When the server does not answer, it tries again after 2 seconds, then at growing intervals of up to 5 minutes. When the server does not know this member, it asks as said above.
- **`party.json`** is a file of its own, on Linux readable only by you. It holds the keys, the newest list, the counters, the last states, your chosen name and colour, and the server's address and start key if you entered them.
- **None of that** ever goes into `state.json`, backups, problem reports, `crash.json` or messages about problems. On another computer you join again.

## The server's side

- **It keeps** the signed lists, the sealed states and requests, and the day a party was last used. It keeps no addresses and writes none to its log, also no party numbers or times of single connections, only totals and its own problems. A party that nobody used for 60 days is deleted.
- **Lists, removals and new codes are written to disk at once.** States stay in memory and are written every 5 minutes and when the server stops, which spares the memory cards of small home servers. If its files are lost, the owner's app opens the party again and the others come back by themselves the next time they ask, which is within 5 minutes to an hour.
- **Limits,** which the host can change:

| What | Limit |
| --- | --- |
| Parties | 20, with 6 members each |
| Connections that have not finished signing in | 32 in all and 4 from one address, 10 seconds each. While all 32 are taken, new ones wait in the system's queue, so that everyone is back soon after a restart |
| All connections | 384: room for every member and everyone who waits, and twice the 32 above. It also counts those that are being closed |
| Wrong start keys from one address | 10 a minute, then a pause of 10 minutes for starting parties only |
| One frame | 12 KiB, checked before any memory is set aside. That is room for a state of 8 KiB and a list with its handovers, which is limited to 2 KiB |
| Frames from a member | 5 a second, and 20 at once. Whoever sends more is read more slowly |
| Waiting for a slow receiver | The newest state of each pair and the newest list. There is no queue. A write that gets nowhere for 100 seconds ends the connection |
| A silent connection | 100 seconds |

- An address in IPv6 counts by its /64 network. Friends in one home share an address, so coming back after a restart costs nothing towards a pause.
- Some container setups hide where a connection comes from, so everyone seems to have one address. The host then has to turn the limits for one address off, and the instructions say how to tell.
- **The start key,** 32 random bytes, lets someone start a party. The host gives it to those who may. It is never in a party code, and it is apart from the server's own key, so a new one does not change the address.
- **Neither key is ever written to the log,** which containers and the system keep. The start key is in a file, and a command on the server itself shows it. Other commands list parties by number, size and last use, delete one, and make a new start key. They work through a local socket that only the server's user can open.
- It opens one TCP port above 1024, and never opens a port on the router by itself. What an app that hosts a party can ask of the router is [below](#asking-the-router).
- `#![forbid(unsafe_code)]`, and no crash from any input: the frame reader and the message reader each get a test with random and cut-off input.

## Hosting inside the app

Added for 2.9.0 ([issue 166](https://github.com/Sinoffate/POE2-AutoBuild/issues/166)). The player clicks "Host on this computer" on the Party page. It is the same server with the same encryption and limits, and everything above holds for it too. What differs:

- **It runs in a thread of the app's process.** A process of its own would have the same rights, so it would only help against crashes. The server has no unsafe code, and a panic in it ends only the server, which the page then says.
- **It listens only while the player hosts and the app is open.** Without that there is no thread, no port and no folder. A switch turns hosting off without leaving the party. Pause only stops the player's own connection. The server stops before the app restarts for an update.
- **It takes connections on all addresses of the computer,** on port 7777 or another one from 1024 that the player chooses. A taken port is said, and never replaced by another one without a word. The app adds no rule to a firewall: Windows asks its own question.
- **There is room for one party.** The other limits are those above.
- **Its files are in the folder `party-server`,** on Linux readable only by the player, on Windows with the rights of the player's own app folder. A lock keeps a second server out of it. The folder is never in a backup or a report. It is deleted when the party ends, and a new party gets new keys.
- **There is no control socket.** The app gets the start key from the server's thread. It never shows, and it is saved only in the files of the party.
- **The player's own app connects to 127.0.0.1** and checks the server's key like every other member. The address for the others is saved next to it and goes only into the party code. It is the computer's address in the home network, which the system names without anything being sent, what the player types, or what [the router names](#asking-the-router). The page shows it, unless names are hidden.
- **A host cannot hand the party over,** because the server would stay on their computer.

**When the address changes,** the host sends the party code again, and a member who is in the party pastes it. The app follows only if the party, its present owner in the member's own signed list and the server's key are all the same. A code for another server is refused, so that a made-up one can never get a start key or lead a member away. The page shows the new address, and nothing connects there before a click. Only the address is taken from the code. Until one of them has shown that it has the server's key, the app tries the new and the old address in turn. An owner's app never follows a code. When the party is full, the copied code has no valid secret, so it only shows the way and lets nobody ask.

## Asking the router

A player who hosts a party from inside the app ([issue 166](https://github.com/Sinoffate/POE2-AutoBuild/issues/166)) can let the app ask the router at home to forward the port. This is `party/router`, a crate of its own with `#![forbid(unsafe_code)]`.

- **Only after a click.** Nothing is sent to the router before that, and never for someone who does not host. Each start of the app needs a new click, and so do a new port and hosting that was turned off, unless the player turned on the switch below. The port closes when hosting stops, when the player chooses another way and when the app closes, which waits up to 3 seconds for it. If the app closes while the router is still being asked, the port can stay open until its hour is over.
- **Only while the party's server has the port.** The button works once the player's own app is connected to the server on this computer, which proves the server's key. The port closes when the server stops, also because of a fault. Otherwise the router would lead the internet to whatever else uses that port.
- **Without a click only with a switch, and only the same router** ([issue 188](https://github.com/Sinoffate/POE2-AutoBuild/issues/188)). "Ask my router again each time I host" is off, and is offered once a click has opened the port at a router that gives itself a number. The app keeps a SHA-256 fingerprint of that number with the party. When the player hosts and the app is connected to its own server, it searches as after a click, but asks for nothing at a router with another number or none: it only reads that router's description. If no router answers, it tries again after a minute, 5 times in all each time the player hosts. After any other answer it waits for a click. Turning the switch off also stops an attempt that runs without a click. The fingerprint is deleted when the switch goes off, when the player chooses another way, when a click opens the port at another router, and with the party.
- **UPnP only.** NAT-PMP needs the router's address, which on Windows takes unsafe code or a large library, and few home routers have it without UPnP. The code is our own, because the known library reads answers of any size and does not check which device a link leads to.
- **Any device at home can answer, so no answer is trusted.** The sender must have a private address, and every link must be `http` with that same address as a number. Requests go out in a way that no other router passes on. Redirects are not followed.
- **Limits:** 8 answers to the search of 2 KiB each, 8 KiB of headers, 128 KiB for the router's description and 16 KiB for other answers, 4 seconds for a request, 15 for everything and 2 for closing. A flood of other packets does not make the search longer.
- **It forwards one TCP port from 1024 up, only to this computer.** It looks first who has the port, and never replaces an entry of another device. It then tries the next 4 ports, and the page shows the one it got. An entry that the player made by hand is used and never deleted.
- **For one hour, renewed every 20 minutes.** After a crash the port closes by itself. A router that only takes entries without an end is refused, and the player has to forward the port by hand.
- **Renewing only asks the router of the click.** The app remembers the number that the router gives itself (`UDN`). A laptop can be in another network by then, where a router has the same address. With another number, or none, nothing is asked of it, and the page asks the player again.
- **What is not finished is taken back.** When the router's answer is lost, the port may be open, so the app looks and closes it again. If that fails, the page tells the player to look in the router's settings.
- **Some routers open a port and cannot say who has it.** There the app closes the port that it was given, but only within the hour for which it is its own, and only if the router still has the number from the click.
- **An address that friends cannot reach is refused** before anything is opened: private, shared by the provider (`100.64.0.0/10`, `192.0.0.0/24`), and those for tests and special uses.
- **Nothing that the router writes is shown or kept.** Only an address, a port, a reason from a fixed list and the fingerprint of the router's number leave the crate. The router gets numbers and the text "POE2-AutoBuild party", which other devices at home can see.

**What is left:** a device at home can pose as the router and name a wrong address. The party code then leads friends there, but it also holds the server's key, so nobody can pose as the server. With the switch on this can also happen without a click, if that device has learned the number of the player's router. The page then says that the address has changed. If several devices answer, the first that opens the port counts, because the app does not know which one is the way to the internet. A router that cannot say who has a port also cannot say that it keeps one for good, so after a crash the port may stay open there.

## The container and its updates

**The image** is built from nothing (`FROM scratch`) and holds the server, its licences and an empty `/data` that belongs to user 10001: no shell, no package manager and no system libraries to keep up to date. The program is linked statically, for x86-64 and 64-bit ARM. It runs as user 10001, never as root.

The instructions start it like this, and work the same with rootless Podman:

```
docker run -d --name party --restart unless-stopped \
  --read-only --cap-drop ALL --security-opt no-new-privileges \
  --memory 64m --pids-limit 32 \
  -v party-data:/data -p 7777:7777 \
  ghcr.io/sinoffate/poe2-autobuild-party:2.4.0
```

Only `/data` can be written to. The server cannot know its address from outside, so the host enters it, and a command adds the public key. Without the container, the instructions come with a systemd service that has the same limits (`DynamicUser`, `ProtectSystem=strict`, `NoNewPrivileges`).

**Publishing**

- `release.yml` builds and publishes it together with the app, from main, and signs the image by its digest and the Linux binaries by their checksum with the same kind of proof as the app. The job that publishes the image gets `packages: write`, and the jobs that build get nothing more than they have today.
- The host can check it with `gh attestation verify oci://ghcr.io/sinoffate/poe2-autobuild-party:2.4.0 --repo Sinoffate/POE2-AutoBuild --signer-workflow Sinoffate/POE2-AutoBuild/.github/workflows/release.yml`.
- **The server's files have names of their own.** The app only installs a file with the app's own name, and a test has to show that it refuses the server's file, although both have a valid signature.
- The base images and tools of the build are pinned by digest, like the actions.

**Updates**

- The server does not update itself, because that would need the right to replace its own program.
- App and server tell each other their versions in the first message inside the encrypted connection. That message and the connection's own prologue never change, so that even two versions that cannot work together can say which one is too old. The owner's page says when the server is older than the newest one. After a security fix, a new app refuses servers without it and says what the host has to do.

## What it costs

- **Someone who gets a member's `party.json`** can read what is sent to that member and pose as them until they are removed. They can also pose as any other member, but only to that one. With the owner's file they can let people in.
- **Past states are not protected from that.** Whoever kept the sealed states, such as the host, and later gets a member's file can open what was sent to that member.
- **The host can tell the same member from day to day,** and so when somebody usually plays. Members see it too, from the age of the state.
- **The app connects every time it runs,** and not only when you play together. That is what Pause is for.

For a level, a zone and a list of items this is a fair price.

## Why one server for each group

One server for everyone would see the addresses of all players and when they play, with duties under privacy laws. Anyone could start a party there, so it would need stricter limits and someone who watches it, and an outage or a flood would hit everyone. The app would also have a fixed place it talks to. With one for each group, those who can see anything are friends, strangers rarely find it, and nobody has to run a service for people they don't know.

## What people are told

**Before joining or starting,** on the page:

> The others in the party see the name you choose, your level, zone, next step, what your build needs, and when your app was last open. This goes on until you pause or leave. Whoever runs the server cannot read it. They can see your IP address and when the app is open. The owner of the party decides who gets in. Only join people you trust.

**Who hosts inside the app,** before the first start: that every party code holds the address of their home, and that Windows may ask whether others may reach the app.

**Who runs a server,** in the instructions:

- The server's address is in every party code. At home, that is your home's address on the internet. If you don't want to share it, use a rented server or a private network such as Tailscale or WireGuard.
- Forward only the one port, and don't run it as root.
- Docker opens published ports past some firewalls, such as `ufw`.
- Make a new start key if the old one got out. Parties and the address stay.

**The Readme** has to change with the feature:

- "No account, no server, no tracking" becomes: no account, no tracking, and no server unless you join a party, which is then one that you or a friend runs.
- "All of it stays on your computer" gets the exception, with the list of what is shared, and `party.json` joins the list of files.
- [SECURITY.md](../SECURITY.md) adds: reading or changing what a party shares without being in it, and a member or server that makes an app do anything but show progress and mark items.

## Before it is released

- The limits above are covered by tests, with six members, a member who is removed and tries the old code, a handover while someone is away and one that the server keeps back, an owner restored from a backup, a made-up list, a server that changes, repeats and holds back messages, and a server with another key.
- The Security Engineer reads the server, the app's part and the change to `release.yml`.
- Two people try it over the internet with a server at home.
