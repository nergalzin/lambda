# Lambda

A game launcher for Linux, written in Rust with GTK 4 and libadwaita. It is the successor of
[Gamerdeck](https://github.com/nergalzin/gamerdeck), a fork of
[Cartridges](https://apps.gnome.org/Cartridges/) by kramo.

**Early development.** It opens an existing library, and adds, edits, hides, removes and launches
games. It cannot import games from Steam and the other launchers yet.

## Run it

You need Rust 1.92 or newer, GTK 4.14 or newer and libadwaita 1.6 or newer, and
`glib-compile-resources` (part of the GLib development files).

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
- Hidden games are in the menu, under "Show Hidden".

| Keys | What they do |
|---|---|
| Ctrl+F | Search |
| Ctrl+N | Add a game |
| Ctrl+Z | Undo hiding or removing |
| Ctrl+H | Show the hidden games |
| F9 | Show or hide the list of sources |
| Delete | Remove the game of the page |
| Ctrl+, | Preferences |
| Ctrl+Q | Quit |

Removing a game only marks its file as removed (`"removed": true`); the file and the cover stay.

## Files

| Folder | What it has |
|---|---|
| `~/.local/share/lambda` | The games (`games/*.json`) and their covers (`covers/`) |
| `~/.config/lambda` | The settings |

The game files use the format of Cartridges. Keys that Lambda does not know are kept.

## Development

`scripts/test.sh` runs every check: format, lints, and the tests, including the real window on a
virtual display (it needs `kwin_wayland` and `dbus-run-session`).
`LAMBDA_SHOTS=folder` also saves pictures of the window.

| Path | What it is |
|---|---|
| `src/game.rs`, `library.rs`, `query.rs`, `launch.rs`, `platform.rs`, `dates.rs`, `settings.rs` | The logic, without widgets |
| `src/artwork.rs` | Turning images into covers and blurred backdrops |
| `src/covers.rs` | Decoding covers in the background, with a 64 MB cache |
| `src/ui/window.rs` | The window: it owns the games and everything that changes them |
| `src/ui/shelf.rs`, `card.rs`, `item.rs` | The grid with its search, a card, and a game as a list item |
| `src/ui/sidebar.rs`, `details.rs`, `editor.rs`, `preferences.rs` | The other parts of the window |
| `examples/bench.rs` | Start time, memory and search time of a given library |

## License

GPL-3.0-or-later (see [LICENSE](LICENSE)), like Cartridges, on which it is based. Thanks to kramo
and the Cartridges contributors.

Lambda is not affiliated with or endorsed by Valve.
