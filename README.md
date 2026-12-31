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

![The Stage layout: the image of the game that is chosen fills the window, with its name, play time, ProtonDB rating and buttons, over a row with the other covers](docs/screenshots/stage.png)

## Layouts

Choose one in the main menu, under Layout, or in Preferences.

| Layout | How it is |
|---|---|
| **Stage** (the default) | The game takes the window, over a row with the others |
| **Split** | The game stays on the left, and the grid on the right scrolls |
| **Scroll** | The game on top and a grid below. The top gets small when you scroll |

| | |
|---|---|
| ![The Split layout](docs/screenshots/split.png) | ![The Scroll layout](docs/screenshots/scroll.png) |
| **Split** | **Scroll** |

## Screenshots

The games in these pictures do not exist: their names, covers, ratings and play times were made up
for them.

| | |
|---|---|
| ![A collection, with the PlayStation symbols](docs/screenshots/collection.png) | ![The collections of a game](docs/screenshots/collections.png) |
| **A collection**, with the PlayStation symbols | **Collections.** A game can be in many |
| ![The preferences, in the place of the library with their categories on the left](docs/screenshots/preferences.png) | ![The preferences in a panel on the right, with the library beside them](docs/screenshots/panel.png) |
| **Preferences**, inside of the window | **The side panel**, which keeps the library in view |
| ![The import preferences](docs/screenshots/import.png) | ![The online preferences](docs/screenshots/online.png) |
| **Import** from ten sources, each with its switch | **Online services**, off until you turn them on |
| ![The reports of ProtonDB about a game, with the launch options that worked](docs/screenshots/reports.png) | ![The games of Steam and Heroic with the version of Proton of each one](docs/screenshots/proton.png) |
| **Reports of ProtonDB**, with launch options to apply | **Proton**, for each game of Steam and Heroic |
| ![The versions of Proton, with who uses them](docs/screenshots/versions.png) | |
| **The versions of Proton**, to install and remove | |

## Install

There are three ways, and none needs `sudo`. Choose one.

| | AppImage | Flatpak | From the source code |
|---|---|---|---|
| Best for | Trying it: one file, nothing to install | Any system with Flatpak | Arch, CachyOS and other up to date systems |
| In the applications menu | No, unless you add it | Yes | Yes |
| Library | `~/.local/share/lambda` | `~/.var/app/io.github.nergalzin.Lambda` | `~/.local/share/lambda` |

On the first run Lambda copies the library of Gamerdeck or Cartridges, if you have one. The original
is only read, and the copy is made once.

The AppImage and the Flatpak are in the [releases](https://github.com/nergalzin/lambda/releases), for
x86_64 computers.

### AppImage

1. Download the file that ends in `.AppImage` and put it in a folder where it can stay.
2. Let it run: in your file manager, open its Properties and turn on "Executable as Program", or run
   `chmod +x Lambda-*.AppImage`.
3. Open it with two clicks.

It needs glibc 2.39 or newer (Ubuntu 24.04, Fedora 40, Debian 13 and later). On older systems, use the
Flatpak. To have it in the applications menu, open it with
[Gear Lever](https://flathub.org/apps/it.mijorus.gearlever).

**Update:** in the main menu, Check for Updates.

**Uninstall:** delete the file. Your library and settings stay in the folders listed in
[Files](#files): delete them too if you do not want them.

### Flatpak

1. Download the file that ends in `.flatpak`.
2. In the folder where it is, run:

   ```sh
   flatpak install --user ./Lambda-*.flatpak
   ```

3. Open Lambda from the applications menu.

**Update:** in the main menu, Check for Updates.

**Uninstall:** `flatpak uninstall --user io.github.nergalzin.Lambda` keeps your library and settings.
Add `--delete-data` to delete them too.

The Flatpak can read and write your files, to find the libraries of the launchers; use the network,
for the online services and the updates; read your controllers; and run commands outside of the
sandbox, which is how it starts your games and installs its updates.

### From the source code

1. Install what it needs. On Arch Linux and CachyOS (`sudo` is for this step only, because it
   installs packages of the system):

   ```sh
   sudo pacman -S --needed git rust pkgconf gtk4 libadwaita openssl sqlite fontconfig systemd-libs glib2-devel
   ```

   On other systems: Rust 1.92, GTK 4.14 and libadwaita 1.6, or newer, `glib-compile-resources`, and
   the development files of OpenSSL, SQLite, fontconfig and udev.
2. Get the code and install it:

   ```sh
   git clone https://github.com/nergalzin/lambda.git
   cd lambda
   scripts/install.sh
   ```

3. Open Lambda from the applications menu, or run `~/.local/bin/lambda`.

**Update:** in the main menu, Check for Updates, which downloads the new code and builds it. Or run
`scripts/update.sh` in the same folder. Keep that folder: both need it.

**Uninstall:** run `scripts/uninstall.sh`. It removes what was installed, and asks before deleting
your library and settings. `--keep-data` and `--delete-data` skip the question. Then you can delete
the folder with the code.

## Updates

Check for Updates, in the main menu, asks GitHub for the last version. If there is a new one, Lambda
shows what changed and installs it when you say so, checking first that the file is the one that was
published. Your library and settings stay.

In Preferences, under Updates, Lambda can also check every time it starts. That is off until you turn
it on. The question says nothing about you or your games.

## Search from GNOME

With the Flatpak, the games also appear in the search of GNOME. With the others they do not,
because GNOME only looks in the folders of the system. Hidden games never appear.

From a terminal, `lambda --search TEXT` opens with a search and `lambda --launch ID` launches a game.
The ID is the name of its file in `games/`, without `.json`.

## Use it

- Click a cover to choose the game, and Play, two clicks or Enter to play it. A preference makes one
  click enough.
- Right click a cover (or press the Menu key) for the rest: its Proton, search it on the web, edit,
  change its images, hide, remove. The button with three dots has the same.
- Type anywhere to search by name or developer. Enter goes to the results.
- The tabs on top show the favorites, the collections and each source.
- The image behind the game is the one Steam keeps in your computer, one from SteamGridDB, or the cover.
  To choose it yourself, see [Covers and backgrounds](#covers-and-backgrounds).
- Hidden games are in the menu, under "Show Hidden".

| Keys | What they do |
|---|---|
| Ctrl+F | Search |
| Ctrl+N | Add a game |
| Ctrl+I | Import games |
| Ctrl+Z | Undo an import, hiding, removing, or changing a collection, the launch options or the Proton |
| Ctrl+H | Show the hidden games |
| Delete | Remove the game that is chosen |
| Ctrl+, | Preferences |
| Ctrl+Q | Quit |

Removing a game only marks its file as removed (`"removed": true`); the file and the cover stay.

## Main menu

The button with three lines, F10 or the Menu button of a controller (OPTIONS) opens it. It has the layouts,
the order of the games, the hidden ones, Proton, the preferences, the updates and "Quit Lambda". Choosing a
layout or an order leaves it open, to try several.

In Preferences, under General, "Main Menu" chooses how it looks:

| Visual Panel (the default) | Compact |
|---|---|
| ![The visual panel, with a drawing of each layout and every order in view](docs/screenshots/menu-panel.png) | ![The compact menu, with icons](docs/screenshots/menu-compact.png) |
| A drawing of each layout, and every order in view | Smaller, with icons. Sort opens the orders |

## Preferences

Open them from the main menu or with Ctrl+,. They are inside of the window, in three categories: General,
Import and Online. Back, Esc or the B button of a controller (Circle) returns to the library, and LB and
RB (L1 and R1) change the category.

In General, "Preferences" chooses where they open. The change is seen at once:

| Place | How it is |
|---|---|
| **Full Page** (the default) | In the place of the library, with the categories on the left |
| **Side Panel** | On the right, with the library in view: you see a new layout while you choose it |

## Covers and backgrounds

Right click a cover (or use the button with three dots) and open "Cover…", to change the cover of the
game, or "Background…", to change the image behind it. The two buttons on top go from one to the other.

- It shows the images SteamGridDB has for that game. Click one to use it.
- If the game is not the right one, change the name on top.
- "Choose a File…" uses an image of yours, also with SteamGridDB off. It is copied to the library.
- "Use Automatic" goes back to the image Lambda finds by itself.

The images you choose are never replaced by a download. The background is the same in the three
layouts. Searching needs [SteamGridDB](#online-services) turned on.

## Proton

For the games of Steam, right click a cover (or use the button with three dots) and open "Proton…" to
choose the version that runs the game. It is the same choice as in the properties of the game in Steam,
under Compatibility.

- It lists the versions in this computer: the ones from Valve, the ones in `compatibilitytools.d` in the
  folder of Steam, like GE-Proton, and the ones installed in the system.
- "Default of Steam" leaves the choice to Steam.
- When the version of a game is not in the computer anymore, it has a warning.
- Undo brings back the one it had.
- Steam has to be closed, because it would undo the change. While it is open, Lambda shows the version and
  offers to open the properties of the game.

This changes only that game in `config/config.vdf`, in the folder of Steam, and leaves a copy of the file
as it was beside it, named `config.vdf.lambda-backup`. It does not use the internet.

### Proton of your games

"Proton", in the main menu, has every game of Steam and of Heroic in your library that uses Proton, with
the icon of its launcher. Press the version of a game to choose another one. The change is saved at once,
and Undo takes it back.

- The tabs show one launcher alone, and the search finds a game by its name. With a controller, LB and RB
  (L1 and R1) change the tab.
- The color beside each version is the one it has in "Manage Versions…". Point at a version to see its whole
  name.
- Close the launcher first: while Steam or Heroic is open, its games can only be looked at.
- Heroic also uses the versions in the folder of Steam, so one download is enough for both.
- For a game of Heroic, only its version changes in `GamesConfig`. The file as it was stays beside it,
  with `.lambda-backup` at the end of its name.
- "Proton…", in the menu of a game of Heroic, opens this page at that game.

### Proton versions

"Manage Versions…", in that page, has two tabs. With a controller, LB and RB (L1 and R1) change between them.

**Installed** has every version in this computer, its size and the games that chose it, by launcher. The bar
shows how much room each one takes.

- Point at a version, or go to its buttons with the keyboard or a controller, to make its part of the bar
  stand out.
- Each version shows three games of each launcher. **and N more** opens all of them, where you can also
  change the version of each one. Back returns to the versions.
- **Free Up…** removes at once the versions that no game chose, after showing which ones. Lambda only knows
  the games of Steam and of Heroic: check the list if you use another launcher with the same versions.
- **The trash** removes one version. If games use it, they go back to the default of their launcher.
- Steam has to be closed to remove the versions in its folder, and Heroic too if its games use them.
- Steam removes the ones of Valve, and asks about each one. It may need them for games without a choice, and
  then downloads them again.
- A version that is the default can't be removed, and the ones of the system are managed by your system.

**Available** has what can be installed.

- **New versions of GE-Proton:** press Turn On, there or in Preferences, under Online. Each time you open
  the page, Lambda asks GitHub for the list and says if there is a newer one than yours.
- **Install** downloads about 600 MB, checks that the file is the one that was published, and puts it in
  `compatibilitytools.d`. You can go on using Lambda meanwhile. If Steam is open, restart it to see the
  new version.
- **The ones of Valve** can only be downloaded by Steam. Install opens Steam, if it is closed, and its
  window to confirm. The progress is then shown here, as far as Steam writes it in its files.
- The versions whose author says not to use them have a warning, and no Install button.

## Favorites and collections

The star and the bookmark beside Play add the game to the favorites and to your collections. Where they do
not fit, in a narrow window, they are in the menu of the game. A game can be in many.
"Collections…" also creates new ones. Both appear in the tabs.

To rename or delete a collection, open it and use the pencil on top. Its games stay in the library.
A collection goes away with its last game.

## Play time

Beside its name, a game shows how long you played it, and the menu can sort by it.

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
| B | Circle | Go back, or close the menu, the dialog or the search. In the games, open the main menu at "Quit Lambda": A (Cross) quits, B (Circle) stays |
| X | Square | Menu of the game |
| Y | Triangle | Search |
| LB, RB | L1, R1 | Previous and next source |
| Menu | Options | Main menu |

The buttons of the window, like the one that closes it, are at the right end of the top of every page.

Lambda ignores the controller while another window is in front, so it does nothing while you play.

## Import games

Use the + button, then Import. Lambda reads Steam, Lutris, Faugus, Heroic, Bottles, itch, Legendary,
RetroArch, Flatpak games and the desktop entries of the system. Importing never changes their files.
Launchers, tools, emulators and runtimes like Proton are left out.

In Preferences, under Import, you can turn each source off, choose where its library is, and import
every time Lambda starts.

- A game you uninstalled leaves the library, and comes back as it was if you install it again.
- When a launcher or a disk cannot be read, its games stay.
- A game you removed is not imported again. "Removed Games", in the same page, brings it back.

## Online services

All of them are off until you turn them on in Preferences, under Online. With them off, Lambda only
uses the internet when you check for updates.

| Service | What it gives | What it is sent |
|---|---|---|
| ProtonDB | How well each game runs on Linux, and the [reports](#reports-of-protondb) about it | The Steam ID of the game, to ProtonDB, and to GitHub when you open its reports. For games of other launchers, their title goes to the Steam store to find it |
| Steam | The developer of your Steam games. Apps that are not games are removed, with Undo | The Steam ID of the games |
| GE-Proton | The list of [versions](#proton-versions), when you open the page, and the ones you install | Nothing about you or your games, to GitHub |
| SteamGridDB | Covers and backgrounds for the games you import, or for all with Update Covers, and the ones you search in Cover… and Background… | Your key, and the Steam ID or the title of the games, or the name you search |

### Reports of ProtonDB

With ProtonDB on, click the rating beside the name of a game to read what other people say about it,
without leaving Lambda. On top are the launch options that worked for more people.

- The **i** button explains each part: what it does, when it helps, and if it is not needed anymore.
- **Copy** works for every game.
- **View on ProtonDB** opens the page of the game in your browser.
- **Apply…** is for the games of Steam. It shows what the game has now and what it would have, which you
  can change before you accept, and Undo brings the old ones back.
- Steam has to be closed, because it would undo the change. While it is open, Lambda offers to copy the
  launch options and open the properties of the game.
- Anyone can write a report. Launch options that run commands, start unknown programs or load files have
  a warning and no Apply button.

Applying changes only that line in `localconfig.vdf`, in the folder of Steam, and leaves a copy of the
file as it was beside it, named `localconfig.vdf.lambda-backup`.

The reports come from [lambda-api-proton](https://github.com/nergalzin/lambda-api-proton), which publishes
the monthly export of ProtonDB, so the last ones may be missing. They are asked for only when you open
them. They contain information from [ProtonDB](https://www.protondb.com), made available under the
[Open Database License](https://opendatacommons.org/licenses/odbl/1-0/).

To use SteamGridDB:

1. Create a free account at [steamgriddb.com](https://www.steamgriddb.com) and get a key in
   [its preferences](https://www.steamgriddb.com/profile/preferences/api).
2. Paste it in Preferences, Online, API Key. It is kept in `~/.config/lambda/settings.json`, which
   only your user can read, and is only sent to SteamGridDB.
3. Turn on Download Covers and Backgrounds.

Covers can be animated (GIF, WebP or PNG). The one of the game that is chosen moves,
unless animations are off in your system. A cover you chose yourself is never replaced.

## Files

| Folder | What it has |
|---|---|
| `~/.local/share/lambda` | The games (`games/*.json`) their covers (`covers/`) and backgrounds (`art/`) |
| `~/.config/lambda` | The settings |
| `~/.cache/lambda` | The ratings of ProtonDB, kept for a week, and the font of the names |

The game files use the format of Cartridges. Keys that Lambda does not know are kept.

## Development

`cargo run --release` runs it without installing.

`scripts/screenshots.sh` makes the pictures of this page again, on a virtual display and with a made-up
library. It needs KWin and Pillow.

`scripts/test.sh` runs every check: format, lints, and the tests, including the real window on a
virtual display (it needs `kwin_wayland` and `dbus-run-session`).
`LAMBDA_SHOTS=folder` also saves pictures of the window.

`scripts/build-appimage.sh` and `scripts/build-flatpak.sh` build the packages, in `dist`. The first one
works in a Debian of its own, in `~/.cache/lambda-appimage`, which `--clean` deletes. The second one
needs `flatpak install --user flathub org.flatpak.Builder`.

### Publish a version

1. Change the version in `Cargo.toml` and say what is new in
   `data/io.github.nergalzin.Lambda.metainfo.xml`. Commit.
2. Run `scripts/build-release.sh`.
3. Run `scripts/publish.sh`. It shows what is new and the files, asks, and then pushes and creates the
   tag and the release. `--dry-run` only shows them. It needs the
   [GitHub CLI](https://cli.github.com), after `gh auth login`.

Without the GitHub CLI, push and create a release in the page of GitHub with the tag `v` and the
version, like `v0.2.0`. Add the two files of `dist` without changing their names: the updates look for
them. What you write there is what the app shows.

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
| `src/artwork.rs` | Turning images into covers |
| `src/art.rs` | Finding the image behind a game, and its color |
| `src/fonts.rs` | The font of the names |
| `src/update.rs` | Installing a new version, and what an AppImage needs |
| `src/covers.rs` | Decoding covers in the background, with a 64 MB cache |
| `src/ui/window.rs` | The window: it owns the games and everything that changes them |
| `src/ui/stage.rs` | The page: its three layouts and the image behind |
| `src/ui/current.rs`, `hero.rs` | The game that is chosen |
| `src/ui/games.rs`, `tile.rs`, `game_menu.rs`, `item.rs` | The row and the grid, a cover, its menu, and a game as a list item |
| `src/ui/top.rs`, `tabs.rs` | The bar on top, with the tabs and the search |
| `src/ui/updates.rs` | Checking for updates |
| `src/ui/preferences.rs`, `import_page.rs`, `online_page.rs` | The page of the preferences, and its categories |
| `src/ui/editor.rs` | The dialog to add and edit a game |
| `src/ui/controller.rs`, `hints.rs` | Moving with a controller, and the legend |
| `src/ui/main_menu.rs` | The main menu, in its two styles |
| `src/ui/collections.rs` | Favorites and collections |
| `src/ui/protondb_page.rs` | The reports of ProtonDB |
| `src/explain.rs`, `src/ui/explain.rs` | What each launch option does |
| `src/launch_options.rs`, `src/ui/launch_options.rs` | Changing the launch options of a game of Steam |
| `src/proton.rs`, `src/ui/proton.rs` | Choosing the version of Proton of a game of Steam |
| `src/heroic_proton.rs`, `src/ui/proton_games.rs` | The Proton of the games of Heroic, and the page with every game |
| `src/proton_files.rs`, `src/ui/proton_page.rs` | Installing and removing versions of Proton, and their page |
| `src/vdf.rs` | Reading and replacing the settings files of Steam |
| `src/ui/images.rs` | Choosing the cover of a game and the image behind it |
| `src/ui/online.rs` | What the window does with the online services |
| `examples/bench.rs` | Start time, memory and search time of a given library |
| `examples/scan.rs` | Prints what an import would find, without changing anything |

## License

GPL-3.0-or-later (see [LICENSE](LICENSE)), like Cartridges, on which it is based. Thanks to kramo
and the Cartridges contributors.

The icon of the app is based on the one of Cartridges, by kramo and contributors, modified in 2026
(GPL-3.0-or-later). The console icons have their own licenses: see
[data/consoles/README.md](data/consoles/README.md). The names of the games are written with a font made
from Archivo (SIL Open Font License 1.1): see [data/fonts/README.md](data/fonts/README.md).

Lambda is not affiliated with or endorsed by Valve.
