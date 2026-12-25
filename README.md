# Game Manager

A Windows app that fixes games that break after an update. It clears a game's old settings so the game makes fresh ones, like "Clear data" on Android, and it keeps your saves safe while doing it.

This is the first version. Please read [What has been tested](#what-has-been-tested) before you use it on a game you care about.

## What it does

The app finds your installed games and gives each one a page with these buttons:

- **Reset settings:** clears the settings and keeps the saves.
- **Export saves:** copies the saves into one .zip file that you can keep or move to another PC.
- **Import saves:** puts exported saves back. The ones you have now are backed up first.
- **Restore:** undoes any reset, clear or import.
- **Clear everything:** clears settings and saves, after a warning.

Nothing happens until you've seen the exact list of files and pressed the button a second time.

## Try it first

Press **Try a practice game**. It makes a pretend game with made-up files, so you can press every button with nothing real at stake.

## Which games it finds

Steam, Epic Games, GOG, EA, Ubisoft, Battle.net, Rockstar and the Xbox app. Use **Add game** for anything else, and pick the folder the game is installed in.

## How it keeps your files safe

- **Backup first:** every file is copied and the copy is checked before the original is removed. If any step fails, everything is put back.
- **Unsure means keep:** if the list calls a file both settings and save, doesn't say what it is, or its name looks like a save, Reset settings leaves it alone and tells you.
- **Only the game's own folders:** the app refuses whole folders like Documents or AppData, Windows folders, other games' folders, and links to other places.
- **Install folder:** settings inside the game's install folder start unticked, because some came with the game and the game can't make them again.
- **Not while playing:** it stops if the game is running or a file is in use.
- **Careful imports:** programs, scripts and files that try to go anywhere else are left out.
- **Power cuts:** if the app is cut off halfway, it offers to put everything back the next time it starts.

Backups are ordinary folders in `%LocalAppData%\GameManager\Backups`. They stay until you delete them.

## What it can't do yet

- **Xbox app and Game Pass saves:** these use their own format, so the app leaves them alone. Settings can still be reset.
- **Games with no listed folders:** many games on PCGamingWiki have no folders filled in yet. The app does nothing for those.
- **Online copies:** Steam and other stores may bring old files back after a reset. The app warns you when a game has this.
- **Saves from another person:** some games only load saves from the account that made them.
- **Settings shared by everyone on the PC:** a few older games keep them where only an administrator can change them. The app leaves these alone.

## What has been tested

All tests use made-up folders. They cover broad and odd paths, links, locked files, a running game, full drives, failures at each step, damaged backups and hostile import files.

The app has **not** been tried with real installed games or real store launchers yet.

## Where the locations come from

The app downloads the [Ludusavi Manifest](https://github.com/mtkennerly/ludusavi-manifest) (MIT license) the first time it starts and checks for a newer one once a week. That list is built from [PCGamingWiki](https://www.pcgamingwiki.com/), whose text is shared under [CC BY-NC-SA 3.0](https://creativecommons.org/licenses/by-nc-sa/3.0/). That license doesn't allow commercial use, so it matters if this app is ever sold. This repository doesn't contain a copy of the list.

If a folder is wrong or missing, fixing the game's page on PCGamingWiki fixes it for everyone.

The app sends nothing about you or your games anywhere. Downloading the list is the only time it goes online by itself.

## If the window stays black

Some graphics drivers can't draw the window. Start the app with `GameManager.exe --simple-graphics`.

## Building it yourself

Install the [.NET 10 SDK](https://dotnet.microsoft.com/download/dotnet/10.0), then run `build.cmd`. The program appears in the `out` folder.

To run the tests:

```
dotnet run --project tests/GameManager.Tests
dotnet run --project tests/GameManager.UiTests
```

- `src/GameManager.Core`: finding games, reading the list, backups, export and import
- `src/GameManager.App`: the window
- `tests`: the tests, each on a made-up PC in a temporary folder

The parts written by others that the program contains are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
