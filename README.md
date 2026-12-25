# Game Manager

An app that fixes games that break after an update. It clears a game's old settings so the game makes fresh ones, like "Clear data" on Android, and it keeps your saves safe while doing it. It runs on Windows, Linux and Mac, and it's written entirely in Rust.

Please read [What has been tested](#what-has-been-tested) before you use it on a game you care about.

## What it does

The app finds your installed games and gives each one a page with these buttons:

- **Reset settings:** clears the settings and keeps the saves.
- **Export saves:** copies the saves into one .zip file that you can keep or move to another computer.
- **Import saves:** puts exported saves back. The ones you have now are backed up first.
- **Restore:** undoes any reset, clear or import.
- **Clear everything:** clears settings and saves, after a warning.

Nothing happens until you've seen the exact list of files and pressed the button a second time.

**Try it first:** press **Try a practice game**. It makes a pretend game with made-up files, so you can press every button with nothing real at stake.

## Which games it finds

| | Windows | Linux | Mac |
|---|---|---|---|
| Steam | yes | yes, also Flatpak and Snap | yes |
| Epic Games | yes | yes, the new launcher | yes |
| GOG | yes | yes, from GOG's own installers | yes |
| EA | yes | through Lutris | add by hand |
| Ubisoft | yes | through Lutris | not made for Mac |
| Battle.net | yes | through Lutris | yes |
| Rockstar | yes | through Lutris | not made for Mac |
| Xbox app | yes | not made for Linux | not made for Mac |
| Heroic | | yes | yes |
| Lutris | | yes | |
| App Store | | | yes |

On Linux it also handles Windows games that run in Proton or Wine: it looks inside the small Windows folder that belongs to the game.

Use **Add game** for anything else, and pick the folder the game is installed in.

## How it keeps your files safe

- **Backup first:** every file is copied and the copy is checked before the original is removed. If any step fails, everything is put back.
- **Unsure means keep:** if the list calls a file both settings and save, doesn't say what it is, or its name looks like a save, Reset settings leaves it alone and tells you.
- **Only the game's own folders:** the app refuses whole folders like Documents or AppData, system folders, other games' folders, and links to other places.
- **Install folder:** settings inside the game's install folder start unticked, because some came with the game and the game can't make them again.
- **Not while playing:** it stops if the game is running, if it can't tell whether it is, or if a file is in use.
- **Careful imports:** programs, scripts and files that try to go anywhere else are left out.
- **Power cuts:** if the app is cut off halfway, it offers to put back what it had moved the next time it starts.

Backups are ordinary folders. They stay until you delete them.

- **Windows:** `%LocalAppData%\GameManager\Backups`
- **Linux:** `~/.local/share/GameManager/Backups`
- **Mac:** `~/Library/Application Support/GameManager/Backups`

## What it can't do yet

- **Registry inside Proton and Wine:** some Windows games keep settings in the Windows registry. On Linux and Mac the app leaves that part alone and says so on the game's page.
- **Xbox app and Game Pass saves:** these use their own format, so the app leaves them alone. Settings can still be reset.
- **Games with no listed folders:** many games on PCGamingWiki have no folders filled in yet. The app does nothing for those.
- **Windows games added by hand on Linux:** the app doesn't know which Wine folder they use. Games in Lutris or Heroic are fine.
- **Online copies:** Steam and other stores may bring old files back after a reset. The app warns you when a game has this.
- **Saves from another person:** some games only load saves from the account that made them.

## What has been tested

Every change runs the tests on real Windows, Linux and Mac machines at GitHub. They use made-up folders, and cover broad and odd paths, links, locked files, a running game, full drives, failures at each step, damaged backups and hostile import files. The finished program is also opened on each system, where it has to get the location list and find a made-up copy of a well-known game.

The app has **not** been tried with real installed games or real store launchers yet.

## Opening it the first time

The program isn't signed with a paid certificate, so the system asks about it once.

- **Windows:** if a blue "Windows protected your PC" box appears, press **More info**, then **Run anyway**.
- **Mac:** open it once and close the warning. Then go to **System Settings**, **Privacy & Security**, scroll down and press **Open Anyway**.
- **Linux:** unpack the file and open `GameManager`. If nothing happens, install the package `libxkbcommon-x11-0` (called `libxkbcommon-x11` on Fedora and Arch).

If the window stays black, start the program with `--simple-graphics`.

## Where the locations come from

The app downloads the [Ludusavi Manifest](https://github.com/mtkennerly/ludusavi-manifest) (MIT license) the first time it starts and checks for a newer one once a week. That list is built from [PCGamingWiki](https://www.pcgamingwiki.com/), whose text is shared under [CC BY-NC-SA 3.0](https://creativecommons.org/licenses/by-nc-sa/3.0/). That license doesn't allow commercial use, so it matters if this app is ever sold. This repository doesn't contain a copy of the list.

If a folder is wrong or missing, fixing the game's page on PCGamingWiki fixes it for everyone.

The app sends nothing about you or your games anywhere. Downloading the list is the only time it goes online by itself.

## How this repository is laid out

- `windows`, `linux`, `mac`: one folder for each system, and inside it one folder for each store.
- `shared/core`: what all three need, such as backups, the safety rules and reading the list. It's written once, so a safety fix reaches every system.
- `shared/window`: the window and its buttons.
- `shared/testing`: the made-up computer that the tests run on.

## Building it yourself

Install [Rust](https://rustup.rs), then run the line for your system. The program appears in `target/release`, or in `out` for Linux and Mac.

```
cargo build --release -p gm-windows
bash linux/package.sh
bash mac/package.sh
```

To run the tests:

```
cargo test --workspace
```

The parts written by others that the program contains are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md), and in the app itself under **Credits**.
