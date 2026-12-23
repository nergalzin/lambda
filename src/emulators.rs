//! Recognizing the emulator, and so the console, of a game started through one.

use std::path::Path;

use crate::platform::Client;

pub struct Emulator {
    pub id: &'static str,
    pub console: &'static str,
    pub client: Client,
    /// Other names of its program, lowercase.
    aliases: &'static [&'static str],
}

macro_rules! emulators {
    ($($id:literal $console:literal $name:literal $command:literal $flatpak:literal [$($alias:literal)*];)*) => {
        &[$(Emulator {
            id: $id,
            console: $console,
            client: Client { name: $name, command: $command, flatpak: $flatpak },
            aliases: &[$($alias),*],
        }),*]
    };
}

static EMULATORS: &[Emulator] = emulators! {
    "pcsx2" "ps2" "PCSX2" "pcsx2-qt" "net.pcsx2.PCSX2" ["pcsx2-qt"];
    "dolphin" "gamecube" "Dolphin" "dolphin-emu" "org.DolphinEmu.dolphin-emu" ["dolphin-emu"];
    "rpcs3" "ps3" "RPCS3" "rpcs3" "net.rpcs3.RPCS3" [];
    "ppsspp" "psp" "PPSSPP" "ppsspp" "org.ppsspp.PPSSPP" ["ppsspp-qt"];
    "cemu" "wiiu" "Cemu" "cemu" "info.cemu.Cemu" [];
    "ryujinx" "switch" "Ryujinx" "ryujinx" "org.ryujinx.Ryujinx" [];
    "yuzu" "switch" "Yuzu" "yuzu" "org.yuzu_emu.yuzu" [];
    "xemu" "xbox" "xemu" "xemu" "app.xemu.xemu" [];
    "duckstation" "ps1" "DuckStation" "duckstation" "org.duckstation.DuckStation" [];
    "melonds" "nds" "melonDS" "melonDS" "net.kuribo64.melonDS" ["melonds-qt"];
    "citra" "3ds" "Citra" "citra-qt" "org.citra_emu.citra" ["citra-qt"];
    "mgba" "gba" "mGBA" "mgba-qt" "io.mgba.mGBA" ["mgba-qt"];
    "snes9x" "snes" "Snes9x" "snes9x-gtk" "com.snes9x.Snes9x" ["snes9x-gtk"];
    "mesen" "nes" "Mesen" "Mesen" "com.github.toyvan.mesen" [];
};

const WRAPPERS: [&str; 4] = ["mangohud", "gamemoderun", "prime-run", "gamescope"];

pub fn by_id(id: &str) -> Option<&'static Emulator> {
    EMULATORS.iter().find(|emulator| emulator.id == id)
}

/// The picture of a console, in the resources of the app.
pub fn console_icon(console: &str) -> Option<String> {
    let file = match console {
        "ps1" | "ps2" | "ps3" | "psp" => "playstation.svg",
        "xbox" => "xbox.svg",
        "dreamcast" | "megadrive" => "sega.svg",
        "gamecube" => "gamecube.png",
        "wiiu" => "wiiu.png",
        "switch" => "switch.png",
        "n64" => "n64.png",
        "nds" => "nds.png",
        "3ds" => "3ds.png",
        "gba" => "gba.png",
        "gbc" => "gbc.png",
        "snes" => "snes.png",
        "nes" => "nes.png",
        _ => return None,
    };
    Some(format!("/io/github/nergalzin/Lambda/consoles/{file}"))
}

/// The emulator a command line starts, even behind the usual wrappers. Only
/// the program counts: a later word may be anything.
pub fn detect(command: &str) -> Option<&'static Emulator> {
    let words = shlex::split(command)?;
    let mut words = words.iter().map(String::as_str).peekable();
    loop {
        let word = words.next()?;
        let program = Path::new(word).file_name()?.to_str()?;
        if program == "env" {
            while words
                .peek()
                .is_some_and(|word| word.contains('=') || word.starts_with('-'))
            {
                words.next();
            }
        } else if program == "flatpak" {
            words.find(|word| *word == "run")?;
            let app = words.find(|word| !word.starts_with('-'))?;
            return EMULATORS
                .iter()
                .find(|emulator| emulator.client.flatpak == app);
        } else if !WRAPPERS.contains(&program) {
            let program = program.to_lowercase();
            return EMULATORS.iter().find(|emulator| {
                emulator.id == program || emulator.aliases.contains(&program.as_str())
            });
        }
    }
}
