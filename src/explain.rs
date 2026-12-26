//! What the parts of launch options do, in words for who plays.
//!
//! Checked in December 2026 with the documentation and the code of Proton, GE-Proton,
//! Proton-CachyOS, DXVK, vkd3d-proton, Mesa, MangoHud and gamescope. The reports are from many
//! years, and a lot of what they tell to use does nothing anymore: that is said too.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Current,
    /// Only these versions of Proton have it
    Only(&'static str),
    /// It does nothing in the Proton of today
    Old,
}

#[derive(Debug)]
pub struct Entry {
    pub group: &'static str,
    /// The first one is the most used
    pub names: &'static [&'static str],
    pub state: State,
    pub text: &'static str,
}

const GE: State = State::Only("GE-Proton and Proton-CachyOS");
const GE_ONLY: State = State::Only("GE-Proton");
const CACHY: State = State::Only("Proton-CachyOS");

pub const ENTRIES: &[Entry] = &[
    Entry {
        group: "Graphics",
        names: &["PROTON_USE_WINED3D", "PROTON_USE_WINED3D11"],
        state: State::Current,
        text: "Draws DirectX 9, 10 and 11 with OpenGL and not with Vulkan (DXVK). Try it when an old game shows a black screen or your graphics card has no good Vulkan. It is slower in most games.",
    },
    Entry {
        group: "Graphics",
        names: &["PROTON_NO_D3D11"],
        state: State::Current,
        text: "Hides DirectX 11 from the game, for the ones that can also use DirectX 9 and run better with it.",
    },
    Entry {
        group: "Graphics",
        names: &["PROTON_NO_D3D10"],
        state: State::Current,
        text: "Hides DirectX 10 from the game, for the ones that can also use DirectX 9 and run better with it.",
    },
    Entry {
        group: "Graphics",
        names: &["PROTON_DXVK_D3D8"],
        state: State::Current,
        text: "Draws DirectX 8 with Vulkan. For very old games. GE-Proton already does it.",
    },
    Entry {
        group: "Graphics",
        names: &["DXVK_CONFIG"],
        state: State::Current,
        text: "Settings of DXVK, which draws DirectX 8 to 11, separated with a semicolon. For example, dxvk.maxFrameRate = 60 limits the frames per second.",
    },
    Entry {
        group: "Graphics",
        names: &["DXVK_CONFIG_FILE"],
        state: State::Current,
        text: "The file with the settings of DXVK. It has to exist in your computer.",
    },
    Entry {
        group: "Graphics",
        names: &["DXVK_FILTER_DEVICE_NAME"],
        state: State::Current,
        text: "Uses only the graphics card with this in its name, in computers with more than one. With a wrong name the game does not start.",
    },
    Entry {
        group: "Graphics",
        names: &["DXVK_ASYNC"],
        state: State::Old,
        text: "Made the game go on while shaders were prepared, to have less stutter. It only works in modified versions of DXVK: the one of Proton ignores it and has a better way, which is always on.",
    },
    Entry {
        group: "Graphics",
        names: &["DXVK_FRAME_RATE"],
        state: State::Old,
        text: "Limited the frames per second. DXVK removed it: use DXVK_CONFIG=\"dxvk.maxFrameRate = 60\", MangoHud or gamescope.",
    },
    Entry {
        group: "Graphics",
        names: &["DXVK_STATE_CACHE"],
        state: State::Old,
        text: "Was about a cache of older versions of DXVK, which does not exist anymore.",
    },
    Entry {
        group: "Graphics",
        names: &["PROTON_USE_D9VK"],
        state: State::Old,
        text: "Turned on Vulkan for DirectX 9. It is always on since Proton 5.0.",
    },
    Entry {
        group: "Graphics",
        names: &["VKD3D_CONFIG"],
        state: State::Current,
        text: "Options for DirectX 12 games, separated with commas. nodxr turns ray tracing off, and dxr forces it on. no_upload_hvv saves video memory, and may be slower. dxr11 and descriptor_heap are from older versions and are not needed anymore.",
    },
    Entry {
        group: "Graphics",
        names: &["VKD3D_FEATURE_LEVEL"],
        state: State::Current,
        text: "Tells DirectX 12 games that the graphics card has this level, like 12_1, also when it does not. For games that refuse to start.",
    },
    Entry {
        group: "Graphics",
        names: &["VKD3D_SHADER_MODEL"],
        state: State::Current,
        text: "Tells DirectX 12 games that the graphics card has this version of shaders. For games that refuse to start.",
    },
    Entry {
        group: "Graphics",
        names: &["VKD3D_DISABLE_EXTENSIONS"],
        state: State::Current,
        text: "Turns off parts of Vulkan in DirectX 12 games. To avoid a crash or a problem of a driver in one game.",
    },
    Entry {
        group: "Graphics",
        names: &["VKD3D_FRAME_RATE"],
        state: State::Current,
        text: "Limits the frames per second of DirectX 12 games.",
    },
    Entry {
        group: "Graphics",
        names: &["PROTON_VKD3D_HEAP"],
        state: State::Old,
        text: "Tried a new way to use memory in DirectX 12, mostly for NVIDIA. It is now part of vkd3d-proton.",
    },
    Entry {
        group: "Graphics",
        names: &["PROTON_DXVK_LOWLATENCY"],
        state: CACHY,
        text: "Uses a version of DXVK that shows what you do sooner, in DirectX 8 to 11 games.",
    },
    Entry {
        group: "Graphics",
        names: &["ENABLE_VKBASALT"],
        state: State::Current,
        text: "Turns on vkBasalt, which adds sharpness and other effects over the image. It has to be installed.",
    },
    Entry {
        group: "Graphics",
        names: &["PROTON_LOCAL_SHADER_CACHE"],
        state: GE,
        text: "Keeps the shaders of each game apart, also with Shader Pre-Caching off in Steam.",
    },
    Entry {
        group: "Upscaling and HDR",
        names: &["PROTON_FSR4_UPGRADE"],
        state: GE,
        text: "Downloads FSR 4 and uses it in games that have FSR 3.1. For recent AMD graphics cards.",
    },
    Entry {
        group: "Upscaling and HDR",
        names: &["PROTON_FSR4_RDNA3_UPGRADE"],
        state: State::Old,
        text: "Was FSR 4 for the RX 7000. GE-Proton ignores it now: use PROTON_FSR4_UPGRADE.",
    },
    Entry {
        group: "Upscaling and HDR",
        names: &["PROTON_DLSS_UPGRADE"],
        state: GE,
        text: "Downloads a newer DLSS and uses it in the place of the one of the game. For NVIDIA RTX.",
    },
    Entry {
        group: "Upscaling and HDR",
        names: &["PROTON_ENABLE_NGX_UPDATER"],
        state: GE_ONLY,
        text: "Lets the NVIDIA driver download a newer DLSS for the game. It needs a recent driver.",
    },
    Entry {
        group: "Upscaling and HDR",
        names: &["DXVK_NVAPI_DRS_NGX_DLSS_SR_OVERRIDE_RENDER_PRESET_SELECTION"],
        state: State::Current,
        text: "Chooses the model of DLSS, which changes how sharp and how stable the image is. For NVIDIA RTX.",
    },
    Entry {
        group: "Upscaling and HDR",
        names: &["WINE_FULLSCREEN_FSR"],
        state: GE_ONLY,
        text: "Makes a lower resolution fill the screen with FSR 1. Choose a lower resolution in the game, in full screen.",
    },
    Entry {
        group: "Upscaling and HDR",
        names: &["WINE_FULLSCREEN_FSR_STRENGTH"],
        state: GE_ONLY,
        text: "The sharpness of WINE_FULLSCREEN_FSR, from 0, the most, to 5.",
    },
    Entry {
        group: "Upscaling and HDR",
        names: &["WINE_FULLSCREEN_INTEGER_SCALING"],
        state: State::Current,
        text: "Makes a low resolution bigger with sharp pixels. For games with pixel art.",
    },
    Entry {
        group: "Upscaling and HDR",
        names: &["DXVK_HDR"],
        state: State::Current,
        text: "Lets DirectX games use HDR. The screen and the desktop need to have HDR on. The newest GE-Proton finds it by itself.",
    },
    Entry {
        group: "Upscaling and HDR",
        names: &["PROTON_ENABLE_HDR", "PROTON_USE_HDR"],
        state: State::Old,
        text: "Turned HDR on in GE-Proton and Proton-CachyOS. The newest GE-Proton finds HDR by itself, and Proton-CachyOS replaced it with DXVK_HDR.",
    },
    Entry {
        group: "Upscaling and HDR",
        names: &["ENABLE_HDR_WSI"],
        state: State::Current,
        text: "Turns on an extra program that gives HDR to games without PROTON_ENABLE_WAYLAND. It has to be installed.",
    },
    Entry {
        group: "NVIDIA",
        names: &["PROTON_ENABLE_NVAPI"],
        state: State::Old,
        text: "Turned on the features of NVIDIA, like DLSS. Proton already does it.",
    },
    Entry {
        group: "NVIDIA",
        names: &["PROTON_DISABLE_NVAPI"],
        state: State::Current,
        text: "Turns off the features of NVIDIA, like DLSS. For games that crash with them.",
    },
    Entry {
        group: "NVIDIA",
        names: &["PROTON_FORCE_NVAPI"],
        state: State::Current,
        text: "Shows the features of NVIDIA to the game with any graphics card. For tests: it does not bring DLSS to AMD or Intel.",
    },
    Entry {
        group: "NVIDIA",
        names: &["DXVK_ENABLE_NVAPI"],
        state: State::Current,
        text: "Stops DXVK from hiding that the graphics card is an NVIDIA. Proton already takes care of it.",
    },
    Entry {
        group: "NVIDIA",
        names: &["PROTON_HIDE_NVIDIA_GPU"],
        state: State::Current,
        text: "Says that an NVIDIA graphics card is an AMD one, for games that fail when they look for things of the Windows driver. With 0 it is not hidden, which some games need to offer DLSS.",
    },
    Entry {
        group: "NVIDIA",
        names: &["PROTON_NVIDIA_LIBS"],
        state: GE,
        text: "Adds NVIDIA libraries that Proton does not have, for PhysX and others. Use it only in a game that needs them.",
    },
    Entry {
        group: "NVIDIA",
        names: &["__NV_PRIME_RENDER_OFFLOAD"],
        state: State::Current,
        text: "In laptops with two graphics cards, uses the NVIDIA one. It goes together with __GLX_VENDOR_LIBRARY_NAME=nvidia. The program prime-run does the same.",
    },
    Entry {
        group: "NVIDIA",
        names: &["__GLX_VENDOR_LIBRARY_NAME"],
        state: State::Current,
        text: "With nvidia, OpenGL games use the NVIDIA graphics card, in laptops with two.",
    },
    Entry {
        group: "NVIDIA",
        names: &["__VK_LAYER_NV_optimus"],
        state: State::Current,
        text: "With NVIDIA_only, Vulkan games see only the NVIDIA graphics card, in laptops with two.",
    },
    Entry {
        group: "NVIDIA",
        names: &["__GL_SHADER_DISK_CACHE"],
        state: State::Current,
        text: "Keeps the shaders in the disk, to have less stutter the next time. It is on by default.",
    },
    Entry {
        group: "NVIDIA",
        names: &["__GL_SHADER_DISK_CACHE_SKIP_CLEANUP"],
        state: State::Current,
        text: "Does not delete old shaders when the cache is full. Less stutter in big games, and more space used.",
    },
    Entry {
        group: "NVIDIA",
        names: &["__GL_SHADER_DISK_CACHE_SIZE"],
        state: State::Current,
        text: "How big the cache of shaders can be, in bytes.",
    },
    Entry {
        group: "NVIDIA",
        names: &["__GL_SHADER_DISK_CACHE_PATH"],
        state: State::Current,
        text: "The folder of the cache of shaders. It has to exist in your computer.",
    },
    Entry {
        group: "NVIDIA",
        names: &["__GL_THREADED_OPTIMIZATIONS"],
        state: State::Current,
        text: "Lets the driver use another thread in OpenGL games. It can make them faster, or crash.",
    },
    Entry {
        group: "AMD and Intel",
        names: &["RADV_PERFTEST"],
        state: State::Current,
        text: "Tries new things of the AMD driver. Many values of old reports, like gpl, aco and rt, are always on now and do nothing.",
    },
    Entry {
        group: "AMD and Intel",
        names: &["RADV_DEBUG"],
        state: State::Current,
        text: "Turns off parts of the AMD driver, to find the cause of a problem. Many of its values make the game slower.",
    },
    Entry {
        group: "AMD and Intel",
        names: &["AMD_VULKAN_ICD"],
        state: State::Current,
        text: "Chooses the AMD driver when there are two. RADV is the one of almost every system, so it is rarely needed.",
    },
    Entry {
        group: "AMD and Intel",
        names: &["ENABLE_LAYER_MESA_ANTI_LAG"],
        state: State::Current,
        text: "Turns on Anti-Lag, to show what you do sooner. It works in games that offer AMD Anti-Lag 2.",
    },
    Entry {
        group: "AMD and Intel",
        names: &["DRI_PRIME"],
        state: State::Current,
        text: "With 1, uses the other graphics card, in computers with two.",
    },
    Entry {
        group: "AMD and Intel",
        names: &["mesa_glthread"],
        state: State::Current,
        text: "Lets the driver use another thread in OpenGL games. It can make them faster.",
    },
    Entry {
        group: "AMD and Intel",
        names: &["MESA_LOADER_DRIVER_OVERRIDE"],
        state: State::Current,
        text: "Uses another OpenGL driver. With zink, OpenGL goes through Vulkan.",
    },
    Entry {
        group: "AMD and Intel",
        names: &["MESA_VK_WSI_PRESENT_MODE"],
        state: State::Current,
        text: "How the images get to the screen: fifo is with V-Sync, immediate is without it, and mailbox is in between.",
    },
    Entry {
        group: "AMD and Intel",
        names: &["MESA_SHADER_CACHE_MAX_SIZE"],
        state: State::Current,
        text: "How big the cache of shaders can be, like 10G.",
    },
    Entry {
        group: "AMD and Intel",
        names: &["vblank_mode"],
        state: State::Current,
        text: "With 0, turns off V-Sync in OpenGL games.",
    },
    Entry {
        group: "AMD and Intel",
        names: &["VK_ICD_FILENAMES", "VK_DRIVER_FILES"],
        state: State::Current,
        text: "The file of the Vulkan driver to use. The path changes with each system, and with a wrong one the game does not start.",
    },
    Entry {
        group: "Performance and compatibility",
        names: &["PROTON_USE_NTSYNC"],
        state: State::Old,
        text: "Turned on NTSync, which makes the parts of a game wait for each other as in Windows. Proton already uses it when the system has it.",
    },
    Entry {
        group: "Performance and compatibility",
        names: &["PROTON_NO_NTSYNC"],
        state: State::Current,
        text: "Turns NTSync off. For a game that freezes with it.",
    },
    Entry {
        group: "Performance and compatibility",
        names: &["PROTON_NO_FSYNC"],
        state: State::Current,
        text: "Turns off Fsync, one of the ways Proton makes the parts of a game wait for each other. For a game that freezes. It can be slower.",
    },
    Entry {
        group: "Performance and compatibility",
        names: &["PROTON_NO_ESYNC"],
        state: State::Old,
        text: "Turned off Esync, for games that froze. Proton 11 does not have it anymore.",
    },
    Entry {
        group: "Performance and compatibility",
        names: &["WINE_CPU_TOPOLOGY"],
        state: State::Current,
        text: "Shows only some cores of the processor to the game, like 8:0,1,2,3,4,5,6,7. For old games that crash with many cores.",
    },
    Entry {
        group: "Performance and compatibility",
        names: &["PROTON_FORCE_LARGE_ADDRESS_AWARE"],
        state: State::Old,
        text: "Lets 32-bit games use more memory. Proton already does it.",
    },
    Entry {
        group: "Performance and compatibility",
        names: &["PROTON_HEAP_DELAY_FREE"],
        state: State::Current,
        text: "Waits before it frees memory. It avoids crashes in games with that kind of bug.",
    },
    Entry {
        group: "Performance and compatibility",
        names: &["PROTON_USE_WOW64"],
        state: State::Current,
        text: "Runs 32-bit games without the 32-bit libraries of the system.",
    },
    Entry {
        group: "Performance and compatibility",
        names: &["PROTON_SET_GAME_DRIVE"],
        state: State::Current,
        text: "Shows the Steam library as the drive S:. For launchers that do not see enough free space.",
    },
    Entry {
        group: "Performance and compatibility",
        names: &["WINEDLLOVERRIDES"],
        state: State::Current,
        text: "Chooses who gives a library to the game. n,b is first the one in the folder of the game: mods need it, like dinput8=n,b. An empty value turns the library off.",
    },
    Entry {
        group: "Performance and compatibility",
        names: &["OPENSSL_ia32cap"],
        state: State::Current,
        text: "Avoids a crash of old games in newer Intel processors.",
    },
    Entry {
        group: "Performance and compatibility",
        names: &["SteamDeck", "STEAMDECK", "SteamOS"],
        state: State::Current,
        text: "With SteamDeck=1 the game thinks that it is in a Steam Deck. Some games then skip their launcher or change their settings. With 0, the opposite.",
    },
    Entry {
        group: "Performance and compatibility",
        names: &["LD_PRELOAD"],
        state: State::Current,
        text: "Loads a library before the game. Empty, it turns off the one of the Steam overlay, which some people use against stutter that grows with time. The overlay stops working.",
    },
    Entry {
        group: "Performance and compatibility",
        names: &["PROTON_LOG"],
        state: State::Current,
        text: "Writes what happens in a file of your home folder, named steam- and the number of the game. To find why a game does not open. Take it out after.",
    },
    Entry {
        group: "Performance and compatibility",
        names: &["WINEDEBUG"],
        state: State::Current,
        text: "Which messages Wine writes. With -all, none.",
    },
    Entry {
        group: "Window, sound and controllers",
        names: &["PROTON_ENABLE_WAYLAND", "PROTON_USE_WAYLAND"],
        state: GE,
        text: "The game uses Wayland directly, without X11. HDR needs it in some desktops. It is still a test: the Steam overlay and some windows can fail.",
    },
    Entry {
        group: "Window, sound and controllers",
        names: &["WAYLANDDRV_PRIMARY_MONITOR"],
        state: GE,
        text: "The screen where the game opens, by its name, like DP-1. Only with PROTON_ENABLE_WAYLAND.",
    },
    Entry {
        group: "Window, sound and controllers",
        names: &["PROTON_NO_WM_DECORATION"],
        state: GE,
        text: "Takes out the borders your desktop puts in the window of the game.",
    },
    Entry {
        group: "Window, sound and controllers",
        names: &["SDL_VIDEODRIVER", "SDL_VIDEO_DRIVER"],
        state: State::Current,
        text: "With x11 or wayland, chooses how native Linux games open their window.",
    },
    Entry {
        group: "Window, sound and controllers",
        names: &["PULSE_LATENCY_MSEC"],
        state: State::Current,
        text: "Gives more time to the sound, in milliseconds. 60 is common against sound that crackles. Too much, and the sound comes late.",
    },
    Entry {
        group: "Window, sound and controllers",
        names: &["PROTON_ENABLE_HIDRAW"],
        state: State::Current,
        text: "Gives the controller to the game directly. For the features of a DualSense, with Steam Input off.",
    },
    Entry {
        group: "Window, sound and controllers",
        names: &["PROTON_PREFER_SDL", "PROTON_USE_SDL"],
        state: GE,
        text: "Reads the controllers in another way. Try it when the game does not see yours, or mixes its buttons.",
    },
    Entry {
        group: "Window, sound and controllers",
        names: &["HOST_LC_ALL"],
        state: State::Current,
        text: "The language and region the game sees, like ja_JP.UTF-8. For games that show wrong letters or do not open.",
    },
    Entry {
        group: "Window, sound and controllers",
        names: &["GST_PLUGIN_FEATURE_RANK"],
        state: State::Current,
        text: "Chooses who plays the videos of the game. For videos that are black or crash.",
    },
    Entry {
        group: "Window, sound and controllers",
        names: &["PRESSURE_VESSEL_FILESYSTEMS_RW"],
        state: State::Current,
        text: "Lets the game see more folders of your computer. They have to exist.",
    },
    Entry {
        group: "Window, sound and controllers",
        names: &["OBS_VKCAPTURE"],
        state: State::Current,
        text: "Lets OBS record the game directly. The plugin obs-vkcapture has to be installed.",
    },
    Entry {
        group: "Programs",
        names: &["gamemoderun"],
        state: State::Current,
        text: "Turns on GameMode while you play: the processor and the system give priority to the game. It has to be installed.",
    },
    Entry {
        group: "Programs",
        names: &["game-performance"],
        state: State::Current,
        text: "The same idea in CachyOS: it uses the performance profile while you play.",
    },
    Entry {
        group: "Programs",
        names: &["mangohud", "MANGOHUD"],
        state: State::Current,
        text: "Shows the frames per second, the temperatures and the use of your computer over the game. It has to be installed.",
    },
    Entry {
        group: "Programs",
        names: &["MANGOHUD_CONFIG"],
        state: State::Current,
        text: "What MangoHud shows, separated with commas. fps_limit=60 limits the frames per second, and no_display hides the rest.",
    },
    Entry {
        group: "Programs",
        names: &["DXVK_HUD"],
        state: State::Current,
        text: "Shows information over DirectX 8 to 11 games: fps, or compiler, which tells when shaders are being prepared. It does not change the game.",
    },
    Entry {
        group: "Programs",
        names: &["gamescope"],
        state: State::Current,
        text: "Puts the game in a screen of its own. -W and -H are the size of the window, -w and -h the resolution of the game, -r the limit of frames, -f is full screen and -F fsr makes it sharper. What comes after -- runs inside. It has to be installed.",
    },
    Entry {
        group: "Programs",
        names: &["prime-run"],
        state: State::Current,
        text: "Uses the NVIDIA graphics card, in laptops with two.",
    },
    Entry {
        group: "Programs",
        names: &["dlss-swapper"],
        state: State::Current,
        text: "A program of CachyOS that uses the newest model of DLSS. For NVIDIA RTX.",
    },
    Entry {
        group: "Programs",
        names: &["obs-gamecapture", "obs-vkcapture"],
        state: State::Current,
        text: "Lets OBS record the game directly. It has to be installed.",
    },
    Entry {
        group: "Programs",
        names: &["strangle"],
        state: State::Current,
        text: "Limits the frames per second to the number after it. It has to be installed.",
    },
    Entry {
        group: "Programs",
        names: &["env"],
        state: State::Current,
        text: "Sets the variables that come after it.",
    },
    Entry {
        group: "Programs",
        names: &["%command%"],
        state: State::Current,
        text: "The game itself. Steam puts it here: variables and programs go before, and options of the game go after.",
    },
    Entry {
        group: "Options of the games",
        names: &["-vulkan", "--vulkan", "-force-vulkan"],
        state: State::Current,
        text: "Uses Vulkan, in games that have it.",
    },
    Entry {
        group: "Options of the games",
        names: &["-dx11", "-d3d11", "--use-d3d11", "-force-d3d11"],
        state: State::Current,
        text: "Uses DirectX 11, in games that have it. Many run better with it than with DirectX 12.",
    },
    Entry {
        group: "Options of the games",
        names: &["-dx12", "-d3d12"],
        state: State::Current,
        text: "Uses DirectX 12, in games that have it.",
    },
    Entry {
        group: "Options of the games",
        names: &[
            "--launcher-skip",
            "--skip-launcher",
            "-nolauncher",
            "-skiplauncher",
            "/nolauncher",
            "-FastLaunch",
        ],
        state: State::Current,
        text: "Opens the game without its launcher.",
    },
    Entry {
        group: "Options of the games",
        names: &[
            "-novid",
            "-skipintro",
            "--intro-skip",
            "-nosplash",
            "-nostartupmovies",
            "-nointro",
            "-skipStartScreen",
            "--skipStartScreen",
            "+com_skipIntroVideo",
        ],
        state: State::Current,
        text: "Skips the videos or the screens of the start.",
    },
    Entry {
        group: "Options of the games",
        names: &["-windowed", "-window"],
        state: State::Current,
        text: "Opens the game in a window.",
    },
    Entry {
        group: "Options of the games",
        names: &["-noborder", "-borderless", "-popupwindow"],
        state: State::Current,
        text: "Opens the game in a window without borders.",
    },
    Entry {
        group: "Options of the games",
        names: &["-fullscreen"],
        state: State::Current,
        text: "Opens the game in full screen.",
    },
    Entry {
        group: "Options of the games",
        names: &["-nojoy"],
        state: State::Current,
        text: "Turns controllers off, in games of Valve.",
    },
    Entry {
        group: "Options of the games",
        names: &["-high"],
        state: State::Current,
        text: "Asks for more priority in the processor. It rarely changes something.",
    },
    Entry {
        group: "Options of the games",
        names: &["-USEALLAVAILABLECORES"],
        state: State::Current,
        text: "Asks the game to use every core of the processor. Most games already do.",
    },
    Entry {
        group: "Options of the games",
        names: &["+fps_max"],
        state: State::Current,
        text: "Limits the frames per second, in games of Valve. 0 is without a limit.",
    },
    Entry {
        group: "Options of the games",
        names: &["-console"],
        state: State::Current,
        text: "Turns on the console, in games of Valve.",
    },
];

/// A part of launch options, as it is written, and what it is when that is known.
#[derive(Debug)]
pub struct Part {
    pub text: String,
    pub entry: Option<&'static Entry>,
}

pub fn find(name: &str) -> Option<&'static Entry> {
    let has = |same: fn(&str, &str) -> bool| {
        ENTRIES
            .iter()
            .find(|entry| entry.names.iter().any(|known| same(known, name)))
    };
    // Steam and Linux tell uppercase from lowercase, most games do not
    has(|known, name| known == name).or_else(|| {
        name.starts_with(['-', '+', '/'])
            .then(|| has(|known, name| known.eq_ignore_ascii_case(name)))
            .flatten()
    })
}

/// Each part of the line, in its order. A program comes together with its options.
pub fn explain(line: &str) -> Vec<Part> {
    let words =
        shlex::split(line).unwrap_or_else(|| line.split_whitespace().map(str::to_owned).collect());
    let has_command = words.iter().any(|word| word == "%command%");
    let mut parts: Vec<Part> = Vec::new();
    let mut before_game = has_command;
    let mut in_program = false;
    for word in words {
        let name = word.split_once('=').map(|(name, _)| name);
        let is_variable = name.is_some_and(|name| {
            !name.is_empty()
                && name
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric() || character == '_')
        });
        if word == "%command%" {
            before_game = false;
            in_program = false;
        } else if word == "--" && in_program {
            in_program = false;
            continue;
        } else if !is_variable && find(&word).is_none() {
            // Options of the program, or the value of an option of the game
            let belongs = in_program || !before_game && !word.starts_with(['-', '+', '/', '%']);
            if belongs
                && let Some(last) = parts.last_mut()
                && last.text != "%command%"
            {
                last.text.push(' ');
                last.text.push_str(&word);
                continue;
            }
        } else if in_program && word.starts_with('-') {
            if let Some(last) = parts.last_mut() {
                last.text.push(' ');
                last.text.push_str(&word);
            }
            continue;
        }
        if before_game && !is_variable {
            in_program = true;
        } else if is_variable {
            in_program = false;
        }
        let entry = find(name.filter(|_| is_variable).unwrap_or(&word));
        parts.push(Part { text: word, entry });
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(line: &str) -> Vec<(String, Option<&'static str>)> {
        explain(line)
            .into_iter()
            .map(|part| (part.text, part.entry.map(|entry| entry.names[0])))
            .collect()
    }

    #[test]
    fn names_are_there_once() {
        let mut names: Vec<_> = ENTRIES.iter().flat_map(|entry| entry.names).collect();
        let all = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), all);
        // The groups are together
        let mut groups: Vec<_> = ENTRIES.iter().map(|entry| entry.group).collect();
        groups.dedup();
        let shown = groups.len();
        groups.sort();
        groups.dedup();
        assert_eq!(groups.len(), shown);
    }

    #[test]
    fn parts_of_a_line() {
        let some = |text: &str, name| (text.to_owned(), name);
        assert_eq!(
            told(
                "WINEDLLOVERRIDES=\"a=n;b=n,b\" X_Y=1 gamescope -W 1920 -h 1080 -F fsr -- mangohud %command% -DX11 +fps_max 60 -odd"
            ),
            [
                some("WINEDLLOVERRIDES=a=n;b=n,b", Some("WINEDLLOVERRIDES")),
                some("X_Y=1", None),
                some("gamescope -W 1920 -h 1080 -F fsr", Some("gamescope")),
                some("mangohud", Some("mangohud")),
                some("%command%", Some("%command%")),
                some("-DX11", Some("-dx11")),
                some("+fps_max 60", Some("+fps_max")),
                some("-odd", None),
            ]
        );
        assert_eq!(told("-novid"), [some("-novid", Some("-novid"))]);
        assert_eq!(told("gamescope -fullscreen -- %command%").len(), 2);
        assert_eq!(told("it's broken").len(), 1);
        assert!(told("").is_empty());
    }
}
