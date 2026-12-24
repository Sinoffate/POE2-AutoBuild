# Running a party server

**You may not need this.** Since 2.11.0 the app can host a party by itself, on Windows and on Linux: open the Party page and click "Host on this computer". Friends can then connect while your app is open. The server on this page is for a party that is always on.

A party server lets the apps of friends show each other their progress. One of you runs it, and the others need nothing but the app. It runs on Linux, on a PC, a rented server or a small home server with a 64-bit processor (x86-64 or ARM). It needs about 1 MB of memory and hardly any processor time.

What you share is encrypted, and the server cannot read it. [PARTY-SECURITY.md](PARTY-SECURITY.md) has the details.

**This is new.** It was tested with simulated bad connections, but nobody has tried it between homes over the internet yet, or on a real ARM computer. If something does not work, please [open an issue](https://github.com/Sinoffate/POE2-AutoBuild/issues).

[The wiki](https://github.com/Sinoffate/POE2-AutoBuild/wiki/Party-server) goes through the setup step by step, also with Docker Compose and with an image that you build yourself. This page has the short version and all settings.

## Before you start

- **Your address is in every party code.** At home, that is your home's address on the internet. If you don't want to share it, use a rented server or a private network such as Tailscale or WireGuard.
- **Friends outside your network** have to reach port 7777 (TCP). At home, forward this one port on your router to the computer with the server. The server never opens a port by itself.
- **Docker opens published ports past some firewalls,** such as `ufw`.

## With Docker or Podman

```
docker run -d --name party --restart unless-stopped \
  --read-only --cap-drop ALL --security-opt no-new-privileges \
  --memory 64m --pids-limit 32 \
  -v party-data:/data -p 7777:7777 \
  ghcr.io/sinoffate/poe2-autobuild-party:2.4.0
```

For Podman, write `podman` instead of `docker`. It does not need root. Two things differ:

- When you run it without root, add `--network pasta`. Without that, some versions, such as 4.9, make everyone seem to have the same address.
- Nothing starts the container again after the computer restarts, unless you write `--restart always` instead of `--restart unless-stopped` and run these two once, as the user who runs the container:

```
systemctl --user enable podman-restart.service
loginctl enable-linger
```

## Without a container

Download `party-server-v2.4.0-linux-x64.tar.gz`, or `arm64` for a 64-bit ARM processor, from the [releases](https://github.com/Sinoffate/POE2-AutoBuild/releases). Then, in the folder where you unpacked it:

```
sudo install -m 755 party-server /usr/local/bin/
sudo install -m 644 party-server.service /etc/systemd/system/
sudo systemctl enable --now party-server
```

It gets a user of its own and can only write to its own folder.

## What to give to your friends

Commands go to the running server. In a container they start with `docker exec party /party-server`, and with systemd with `sudo PARTY_DATA=/var/lib/party-server party-server`.

| Command | What it does |
| --- | --- |
| `address <host> [port]` | Shows the server's address with its key, such as `party.example.org:7777/3f0c…`. The host is the name or IP address where others reach you |
| `start-key` | Shows the key that lets someone start a party |
| `new-start-key` | Replaces that key, in case it got out. Parties and the address stay |
| `parties` | Lists the parties by number, size and last use |
| `delete <number>` | Deletes one |

Whoever starts the party needs the address and the start key, and enters both in the app. Everyone else only needs the party code from that person.

## If friends cannot reach it

Someone outside your network can test the port with `nc -vz party.example.org 7777`. If that fails, it is usually one of these.

- **Your provider gives several homes one address.** Compare the internet address that your router shows with the one that a "what is my IP" page shows. If they differ, or the router's is between 100.64.0.0 and 100.127.255.255, forwarding a port does not help. Ask your provider for an IPv4 address of your own, or use IPv6, a private network or a rented server.
- **It works for friends but not at home.** Many routers do not let you reach your own internet address from inside. Give out a name instead of a number. Then, on each PC at home, let that name lead to the server's address in your network, with a line such as `192.168.1.20 party.example.org` in the file `/etc/hosts`, or `C:\Windows\System32\drivers\etc\hosts` on Windows. The app recognises the server by its key, so this is safe.
- **Your home's address changed.** The address is in every party code and in everyone's app. With a name from a dynamic DNS service it can change, because the app looks the name up each time it connects.
- **IPv6** needs no forwarding, but the router's firewall has to let port 7777 through to the server. If a name has both kinds of address, the app tries one after the other, for 5 seconds each.
- **A web proxy or web tunnel is in between.** The server does not speak HTTP or TLS, so it does not work behind an ordinary web proxy, Cloudflare Tunnel's web addresses or Tailscale Funnel. A proxy that passes plain TCP on works, but it hides where connections come from, so set `PARTY_PER_ADDRESS` to 0. A private network such as Tailscale or WireGuard works without any forwarding.

## Settings

These are variables of the environment: `-e NAME=value` for the container, or `Environment=NAME=value` in the service file. The usual values are fine for most.

| Name | Usually | What it is |
| --- | --- | --- |
| `PARTY_PORT` | 7777 | The port, from 1024. In a container, change the first number of `-p 7777:7777` instead |
| `PARTY_LIMIT` | 20 | Parties at the same time. 100 full ones need up to 40 MB, so for more, raise `--memory` or `MemoryMax` too |
| `PARTY_SIGNING_IN` | 32 | Connections that have not signed in yet |
| `PARTY_PER_ADDRESS` | 4 | How many of those may come from one address. 0 turns every limit for one address off |
| `PARTY_DATA` | `/data` | The folder for its files |

**If friends are turned away although the server is not busy,** your container setup may hide where connections come from, so that everybody seems to have the same address. Docker can do that for friends who come over IPv6, and Podman and Docker without root for everyone. With Podman, `--network pasta` helps. Otherwise set `PARTY_PER_ADDRESS` to 0.

## Its files

The data folder holds the server's key, the start key, and the parties. Whoever has the server's key can pretend to be your server, but still cannot read what members share.

- **To move the server,** stop it and take the whole folder with you. With Podman, `podman volume export party-data -o party-data.tar` puts it into one file. On the other computer, `podman volume create party-data` and `podman volume import party-data party-data.tar` bring it back. That file has the server's key in it, so delete it on both computers afterwards. If its address changes, everyone has to enter the new one.
- **If the folder is lost,** the server gets a new key and with it a new address. Members keep their party, and one with the new start key can bring it back.
- A party that nobody used for 60 days is deleted.

## Updates

The server does not update itself. The app shows the owner of a party when a newer one is out. For a container, get the new image, remove the old container with `docker rm -f party`, and start it again as above. The parties are in `party-data` and stay.

To check that a download was made by this project:

```
gh attestation verify oci://ghcr.io/sinoffate/poe2-autobuild-party:2.4.0 --repo Sinoffate/POE2-AutoBuild \
  --signer-workflow Sinoffate/POE2-AutoBuild/.github/workflows/release.yml
gh attestation verify party-server-v2.4.0-linux-x64.tar.gz --repo Sinoffate/POE2-AutoBuild \
  --signer-workflow Sinoffate/POE2-AutoBuild/.github/workflows/release.yml
```
