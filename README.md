# Lambda

A game launcher for Linux, written in Rust with GTK 4 and libadwaita. It is the successor of
[Gamerdeck](https://github.com/nergalzin/gamerdeck), a fork of
[Cartridges](https://apps.gnome.org/Cartridges/) by kramo.

**Early development.** It imports the games of your launchers, and adds, edits, hides, removes and
launches them, with the mouse, the keyboard or a controller. Translations are still to come.

## Run it

You need Rust 1.92 or newer, GTK 4.14 or newer and libadwaita 1.6 or newer, and
`glib-compile-resources` (part of the GLib development files) and the OpenSSL and udev development files.

```sh
cargo run --release
```

On the first run it copies the library of Gamerdeck or Cartridges to `~/.local/share/lambda`. The
original is only read. The copy is made once: what changes in the other app later does not appear
here. To copy it again, close Lambda and delete that folder.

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
| Ctrl+Z | Undo an import, hiding or removing |
| Ctrl+H | Show the hidden games |
| F9 | Show or hide the list of sources |
| Delete | Remove the game of the page |
| Ctrl+, | Preferences |
| Ctrl+Q | Quit |

Removing a game only marks its file as removed (`"removed": true`); the file and the cover stay.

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
| `src/artwork.rs` | Turning images into covers and blurred backdrops |
| `src/covers.rs` | Decoding covers in the background, with a 64 MB cache |
| `src/ui/window.rs` | The window: it owns the games and everything that changes them |
| `src/ui/shelf.rs`, `card.rs`, `item.rs` | The grid with its search, a card, and a game as a list item |
| `src/ui/sidebar.rs`, `details.rs`, `editor.rs`, `preferences.rs`, `import_page.rs`, `online_page.rs` | The other parts of the window |
| `src/ui/home.rs`, `banner.rs`, `rail.rs` | What is above the library |
| `src/ui/controller.rs`, `hints.rs` | Moving with a controller, and the legend |
| `src/ui/online.rs` | What the window does with the online services |
| `examples/bench.rs` | Start time, memory and search time of a given library |
| `examples/scan.rs` | Prints what an import would find, without changing anything |

## License

GPL-3.0-or-later (see [LICENSE](LICENSE)), like Cartridges, on which it is based. Thanks to kramo
and the Cartridges contributors. The console icons have their own licenses: see
[data/consoles/README.md](data/consoles/README.md).

Lambda is not affiliated with or endorsed by Valve.
