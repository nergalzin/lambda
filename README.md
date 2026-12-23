<div align="center">
  <img src="data/icons/hicolor/scalable/apps/io.github.nergalzin.Lambda.svg" width="128" height="128" alt="The icon of Lambda">

  <h1>Lambda</h1>

  <p>Launch all your games</p>
</div>

A game launcher for Linux, written in Rust with GTK 4 and libadwaita. It is the successor of
[Gamerdeck](https://github.com/nergalzin/gamerdeck), a fork of
[Cartridges](https://apps.gnome.org/Cartridges/) by kramo.

It imports the games of your launchers, and adds, edits, hides, removes and launches them, with the
mouse, the keyboard or a controller.

![The library: a banner with the game in focus, the games played last, the covers with their launcher and ProtonDB rating, and the legend of the controller](docs/screenshots/library.png)

## Screenshots

The games in these pictures do not exist: their names, covers, ratings and play times were made up
for them.

| | |
|---|---|
| ![The page of a game](docs/screenshots/game.png) | ![The collections of a game](docs/screenshots/collections.png) |
| **The page of a game**, with its play time and ProtonDB rating | **Collections.** A game can be in many |
| ![The import preferences](docs/screenshots/import.png) | ![The online preferences](docs/screenshots/online.png) |
| **Import** from ten sources, each with its switch | **Online services**, off until you turn them on |

![A collection in light mode, with the sidebar and the PlayStation symbols](docs/screenshots/collection-light.png)

**A collection in light mode**, with the sidebar and the legend with PlayStation symbols.

## Install

There are two ways, and none needs `sudo`. Choose one: with both, the menu shows only one of them.

| | From the source code | Flatpak |
|---|---|---|
| Best for | Arch, CachyOS and other up to date systems | Any system with Flatpak |
| Library | `~/.local/share/lambda` | `~/.var/app/io.github.nergalzin.Lambda` |

Both add Lambda to the applications menu, with its icon. On the first run Lambda copies the library
of Gamerdeck or Cartridges, if you have one. The original is only read, and the copy is made once.

### From the source code

1. Install what it needs. On Arch Linux and CachyOS (`sudo` is for this step only, because it
   installs packages of the system):

   ```sh
   sudo pacman -S --needed git rust pkgconf gtk4 libadwaita openssl sqlite systemd-libs glib2-devel
   ```

   On other systems: Rust 1.92, GTK 4.14 and libadwaita 1.6, or newer, `glib-compile-resources`, and
   the development files of OpenSSL, SQLite and udev.
2. Get the code and install it:

   ```sh
   git clone https://github.com/nergalzin/lambda.git
   cd lambda
   scripts/install.sh
   ```

3. Open Lambda from the applications menu, or run `~/.local/bin/lambda`.

**Update:** in the same folder, run `scripts/update.sh`. Your library and settings stay.

**Uninstall:** run `scripts/uninstall.sh`. It removes what was installed, and asks before deleting
your library and settings. `--keep-data` and `--delete-data` skip the question. Then you can delete
the folder with the code.

### Flatpak

1. Get the code as above, and build the package. The first time it downloads about 2 GB of tools:

   ```sh
   flatpak install --user flathub org.flatpak.Builder
   scripts/build-flatpak.sh
   ```

2. Install it:

   ```sh
   flatpak install --user Lambda.flatpak
   ```

**Update:** run `git pull`, and then `scripts/build-flatpak.sh` and the command of step 2 again.

**Uninstall:** `flatpak uninstall --user io.github.nergalzin.Lambda` keeps your library and settings.
Add `--delete-data` to delete them too.

The Flatpak can read and write your files, to find the libraries of the launchers; use the network,
for the online services; read your controllers; and run commands outside of the sandbox, which is
how it starts your games.

## Search from GNOME

With the Flatpak, the games also appear in the search of GNOME. Installed in `~/.local` they do not,
because GNOME only looks in the folders of the system. Hidden games never appear.

From a terminal, `lambda --search TEXT` opens with a search and `lambda --launch ID` launches a game.
The ID is the name of its file in `games/`, without `.json`.

## Use it

- Click a card, or press Enter on it, to open the page of the game. The button on its corner plays
  it at once. A preference swaps the two.
- Right click a card (or press the Menu key) for the rest: edit, hide, remove, open its launcher.
- Type anywhere to search by name or developer. Enter goes to the results.
- The banner shows the game under the pointer or with the focus. Below it, Continue Playing has the
  games played last, when the window is taller than 820 pixels. A preference hides it.
- Hidden games are in the menu, under "Show Hidden".

| Keys | What they do |
|---|---|
| Ctrl+F | Search |
| Ctrl+N | Add a game |
| Ctrl+I | Import games |
| Ctrl+Z | Undo an import, hiding, removing, or changing a collection |
| Ctrl+H | Show the hidden games |
| F9 | Show or hide the list of sources |
| Delete | Remove the game of the page |
| Ctrl+, | Preferences |
| Ctrl+Q | Quit |

Removing a game only marks its file as removed (`"removed": true`); the file and the cover stay.

## Favorites and collections

The menu of a game, and the buttons of its page, add it to the favorites and to your collections. A
game can be in many. "Collections…" also creates new ones. Both appear in the sidebar.

To rename or delete a collection, open it and use the pencil on top. Its games stay in the library.
A collection goes away with its last game.

## Play time

The page of a game and the banner show how long you played it, and the menu can sort by it.

- **Steam, Lutris, Heroic and Faugus** count it themselves. Lambda reads their numbers from this
  computer, without the internet, so they include what you played before. With more than one Steam
  account, it is the one used last.
- **Games that Lambda starts itself** (desktop entries, RetroArch, Legendary, Flatpak games and the
  ones you add) are counted from now on, also with the window closed. Less than a minute does not
  count. They are kept in `playtime.jsonl`, in the folder of the library.
- **Bottles and itch** games have no play time.

In the Flatpak, a game that is started by a desktop entry has no play time either, because Lambda
cannot see when it ends.

## Use a controller

Xbox and PlayStation controllers work as they are, with a cable or Bluetooth, and others that Linux
knows. A legend at the bottom shows what each button does while you use one. In Preferences you can
keep it always, or never, and choose its symbols.

| Xbox | PlayStation | What it does |
|---|---|---|
| D-pad or left stick | D-pad or left stick | Move. Hold to repeat |
| A | Cross | Play the game, or press what has the focus |
| B | Circle | Go back, or close the menu, the dialog or the search |
| X | Square | Menu of the game |
| Y | Triangle | Search |
| LB, RB | L1, R1 | Previous and next source |
| Menu | Options | Show or hide the list of sources |

Lambda ignores the controller while another window is in front, so it does nothing while you play.

## Import games

Use the + button, then Import. Lambda reads Steam, Lutris, Faugus, Heroic, Bottles, itch, Legendary,
RetroArch, Flatpak games and the desktop entries of the system. It never changes their files.
Launchers, tools, emulators and runtimes like Proton are left out.

In Preferences, under Import, you can turn each source off, choose where its library is, and import
every time Lambda starts.

- A game you uninstalled leaves the library, and comes back as it was if you install it again.
- When a launcher or a disk cannot be read, its games stay.
- A game you removed is not imported again. "Removed Games", in the same page, brings it back.

## Online services

All of them are off until you turn them on in Preferences, under Online. With them off, Lambda does
not use the internet.

| Service | What it gives | What it is sent |
|---|---|---|
| ProtonDB | A badge with how well each game runs on Linux | The Steam ID of the game. For games of other launchers, their title goes to the Steam store to find it |
| Steam | The developer of your Steam games. Apps that are not games are removed, with Undo | The Steam ID of the games |
| SteamGridDB | Covers for the games you import, or for all with Update Covers | Your key, and the Steam ID or the title of the games |

To use SteamGridDB:

1. Create a free account at [steamgriddb.com](https://www.steamgriddb.com) and get a key in
   [its preferences](https://www.steamgriddb.com/profile/preferences/api).
2. Paste it in Preferences, Online, API Key. It is kept in `~/.config/lambda/settings.json`, which
   only your user can read, and is only sent to SteamGridDB.
3. Turn on Download Covers.

Covers can be animated (GIF, WebP or PNG). They move under the pointer and in the page of the game,
unless animations are off in your system. A cover you chose yourself is never replaced.

## Files

| Folder | What it has |
|---|---|
| `~/.local/share/lambda` | The games (`games/*.json`) and their covers (`covers/`) |
| `~/.config/lambda` | The settings |
| `~/.cache/lambda` | The ratings of ProtonDB, kept for a week |

The game files use the format of Cartridges. Keys that Lambda does not know are kept.

## Development

`cargo run --release` runs it without installing.

`scripts/screenshots.sh` makes the pictures of this page again, on a virtual display and with a made-up
library. It needs KWin and Pillow.

`scripts/test.sh` runs every check: format, lints, and the tests, including the real window on a
virtual display (it needs `kwin_wayland` and `dbus-run-session`).
`LAMBDA_SHOTS=folder` also saves pictures of the window.

| Path | What it is |
|---|---|
| `src/game.rs`, `library.rs`, `query.rs`, `launch.rs`, `platform.rs`, `dates.rs`, `settings.rs` | The logic, without widgets |
| `src/import/` | Reading each launcher (`scan`), and deciding what changes (`plan`) |
| `src/emulators.rs` | Recognizing the emulator and the console of a game |
| `src/online/` | The only code that uses the internet: one file per service |
| `src/animation.rs` | Reading and playing animated covers |
| `src/gamepad.rs` | Reading controllers, and what each button means |
| `src/host.rs` | Files and programs outside of the Flatpak |
| `src/search_provider.rs` | The search of GNOME |
| `src/playtime.rs` | Reading and counting the play time |
| `src/artwork.rs` | Turning images into covers and blurred backdrops |
| `src/covers.rs` | Decoding covers in the background, with a 64 MB cache |
| `src/ui/window.rs` | The window: it owns the games and everything that changes them |
| `src/ui/shelf.rs`, `card.rs`, `item.rs` | The grid with its search, a card, and a game as a list item |
| `src/ui/sidebar.rs`, `details.rs`, `editor.rs`, `preferences.rs`, `import_page.rs`, `online_page.rs` | The other parts of the window |
| `src/ui/home.rs`, `banner.rs`, `rail.rs` | What is above the library |
| `src/ui/controller.rs`, `hints.rs` | Moving with a controller, and the legend |
| `src/ui/collections.rs` | Favorites and collections |
| `src/ui/online.rs` | What the window does with the online services |
| `examples/bench.rs` | Start time, memory and search time of a given library |
| `examples/scan.rs` | Prints what an import would find, without changing anything |

## License

GPL-3.0-or-later (see [LICENSE](LICENSE)), like Cartridges, on which it is based. Thanks to kramo
and the Cartridges contributors.

The icon of the app is based on the one of Cartridges, by kramo and contributors, modified in 2026
(GPL-3.0-or-later). The console icons have their own licenses: see
[data/consoles/README.md](data/consoles/README.md).

Lambda is not affiliated with or endorsed by Valve.
