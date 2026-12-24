# Security

## Which versions get fixes

Only the [newest release](https://github.com/Sinoffate/POE2-AutoBuild/releases/latest). The app updates itself, so a fix reaches players as a new version. A fix for a serious security problem is released as soon as it is ready, and does not wait for the next planned version.

## Report a problem

**Do not open an issue or a pull request for it.** Everyone could read about it before it is fixed.

Use GitHub's private reporting: open the [Security tab](https://github.com/Sinoffate/POE2-AutoBuild/security) of this repository and choose [Report a vulnerability](https://github.com/Sinoffate/POE2-AutoBuild/security/advisories/new). You need a GitHub account. Only you and the people who maintain this project can read the report.

Please write:

- the app's version and your system
- what someone could do with it, and what they need for that
- the steps to see it, with a file or link if there is one
- whether anyone else knows about it

Take out the names of characters, accounts and party members.

There is no promised time for an answer, and no reward. If you want to be named in the notes of the version that fixes it, say so.

## Check a download

Every version after 1.0.0 comes with signed proof that this repository's release workflow made it from the main branch. With [GitHub's command line tool](https://cli.github.com) you can check a file:

```
gh attestation verify poe2-autobuild-v<version>-<system>.zip --repo Sinoffate/POE2-AutoBuild --signer-workflow Sinoffate/POE2-AutoBuild/.github/workflows/release.yml
```

The app checks this itself before it installs an update.

## What counts

Problems in the app, its updates or this repository. For example:

- a shared build, a backup, a copied item, a price list or a line in the game's log that makes the app run something, write outside its own files, or stop at every start
- an update that installs something else than this project's release
- reading or changing what a party shares without being in it, or a member or server that makes an app do anything but show progress and mark items
- names from the game leaving your computer
- anything that makes the app read the game's memory or send input to the game, which it must never do

A problem in the game or on its website belongs with [Grinding Gear Games](https://www.pathofexile.com/support), and one in Path of Building with [its own project](https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2).
