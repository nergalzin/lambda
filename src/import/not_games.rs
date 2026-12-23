//! Telling games apart from launchers, tools and emulators.
//!
//! Launchers only know that something is installed next to the games: a desktop entry in the
//! "Game" category can be Steam itself, and Steam lists Proton and its runtimes as apps.

use std::path::Path;

/// Categories of programs that are not games even when they also say "Game".
const CATEGORIES: &[&str] = &[
    "Network",
    "FileTransfer",
    "Utility",
    "PackageManager",
    "System",
    "Settings",
    "Development",
    "Emulator",
    "Monitor",
    "Audio",
    "AudioVideo",
    "Video",
    "Graphics",
    "Office",
];

/// Lowercase, with everything that is not a letter or a digit turned into one space.
const NAMES: &[&str] = &[
    // Stores and launchers
    "steam",
    "epic games launcher",
    "epic games store",
    "epic games",
    "heroic games launcher",
    "heroic",
    "lutris",
    "faugus",
    "faugus launcher",
    "bottles",
    "itch",
    "itch io",
    "battle net",
    "battle net launcher",
    "ea app",
    "ea desktop",
    "origin",
    "ubisoft connect",
    "uplay",
    "gog galaxy",
    "gog galaxy 2 0",
    "rockstar games launcher",
    "xbox",
    "xbox app",
    "amazon games",
    "minigalaxy",
    "gamehub",
    "cartridges",
    "gamerdeck",
    "prism launcher",
    "minecraft launcher",
    "playnite",
    // Tools
    "goverlay",
    "protonup qt",
    "protontricks",
    "steamtinkerlaunch",
    "parsec",
    "mangohud",
    "wine",
    "winecfg",
    // Emulators
    "retroarch",
    "pcsx2",
    "dolphin emulator",
    "rpcs3",
    "duckstation",
    "ppsspp",
    "cemu",
    "ryujinx",
    "yuzu",
    "citra",
    "melonds",
    "mgba",
    "xemu",
];

/// Names of desktop entries and Flatpak ids, lowercase.
const DESKTOP_IDS: &[&str] = &[
    "steam",
    "com.valvesoftware.steam",
    "heroic",
    "com.heroicgameslauncher.hgl",
    "net.lutris.lutris",
    "lutris",
    "io.github.faugus.faugus-launcher",
    "faugus-launcher",
    "com.usebottles.bottles",
    "io.itch.itch",
    "itch",
    "page.kramo.cartridges",
    "hu.kramo.cartridges",
    "io.github.nergalzin.gamerdeck",
    "io.github.nergalzin.lambda",
    "io.github.sharkwouter.minigalaxy",
    "com.github.tkashkin.gamehub",
    "org.prismlauncher.prismlauncher",
    "io.github.benjamimgois.goverlay",
    "goverlay",
    "net.davidotek.pupgui2",
    "com.github.matoking.protontricks",
    "parsecd",
    "com.moonlight_stream.moonlight",
    "dev.lizardbyte.app.sunshine",
    "org.libretro.retroarch",
    "retroarch",
    "net.pcsx2.pcsx2",
    "pcsx2",
];

const COMMANDS: &[&str] = &[
    "steam",
    "heroic",
    "lutris",
    "faugus-launcher",
    "bottles",
    "itch",
    "goverlay",
    "protontricks",
    "steamtinkerlaunch",
    "parsecd",
    "moonlight",
    "sunshine",
    "retroarch",
    "pcsx2",
    "pcsx2-qt",
    "cartridges",
    "gamerdeck",
];

/// Programs that run the command after them.
const WRAPPERS: &[&str] = &[
    "env",
    "mangohud",
    "gamemoderun",
    "prime-run",
    "nice",
    "taskset",
];

/// Whether a name is a launcher, a tool, an emulator or a Steam runtime.
pub fn is_not_a_game_name(name: &str) -> bool {
    let normalized = name
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    NAMES.contains(&normalized.as_str()) || is_steam_tool(&name.trim().to_lowercase())
}

/// What Steam installs next to the games.
fn is_steam_tool(name: &str) -> bool {
    let is_version = |text: &str| {
        text.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | ' ' | '-'))
    };
    let starts_word = |word: &str| {
        name.strip_prefix(word)
            .is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
    };
    if let Some(version) = name.strip_prefix("proton ") {
        return [
            "experimental",
            "hotfix",
            "easyanticheat runtime",
            "battleye runtime",
        ]
        .contains(&version)
            || (version.starts_with(|c: char| c.is_ascii_digit()) && is_version(version));
    }
    name.strip_prefix("proton-ge").is_some_and(is_version)
        || [
            "steamworks common redistributables",
            "steamvr",
            "steam controller configs",
            "wallpaper engine",
        ]
        .contains(&name)
        || name.starts_with("source sdk base 20")
        || name
            .strip_suffix(" dedicated server")
            .is_some_and(|game| !game.is_empty())
        || ["steam linux runtime", "gamerdeck", "cartridges"]
            .into_iter()
            .any(starts_word)
}

/// The words of a command line, from the program on: no wrappers and no field codes (%U, @@u).
fn command_words(command: &str) -> Vec<String> {
    let words = shlex::split(command)
        .unwrap_or_else(|| command.split_whitespace().map(str::to_owned).collect());
    words
        .into_iter()
        .filter(|word| !word.starts_with('%') && !word.starts_with("@@"))
        .skip_while(|word| {
            WRAPPERS.contains(&word.as_str()) || (word.contains('=') && !word.starts_with('-'))
        })
        .collect()
}

/// The program a command line runs (for a Flatpak, its id), and whether it is told what to open:
/// "steam %U" opens Steam, "pcsx2-qt -fullscreen game.iso" plays a game.
fn program_and_target(command: &str) -> (String, bool) {
    let words = command_words(command);
    let name = |word: &String| {
        Path::new(word)
            .file_name()
            .map_or(String::new(), |name| name.to_string_lossy().into())
    };
    let mut rest = words.iter();
    let mut program = rest.next().map(name).unwrap_or_default();
    if program == "flatpak" && words.get(1).is_some_and(|word| word == "run") {
        rest.next();
        program = rest
            .find(|word| !word.starts_with('-'))
            .cloned()
            .unwrap_or(program);
    }
    (program, rest.any(|word| !word.starts_with('-')))
}

/// Whether a desktop entry in the "Game" category is not a game.
///
/// Names always count. The rest only counts when the entry opens the program itself: a shortcut
/// that starts one game on an emulator is a game.
pub fn is_not_a_game_entry<S: AsRef<str>>(
    id: &str,
    name: &str,
    command: &str,
    categories: &[S],
) -> bool {
    if is_not_a_game_name(name) {
        return true;
    }
    let (program, has_target) = program_and_target(command);
    !has_target
        && (categories
            .iter()
            .any(|category| CATEGORIES.contains(&category.as_ref()))
            || DESKTOP_IDS.contains(&id.to_lowercase().as_str())
            || COMMANDS.contains(&program.as_str())
            || DESKTOP_IDS.contains(&program.to_lowercase().as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launchers_tools_and_runtimes_are_not_games() {
        for name in [
            "Proton 11.0",
            "Proton 9.0-4",
            "Proton Experimental",
            "Proton Hotfix",
            "Proton EasyAntiCheat Runtime",
            "Proton-GE 9-1",
            "Steam Linux Runtime 4.0",
            "Steam Linux Runtime 3.0 (sniper)",
            "Steamworks Common Redistributables",
            "SteamVR",
            "Wallpaper Engine",
            "Source SDK Base 2013 Multiplayer",
            "Half-Life Dedicated Server",
            "Steam",
            "Epic Games Launcher",
            "Heroic Games Launcher",
            "Battle.net®",
            "EA app",
            "GOG GALAXY",
            "ProtonUp-Qt",
            "PCSX2",
            "Gamerdeck (TESTE)",
            "Cartridges",
        ] {
            assert!(is_not_a_game_name(name), "{name}");
        }
    }

    #[test]
    fn games_with_similar_names_are_games() {
        for name in [
            "Elden Ring",
            "Street Fighter™ 6",
            "Proton Pulse",
            "Epic Mickey",
            "Heroic Hearts",
            "Steam Hammer",
            "Origin of the Universe",
            "Portal",
            "Cartridgesque",
            "東方",
            "Half-Life",
        ] {
            assert!(!is_not_a_game_name(name), "{name}");
        }
    }

    #[test]
    fn entries_that_open_a_program_are_not_games() {
        for (id, name, command, categories) in [
            (
                "steam",
                "Steam",
                "/usr/bin/steam %U",
                &["Network", "Game"][..],
            ),
            ("x", "Client", "heroic %U", &["Game"]),
            ("parsecd", "P", "/usr/bin/parsecd %u", &["Game"]),
            ("x", "Emulator", "x %f", &["Game", "Emulator"]),
            ("x", "Some tool", "env FOO=1 goverlay", &["Game"]),
            (
                "x",
                "Client",
                "flatpak run com.valvesoftware.Steam @@u %U @@",
                &["Game"],
            ),
            (
                "x",
                "Client",
                "flatpak run --branch=stable com.valvesoftware.Steam",
                &["Game"],
            ),
        ] {
            assert!(
                is_not_a_game_entry(id, name, command, categories),
                "{command}"
            );
        }
    }

    #[test]
    fn entries_that_open_a_game_are_games() {
        for (id, command, categories) in [
            ("supertuxkart", "supertuxkart", &["Game", "ArcadeGame"][..]),
            ("0ad", "0ad %f", &["Game", "StrategyGame"]),
            (
                "gt4",
                r#"mangohud pcsx2-qt -fullscreen "/roms/GT4.iso""#,
                &["Game", "Emulator"],
            ),
            (
                "sf",
                "flatpak run org.libretro.RetroArch -L core.so rom.sfc",
                &["Game"],
            ),
            ("elden", "steam steam://rungameid/1245620", &["Game"]),
        ] {
            assert!(
                !is_not_a_game_entry(id, "A Game", command, categories),
                "{command}"
            );
        }
    }
}
