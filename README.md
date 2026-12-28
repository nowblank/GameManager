# Game Manager

An app that fixes games that break after an update. It clears a game's old settings so the game makes fresh ones, like "Clear data" on Android, and it keeps your saves safe while doing it. It runs on Windows, Linux and Mac, and it's written entirely in Rust.

Please read [What has been tested](#what-has-been-tested) before you use it on a game you care about.

## What it does

The app finds your installed games and gives each one a page with these buttons:

- **Clear everything:** clears settings, saves and the rest, after a warning.
- **Reset settings:** clears only the settings and keeps the saves.
- **Clear cache and logs:** clears only caches, logs and crash reports, which a game makes again by itself.
- **Clear saves:** clears only the saves, after a warning.
- **Clear unsorted data:** clears what nobody has labelled, or what holds settings and saves in one place, after a warning. It only shows when there is some.
- **Restore:** undoes any reset, clear or import.
- **Export saves:** copies the saves into one .zip file that you can keep or move to another computer.
- **Import saves:** puts exported saves back. The ones you have now are backed up first.

The page also lists every place where the game keeps its data, with a link that opens it.

Nothing happens until you've seen the exact list of files and pressed the button a second time.

**In a large library:** search by name, or show one store, only games with backups, or games whose folders aren't known. The arrow keys walk through the list. **Options** has the colours, the text size and the keyboard shortcuts.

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
| Amazon Games | yes | through Heroic | through Heroic |
| Riot Games | yes | not made for Linux | add by hand |
| itch.io | yes | yes | yes |
| Heroic | | yes | yes |
| Lutris | | yes | |
| App Store | | | yes |

On Linux it also handles Windows games that run in Proton or Wine: it looks inside the small Windows folder that belongs to the game.

Games that the itch app installed outside its own folder aren't found yet, so add those by hand.

A title with an edition behind it, such as "Digital Deluxe Edition", is matched to the game itself. Remasters and definitive editions are never guessed, because they often keep their files somewhere else.

Use **Add game** for anything else, and pick the folder the game is installed in. If the location list doesn't have the game, choose **It isn't in this list** and add its folders yourself.

## Adding your own folders

On any game's page, **Add folder** and **Add file** add a place that the app doesn't know. The app asks what's in it, and that decides which button clears it:

| You say | Cleared by |
|---|---|
| Settings | Reset settings. Anything named like a save is held back. |
| Cache and logs | Clear cache and logs |
| Saves | Clear saves, after a warning |
| I'm not sure, or it's a mix | Clear unsorted data, after a warning |

**Clear everything** takes them all. A place you add gets the same backup as any other. The app refuses whole drives, system folders, other people's folders, main folders like Documents or AppData, a game's whole install folder and places that belong to another game. **Remove** only takes a place off the page. Its files stay, and older backups of it can still be restored.

## How it keeps your files safe

- **Backup first:** every file is copied and the copy is checked before the original is removed. If any step fails, everything is put back.
- **Unsure means keep:** if the list calls a file both settings and save, doesn't say what it is, or its name looks like a save, Reset settings leaves it alone and tells you.
- **One button, one kind:** a button never takes more than its name says. Caches and logs are told apart by the names of their folders and files.
- **Only the game's own folders:** the app refuses whole folders like Documents or AppData, system folders, other games' folders, and links to other places.
- **Install folder:** settings inside the game's install folder start unticked, because some came with the game and the game can't make them again.
- **Not while playing:** it stops if the game is running, if it can't tell whether it is, or if a file is in use. This also works for a game folder that is a link to another drive.
- **Exports are read back:** an exported file is checked from start to end before the app says it's done, and it never replaces another file unasked.
- **Careful imports:** programs, scripts and files that try to go anywhere else are left out.
- **Power cuts:** if the app is cut off halfway, it offers to put back what it had moved the next time it starts.

Backups are ordinary folders. They stay until you delete them, and each game's page shows how much room they take. A backup knows by itself where its files belong, also for folders you added.

- **Windows:** `%LocalAppData%\GameManager\Backups`
- **Linux:** `~/.local/share/GameManager/Backups`
- **Mac:** `~/Library/Application Support/GameManager/Backups`

## What it can't do yet

- **Registry inside Proton and Wine:** some Windows games keep settings in the Windows registry. On Linux and Mac the app leaves that part alone and says so on the game's page.
- **Xbox app and Game Pass saves:** these use their own format, so the app leaves them alone. Settings can still be reset.
- **Games with no listed folders:** many games on PCGamingWiki have no folders filled in yet. You can add them yourself.
- **Registry keys of your own:** you can add folders and files, but not places in the Windows registry.
- **Windows games added by hand on Linux:** the app doesn't know which Wine folder they use. Games in Lutris or Heroic are fine.
- **Online copies:** Steam and other stores may bring old files back after a reset. The app warns you when a game has this.
- **Saves from another person:** some games only load saves from the account that made them.

## What has been tested

Every change runs the tests on real Windows, Linux and Mac machines at GitHub. They use made-up folders, and cover broad and odd paths, wrong picks of your own, links, locked files, a running game, full drives, failures at each step, damaged backups and hostile import files. The finished program is also opened on each system, where it has to get the location list and find a made-up copy of a well-known game.

The app has **not** been tried with real installed games or real store launchers yet.

## Opening it the first time

The program isn't signed with a paid certificate, so the system asks about it once.

- **Windows:** if a blue "Windows protected your PC" box appears, press **More info**, then **Run anyway**.
- **Mac:** open it once and close the warning. Then go to **System Settings**, **Privacy & Security**, scroll down and press **Open Anyway**.
- **Linux:** unpack the file and open `GameManager`. If nothing happens, install the package `libxkbcommon-x11-0` (called `libxkbcommon-x11` on Fedora and Arch).

If the graphics chip can't open the window, the app tries again without it. If the window stays black, start the program with `--simple-graphics` yourself.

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
