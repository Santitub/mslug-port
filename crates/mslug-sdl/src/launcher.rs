//! Start, pause and settings screen, with a military look.
//!
//! On opening `mslug-sdl` the game does not start: over its own background
//! (pixel art of a desert at sunset, `assets/background.png`, generated with
//! `tools/ui/background.py`) there is a steel plate with the title and the
//! options `PLAY`, `LOAD BIOS`, `LOAD ROM`, `SETTINGS`, `MULTIPLAYER` (beta,
//! `crate::lobby`), `HIGH SCORES`, `CREDITS` and `EXIT`; at the bottom, a strip
//! with the state of the ROM, the pads and the version. The machine is not
//! turned on until `PLAY` is pressed. During the game, Esc (or Guide) opens it
//! again with the game stopped (and blurred in the background): `CONTINUE`,
//! `RESTART`, `SETTINGS`, `MAIN MENU` and `EXIT`.
//!
//! `SETTINGS` is a panel with tabs (`DISPLAY`, `SOUND`, `GAME`, `CONTROLS`): on
//! the left the options and on the right the explanation of the chosen one. For
//! the picture filter, below the explanation, a small box with the game's
//! tutorial through the chosen filter ([`Shot`]).
//!
//! `CREDITS` rolls the credits from bottom to top and `HIGH SCORES` shows the
//! saved table (`mslug_core::scores`). The texts are in Spanish or English
//! (`mslug_core::lang`).
//!
//! It is used with the mouse (click; in the settings, ‹ and › or right click =
//! previous value, and the wheel to scroll), the keyboard (cursors, Enter, Esc;
//! Q/E or PgUp/PgDn change tab) or the pad (d-pad or stick, A, B; LB/RB tabs).
//! It only proposes commands ([`Cmd`]); the main loop carries them out.

use crate::prefs::Region;
use crate::preview;
use crate::ui::{ease, fade, theme, Face, Ui};
use mslug_core::bezel::Bezel;
use mslug_core::skins::Style as SkinStyle;
use mslug_core::lang::{tr, Choice};
use mslug_core::netplay::weapon_name;
use mslug_core::post::{Post, Preset, Quality};
use crate::debug::{self, Opts};
use crate::takes;
use mslug_core::scores::Score;
use mslug_game::boot::Boot;
use mslug_core::trf;
use mslug_game::tweaks::Tweaks;
use sdl2::controller::{Axis, Button};
use sdl2::event::Event;
use sdl2::keyboard::Keycode;
use sdl2::mouse::MouseButton;
use sdl2::pixels::Color;
use sdl2::rect::{Point, Rect};
use sdl2::render::{BlendMode, WindowCanvas};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What the screen needs to know to draw the values.
#[derive(Clone)]
pub struct State {
    pub fullscreen: bool,
    pub tweaks: Tweaks,
    /// The cheats only work with the ported code (not with `--original`).
    pub tweaks_on: bool,
    /// It can restart or go back to the main menu (not while recording or
    /// replaying).
    pub can_reset: bool,
    /// The settings of the game (speed, lives, difficulty, weapon and cheats)
    /// can be changed: only before starting it.
    pub can_tune: bool,
    pub filter: Preset,
    /// Quality of the "Tube with a frame" filter (only used with it).
    pub quality: Quality,
    pub original_aspect: bool,
    /// Master volume (0..100) and mute.
    pub volume: u8,
    pub muted: bool,
    /// There is sound output (not with `--mute`).
    pub sound: bool,
    /// Smooth speed (CPU at double) or accurate (the arcade's).
    pub fluid: bool,
    /// BIOS country.
    pub region: Region,
    pub lang: Choice,
    /// Frame of the black bars.
    pub bezel: Bezel,
    /// Look of the soldiers (bars and online selection).
    pub skin: SkinStyle,
    /// Record online games.
    pub record_net: bool,
    /// Look for a new version on opening, and how the last search went.
    pub updates: bool,
    pub update_info: String,
    /// `DEBUG` tab (debug build).
    pub debug: Opts,
    /// There is a game in which to force things.
    pub can_force: bool,
    pub takes: takes::View,
}

/// Which file is being chosen: the zip with the BIOSes or the game's romset.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    Bios,
    Game,
}

/// State of a file (BIOS or game).
pub enum Rom<'a> {
    Ready { path: &'a Path, bytes: u64 },
    Missing(&'a Path),
    Failed(&'a Path),
}

/// Picture of the filter preview.
pub enum Shot<'a> {
    /// Without a ROM there is nowhere to get it from.
    NoRom,
    /// It is being recorded.
    Recording,
    Failed,
    /// Current picture of the clip (`0xRRGGBBAA`, `preview::W`×`preview::H`).
    Frame(&'a [u32]),
}

/// Data of the bottom strip and of the `SYSTEM` tab.
pub struct Info<'a> {
    /// The game's romset.
    pub rom: Rom<'a>,
    /// Zip with the BIOSes.
    pub bios: Rom<'a>,
    /// Names of the connected pads (the first is player 1).
    pub pads: Vec<String>,
    /// Playing the original program of the ROM (`--original`).
    pub original: bool,
    /// Preview of the filters.
    pub preview: Shot<'a>,
    /// High score table (empty without a ROM).
    pub scores: &'a [Score],
}

/// Commands carried out by the main loop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    /// Start or go on with the game (closes the screen).
    Play,
    /// Open the pause screen.
    Menu,
    Pause,
    Reset,
    Fullscreen,
    Screenshot,
    Controls,
    Quit,
    Tweaks(Tweaks),
    Filter(Preset),
    /// Quality of the "Tube with a frame" filter.
    Quality(Quality),
    Aspect,
    /// Master volume (0..100).
    Volume(u8),
    /// Mute or not.
    Mute,
    /// Switch between smooth and accurate speed.
    Speed,
    /// BIOS country.
    Region(Region),
    Lang(Choice),
    Bezel(Bezel),
    Skin(SkinStyle),
    /// Record online games or not.
    RecordNet,
    /// Look for a new version on opening or not.
    Updates,
    /// Look for a new version now.
    CheckUpdate,
    /// Install the one found.
    Update,
    /// Settings of the `DEBUG` tab.
    Debug(Opts),
    /// Force in the game what is chosen in `DEBUG`.
    Force,
    /// Record and replay games (also in `DEBUG`).
    Take(takes::Cmd),
    /// Leave the online game (the start screen comes back).
    Leave,
    /// Leave the game and go back to the start screen.
    MainMenu,
}

/// What the main loop must do after an event.
pub enum Response {
    /// The event is not for the screen (closing the window, focus...).
    Ignored,
    Consumed,
    Run(Cmd),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Main,
    Settings,
    Credits,
    Scores,
    /// Multijugador (`crate::lobby`).
    Multi,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Entry {
    Play,
    Reset,
    Bios,
    Rom,
    Settings,
    Multi,
    Scores,
    Credits,
    MainMenu,
    /// Install the new version found.
    Update,
    Quit,
    /// Leave the online game.
    Leave,
}

/// Tabs of the settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Display,
    Sound,
    Game,
    Controls,
    Debug,
}

/// `DEBUG` is only in the debug build.
const TABS: &[Tab] = if debug::ON {
    &[Tab::Display, Tab::Sound, Tab::Game, Tab::Controls, Tab::Debug]
} else {
    &[Tab::Display, Tab::Sound, Tab::Game, Tab::Controls]
};

fn tab_label(t: Tab) -> &'static str {
    match t {
        Tab::Display => tr("PANTALLA", "DISPLAY"),
        Tab::Sound => tr("SONIDO", "SOUND"),
        Tab::Game => tr("PARTIDA", "GAME"),
        Tab::Controls => tr("CONTROLES", "CONTROLS"),
        Tab::Debug => "DEBUG",
    }
}

fn tab_help(t: Tab) -> &'static str {
    match t {
        Tab::Display => tr("Cómo se ve el juego: filtros que imitan una pantalla de tubo, la proporción del píxel de la Neo Geo, un marco para las franjas negras, la pantalla completa, el idioma de los menús y las actualizaciones.", "How the game looks: filters that imitate a CRT screen, the Neo Geo pixel aspect ratio, a frame for the black bars, full screen, the language of the menus and the updates."),
        Tab::Sound => tr("Volumen del juego (música, voces y efectos salen mezclados del chip de sonido de la Neo Geo).", "Game volume (music, voices and effects come already mixed from the Neo Geo sound chip)."),
        Tab::Game => tr("Velocidad del juego, región de la BIOS, vidas, dificultad, arma inicial y trucos. Los ajustes de partida y los trucos sólo funcionan con el port (arranca sin --original).", "Game speed, BIOS region, lives, difficulty, starting weapon and cheats. Game settings and cheats only work with the port (start without --original)."),
        Tab::Controls => tr("Teclas y botones de cada jugador, y los mandos conectados.", "Keys and buttons for each player, and the connected gamepads."),
        Tab::Debug => tr("Herramientas para probar el port: en qué modo arranca la máquina, a qué velocidad va el tiempo, un panel de datos sobre la partida, forzar cosas en ella y grabarla.\nEn la partida: F4 fuerza otra vez lo elegido, F6 panel, F7 pausa y avanza un frame, F8 más lento, F9 más rápido, P seguir.", "Tools to test the port: the mode the machine starts in, how fast time goes, a data panel over the game, forcing things in it and recording it.\nIn game: F4 forces the chosen thing again, F6 panel, F7 pause and advance one frame, F8 slower, F9 faster, P resume."),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Row {
    Filter,
    Quality,
    Aspect,
    Bezel,
    Skin,
    Fullscreen,
    Language,
    Volume,
    Mute,
    Lives,
    Difficulty,
    Weapon,
    Player2,
    InfLives,
    InfBombs,
    InfAmmo,
    Invincible,
    Original,
    RecordNet,
    Updates,
    CheckUpdate,
    Speed,
    Region,
    Controls,
    Pad1,
    Pad2,
    Boot,
    Time,
    Overlay,
    What,
    Place,
    Force,
    Record,
    Take,
    PlayTake,
    StopTake,
}

/// Element of a tab's list.
#[derive(Clone, Copy)]
enum Item {
    Section(&'static str),
    Row(Row),
}

fn items(t: Tab, tweaks_on: bool) -> Vec<Item> {
    use Item::{Row as R, Section as S};
    match t {
        Tab::Display => vec![
            S(tr("IMAGEN", "PICTURE")),
            R(Row::Filter),
            R(Row::Quality),
            R(Row::Aspect),
            R(Row::Bezel),
            R(Row::Skin),
            S(tr("VENTANA", "WINDOW")),
            R(Row::Fullscreen),
            S(tr("IDIOMA", "LANGUAGE")),
            R(Row::Language),
            S(tr("ACTUALIZACIONES", "UPDATES")),
            R(Row::Updates),
            R(Row::CheckUpdate),
        ],
        Tab::Sound => vec![S(tr("VOLUMEN", "VOLUME")), R(Row::Volume), R(Row::Mute)],
        Tab::Game => vec![
            S(tr("VELOCIDAD", "SPEED")),
            R(Row::Speed),
            S(tr("MÁQUINA", "MACHINE")),
            R(Row::Region),
            S(if tweaks_on { tr("PARTIDA", "GAME") } else { tr("PARTIDA · SÓLO CON EL PORT", "GAME · ONLY WITH THE PORT") }),
            R(Row::Lives),
            R(Row::Difficulty),
            R(Row::Weapon),
            R(Row::Player2),
            S(tr("TRUCOS", "CHEATS")),
            R(Row::InfLives),
            R(Row::InfBombs),
            R(Row::InfAmmo),
            R(Row::Invincible),
            R(Row::Original),
            S(tr("MULTIJUGADOR EN RED", "NETWORK MULTIPLAYER")),
            R(Row::RecordNet),
        ],
        Tab::Controls => vec![S(tr("ASIGNACIÓN", "MAPPING")), R(Row::Controls), S(tr("MANDOS CONECTADOS", "CONNECTED GAMEPADS")), R(Row::Pad1), R(Row::Pad2)],
        Tab::Debug => vec![S(tr("ARRANQUE", "START")), R(Row::Boot), S(tr("TIEMPO", "TIME")), R(Row::Time), S(tr("PANEL", "PANEL")), R(Row::Overlay),
            S(tr("FORZAR EN LA PARTIDA", "FORCE IN THE GAME")), R(Row::What), R(Row::Place), R(Row::Force),
            S(tr("GRABACIONES", "RECORDINGS")), R(Row::Record), R(Row::Take), R(Row::PlayTake), R(Row::StopTake)],
    }
}

fn tab_rows(t: Tab) -> Vec<Row> {
    items(t, true)
        .into_iter()
        .filter_map(|i| match i {
            Item::Row(r) => Some(r),
            Item::Section(_) => None,
        })
        .collect()
}

/// How a row is presented and used.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Value changed with left/right.
    Value,
    /// Numeric value with a bar (volume).
    Slider,
    /// Button (to be pressed).
    Button,
    /// Data (only informs).
    Field,
}

fn kind(r: Row) -> Kind {
    match r {
        Row::Original | Row::Controls | Row::CheckUpdate | Row::Force | Row::Record | Row::PlayTake | Row::StopTake => Kind::Button,
        Row::Pad1 | Row::Pad2 => Kind::Field,
        Row::Volume => Kind::Slider,
        _ => Kind::Value,
    }
}

/// Weapons of the initial weapon cheat (names in `weapon_name`).
pub(crate) const WEAPONS: [u8; 5] = [0, 4, 1, 3, 2];

/// Lives at the start (`None` = BIOS setting).
pub(crate) const LIVES: [Option<u8>; 7] = [None, Some(1), Some(2), Some(3), Some(5), Some(9), Some(99)];

/// Difficulties (`None` = BIOS setting; 0..8 = levels 1..8).
pub(crate) const LEVELS: [Option<u8>; 9] = [None, Some(0), Some(1), Some(2), Some(3), Some(4), Some(5), Some(6), Some(7)];

/// Next (or previous, with `d` < 0) value of `list` after `cur`.
pub(crate) fn cycle<T: PartialEq + Copy>(list: &[T], cur: T, d: i32) -> T {
    let i = list.iter().position(|&v| v == cur).unwrap_or(0) as i32;
    list[(i + d).rem_euclid(list.len() as i32) as usize]
}

fn row_label(r: Row) -> &'static str {
    match r {
        Row::Filter => tr("Filtro de imagen", "Picture filter"),
        Row::Quality => tr("Calidad del filtro", "Filter quality"),
        Row::Aspect => tr("Proporción original (45:44)", "Original aspect (45:44)"),
        Row::Bezel => tr("Franjas negras", "Black bars"),
        Row::Skin => tr("Soldados", "Soldiers"),
        Row::Language => tr("Idioma", "Language"),
        Row::Fullscreen => tr("Pantalla completa", "Full screen"),
        Row::Volume => tr("Volumen general", "Master volume"),
        Row::Mute => tr("Silenciar", "Mute"),
        Row::RecordNet => tr("Grabar las partidas", "Record the matches"),
        Row::Updates => tr("Buscar al abrir", "Check on opening"),
        Row::CheckUpdate => tr("Buscar ahora", "Check now"),
        Row::Lives => tr("Vidas al empezar", "Starting lives"),
        Row::Difficulty => tr("Dificultad", "Difficulty"),
        Row::Weapon => tr("Arma al empezar", "Starting weapon"),
        Row::Player2 => tr("Jugar con Tarma", "Play as Tarma"),
        Row::InfLives => tr("Vidas infinitas", "Infinite lives"),
        Row::InfBombs => tr("Bombas infinitas", "Infinite bombs"),
        Row::InfAmmo => tr("Munición infinita", "Infinite ammo"),
        Row::Invincible => tr("Invencible", "Invincible"),
        Row::Original => tr("Todo como el original", "Everything as the original"),
        Row::Speed => tr("Velocidad", "Speed"),
        Row::Region => tr("Región de la BIOS", "BIOS region"),
        Row::Controls => tr("Configurar teclado y mandos", "Set up keyboard and gamepads"),
        Row::Pad1 => tr("Jugador 1", "Player 1"),
        Row::Pad2 => tr("Jugador 2", "Player 2"),
        Row::Boot => tr("Arrancar en", "Start in"),
        Row::Time => tr("Paso del tiempo", "Time scale"),
        Row::Overlay => tr("Datos en pantalla", "On-screen data"),
        Row::What => tr("Qué", "What"),
        Row::Place => tr("Dónde", "Where"),
        Row::Force => tr("Forzarlo", "Force it"),
        Row::Record => tr("Grabar una partida nueva", "Record a new game"),
        Row::Take => tr("Grabación", "Recording"),
        Row::PlayTake => tr("Reproducir la grabación", "Play the recording"),
        Row::StopTake => tr("Parar", "Stop"),
    }
}

fn yes(b: bool) -> String {
    if b { tr("Sí", "Yes") } else { "No" }.to_string()
}

fn file_name(p: &Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// Name of a frame for the bars.
fn skin_label(k: SkinStyle) -> &'static str {
    match k {
        SkinStyle::Classic => tr("Clásicos", "Classic"),
        SkinStyle::Christmas => tr("Navidad", "Christmas"),
    }
}

fn bezel_label(b: Bezel) -> &'static str {
    match b {
        Bezel::Off => tr("Negras", "Black"),
        Bezel::Plate => tr("Chapa militar", "Army plate"),
        Bezel::Soldiers => tr("Marco y Tarma", "Marco and Tarma"),
        Bezel::Ambient => tr("Luz ambiental", "Ambient light"),
    }
}

fn region_label(r: Region) -> &'static str {
    match r {
        Region::Japan => tr("Japón", "Japan"),
        Region::Usa => tr("EE. UU.", "USA"),
        Region::Europe => tr("Europa", "Europe"),
    }
}

/// Name of a language (each in its own).
fn lang_label(l: Choice) -> &'static str {
    match l {
        Choice::Auto => tr("Automático (español)", "Automatic (English)"),
        Choice::Es => "Español",
        Choice::En => "English",
    }
}

fn row_value(r: Row, s: &State, pads: &[String]) -> String {
    let t = s.tweaks;
    match r {
        Row::Filter => s.filter.label().to_string(),
        Row::Quality => s.quality.label().to_string(),
        Row::Aspect => yes(s.original_aspect),
        Row::Bezel => bezel_label(s.bezel).to_string(),
        Row::Skin => skin_label(s.skin).to_string(),
        Row::Language => lang_label(s.lang).to_string(),
        Row::Fullscreen => yes(s.fullscreen),
        Row::Volume => format!("{} %", s.volume),
        Row::Mute => yes(s.muted),
        Row::RecordNet => yes(s.record_net),
        Row::Updates => yes(s.updates),
        Row::Lives => t.lives.map_or("BIOS".to_string(), |n| n.to_string()),
        Row::Difficulty => t.difficulty.map_or("BIOS".to_string(), |n| trf!("Nivel {}", "Level {}", n + 1)),
        Row::Weapon => weapon_name(t.weapon.unwrap_or(0)).to_string(),
        Row::Player2 => yes(t.swap_players),
        Row::InfLives => yes(t.infinite_lives),
        Row::InfBombs => yes(t.infinite_bombs),
        Row::InfAmmo => yes(t.infinite_ammo),
        Row::Invincible => yes(t.invincible),
        Row::Region => region_label(s.region).to_string(),
        Row::Speed => if s.fluid { tr("Fluida", "Smooth") } else { tr("Precisa", "Accurate") }.to_string(),
        Row::Pad1 => pads.first().cloned().unwrap_or_else(|| tr("Teclado", "Keyboard").to_string()),
        Row::Pad2 => pads.get(1).cloned().unwrap_or_else(|| tr("Teclado", "Keyboard").to_string()),
        Row::Boot => debug::boot_label(s.debug.boot).to_string(),
        Row::Time => debug::speed_label(s.debug.speed),
        Row::Overlay => yes(s.debug.overlay),
        Row::What => s.debug.force_label().to_string(),
        Row::Place if !s.debug.placed() => "—".to_string(),
        Row::Place => s.debug.place_label().to_string(),
        Row::Take if s.takes.name.is_empty() => tr("(ninguna)", "(none)").to_string(),
        Row::Take => s.takes.name.clone(),
        Row::Original | Row::Controls | Row::CheckUpdate | Row::Force | Row::Record | Row::PlayTake | Row::StopTake => String::new(),
    }
}

/// Explanation of the row, for the right column.
fn row_help(r: Row, s: &State) -> String {
    let mut h = match r {
        Row::Filter => filter_help(s.filter).to_string(),
        Row::Quality if s.filter != Preset::Cabinet => tr("Sólo se ajusta con el filtro «Tubo con marco».", "Only adjustable with the «Tube with bezel» filter.").to_string(),
        Row::Quality => quality_help(s.quality).to_string(),
        Row::Updates => tr("Al abrir el programa mira en GitHub si ha salido una versión nueva. Si la hay, avisa y aparece ACTUALIZAR en el menú principal: la descarga, la instala y vuelve a abrir el programa.", "On opening, the program looks on GitHub for a new version. If there is one, it says so and UPDATE appears in the main menu: it downloads it, installs it and opens the program again.").to_string(),
        Row::CheckUpdate => tr("Mira ahora si ha salido una versión nueva.", "Looks for a new version now.").to_string() + if s.update_info.is_empty() { "" } else { "\n" } + &s.update_info,
        Row::Aspect => tr("La Neo Geo dibuja píxeles un poco más anchos que altos (45:44). Actívalo para ver la imagen con la forma que tenía en un monitor de la época; desactivado, los píxeles son cuadrados.", "The Neo Geo draws pixels slightly wider than tall (45:44). Turn it on to see the picture with the shape it had on a period monitor; off, pixels are square.").to_string(),
        Row::Fullscreen => tr("Ocupa toda la pantalla. También con F11.", "Uses the whole screen. Also with F11.").to_string(),
        Row::Volume if !s.sound => tr("Sin sonido: el programa se ha arrancado con --mute.", "No sound: the program was started with --mute.").to_string(),
        Row::Volume => tr("Volumen de todo el sonido del juego, de 0 a 100 %, de diez en diez. Con el ratón, pulsa en la barra.", "Volume of all the game sound, from 0 to 100 %, in steps of ten. With the mouse, click on the bar.").to_string(),
        Row::Mute if !s.sound => tr("Sin sonido: el programa se ha arrancado con --mute.", "No sound: the program was started with --mute.").to_string(),
        Row::Mute => tr("Quita el sonido sin perder el volumen elegido.", "Turns the sound off without losing the chosen volume.").to_string(),
        Row::Lives => tr("Vidas con las que empieza cada jugador. «BIOS» deja el ajuste de la máquina.", "Lives each player starts with. “BIOS” keeps the machine setting.").to_string(),
        Row::Difficulty => tr("Nivel de dificultad, de 1 (el más fácil) a 8 (el más difícil). «BIOS» deja el ajuste de la máquina.", "Difficulty level, from 1 (easiest) to 8 (hardest). “BIOS” keeps the machine setting.").to_string(),
        Row::Weapon => tr("Arma con la que se empieza cada vida en lugar de la pistola.", "Weapon you start each life with instead of the pistol.").to_string(),
        Row::Player2 => tr("Juega con el segundo soldado (Tarma) usando los controles del jugador 1.", "Play as the second soldier (Tarma) with the player 1 controls.").to_string(),
        Row::InfLives => tr("Las vidas no se gastan.", "Lives are not used up.").to_string(),
        Row::InfBombs => tr("Las granadas no se gastan.", "Grenades are not used up.").to_string(),
        Row::InfAmmo => tr("La munición de las armas especiales no se gasta.", "Special weapon ammo is not used up.").to_string(),
        Row::Invincible => tr("Nada te hace daño.", "Nothing hurts you.").to_string(),
        Row::Skin => tr("Cómo van vestidos Marco y Tarma en las franjas («Marco y Tarma») y al elegir soldado en el multijugador: como en el juego o de Navidad. En la partida siempre son los del juego.", "How Marco and Tarma are dressed in the bars («Marco and Tarma») and when choosing a soldier in multiplayer: as in the game or for Christmas. In the game itself they are always the original ones.").to_string(),
        Row::Bezel => tr("Qué se pinta en las franjas que quedan alrededor del juego cuando la pantalla es más ancha (o más alta) que su imagen: nada, una chapa militar, la chapa con los dos soldados o el propio juego difuminado.", "What fills the bars left around the game when the screen is wider (or taller) than its picture: nothing, an army plate, the plate with both soldiers, or the game itself blurred.").to_string(),
        Row::Language => tr("Idioma de los menús. El automático es el del sistema. El juego no cambia.", "Language of the menus. Automatic follows the system. The game itself does not change.").to_string(),
        Row::Speed | Row::Region if !s.can_tune => tr("No se pueden cambiar con la partida empezada: hazlo desde el menú principal, antes de JUGAR. En red los fija la sala.", "They cannot be changed once the game has started: do it from the main menu, before PLAY. Online, the room sets them.").to_string(),
        Row::Speed if s.fluid => tr("Fluida: el procesador del juego va al doble de rápido, así que las partes con muchos enemigos y explosiones ya no van a cámara lenta. El juego no va más deprisa: sigue el ritmo de la pantalla.", "Smooth: the game processor runs twice as fast, so the parts with many enemies and explosions no longer go in slow motion. The game is not faster: it follows the pace of the screen.").to_string(),
        Row::Speed => tr("Precisa: el procesador va a la velocidad de la recreativa, con las mismas ralentizaciones cuando hay mucho en pantalla. Es el modo para jugar igual que en la máquina original.", "Accurate: the processor runs at the speed of the arcade machine, with the same slowdowns when there is a lot on screen. The mode to play just like on the original machine.").to_string(),
        Row::Region => region_help(s.region).to_string(),
        Row::RecordNet => tr("Guarda cada partida en red en un fichero nuevo «red-NNNN.txt» (los mandos de los dos, no vídeo), en la carpeta records. Se vuelve a ver con --replay FICHERO. Vale para la siguiente partida.", "Saves each network match in a new file “red-NNNN.txt” (both players' inputs, not video) in the records folder. Watch it again with --replay FILE. Applies to the next match.").to_string(),
        Row::Original => tr("Quita todos los trucos y deja la partida exactamente como en el original.", "Removes every cheat and leaves the game exactly as the original.").to_string(),
        Row::Controls => tr("Asigna teclas y botones a cada jugador (hasta cuatro por acción). También con F1. Se guarda en input.cfg.", "Assigns keys and buttons to each player (up to four per action). Also with F1. Saved in input.cfg.").to_string(),
        Row::Pad1 | Row::Pad2 => tr("El primer mando que se conecta es el jugador 1 y el segundo, el jugador 2. Sin mando se juega con el teclado: jugador 1 con cursores, Z X C V, 1 START y 5 moneda; jugador 2 con I J K L, Q W E R, 2 START y 6 moneda.", "The first gamepad connected is player 1 and the second is player 2. Without a gamepad you play with the keyboard: player 1 with arrow keys, Z X C V, 1 START and 5 coin; player 2 with I J K L, Q W E R, 2 START and 6 coin.").to_string(),
        Row::Boot if !s.can_tune => tr("No se puede cambiar con la partida empezada: vuelve antes al menú principal.", "It cannot be changed once the game has started: go back to the main menu first.").to_string(),
        Row::Boot => boot_help(s.debug.boot).to_string(),
        Row::Time => tr("Cámara lenta o rápida para toda la máquina. Si no es x1, sin sonido. En la partida: F8 más lento, F9 más rápido, F7 pausa y avanza un frame (déjala pulsada para varios), P sigue.", "Slow or fast motion for the whole machine. No sound unless it is x1. In game: F8 slower, F9 faster, F7 pauses and advances one frame (hold it for more), P resumes.").to_string(),
        Row::Overlay => tr("Panel sobre la partida: frame, fps, tiempo de emulación, ciclos que debe la CPU, por dónde va el programa y las rutinas sin portar que han salido. También con F6.", "Panel over the game: frame, fps, emulation time, cycles the CPU owes, where the program is and the routines not ported yet that came up. Also with F6.").to_string(),
        Row::What => tr("Un objeto, que aparece junto al jugador como los de las misiones, o algo que se cambia en la partida.", "An object, which appears next to the player like those in the missions, or something that changes in the game.").to_string(),
        Row::Place => tr("Dónde aparece el objeto, respecto al jugador.", "Where the object appears, relative to the player.").to_string(),
        Row::Force if !s.can_force => tr("Hace falta una partida en marcha: juega, abre la pausa y vuelve aquí. En red o reproduciendo una grabación no se puede.", "A game must be running: play, open the pause menu and come back here. Not available online or while playing a recording.").to_string(),
        Row::Force => tr("Sigue la partida y lo hace. Con F4 lo repites sin volver al menú. Si se está grabando, queda anotado. Desde ese momento la partida no guarda récords, ajustes ni tarjeta.", "Resumes the game and does it. F4 repeats it without coming back to the menu. If you are recording, it is written down. From then on the game does not save scores, settings or the card.").to_string(),
        Row::Record | Row::Take | Row::PlayTake if !s.can_tune => tr("Se empieza desde el menú principal, con la máquina apagada.", "It starts from the main menu, with the machine off.").to_string(),
        Row::Record => tr("Enciende la máquina y graba lo que hagas con los mandos, en un fichero nuevo. Vale el arranque, la velocidad, la región y los trucos que tengas puestos, y quedan anotados. Empieza con los ajustes de fábrica y no guarda récords. Acaba con «Parar», al volver al menú principal o al salir.", "Turns the machine on and records what you do with the controls, in a new file. The start mode, speed, region and cheats you have set are used and written down. It starts with factory settings and does not save scores. It ends with “Stop”, going back to the main menu or quitting.").to_string(),
        Row::Take | Row::PlayTake if s.takes.name.is_empty() => tr("Todavía no hay ninguna grabación.", "There are no recordings yet.").to_string(),
        Row::Take => s.takes.info.clone(),
        Row::PlayTake => tr("Repite la partida elegida arriba, desde el encendido. Puedes pausar, ir frame a frame o cambiar la velocidad. Al acabar, los mandos vuelven a ti y la partida sigue.", "Repeats the game chosen above, from power-on. You can pause, go frame by frame or change the speed. When it ends, the controls go back to you and the game continues.").to_string(),
        Row::StopTake => tr("Deja de grabar (y guarda el fichero) o de reproducir. La partida sigue contigo a los mandos.", "Stops recording (and saves the file) or playing. The game continues with you at the controls.").to_string() + if s.takes.last.is_empty() { "" } else { "\n" } + &s.takes.last,
    };
    if is_tweak(r) && !s.tweaks_on {
        h.push_str(tr("\nLos ajustes de partida sólo funcionan con el port: arranca sin --original.", "\nGame settings only work with the port: start without --original."));
    }
    h
}

/// Explanation of each picture filter.
fn filter_help(p: Preset) -> &'static str {
    match p {
        Preset::None => tr("Sin filtro: los píxeles se ven nítidos y cuadrados, tal cual los dibuja la máquina. Es lo más fiel a los datos, pero no a cómo se veía en una pantalla de tubo.", "No filter: pixels look sharp and square, just as the machine draws them. The most faithful to the data, but not to how it looked on a CRT."),
        Preset::Smooth => tr("Sin filtro de tubo, pero con los bordes de los píxeles suavizados al ampliar la imagen: se ve más blanda.", "No CRT filter, but the pixel edges are softened when the picture is enlarged: it looks softer."),
        Preset::Scanlines => tr("Sólo las líneas de barrido: entre cada línea de la imagen queda una franja oscura, como en cualquier pantalla de tubo de baja resolución. Sin curvatura ni máscara de color.", "Scanlines only: a dark gap between the lines of the picture, as on any low-resolution CRT. No curvature and no colour mask."),
        Preset::Arcade => tr("Monitor de recreativa de un mueble MVS: líneas de barrido marcadas, máscara de ranuras (las franjas verticales de colores del tubo) y una ligera curvatura.", "Arcade monitor of an MVS cabinet: strong scanlines, slot mask (the vertical colour stripes of the tube) and a slight curvature."),
        Preset::Tv => tr("Televisor de casa con una consola AES: imagen más blanda, máscara de puntos, más curvatura y bordes oscurecidos.", "Home TV with an AES console: softer picture, dot mask, more curvature and darkened edges."),
        Preset::Pvm => tr("Monitor profesional (PVM) de los que se usaban en estudios: muy nítido, con una rejilla fina y pantalla plana.", "Professional monitor (PVM) like those used in studios: very sharp, with a fine grille and a flat screen."),
        Preset::Cabinet => tr("Tubo con marco: el monitor de recreativa dentro de un bisel de plástico, con el brillo del tubo y su reflejo en el bisel según la calidad elegida.", "Tube with bezel: the arcade monitor inside a plastic bezel, with the tube glow and its reflection on the bezel depending on the chosen quality."),
    }
}

/// Explanation of each region.
fn region_help(r: Region) -> &'static str {
    match r {
        Region::Japan => tr(
            "Textos en japonés, con sangre y otro final si acabáis los dos jugadores. En red vale la de la sala.",
            "Japanese text, blood and a different ending if both players finish. Online games use the room's region.",
        ),
        Region::Usa => tr(
            "En inglés y sin sangre; cada jugador tiene sus créditos. En red vale la de la sala.",
            "In English, without blood; each player has their own credits. Online games use the room's region.",
        ),
        Region::Europe => tr(
            "En inglés y sin sangre; los créditos son comunes. En red vale la de la sala.",
            "In English, without blood; credits are shared. Online games use the room's region.",
        ),
    }
}

/// Explanation of each boot mode.
fn boot_help(b: Boot) -> &'static str {
    match b {
        Boot::Game => tr("El juego normal, como al encender la máquina.", "The normal game, as when the machine is turned on."),
        Boot::BiosTest => tr("Menú de servicio de la recreativa: prueba de la máquina, ajustes, contabilidad y reloj. Palanca y A para elegir, C para volver; con EXIT va al juego. Los ajustes se guardan.", "Service menu of the arcade machine: hardware test, settings, bookkeeping and clock. Stick and A to choose, C to go back; EXIT goes to the game. Settings are saved."),
        Boot::SoundTest => tr("Test de sonido del juego, oculto en la versión comercial. Con ARRIBA + D se pasa al selector de escenas. No guarda récords.", "Sound test of the game, hidden in the commercial version. UP + D goes on to the scene selector. Scores are not saved."),
        Boot::Scenes => tr("Selector de escenas del juego, oculto en la versión comercial: B pasa a la siguiente y A la lanza. No guarda récords.", "Scene selector of the game, hidden in the commercial version: B goes to the next one and A starts it. Scores are not saved."),
        Boot::Mission2 | Boot::Mission3 | Boot::Mission4 | Boot::Mission5 | Boot::Mission6 => tr("El arranque normal, pero al echar moneda y pulsar START la partida empieza en esa misión, con las vidas y el arma de una partida nueva. No guarda récords.", "The normal start, but after inserting a coin and pressing START the game begins at that mission, with the lives and weapon of a new game. Scores are not saved."),
    }
}

/// Explanation of each quality of the "Tube with a frame" filter.
fn quality_help(q: Quality) -> &'static str {
    match q {
        Quality::Low => tr("Baja: el tubo y el bisel de plástico, sin brillo ni reflejos. La más ligera.", "Low: the tube and the plastic bezel, with no glow or reflections. The lightest."),
        Quality::Medium => tr("Media: añade el brillo que la imagen deja alrededor, sobre el cristal del tubo.", "Medium: adds the glow the picture leaves around it, on the tube glass."),
        Quality::High => tr("Alta: además, la imagen se refleja en el bisel y el cristal tiene un brillo suave. La que más cuesta.", "High: also, the picture reflects on the bezel and the glass has a soft sheen. The most demanding."),
    }
}

fn is_tweak(r: Row) -> bool {
    matches!(
        r,
        Row::Lives
            | Row::Difficulty
            | Row::Weapon
            | Row::Player2
            | Row::InfLives
            | Row::InfBombs
            | Row::InfAmmo
            | Row::Invincible
            | Row::Original
    )
}

/// Next or previous index out of `n`, wrapping around.
fn turn(i: usize, n: usize, d: i32) -> usize {
    (i as i32 + d).rem_euclid(n as i32) as usize
}

/// Command that changes the row's value (`d` = +1 next, -1 previous).
fn change(r: Row, s: &State, d: i32) -> Option<Cmd> {
    let mut t = s.tweaks;
    match r {
        Row::Filter => return Some(Cmd::Filter(cycle(&Preset::MENU, s.filter, d))),
        Row::Quality => return (s.filter == Preset::Cabinet).then(|| Cmd::Quality(cycle(&Quality::ALL, s.quality, d))),
        Row::Aspect => return Some(Cmd::Aspect),
        Row::Bezel => return Some(Cmd::Bezel(cycle(&Bezel::ALL, s.bezel, d))),
        Row::Skin => return Some(Cmd::Skin(cycle(&SkinStyle::ALL, s.skin, d))),
        Row::Language => return Some(Cmd::Lang(cycle(&Choice::ALL, s.lang, d))),
        Row::Fullscreen => return Some(Cmd::Fullscreen),
        Row::Volume => return Some(Cmd::Volume((i32::from(s.volume) + 10 * d).clamp(0, 100) as u8)),
        Row::Mute => return Some(Cmd::Mute),
        Row::RecordNet => return Some(Cmd::RecordNet),
        Row::Updates => return Some(Cmd::Updates),
        Row::CheckUpdate => return Some(Cmd::CheckUpdate),
        Row::Speed => return s.can_tune.then_some(Cmd::Speed),
        Row::Region => return s.can_tune.then(|| Cmd::Region(cycle(&Region::ALL, s.region, d))),
        Row::Controls => return Some(Cmd::Controls),
        Row::Pad1 | Row::Pad2 => return None,
        Row::Boot => return s.can_tune.then(|| Cmd::Debug(Opts { boot: cycle(&Boot::ALL, s.debug.boot, d), ..s.debug })),
        Row::Time => return Some(Cmd::Debug(Opts { speed: cycle(&debug::SPEEDS, s.debug.speed, d), ..s.debug })),
        Row::Overlay => return Some(Cmd::Debug(Opts { overlay: !s.debug.overlay, ..s.debug })),
        Row::What => return Some(Cmd::Debug(Opts { force: turn(s.debug.force, mslug_bridge::force::list::FORCED_LEN, d), ..s.debug })),
        Row::Place => return s.debug.placed().then(|| Cmd::Debug(Opts { place: turn(s.debug.place, mslug_bridge::force::list::PLACES_LEN, d), ..s.debug })),
        Row::Force => return s.can_force.then_some(Cmd::Force),
        Row::Record => return s.can_tune.then_some(Cmd::Take(takes::Cmd::Record)),
        Row::Take => return s.can_tune.then_some(Cmd::Take(takes::Cmd::Pick(d))),
        Row::PlayTake => return s.can_tune.then_some(Cmd::Take(takes::Cmd::Play)),
        Row::StopTake => return s.takes.busy.then_some(Cmd::Take(takes::Cmd::Stop)),
        Row::Lives => t.lives = cycle(&LIVES, t.lives, d),
        Row::Difficulty => t.difficulty = cycle(&LEVELS, t.difficulty, d),
        Row::Weapon => {
            let w = cycle(&WEAPONS, t.weapon.unwrap_or(0), d);
            t.weapon = (w != 0).then_some(w);
        }
        Row::Player2 => t.swap_players ^= true,
        Row::InfLives => t.infinite_lives ^= true,
        Row::InfBombs => t.infinite_bombs ^= true,
        Row::InfAmmo => t.infinite_ammo ^= true,
        Row::Invincible => t.invincible ^= true,
        Row::Original => t = Tweaks::default(),
    }
    (s.tweaks_on && s.can_tune && (r != Row::Original || s.tweaks != Tweaks::default())).then_some(Cmd::Tweaks(t))
}

/// Where a row's value goes with its arrows ("‹ value ›"): used by the drawing
/// and the mouse.
pub(crate) struct ValueAt {
    /// Value, cut to what fits.
    pub text: String,
    pub prev: i32,
    pub x: i32,
    pub next: i32,
    /// "Previous" area: from slightly before ‹ to the middle of the value.
    pub left: i32,
    pub mid: i32,
}

impl ValueAt {
    fn new(ui: &mut Ui, m: &Metrics, rc: Rect, r: Row, s: &State, pads: &[String]) -> ValueAt {
        let label = row_label(r).to_uppercase();
        let lw = ui.width_at(Face::Bold, m.size(21.0), &label);
        Self::place(ui, m, rc, lw, m.size(22.0), row_value(r, s, pads))
    }

    /// `lw` = width of the label; `size` = letter size of the value.
    pub fn place(ui: &mut Ui, m: &Metrics, rc: Rect, lw: i32, size: u32, mut text: String) -> ValueAt {
        let pad = m.px(18.0);
        let (aw, gap) = (ui.width_at(Face::Regular, size, "›"), m.px(12.0));
        let room = rc.width() as i32 - 2 * pad - lw - m.px(20.0) - 2 * (aw + gap);
        while !text.is_empty() && ui.width_at(Face::Regular, size, &text) > room {
            text.pop();
            if text.chars().count() > 1 {
                text.pop();
                text.push('…');
            }
        }
        let next = rc.right() - pad - aw;
        let w = ui.width_at(Face::Regular, size, &text);
        let x = next - gap - w;
        let prev = x - gap - aw;
        ValueAt { text, prev, x, next, left: prev - m.px(18.0), mid: x + w / 2 }
    }
}

/// Result of the file dialog (`Err` = there is no dialog).
type Pick = Result<Option<PathBuf>, ()>;

pub struct Launcher {
    pub open: bool,
    /// Multiplayer screen.
    pub lobby: crate::lobby::Lobby,
    /// Playing online (the pause does not stop the game and there is no
    /// restart).
    pub net: bool,
    /// The game has already started: the screen is the pause one.
    pub in_game: bool,
    page: Page,
    /// Chosen option of the main page.
    sel: usize,
    tab: Tab,
    /// Chosen row of the tab.
    row: usize,
    /// The focus is on the tab bar.
    on_tabs: bool,
    /// Scroll of the settings list (pixels).
    scroll: i32,
    /// The list follows the chosen row (not after using the wheel).
    follow: bool,
    /// Mouse position (to highlight tabs and buttons).
    mouse: (i32, i32),
    /// System dialog to choose the ROM (in another thread).
    picking: Option<(Slot, Receiver<Pick>)>,
    /// Process of the dialog, to close it if the program exits before choosing.
    dialog: Arc<Mutex<Option<Child>>>,
    note: Option<(String, Instant)>,
    /// New version that can be installed.
    update: Option<String>,
    /// Last direction of the stick (to move one at a time).
    stick: i8,
    /// When it was opened: presses right afterwards (e.g. the Enter that
    /// launched the program from a terminal) do not count. It is also the start
    /// of the bottom strip's entrance.
    since: Instant,
    /// Start of the plate's entrance animation.
    shown: Instant,
    /// Animated position (y) of the chosen option's bar.
    sel_y: Option<f32>,
    /// Last drawing (for the step of the animations).
    last: Instant,
    /// Entrance of the settings panel.
    set_shown: Instant,
    /// Tab change: when and which way (-1 left, 1 right).
    tab_t: Instant,
    tab_dir: i32,
    /// Animated underline of the tab (x, width).
    under: Option<(f32, f32)>,
    /// Animated position (y, in the unscrolled list) of the row's frame.
    row_y: Option<f32>,
    /// Explanation shown (tab, row, focus on tabs) and since when.
    desc_key: (Tab, usize, bool),
    desc_t: Instant,
    /// Last value changed: row, direction and when.
    flash: Option<(Row, i32, Instant)>,
    /// Volume drawn in the bar (approaches the real one).
    vol_shown: Option<f32>,
    /// Nothing has been drawn yet (the animations start on the first drawing,
    /// not on creating the screen before the window).
    fresh: bool,
    /// Filter of the preview (for its size) and intermediate pictures.
    post: Option<Post>,
    post_buf: Vec<u32>,
    /// Credits: start and manual advance (pixels).
    credits_t: Instant,
    credits_off: f32,
    /// Smooth manual advance: direction held (-1 up, 1 down, 0 none), what is
    /// left of the wheel's travel and the last drawing.
    credits_hold: f32,
    credits_push: f32,
    credits_tick: Instant,
}

/// Time after opening the screen during which presses are ignored.
const SETTLE: Duration = Duration::from_millis(600);

/// Measures in real pixels (`u` = scale relative to 1100×900).
pub(crate) struct Metrics {
    pub u: f32,
    pub x0: i32,
}

impl Metrics {
    pub fn new(w: u32, h: u32) -> Self {
        let u = (h as f32 / 900.0).min(w as f32 / 1100.0).max(0.45);
        let x0 = ((w as f32 * 0.06) as i32).max((32.0 * u) as i32);
        Metrics { u, x0 }
    }
    pub fn px(&self, v: f32) -> i32 {
        (v * self.u).round() as i32
    }
    pub fn size(&self, v: f32) -> u32 {
        self.px(v).max(9) as u32
    }
}

/// Positions of the main page.
struct MainLayout {
    panel: Rect,
    band: Rect,
    title_y: i32,
    title_size: u32,
    sub_y: i32,
    rule_y: i32,
    entries: Vec<Rect>,
    strip: Rect,
}

/// Positions of the settings panel.
struct SetLayout {
    panel: Rect,
    header: Rect,
    tabs: Vec<Rect>,
    close: Rect,
    /// Visible area of the list.
    view: Rect,
    /// Section titles (and, on screen, text).
    sections: Vec<(i32, &'static str)>,
    /// Rows on screen (already scrolled).
    rows: Vec<Rect>,
    /// Total height of the list.
    content: i32,
    /// Column of the explanation (if it fits).
    desc: Option<Rect>,
    footer: Rect,
}

impl Launcher {
    pub fn new(open: bool) -> Self {
        Launcher {
            open,
            lobby: crate::lobby::Lobby::default(),
            net: false,
            in_game: !open,
            page: Page::Main,
            sel: 0,
            tab: Tab::Display,
            row: 0,
            on_tabs: false,
            scroll: 0,
            follow: true,
            mouse: (-1, -1),
            picking: None,
            dialog: Arc::default(),
            note: None,
            update: None,
            stick: 0,
            since: Instant::now(),
            shown: Instant::now(),
            sel_y: None,
            last: Instant::now(),
            fresh: true,
            set_shown: Instant::now(),
            tab_t: Instant::now(),
            tab_dir: 0,
            under: None,
            row_y: None,
            desc_key: (Tab::Display, 0, false),
            desc_t: Instant::now(),
            flash: None,
            vol_shown: None,
            post: None,
            post_buf: Vec::new(),
            credits_t: Instant::now(),
            credits_off: 0.0,
            credits_hold: 0.0,
            credits_push: 0.0,
            credits_tick: Instant::now(),
        }
    }

    /// Opens the pause screen (during the game).
    pub fn pause_menu(&mut self) {
        self.open = true;
        self.in_game = true;
        self.page = Page::Main;
        self.sel = 0;
        self.since = Instant::now();
        self.shown = Instant::now();
        self.sel_y = None;
    }

    /// Closes the screen to play.
    pub fn play(&mut self) {
        self.open = false;
        self.in_game = true;
        self.page = Page::Main;
    }

    /// A good file, but the other one is missing: notice and go to the option
    /// of the missing one.
    pub fn file_loaded(&mut self, slot: Slot) {
        let (msg, next) = match slot {
            Slot::Bios => (tr("BIOS cargadas. Falta la ROM de Metal Slug.", "BIOS loaded. The Metal Slug ROM is missing."), Entry::Rom),
            Slot::Game => (tr("ROM cargada. Faltan las BIOS de la Neo Geo.", "ROM loaded. The Neo Geo BIOS is missing."), Entry::Bios),
        };
        self.note(msg);
        if self.page == Page::Main {
            if let Some(i) = self.entries().iter().position(|&e| e == next) {
                self.sel = i;
            }
        }
    }

    /// Both files ready: notice and go to `PLAY`.
    pub fn files_ready(&mut self, slot: Slot) {
        self.note(match slot {
            Slot::Bios => tr("BIOS cargadas. Todo listo.", "BIOS loaded. All set."),
            Slot::Game => tr("ROM cargada. Todo listo.", "ROM loaded. All set."),
        });
        if self.page == Page::Main {
            self.sel = 0;
        }
    }

    /// There is a new version: option in the main menu.
    pub fn update_found(&mut self, version: &str) {
        // The selection stays on the same option.
        let chosen = self.entries().get(self.sel).copied();
        self.update = Some(version.to_string());
        if let Some(i) = chosen.and_then(|c| self.entries().iter().position(|&e| e == c)) {
            self.sel = i;
        }
    }

    /// Message that changes in place, without coming in again.
    pub fn progress(&mut self, msg: String) {
        let now = Instant::now();
        self.note = Some((msg, now.checked_sub(Duration::from_millis(400)).unwrap_or(now)));
    }

    /// Brief message (bottom right).
    pub fn note(&mut self, msg: impl Into<String>) {
        self.note = Some((msg.into(), Instant::now()));
    }

    /// File chosen in the dialog (if it has finished) and what for.
    pub fn poll_pick(&mut self) -> Option<(Slot, PathBuf)> {
        let (slot, rx) = self.picking.as_ref()?;
        let (slot, r) = (*slot, rx.try_recv().ok()?);
        self.picking = None;
        match r {
            Ok(p) => p.map(|p| (slot, p)),
            Err(()) => {
                self.note(tr("No hay diálogo de ficheros: arrastra los zips a esta ventana.", "No file dialog available: drag the zips onto this window."));
                None
            }
        }
    }

    fn pick(&mut self, slot: Slot) {
        if self.picking.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let dialog = self.dialog.clone();
        std::thread::spawn(move || {
            let _ = tx.send(file_dialog(&dialog, slot));
        });
        self.picking = Some((slot, rx));
    }

    // --- Main page ---

    fn entries(&self) -> Vec<Entry> {
        if self.in_game && self.net {
            vec![Entry::Play, Entry::Settings, Entry::Leave]
        } else if self.in_game {
            vec![Entry::Play, Entry::Reset, Entry::Settings, Entry::MainMenu, Entry::Quit]
        } else {
            let mut l = vec![Entry::Play, Entry::Bios, Entry::Rom, Entry::Settings, Entry::Multi, Entry::Scores, Entry::Credits, Entry::Quit];
            if self.update.is_some() {
                l.insert(l.len() - 1, Entry::Update);
            }
            l
        }
    }

    fn entry_label(&self, e: Entry) -> &'static str {
        match e {
            Entry::Play if self.in_game => tr("CONTINUAR", "CONTINUE"),
            Entry::Play => tr("JUGAR", "PLAY"),
            Entry::Reset => tr("REINICIAR", "RESTART"),
            Entry::Bios => tr("CARGAR BIOS", "LOAD BIOS"),
            Entry::Rom => tr("CARGAR ROM", "LOAD ROM"),
            Entry::Settings => tr("AJUSTES", "SETTINGS"),
            Entry::Multi => tr("MULTIJUGADOR", "MULTIPLAYER"),
            Entry::Scores => tr("RÉCORDS", "HIGH SCORES"),
            Entry::MainMenu => tr("MENÚ PRINCIPAL", "MAIN MENU"),
            Entry::Credits => tr("CRÉDITOS", "CREDITS"),
            Entry::Update => tr("ACTUALIZAR", "UPDATE"),
            Entry::Quit => tr("SALIR", "QUIT"),
            Entry::Leave => tr("SALIR DE LA PARTIDA", "LEAVE MATCH"),
        }
    }

    fn entry_enabled(&self, e: Entry, s: &State, rom_ok: bool) -> bool {
        match e {
            Entry::Play => rom_ok,
            Entry::Reset | Entry::MainMenu => s.can_reset && rom_ok,
            // With the dialog open it stays chosen (pressing again does
            // nothing: `pick` does not open another).
            Entry::Bios | Entry::Rom => true,
            Entry::Multi | Entry::Scores => rom_ok,
            Entry::Settings | Entry::Credits | Entry::Update | Entry::Quit | Entry::Leave => true,
        }
    }

    fn main_ok(&self, i: usize, s: &State, rom_ok: bool) -> bool {
        self.entries().get(i).is_some_and(|&e| self.entry_enabled(e, s, rom_ok))
    }

    /// Next enabled option (wraps around).
    fn step(&mut self, s: &State, rom_ok: bool, d: isize) {
        let n = self.entries().len() as isize;
        let mut i = self.sel as isize;
        for _ in 0..n {
            i = (i + d).rem_euclid(n);
            if self.main_ok(i as usize, s, rom_ok) {
                self.sel = i as usize;
                return;
            }
        }
    }

    /// Valid chosen option (the first enabled one if the current one is not).
    fn fix_sel(&mut self, s: &State, rom_ok: bool) {
        if !self.main_ok(self.sel, s, rom_ok) {
            self.step(s, rom_ok, 1);
        }
        if !self.row_ok(self.row, s) {
            self.row = self.first_row(s);
        }
    }

    // --- Ajustes ---

    fn rows(&self) -> Vec<Row> {
        tab_rows(self.tab)
    }

    fn row_ok(&self, i: usize, s: &State) -> bool {
        self.rows().get(i).is_some_and(|&r| match r {
            Row::Original => s.tweaks_on && s.can_tune && s.tweaks != Tweaks::default(),
            Row::Volume | Row::Mute => s.sound,
            Row::Speed | Row::Region | Row::Boot | Row::Record => s.can_tune,
            Row::Take | Row::PlayTake => s.can_tune && !s.takes.name.is_empty(),
            Row::StopTake => s.takes.busy,
            Row::Place => s.debug.placed(),
            Row::Force => s.can_force,
            Row::Quality => s.filter == Preset::Cabinet,
            _ if is_tweak(r) => s.tweaks_on && s.can_tune,
            _ => true,
        })
    }

    fn first_row(&self, s: &State) -> usize {
        (0..self.rows().len()).find(|&i| self.row_ok(i, s)).unwrap_or(0)
    }

    /// Next enabled row without wrapping around; `false` if there is none.
    fn row_step(&mut self, s: &State, d: isize) -> bool {
        let n = self.rows().len() as isize;
        let mut i = self.row as isize + d;
        while (0..n).contains(&i) {
            if self.row_ok(i as usize, s) {
                self.row = i as usize;
                return true;
            }
            i += d;
        }
        false
    }

    fn set_tab(&mut self, t: Tab, s: &State) {
        let pos = |t: Tab| TABS.iter().position(|&x| x == t).unwrap_or(0) as i32;
        if t != self.tab {
            self.tab_dir = (pos(t) - pos(self.tab)).signum();
            self.tab_t = Instant::now();
            self.row_y = None;
        }
        self.tab = t;
        self.row = self.first_row(s);
        self.scroll = 0;
        self.follow = true;
    }

    fn next_tab(&mut self, s: &State, d: isize) {
        let i = TABS.iter().position(|&t| t == self.tab).unwrap_or(0) as isize;
        self.set_tab(TABS[(i + d).rem_euclid(TABS.len() as isize) as usize], s);
    }

    fn open_settings(&mut self, s: &State) {
        self.page = Page::Settings;
        self.set_shown = Instant::now();
        self.tab_t = Instant::now();
        self.tab_dir = 0;
        self.under = None;
        self.row_y = None;
        self.on_tabs = false;
        self.set_tab(self.tab, s);
    }

    fn open_credits(&mut self) {
        self.page = Page::Credits;
        self.set_shown = Instant::now();
        self.credits_t = Instant::now();
        self.credits_off = 0.0;
        self.credits_hold = 0.0;
        self.credits_push = 0.0;
    }

    /// Opens the multiplayer screen.
    fn open_multi(&mut self, s: &State) {
        self.page = Page::Multi;
        self.lobby.base = mslug_core::netplay::RoomSettings::from_local(s.tweaks, s.fluid);
        self.lobby.open();
    }

    /// `--net-host` / `--net-join`: opens the multiplayer screen and the room,
    /// or joins that of `join`.
    pub fn quick_net(&mut self, s: &State, host: bool, join: Option<&str>) {
        self.open = true;
        self.in_game = false;
        self.open_multi(s);
        match join {
            Some(a) => self.lobby.join_addr(a),
            None if host => self.lobby.host_now(),
            None => {}
        }
    }

    /// Leaves the game and goes back to the start screen.
    pub fn main_menu(&mut self) {
        self.open = true;
        self.in_game = false;
        self.page = Page::Main;
        self.sel = 0;
        self.since = Instant::now();
        self.shown = Instant::now();
        self.sel_y = None;
    }

    /// Goes back from the online game to the start screen.
    pub fn net_ended(&mut self, msg: Option<String>) {
        self.net = false;
        self.in_game = false;
        self.open = true;
        self.page = Page::Multi;
        self.lobby.open();
        if let Some(m) = msg {
            self.lobby.note(m);
        }
        self.since = Instant::now();
        self.shown = Instant::now();
    }

    /// Starts the online game.
    pub fn net_started(&mut self) {
        self.net = true;
        self.lobby.close();
        self.play();
    }

    fn back(&mut self) -> Response {
        match self.page {
            Page::Multi => {
                self.lobby.close();
                self.page = Page::Main;
                self.shown = Instant::now();
                self.sel_y = None;
                self.sel = self.entries().iter().position(|&e| e == Entry::Multi).unwrap_or(0);
                Response::Consumed
            }
            Page::Settings | Page::Credits | Page::Scores => {
                let from = match self.page {
                    Page::Settings => Entry::Settings,
                    Page::Scores => Entry::Scores,
                    _ => Entry::Credits,
                };
                self.page = Page::Main;
                self.shown = Instant::now();
                self.sel_y = None;
                self.sel = self.entries().iter().position(|&e| e == from).unwrap_or(0);
                Response::Consumed
            }
            Page::Main if self.in_game => Response::Run(Cmd::Play),
            Page::Main => Response::Consumed,
        }
    }

    fn activate(&mut self, s: &State, rom_ok: bool, d: i32) -> Response {
        match self.page {
            Page::Main => {
                if !self.main_ok(self.sel, s, rom_ok) {
                    return Response::Consumed;
                }
                match self.entries()[self.sel] {
                    Entry::Play => Response::Run(Cmd::Play),
                    Entry::Reset => Response::Run(Cmd::Reset),
                    Entry::Bios => {
                        self.pick(Slot::Bios);
                        Response::Consumed
                    }
                    Entry::Rom => {
                        self.pick(Slot::Game);
                        Response::Consumed
                    }
                    Entry::Settings => {
                        self.open_settings(s);
                        Response::Consumed
                    }
                    Entry::Multi => {
                        self.open_multi(s);
                        Response::Consumed
                    }
                    Entry::Leave => Response::Run(Cmd::Leave),
                    Entry::MainMenu => Response::Run(Cmd::MainMenu),
                    Entry::Scores => {
                        self.page = Page::Scores;
                        self.set_shown = Instant::now();
                        Response::Consumed
                    }
                    Entry::Credits => {
                        self.open_credits();
                        Response::Consumed
                    }
                    Entry::Update => Response::Run(Cmd::Update),
                    Entry::Quit => Response::Run(Cmd::Quit),
                }
            }
            Page::Credits | Page::Scores => self.back(),
            Page::Multi => Response::Consumed,
            Page::Settings => {
                if !self.row_ok(self.row, s) {
                    return Response::Consumed;
                }
                let r = self.rows()[self.row];
                let c = change(r, s, d);
                if c.is_some() && matches!(kind(r), Kind::Value | Kind::Slider) {
                    self.flash = Some((r, d, Instant::now()));
                }
                c.map_or(Response::Consumed, Response::Run)
            }
        }
    }

    fn key(&mut self, k: Keycode, s: &State, rom_ok: bool) -> Response {
        if self.page == Page::Multi {
            return match self.lobby.key(k) {
                crate::lobby::Out::Back => self.back(),
                crate::lobby::Out::Consumed => Response::Consumed,
            };
        }
        if self.page == Page::Main {
            match k {
                Keycode::Up => self.step(s, rom_ok, -1),
                Keycode::Down => self.step(s, rom_ok, 1),
                Keycode::Return | Keycode::KpEnter | Keycode::Space => return self.activate(s, rom_ok, 1),
                Keycode::Escape | Keycode::Backspace => return self.back(),
                _ => {}
            }
            return Response::Consumed;
        }
        if matches!(self.page, Page::Credits | Page::Scores) {
            match k {
                Keycode::Up => self.credits_hold = -1.0,
                Keycode::Down => self.credits_hold = 1.0,
                Keycode::Escape | Keycode::Backspace | Keycode::Return | Keycode::KpEnter | Keycode::Space => return self.back(),
                _ => {}
            }
            return Response::Consumed;
        }
        self.follow = true;
        match k {
            Keycode::Up if !self.on_tabs => {
                if !self.row_step(s, -1) {
                    self.on_tabs = true;
                }
            }
            Keycode::Down if self.on_tabs => self.on_tabs = false,
            Keycode::Down => {
                self.row_step(s, 1);
            }
            Keycode::Left | Keycode::Right => {
                let d = if k == Keycode::Left { -1 } else { 1 };
                if self.on_tabs {
                    self.next_tab(s, d as isize);
                } else if self.rows().get(self.row).is_some_and(|&r| matches!(kind(r), Kind::Value | Kind::Slider)) {
                    return self.activate(s, rom_ok, d);
                }
            }
            Keycode::Q | Keycode::PageUp => self.next_tab(s, -1),
            Keycode::E | Keycode::PageDown | Keycode::Tab => self.next_tab(s, 1),
            Keycode::Return | Keycode::KpEnter | Keycode::Space if self.on_tabs => self.on_tabs = false,
            Keycode::Return | Keycode::KpEnter | Keycode::Space => return self.activate(s, rom_ok, 1),
            Keycode::Escape | Keycode::Backspace => return self.back(),
            _ => {}
        }
        Response::Consumed
    }

    /// Handles an event with the screen open; `w`×`h` = real window.
    pub fn event(&mut self, ev: &Event, s: &State, rom_ok: bool, ui: &mut Ui, w: u32, h: u32) -> Response {
        self.fix_sel(s, rom_ok);
        let k = ui.scale();
        let pt = |x: i32, y: i32| ((x as f32 * k) as i32, (y as f32 * k) as i32);
        let settling = self.since.elapsed() < SETTLE;
        let m = Metrics::new(w, h);
        match *ev {
            Event::KeyDown { .. } | Event::MouseButtonDown { .. } | Event::ControllerButtonDown { .. } if settling => {
                Response::Consumed
            }
            // Shortcuts that still work here.
            Event::KeyDown { keycode: Some(Keycode::F11 | Keycode::F12), .. } => Response::Ignored,
            Event::KeyDown { keycode: Some(key), .. } => self.key(key, s, rom_ok),
            Event::KeyUp { keycode: Some(Keycode::Up | Keycode::Down), .. } => {
                self.credits_hold = 0.0;
                Response::Consumed
            }
            Event::ControllerButtonUp { button: Button::DPadUp | Button::DPadDown, .. } => {
                self.credits_hold = 0.0;
                Response::Consumed
            }
            Event::TextInput { ref text, .. } if self.page == Page::Multi => {
                self.lobby.text(text);
                Response::Consumed
            }
            Event::KeyUp { .. } | Event::TextInput { .. } => Response::Consumed,
            Event::MouseMotion { x, y, .. } => {
                let p = pt(x, y);
                self.mouse = p;
                match self.page {
                    Page::Main => {
                        let l = self.main_layout(ui, &m, w, h);
                        if let Some(i) = l.entries.iter().position(|r| r.contains_point(p)) {
                            if self.main_ok(i, s, rom_ok) {
                                self.sel = i;
                            }
                        }
                    }
                    Page::Credits | Page::Scores => {}
                    Page::Multi => self.lobby.mouse_move(p, ui, w, h),
                    Page::Settings => {
                        let l = self.settings_layout(ui, &m, w, h, s);
                        if let Some(i) = self.row_at(&l, p) {
                            if self.row_ok(i, s) {
                                self.row = i;
                                self.on_tabs = false;
                                self.follow = false;
                            }
                        }
                    }
                }
                Response::Consumed
            }
            Event::MouseButtonDown { mouse_btn, x, y, .. } => {
                let p = pt(x, y);
                let right = mouse_btn == MouseButton::Right;
                match self.page {
                    Page::Main => {
                        let l = self.main_layout(ui, &m, w, h);
                        match l.entries.iter().position(|r| r.contains_point(p)) {
                            Some(i) if self.main_ok(i, s, rom_ok) && !right => {
                                self.sel = i;
                                self.activate(s, rom_ok, 1)
                            }
                            _ if right => self.back(),
                            _ => Response::Consumed,
                        }
                    }
                    Page::Multi => match self.lobby.click(p, right, ui, w, h) {
                        crate::lobby::Out::Back => self.back(),
                        crate::lobby::Out::Consumed => Response::Consumed,
                    },
                    Page::Credits | Page::Scores => {
                        let l = credits_layout(&m, w, h);
                        if right || l.close.contains_point(p) || !l.panel.contains_point(p) {
                            return self.back();
                        }
                        Response::Consumed
                    }
                    Page::Settings => {
                        let l = self.settings_layout(ui, &m, w, h, s);
                        if l.close.contains_point(p) {
                            return self.back();
                        }
                        if let Some(i) = l.tabs.iter().position(|r| r.contains_point(p)) {
                            self.set_tab(TABS[i], s);
                            return Response::Consumed;
                        }
                        match self.row_at(&l, p) {
                            Some(i) if self.row_ok(i, s) => {
                                self.row = i;
                                self.on_tabs = false;
                                let r = self.rows()[i];
                                if right && !matches!(kind(r), Kind::Value | Kind::Slider) {
                                    return Response::Consumed;
                                }
                                // On the volume bar, the value of the point.
                                if kind(r) == Kind::Slider && !right {
                                    let bar = slider_rect(l.rows[i], &m);
                                    if bar.contains_point(p) {
                                        let f = (p.0 - bar.x()) as f32 / bar.width() as f32;
                                        let v = ((f * 10.0).ceil().clamp(0.0, 10.0) * 10.0) as u8;
                                        self.flash = Some((r, 0, Instant::now()));
                                        return Response::Run(Cmd::Volume(v));
                                    }
                                }
                                // On ‹ or next to it, the previous value.
                                let back = kind(r) == Kind::Value && {
                                    let v = ValueAt::new(ui, &m, l.rows[i], r, s, &[]);
                                    (v.left..v.mid).contains(&p.0)
                                };
                                self.activate(s, rom_ok, if right || back { -1 } else { 1 })
                            }
                            None if right || !l.panel.contains_point(p) => self.back(),
                            _ => Response::Consumed,
                        }
                    }
                }
            }
            Event::MouseWheel { y, .. } => {
                if self.page == Page::Credits {
                    self.credits_push -= y as f32 * m.px(90.0) as f32;
                }
                if self.page == Page::Settings {
                    self.scroll -= y * m.px(48.0);
                    self.follow = false;
                }
                Response::Consumed
            }
            Event::ControllerButtonDown { button, .. } => {
                let key = match button {
                    Button::DPadUp => Keycode::Up,
                    Button::DPadDown => Keycode::Down,
                    Button::DPadLeft => Keycode::Left,
                    Button::DPadRight => Keycode::Right,
                    Button::LeftShoulder => Keycode::Q,
                    Button::RightShoulder => Keycode::E,
                    Button::A | Button::Start => Keycode::Return,
                    Button::B | Button::Guide | Button::Back => Keycode::Escape,
                    _ => return Response::Consumed,
                };
                self.key(key, s, rom_ok)
            }
            Event::ControllerAxisMotion { axis, value, .. } => {
                let d = if value > 20_000 { 1 } else if value < -20_000 { -1 } else { 0 };
                let r = match axis {
                    Axis::LeftY if d != 0 && d != self.stick => {
                        self.key(if d < 0 { Keycode::Up } else { Keycode::Down }, s, rom_ok)
                    }
                    Axis::LeftX if d != 0 && d != self.stick => {
                        self.key(if d < 0 { Keycode::Left } else { Keycode::Right }, s, rom_ok)
                    }
                    _ => Response::Consumed,
                };
                if axis == Axis::LeftY && d == 0 {
                    self.credits_hold = 0.0;
                }
                if matches!(axis, Axis::LeftX | Axis::LeftY) {
                    self.stick = d;
                }
                r
            }
            Event::ControllerButtonUp { .. } | Event::MouseButtonUp { .. } => Response::Consumed,
            _ => Response::Ignored,
        }
    }

    /// Settings row under point `p` (only in the visible area).
    fn row_at(&self, l: &SetLayout, p: (i32, i32)) -> Option<usize> {
        if !l.view.contains_point(p) {
            return None;
        }
        l.rows.iter().position(|r| r.contains_point(p))
    }

    fn main_layout(&self, ui: &mut Ui, m: &Metrics, w: u32, h: u32) -> MainLayout {
        let strip_h = m.px(58.0);
        let strip = Rect::new(0, h as i32 - strip_h, w, strip_h as u32);
        let pw = m.px(470.0).min(w as i32 - 2 * m.x0);
        let pad = m.px(30.0);
        let band_h = m.px(34.0);
        let title_size = m.size(96.0);
        let (tl, _) = ui.line_at(Face::Stencil, title_size);
        let step = (title_size as f32 * 0.95) as i32;
        let (sl, _) = ui.line_at(Face::Bold, m.size(22.0));
        let n = self.entries().len() as i32;
        // With UPDATE there is one more: a little closer together, so that they fit.
        let (eh, estep) = if n > 8 { (m.px(44.0), m.px(49.0)) } else { (m.px(50.0), m.px(56.0)) };
        let ph = band_h + m.px(22.0) + step + tl + m.px(4.0) + sl + m.px(18.0) + m.px(2.0) + m.px(20.0) + (n - 1) * estep + eh + m.px(26.0);
        let avail = strip.y();
        let y = ((avail - ph) / 2).max(m.px(16.0));
        let panel = Rect::new(m.x0, y, pw as u32, ph as u32);
        let b = m.px(3.0).max(2);
        let band = Rect::new(panel.x() + b, panel.y() + b, (pw - 2 * b) as u32, band_h as u32);
        let title_y = band.bottom() + m.px(22.0);
        let sub_y = title_y + step + tl + m.px(4.0);
        let rule_y = sub_y + sl + m.px(18.0);
        let mut ey = rule_y + m.px(22.0);
        let entries = (0..n)
            .map(|_| {
                let r = Rect::new(panel.x() + pad - m.px(10.0), ey, (pw - 2 * pad + m.px(20.0)) as u32, eh as u32);
                ey += estep;
                r
            })
            .collect();
        MainLayout { panel, band, title_y, title_size, sub_y, rule_y, entries, strip }
    }

    fn settings_layout(&self, ui: &mut Ui, m: &Metrics, w: u32, h: u32, s: &State) -> SetLayout {
        let mx = ((w as i32 - m.px(1240.0)) / 2).max(m.px(30.0));
        let my = m.px(30.0);
        let panel = Rect::new(mx, my, (w as i32 - 2 * mx) as u32, (h as i32 - 2 * my).max(m.px(200.0)) as u32);
        let b = m.px(2.0).max(1);
        let header = Rect::new(panel.x() + b, panel.y() + b, panel.width() - 2 * b as u32, m.px(64.0) as u32);
        let ts = m.size(23.0);
        let mut x = header.x() + m.px(18.0);
        let tabs = TABS
            .iter()
            .map(|&t| {
                let tw = ui.width_at(Face::Bold, ts, tab_label(t)) + m.px(32.0);
                let r = Rect::new(x, header.y(), tw as u32, header.height());
                x += tw + m.px(4.0);
                r
            })
            .collect();
        let cs = m.px(40.0);
        let close = Rect::new(header.right() - m.px(14.0) - cs, header.y() + (header.height() as i32 - cs) / 2, cs as u32, cs as u32);
        let footer_h = m.px(46.0);
        let footer = Rect::new(header.x(), panel.bottom() - b - footer_h, header.width(), footer_h as u32);
        let body_top = header.bottom() + m.px(2.0);
        let left = panel.x() + m.px(26.0);
        let inner_w = panel.width() as i32 - m.px(52.0);
        let show_desc = inner_w > m.px(640.0).max(560);
        let lw = if show_desc { inner_w * 54 / 100 } else { inner_w - m.px(20.0) };
        let view = Rect::new(left, body_top + m.px(16.0), lw as u32, (footer.y() - body_top - m.px(28.0)).max(m.px(60.0)) as u32);
        let desc = show_desc.then(|| {
            let x = view.right() + m.px(44.0);
            Rect::new(x, body_top + m.px(22.0), (panel.right() - m.px(30.0) - x) as u32, (footer.y() - body_top - m.px(40.0)).max(10) as u32)
        });
        // List: section titles and rows.
        let (sec_h, row_h, gap) = (m.px(46.0), m.px(46.0), m.px(8.0));
        let mut cy = 0;
        let mut sections = Vec::new();
        let mut rows = Vec::new();
        for (k, it) in items(self.tab, s.tweaks_on).into_iter().enumerate() {
            match it {
                Item::Section(t) => {
                    if k > 0 {
                        cy += m.px(10.0);
                    }
                    sections.push((cy, t));
                    cy += sec_h;
                }
                Item::Row(_) => {
                    rows.push(Rect::new(view.x(), cy, view.width(), row_h as u32));
                    cy += row_h + gap;
                }
            }
        }
        let content = cy - gap;
        let off = view.y() - self.scroll;
        for (y, _) in &mut sections {
            *y += off;
        }
        for r in &mut rows {
            r.set_y(r.y() + off);
        }
        SetLayout { panel, header, tabs, close, view, sections, rows, content, desc, footer }
    }

    /// Draws the screen (the background is already painted).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, canvas: &mut WindowCanvas, ui: &mut Ui, w: u32, h: u32, s: &State, rom_ok: bool, info: &Info) {
        self.fix_sel(s, rom_ok);
        let m = Metrics::new(w, h);
        canvas.set_blend_mode(BlendMode::Blend);
        if std::mem::take(&mut self.fresh) {
            self.since = Instant::now();
            self.shown = Instant::now();
        }
        let dt = self.last.elapsed().as_secs_f32().min(0.1);
        self.last = Instant::now();
        let open_t = self.since.elapsed().as_secs_f32();
        shade(canvas, w, h, self.in_game, ease(open_t, 0.25));
        let mut l = self.main_layout(ui, &m, w, h);
        // The bottom strip rises on opening.
        let k = ease(open_t, 0.35);
        l.strip.set_y(l.strip.y() + ((1.0 - k) * (l.strip.height() as f32 + m.px(8.0) as f32)) as i32);
        self.draw_strip(canvas, ui, &m, &l, w, rom_ok, info);
        // Plate: slides in from the left.
        let k = ease(self.shown.elapsed().as_secs_f32(), 0.4);
        let dx = -((1.0 - k) * l.panel.right() as f32) as i32;
        l.panel.offset(dx, 0);
        l.band.offset(dx, 0);
        for r in &mut l.entries {
            r.offset(dx, 0);
        }
        // Bar of the chosen option: slides to the new one.
        if let Some(r) = l.entries.get(self.sel) {
            let target = r.y() as f32;
            let y = self.sel_y.get_or_insert(target);
            *y += (target - *y) * (1.0 - (-dt * 22.0).exp());
            if (target - *y).abs() < 0.5 {
                *y = target;
            }
        }
        match self.page {
            Page::Main => self.draw_main(canvas, ui, &m, &l, s, rom_ok),
            Page::Settings => self.draw_settings(canvas, ui, &m, w, h, s, info, dt),
            Page::Credits => self.draw_credits(canvas, ui, &m, w, h),
            Page::Scores => self.draw_scores(canvas, ui, &m, w, h, info.scores),
            Page::Multi => self.lobby.draw(canvas, ui, w, h),
        }
    }

    fn draw_main(&self, canvas: &mut WindowCanvas, ui: &mut Ui, m: &Metrics, l: &MainLayout, s: &State, rom_ok: bool) {
        let t = self.shown.elapsed().as_secs_f32();
        let b = m.px(3.0).max(2);
        ui.plate(canvas, l.panel, b, theme::BORDER, Color::RGBA(24, 26, 18, 236));
        // Hazard strip with the label; the stripes move slowly.
        let march = (self.since.elapsed().as_secs_f32() * m.px(14.0) as f32) as i32;
        ui.hazard_shift(canvas, l.band, m.px(14.0), theme::ACCENT, theme::INK, march);
        // Label only in pause (blinks softly); on the start screen, the strip
        // alone.
        if self.in_game {
            let tag = tr("PAUSA", "PAUSED");
            let ts = m.size(18.0);
            let (tl, _) = ui.line_at(Face::Bold, ts);
            let tw = ui.width_at(Face::Bold, ts, tag) + m.px(24.0);
            let tr = Rect::new(l.band.x() + m.px(18.0), l.band.y() + (l.band.height() as i32 - tl - m.px(6.0)) / 2, tw as u32, (tl + m.px(6.0)) as u32);
            canvas.set_draw_color(theme::INK);
            let _ = canvas.fill_rect(tr);
            let blink = 0.65 + 0.35 * (t * 4.0).cos().abs();
            ui.text_at(canvas, Face::Bold, ts, tr.x() + m.px(12.0), tr.y() + m.px(3.0), tag, fade(theme::ACCENT, blink));
        }

        // Title in stencil letters, on two lines: drops onto the plate like a
        // stamp.
        let x = l.panel.x() + m.px(28.0);
        let step = (l.title_size as f32 * 0.95) as i32;
        for (k, word) in ["METAL", "SLUG"].iter().enumerate() {
            let q = ease(t - 0.15 - k as f32 * 0.1, 0.3);
            let dy = -((1.0 - q) * m.px(36.0) as f32) as i32;
            stencil_title(canvas, ui, x, l.title_y + k as i32 * step + dy, l.title_size, word, q);
        }
        let q = ease(t - 0.35, 0.3);
        ui.text_at(canvas, Face::Bold, m.size(22.0), x + m.px(4.0), l.sub_y, tr("PORT 1:1 A RUST", "1:1 PORT TO RUST"), fade(theme::KHAKI, q));
        // The line is drawn from left to right.
        canvas.set_draw_color(theme::BORDER);
        let rw = ((l.panel.width() as i32 - 2 * m.px(28.0)) as f32 * ease(t - 0.3, 0.4)) as u32;
        if rw > 0 {
            let _ = canvas.fill_rect(Rect::new(x, l.rule_y, rw, m.px(2.0).max(1) as u32));
        }

        // Options: come in one after another from the left.
        let size = m.size(30.0);
        let (lh, _) = ui.line_at(Face::Bold, size);
        let ah = m.px(18.0);
        let entries = self.entries();
        let qs: Vec<f32> = (0..entries.len()).map(|i| ease(t - 0.25 - i as f32 * 0.06, 0.3)).collect();
        let bar = self.sel_y.filter(|_| self.main_ok(self.sel, s, rom_ok));
        if let (Some(y), Some(r)) = (bar, l.entries.get(self.sel)) {
            let q = qs[self.sel];
            let dx = -((1.0 - q) * m.px(40.0) as f32) as i32;
            let br = Rect::new(r.x() + dx, y.round() as i32, r.width(), r.height());
            canvas.set_draw_color(fade(theme::ACCENT, q));
            let _ = canvas.fill_rect(br);
            // The arrow goes back and forth without stopping (soft swing, in
            // fractions of a pixel).
            let push = (0.5 - 0.5 * (t * 5.0).cos()) * 5.0 * m.u;
            ui.arrow(canvas, (br.x() + m.px(16.0)) as f32 + push, br.y() + (br.height() as i32 - ah) / 2, ah, fade(theme::INK, q));
        }
        for (i, (&e, r)) in entries.iter().zip(&l.entries).enumerate() {
            let q = qs[i];
            let dx = -((1.0 - q) * m.px(40.0) as f32) as i32;
            let on = self.entry_enabled(e, s, rom_ok);
            // Dark text if the bar is on top.
            let under = bar.is_some_and(|y| (y - r.y() as f32).abs() < r.height() as f32 / 2.0);
            let ty = r.y() + (r.height() as i32 - lh) / 2;
            let tx = r.x() + m.px(44.0) + dx;
            let ay = r.y() + (r.height() as i32 - ah) / 2;
            let c = if under && on {
                theme::INK
            } else if on {
                ui.arrow(canvas, (r.x() + dx + m.px(16.0)) as f32, ay + ah / 4, ah / 2, fade(theme::BORDER, q));
                theme::TEXT
            } else {
                theme::DISABLED
            };
            ui.text_at(canvas, Face::Bold, size, tx, ty, self.entry_label(e), fade(c, q));
            let tag = match e {
                Entry::Multi => Some("BETA".to_string()),
                Entry::Update => self.update.as_ref().map(|v| format!("v{v}")),
                _ => None,
            };
            if let Some(tag) = tag {
                let ss = m.size(15.0);
                let (sl, _) = ui.line_at(Face::Bold, ss);
                let sw = ui.width_at(Face::Bold, ss, &tag) + m.px(14.0);
                let sr = Rect::new(r.right() + dx - m.px(12.0) - sw, r.y() + (r.height() as i32 - sl - m.px(6.0)) / 2, sw as u32, (sl + m.px(6.0)) as u32);
                let c = if under && on { theme::INK } else if on { theme::ACCENT } else { theme::DISABLED };
                ui.outline(canvas, sr, m.px(1.5).max(1), fade(c, q));
                ui.text_at(canvas, Face::Bold, ss, sr.x() + m.px(7.0), sr.y() + m.px(3.0), &tag, fade(c, q));
            }
        }
    }

    /// Bottom strip: ROM, pads, version and notices.
    #[allow(clippy::too_many_arguments)]
    fn draw_strip(&self, canvas: &mut WindowCanvas, ui: &mut Ui, m: &Metrics, l: &MainLayout, w: u32, rom_ok: bool, info: &Info) {
        let st = l.strip;
        canvas.set_draw_color(Color::RGBA(14, 15, 10, 238));
        let _ = canvas.fill_rect(st);
        ui.hazard(canvas, Rect::new(0, st.y(), w, m.px(6.0).max(3) as u32), m.px(10.0), theme::ACCENT, theme::INK);
        let vs = m.size(20.0);
        let (vl, _) = ui.line_at(Face::Regular, vs);
        let cy = st.y() + m.px(6.0) + (st.height() as i32 - m.px(6.0)) / 2;
        let mut x = m.x0;
        let file = |r: &Rom| match r {
            Rom::Ready { path, bytes } => (format!("{} · {} MB", file_name(path), ((bytes + 512 * 1024) / (1024 * 1024)).max(1)), theme::OK),
            Rom::Missing(p) if p.as_os_str().is_empty() => (tr("Sin elegir", "Not chosen").to_string(), theme::ACCENT),
            Rom::Missing(_) => (tr("No encontrado", "Not found").to_string(), theme::ACCENT),
            Rom::Failed(_) => (tr("No válido", "Not valid").to_string(), theme::ACCENT),
        };
        let (bios, rom) = (file(&info.bios), file(&info.rom));
        let pads = match info.pads.len() {
            0 => (tr("Teclado (sin mando)", "Keyboard (no gamepad)").to_string(), theme::ACCENT),
            1 => (info.pads[0].clone(), theme::OK),
            _ => (format!("{} · {}", info.pads[0], info.pads[1]), theme::OK),
        };
        for (chip, (val, dot)) in [("BIOS", bios), ("ROM", rom), (tr("MANDO", "PAD"), pads)] {
            x += chip_label(canvas, ui, m, x, cy, chip);
            // Status light.
            let d = m.px(9.0).max(4);
            ui.round_rect(canvas, Rect::new(x, cy - d / 2, d as u32, d as u32), d / 2, dot);
            x += d + m.px(8.0);
            ui.text_at(canvas, Face::Regular, vs, x, cy - vl / 2, &val, theme::TEXT);
            x += ui.width_at(Face::Regular, vs, &val) + m.px(36.0);
        }
        let v = if crate::VERSION.starts_with(|c: char| c.is_ascii_digit()) { "v" } else { "" };
        let ver = format!("{v}{}{}", crate::VERSION, if info.original { " · original ROM" } else { "" });
        let hs = m.size(18.0);
        let (hl, _) = ui.line_at(Face::Regular, hs);
        let vw = ui.width_at(Face::Regular, hs, &ver);
        if x + vw < w as i32 - m.x0 {
            ui.text_at(canvas, Face::Regular, hs, w as i32 - m.x0 - vw, cy - hl / 2, &ver, theme::HINT);
        }

        // Aspect of the original pixel (6 MHz clock on a 4:3 screen).
        let note = self.note.as_ref().filter(|(_, t)| t.elapsed() < Duration::from_secs(6)).map(|(n, _)| n.clone());
        let msg = if self.picking.is_some() {
            Some(tr("Elige el fichero en el diálogo…", "Choose the file in the dialog…").to_string())
        } else if note.is_some() {
            note
        } else if !rom_ok && self.page == Page::Main {
            let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            // First the BIOSes, then the game.
            Some(match (&info.bios, &info.rom) {
                (Rom::Failed(p), _) => trf!("{} no contiene las BIOS de la Neo Geo: usa CARGAR BIOS o arrastra neogeo.zip a la ventana.", "{} has no Neo Geo BIOS: use LOAD BIOS or drag neogeo.zip onto the window.", p.display()),
                (Rom::Missing(p), _) if p.as_os_str().is_empty() => tr("Falta la BIOS de la Neo Geo: usa CARGAR BIOS o arrastra neogeo.zip a la ventana.", "The Neo Geo BIOS is missing: use LOAD BIOS or drag neogeo.zip onto the window.").to_string(),
                (Rom::Missing(p), _) => trf!("{} ya no está donde lo elegiste: usa CARGAR BIOS o arrástralo a la ventana.", "{} is no longer where you chose it: use LOAD BIOS or drag it onto the window.", name(p)),
                (_, Rom::Failed(p)) => trf!("{} no es un romset de Metal Slug: usa CARGAR ROM o arrastra mslug.zip a la ventana.", "{} is not a Metal Slug romset: use LOAD ROM or drag mslug.zip onto the window.", p.display()),
                (_, Rom::Missing(p)) if p.as_os_str().is_empty() => tr("Falta el juego: usa CARGAR ROM o arrastra mslug.zip a la ventana.", "The game is missing: use LOAD ROM or drag mslug.zip onto the window.").to_string(),
                (_, Rom::Missing(p)) => trf!("{} ya no está donde lo elegiste: usa CARGAR ROM o arrástralo a la ventana.", "{} is no longer where you chose it: use LOAD ROM or drag it onto the window.", name(p)),
                _ => tr("No arranca con estos ficheros: prueba con otro romset.", "It does not boot with these files: try another romset.").to_string(),
            })
        } else {
            None
        };
        if let Some(msg) = msg {
            let ns = m.size(19.0);
            let (nl, _) = ui.line_at(Face::Regular, ns);
            let max = w as i32 - 2 * m.x0 - m.px(40.0);
            let lines = ui.wrap(Face::Regular, ns, &msg, max.min(m.px(520.0)).max(100));
            let tw = lines.iter().map(|t| ui.width_at(Face::Regular, ns, t)).max().unwrap_or(0);
            let bw = tw + m.px(40.0);
            let bh = nl * lines.len() as i32 + m.px(20.0);
            // Comes in from the right (when a new notice appears).
            let since = self.note.as_ref().filter(|_| self.picking.is_none()).map_or(0.0, |(_, t)| t.elapsed().as_secs_f32());
            let k = if since > 0.0 { ease(since, 0.3) } else { 1.0 };
            let dx = ((1.0 - k) * (bw + m.x0) as f32) as i32;
            let r = Rect::new(w as i32 - m.x0 - bw + dx, st.y() - m.px(18.0) - bh, bw as u32, bh as u32);
            canvas.set_draw_color(Color::RGBA(20, 21, 14, 240));
            let _ = canvas.fill_rect(r);
            ui.outline(canvas, r, m.px(1.5).max(1), theme::BORDER);
            ui.hazard(canvas, Rect::new(r.x(), r.y(), m.px(8.0).max(4) as u32, r.height()), m.px(6.0), theme::ACCENT, theme::INK);
            for (i, t) in lines.iter().enumerate() {
                ui.text_at(canvas, Face::Regular, ns, r.x() + m.px(24.0), r.y() + m.px(10.0) + i as i32 * nl, t, theme::TEXT);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_settings(&mut self, canvas: &mut WindowCanvas, ui: &mut Ui, m: &Metrics, w: u32, h: u32, s: &State, info: &Info, dt: f32) {
        // Scroll: within the limits and following the row.
        let l = self.settings_layout(ui, m, w, h, s);
        let max = (l.content - l.view.height() as i32).max(0);
        let mut scroll = self.scroll;
        if self.follow {
            if let Some(r) = l.rows.get(self.row) {
                let top = r.y() - l.view.y() + self.scroll;
                let sec = m.px(56.0);
                if top - sec < scroll {
                    scroll = top - sec;
                }
                if top + r.height() as i32 > scroll + l.view.height() as i32 {
                    scroll = top + r.height() as i32 - l.view.height() as i32;
                }
            }
        }
        self.scroll = scroll.clamp(0, max);
        let l = self.settings_layout(ui, m, w, h, s);
        let smooth = |v: &mut f32, target: f32, rate: f32| {
            *v += (target - *v) * (1.0 - (-dt * rate).exp());
            if (target - *v).abs() < 0.5 {
                *v = target;
            }
        };

        // Entrance: the panel rises and the background darkens.
        let t_in = self.set_shown.elapsed().as_secs_f32();
        let k_in = ease(t_in, 0.35);
        canvas.set_draw_color(Color::RGBA(0, 0, 0, (120.0 * k_in) as u8));
        let _ = canvas.fill_rect(Rect::new(0, 0, w, h));
        let lift = ((1.0 - k_in) * m.px(48.0) as f32) as i32;
        canvas.set_viewport(Rect::new(0, lift, w, h));

        let b = m.px(2.0).max(1);
        ui.plate(canvas, l.panel, b, theme::BORDER, Color::RGBA(24, 26, 18, 246));
        canvas.set_draw_color(Color::RGBA(14, 15, 10, 255));
        let _ = canvas.fill_rect(l.header);
        canvas.set_draw_color(theme::BORDER);
        let _ = canvas.fill_rect(Rect::new(l.header.x(), l.header.bottom(), l.header.width(), b as u32));

        // Tabs: appear one after another; the underline slides.
        let ts = m.size(23.0);
        let (tl, _) = ui.line_at(Face::Bold, ts);
        let active = TABS.iter().position(|&t| t == self.tab).unwrap_or(0);
        let ar = l.tabs[active];
        let (ux, uw) = self.under.get_or_insert((ar.x() as f32, ar.width() as f32));
        smooth(ux, ar.x() as f32, 18.0);
        smooth(uw, ar.width() as f32, 18.0);
        let (ux, uw) = (*ux as i32, *uw as u32);
        canvas.set_draw_color(Color::RGBA(242, 190, 44, 22));
        let _ = canvas.fill_rect(Rect::new(ux, ar.y(), uw, ar.height()));
        let sh = m.px(6.0).max(3);
        let march = (self.since.elapsed().as_secs_f32() * m.px(10.0) as f32) as i32;
        ui.hazard_shift(canvas, Rect::new(ux, ar.bottom() - sh, uw, sh as u32), m.px(6.0), theme::ACCENT, theme::INK, march);
        for (i, (&t, r)) in TABS.iter().zip(&l.tabs).enumerate() {
            let q = ease(t_in - 0.08 - i as f32 * 0.05, 0.25);
            let c = if t == self.tab {
                theme::ACCENT
            } else if r.contains_point(self.mouse) {
                theme::TEXT
            } else {
                theme::HINT
            };
            if t == self.tab && self.on_tabs {
                // Focus on the tabs: pulsing frame.
                let pulse = 0.55 + 0.45 * (self.since.elapsed().as_secs_f32() * 5.0).sin().abs();
                ui.outline(canvas, Rect::new(r.x() + m.px(3.0), r.y() + m.px(6.0), r.width() - m.px(6.0) as u32, r.height() - m.px(16.0) as u32), b, fade(theme::ACCENT, pulse));
            }
            let dy = ((1.0 - q) * m.px(10.0) as f32) as i32;
            ui.text_at(canvas, Face::Bold, ts, r.x() + m.px(16.0), r.y() + (r.height() as i32 - tl) / 2 - m.px(1.0) + dy, tab_label(t), fade(c, q));
        }
        // Close: on hovering, the X turns slightly (drawn more open).
        let hot = l.close.contains_point(self.mouse);
        ui.outline(canvas, l.close, b, if hot { theme::ACCENT } else { theme::BORDER });
        let c = if hot { theme::ACCENT } else { theme::TEXT };
        let k = l.close.width() as i32 / 4 + if hot { m.px(2.0) } else { 0 };
        let (cx, cy) = (l.close.x() + l.close.width() as i32 / 2, l.close.y() + l.close.height() as i32 / 2);
        canvas.set_draw_color(c);
        for t in -(b / 2)..=(b / 2) {
            let _ = canvas.draw_line(Point::new(cx - k + t, cy - k), Point::new(cx + k + t, cy + k));
            let _ = canvas.draw_line(Point::new(cx + k + t, cy - k), Point::new(cx - k + t, cy + k));
        }

        // List: on changing tab (or on opening) it comes in from the side of
        // the new tab, row by row.
        let t_tab = self.tab_t.elapsed().as_secs_f32();
        let slide = |i: usize| -> (i32, f32) {
            let q = ease(t_tab - i as f32 * 0.035, 0.3);
            let dir = if self.tab_dir == 0 { 1 } else { self.tab_dir };
            (((1.0 - q) * m.px(56.0) as f32 * dir as f32) as i32, q)
        };
        let clip = canvas.clip_rect();
        canvas.set_clip_rect(Rect::new(l.view.x() - m.px(4.0), l.view.y(), l.view.width() + m.px(8.0) as u32, l.view.height()));
        let ss = m.size(20.0);
        for (k, &(y, t)) in l.sections.iter().enumerate() {
            let (sl, _) = ui.line_at(Face::Stencil, ss);
            let (dx, q) = slide(k * 3);
            ui.text_at(canvas, Face::Stencil, ss, l.view.x() + dx, y + m.px(30.0) - sl, t, fade(theme::KHAKI, q));
        }
        let rows = self.rows();
        let (ls, vsz) = (m.size(21.0), m.size(22.0));
        let (ll, _) = ui.line_at(Face::Bold, ls);
        let (vl, _) = ui.line_at(Face::Regular, vsz);
        for (i, (&r, rc0)) in rows.iter().zip(&l.rows).enumerate() {
            let (dx, q) = slide(i + 1);
            let rc = Rect::new(rc0.x() + dx, rc0.y(), rc0.width(), rc0.height());
            let on = self.row_ok(i, s);
            let sel = i == self.row && !self.on_tabs && on;
            canvas.set_draw_color(fade(Color::RGB(34, 37, 26), q));
            let _ = canvas.fill_rect(rc);
            ui.outline(canvas, rc, b, fade(Color::RGB(66, 66, 44), q));
            let tc = fade(
                if !on {
                    theme::DISABLED
                } else if sel {
                    theme::ACCENT
                } else {
                    theme::TEXT
                },
                q,
            );
            let pad = m.px(18.0);
            let mid = |hh: i32| rc.y() + (rc.height() as i32 - hh) / 2;
            match kind(r) {
                Kind::Button => {
                    let t = row_label(r);
                    let tw = ui.width_at(Face::Bold, ls, t);
                    ui.text_at(canvas, Face::Bold, ls, rc.x() + (rc.width() as i32 - tw) / 2, mid(ll), t, tc);
                }
                Kind::Slider => {
                    let label = row_label(r).to_uppercase();
                    ui.text_at(canvas, Face::Bold, ls, rc.x() + pad, mid(ll), &label, tc);
                    // Bar of ten segments; the fill approaches the value.
                    let target = if s.muted { 0.0 } else { f32::from(s.volume) };
                    let v = self.vol_shown.get_or_insert(target);
                    smooth(v, target, 14.0);
                    let v = *v;
                    let bar = slider_rect(rc, m);
                    let seg_w = (bar.width() as i32 - 9 * m.px(3.0)) / 10;
                    for k in 0..10 {
                        let x = bar.x() + k * (seg_w + m.px(3.0));
                        let f = ((v - k as f32 * 10.0) / 10.0).clamp(0.0, 1.0);
                        canvas.set_draw_color(fade(Color::RGB(48, 50, 34), q));
                        let _ = canvas.fill_rect(Rect::new(x, bar.y(), seg_w.max(1) as u32, bar.height()));
                        if f > 0.0 {
                            let col = if !on { theme::DISABLED } else if sel { theme::ACCENT } else { theme::KHAKI };
                            canvas.set_draw_color(fade(col, q));
                            let _ = canvas.fill_rect(Rect::new(x, bar.y(), ((seg_w as f32 * f) as i32).max(1) as u32, bar.height()));
                        }
                    }
                    let txt = if s.muted { tr("MUDO", "MUTED").to_string() } else { format!("{}%", s.volume) };
                    let tw = ui.width_at(Face::Regular, vsz, &txt);
                    ui.text_at(canvas, Face::Regular, vsz, bar.x() - m.px(12.0) - tw, mid(vl), &txt, tc);
                }
                k => {
                    let label = row_label(r).to_uppercase();
                    ui.text_at(canvas, Face::Bold, ls, rc.x() + pad, mid(ll), &label, tc);
                    let at = ValueAt::new(ui, m, rc, r, s, &info.pads);
                    let v = &at.text;
                    // Freshly changed value: comes in from the side of the
                    // change.
                    let (fx, fa) = match self.flash {
                        Some((fr, d, t0)) if fr == r => {
                            let e = ease(t0.elapsed().as_secs_f32(), 0.22);
                            (((1.0 - e) * m.px(18.0) as f32 * d as f32) as i32, e)
                        }
                        _ => (0, 1.0),
                    };
                    let vc = if !on { theme::DISABLED } else if sel { theme::ACCENT } else { theme::TEXT };
                    let right = rc.right() - pad;
                    if k == Kind::Value && sel {
                        // Fixed arrows at the sides; the value moves.
                        ui.text_at(canvas, Face::Regular, vsz, at.next, mid(vl), "›", tc);
                        ui.text_at(canvas, Face::Regular, vsz, at.x + fx, mid(vl), v, fade(vc, q * fa));
                        ui.text_at(canvas, Face::Regular, vsz, at.prev, mid(vl), "‹", tc);
                    } else {
                        let vw = ui.width_at(Face::Regular, vsz, v);
                        ui.text_at(canvas, Face::Regular, vsz, right - vw + fx, mid(vl), v, fade(vc, q * fa));
                    }
                }
            }
        }
        // Frame of the chosen row: slides from one row to another.
        if !self.on_tabs && self.row_ok(self.row, s) {
            if let Some(rc) = l.rows.get(self.row) {
                let target = (rc.y() + self.scroll) as f32;
                let y = self.row_y.get_or_insert(target);
                smooth(y, target, 22.0);
                let (dx, q) = slide(self.row + 1);
                let fr = Rect::new(rc.x() + dx, *y as i32 - self.scroll, rc.width(), rc.height());
                canvas.set_draw_color(fade(Color::RGBA(242, 190, 44, 34), q));
                let _ = canvas.fill_rect(fr);
                ui.outline(canvas, fr, b, fade(theme::ACCENT, q));
                canvas.set_draw_color(fade(theme::ACCENT, q));
                let _ = canvas.fill_rect(Rect::new(fr.x(), fr.y(), m.px(7.0).max(3) as u32, fr.height()));
            }
        } else {
            self.row_y = None;
        }
        canvas.set_clip_rect(clip);
        // Scroll bar.
        let vh = l.view.height() as i32;
        if l.content > vh {
            let tr = Rect::new(l.view.right() + m.px(12.0), l.view.y(), m.px(5.0).max(3) as u32, vh as u32);
            canvas.set_draw_color(Color::RGB(40, 42, 30));
            let _ = canvas.fill_rect(tr);
            let th = (vh * vh / l.content).max(m.px(30.0));
            let ty = tr.y() + (vh - th) * self.scroll / (l.content - vh).max(1);
            canvas.set_draw_color(theme::BORDER);
            let _ = canvas.fill_rect(Rect::new(tr.x(), ty, tr.width(), th as u32));
        }

        // Explanation: fades in on changing row.
        let key = (self.tab, self.row, self.on_tabs);
        if key != self.desc_key {
            self.desc_key = key;
            self.desc_t = Instant::now();
        }
        if let Some(d) = l.desc {
            canvas.set_draw_color(theme::BORDER);
            let _ = canvas.fill_rect(Rect::new(d.x() - m.px(22.0), l.header.bottom(), b as u32, (l.footer.y() - l.header.bottom()) as u32));
            let e = ease(self.desc_t.elapsed().as_secs_f32(), 0.25).min(k_in);
            let (title, value, text) = if self.on_tabs {
                (tab_label(self.tab).to_string(), String::new(), tab_help(self.tab).to_string())
            } else if let Some(&r) = rows.get(self.row) {
                let v = if kind(r) == Kind::Button { String::new() } else { row_value(r, s, &info.pads) };
                (row_label(r).to_uppercase(), v, row_help(r, s))
            } else {
                (String::new(), String::new(), String::new())
            };
            let ts = m.size(26.0);
            let mut y = d.y() + ((1.0 - e) * m.px(12.0) as f32) as i32;
            for t in ui.wrap(Face::Stencil, ts, &title, d.width() as i32) {
                ui.text_at(canvas, Face::Stencil, ts, d.x(), y, &t, fade(theme::TEXT, e));
                y += ui.line_at(Face::Stencil, ts).0;
            }
            if !value.is_empty() {
                let vs = m.size(19.0);
                y += m.px(4.0);
                let v = trf!("ACTUAL: {}", "CURRENT: {}", value.to_uppercase());
                for t in ui.wrap(Face::Bold, vs, &v, d.width() as i32) {
                    ui.text_at(canvas, Face::Bold, vs, d.x(), y, &t, fade(theme::KHAKI, e));
                    y += ui.line_at(Face::Bold, vs).0;
                }
            }
            y += m.px(14.0);
            // The line grows.
            canvas.set_draw_color(Color::RGB(66, 66, 44));
            let _ = canvas.fill_rect(Rect::new(d.x(), y, (m.px(60.0) as f32 * e).max(1.0) as u32, m.px(3.0).max(2) as u32));
            y += m.px(18.0);
            // For the filter, the preview at the bottom; the text ends earlier.
            let shot = (!self.on_tabs && matches!(rows.get(self.row), Some(&(Row::Filter | Row::Quality)))).then(|| preview_rect(d, m, s.original_aspect));
            if let Some(r) = shot {
                self.draw_preview(canvas, ui, m, r, s, &info.preview, e);
            }
            let bottom = shot.map_or(d.bottom(), |r| r.y() - m.px(16.0));
            let bs = m.size(21.0);
            let lh = ui.line_at(Face::Regular, bs).0 * 6 / 5;
            for (i, t) in ui.wrap(Face::Regular, bs, &text, d.width() as i32).iter().enumerate() {
                if y + lh > bottom {
                    break;
                }
                let el = ease(self.desc_t.elapsed().as_secs_f32() - 0.04 * i as f32, 0.25).min(k_in);
                ui.text_at(canvas, Face::Regular, bs, d.x(), y, t, fade(Color::RGB(214, 206, 180), el));
                y += lh;
            }
        }

        // Key help.
        canvas.set_draw_color(Color::RGB(66, 66, 44));
        let _ = canvas.fill_rect(Rect::new(l.footer.x(), l.footer.y(), l.footer.width(), b as u32));
        let hs = m.size(18.0);
        let (hl, _) = ui.line_at(Face::Regular, hs);
        let help = tr("Q / E  pestañas    ·    cursores  elegir y cambiar    ·    Enter  aceptar    ·    Esc  volver", "Q / E  tabs    ·    arrows  choose and change    ·    Enter  accept    ·    Esc  back");
        let hy = l.footer.y() + (l.footer.height() as i32 - hl) / 2;
        ui.text_at(canvas, Face::Regular, hs, l.footer.x() + m.px(24.0), hy, help, fade(theme::HINT, k_in));
        canvas.set_viewport(None);
    }
}

impl Launcher {
    /// Small box of the filter preview in `r` (with the caption below).
    #[allow(clippy::too_many_arguments)]
    fn draw_preview(&mut self, canvas: &mut WindowCanvas, ui: &mut Ui, m: &Metrics, r: Rect, s: &State, shot: &Shot, e: f32) {
        let b = m.px(2.0).max(1);
        let frame = Rect::new(r.x() - b, r.y() - b, r.width() + 2 * b as u32, r.height() + 2 * b as u32);
        canvas.set_draw_color(fade(Color::RGB(8, 9, 6), e));
        let _ = canvas.fill_rect(frame);
        match shot {
            Shot::Frame(px) => {
                let (w, h) = (preview::W, preview::H);
                let (ow, oh) = (r.width() as usize, r.height() as usize);
                let fits = self.post.as_ref().is_some_and(|p| p.preset() == s.filter && p.quality() == s.quality && p.out_size() == (ow, oh));
                if !fits {
                    self.post = Post::with_quality(s.filter, s.quality, w, h, ow, oh);
                }
                match &mut self.post {
                    Some(p) => {
                        self.post_buf.resize(ow * oh, 0);
                        p.apply(px, w, 0, &mut self.post_buf);
                        ui.video(canvas, ow as u32, oh as u32, &self.post_buf, r, false);
                    }
                    // No filter: the pixels as they are, enlarged.
                    None => {
                        self.post_buf.clear();
                        self.post_buf.extend(px.iter().map(|&p| p >> 8 | 0xFF00_0000));
                        ui.video(canvas, w as u32, h as u32, &self.post_buf, r, s.filter == Preset::Smooth);
                    }
                }
                // On appearing, the picture fades in from black.
                if e < 1.0 {
                    canvas.set_draw_color(Color::RGBA(8, 9, 6, ((1.0 - e) * 255.0) as u8));
                    let _ = canvas.fill_rect(r);
                }
            }
            other => {
                let msg = match other {
                    Shot::NoRom => tr("Carga la ROM para ver aquí cómo queda cada filtro.", "Load the ROM to see here how each filter looks."),
                    Shot::Recording => tr("Preparando la vista previa…", "Preparing the preview…"),
                    _ => tr("No se ha podido preparar la vista previa.", "The preview could not be prepared."),
                };
                let ms = m.size(19.0);
                let (ml, _) = ui.line_at(Face::Regular, ms);
                let lines = ui.wrap(Face::Regular, ms, msg, r.width() as i32 - m.px(40.0));
                let mut y = r.y() + (r.height() as i32 - ml * lines.len() as i32) / 2;
                // While recording, the text pulses.
                let pulse = if matches!(other, Shot::Recording) { 0.55 + 0.45 * (self.since.elapsed().as_secs_f32() * 4.0).sin().abs() } else { 1.0 };
                for t in lines {
                    let tw = ui.width_at(Face::Regular, ms, &t);
                    ui.text_at(canvas, Face::Regular, ms, r.x() + (r.width() as i32 - tw) / 2, y, &t, fade(theme::HINT, e * pulse));
                    y += ml;
                }
            }
        }
        ui.outline(canvas, frame, b, fade(theme::BORDER, e));
        let cs = m.size(16.0);
        let cap = trf!("VISTA PREVIA · {}", "PREVIEW · {}", s.filter.label().to_uppercase());
        ui.text_at(canvas, Face::Bold, cs, r.x(), r.bottom() + m.px(8.0), &cap, fade(theme::HINT, e));
    }

    /// Credits: roll from bottom to top in the chosen version.
    fn draw_credits(&mut self, canvas: &mut WindowCanvas, ui: &mut Ui, m: &Metrics, w: u32, h: u32) {
        let l = credits_layout(m, w, h);
        let k_in = self.draw_frame(canvas, ui, m, w, h, &l, tr("CRÉDITOS", "CREDITS"));
        // Roll: rises slowly and starts again at the end.
        let body = l.body;
        {
            let heights: Vec<i32> = CREDITS.iter().map(|&(st, ..)| line_height(ui, m, st)).collect();
            let total: i32 = heights.iter().sum();
            let speed = m.px(42.0) as f32;
            // Manual advance: held at a fixed speed and the wheel gradually
            // (approaches the target with an exponential curve).
            let dt = self.credits_tick.elapsed().as_secs_f32().min(0.1);
            self.credits_tick = Instant::now();
            self.credits_off += self.credits_hold * m.px(520.0) as f32 * dt;
            let mv = self.credits_push * (1.0 - (-14.0 * dt).exp());
            self.credits_off += mv;
            self.credits_push -= mv;
            let span = (total + body.height() as i32) as f32;
            let pos = (self.credits_t.elapsed().as_secs_f32() * speed + self.credits_off).rem_euclid(span);
            let clip = canvas.clip_rect();
            canvas.set_clip_rect(body);
            let mut y = body.bottom() - pos as i32;
            let fade_h = m.px(70.0) as f32;
            for (&(st, es, en), &lh) in CREDITS.iter().zip(&heights) {
                let text = tr(es, en);
                if y + lh >= body.y() && y <= body.bottom() && !text.is_empty() {
                    // Fades on coming in at the bottom and leaving at the top.
                    let mid = (y + lh / 2) as f32;
                    let a = ((mid - body.y() as f32) / fade_h).min((body.bottom() as f32 - mid) / fade_h).clamp(0.0, 1.0) * k_in;
                    draw_menu_line(canvas, ui, m, body, y, st, text, a);
                }
                y += lh;
            }
            canvas.set_clip_rect(clip);
        }

        self.draw_foot(canvas, ui, m, &l, tr("arriba / abajo o rueda  avanzar o retroceder    ·    Esc  volver", "up / down or wheel  forward or back    ·    Esc  back"), k_in);
    }

    /// High scores: the ten best saved scores.
    fn draw_scores(&mut self, canvas: &mut WindowCanvas, ui: &mut Ui, m: &Metrics, w: u32, h: u32, scores: &[Score]) {
        let l = credits_layout(m, w, h);
        let k_in = self.draw_frame(canvas, ui, m, w, h, &l, tr("RÉCORDS", "HIGH SCORES"));
        let t = self.set_shown.elapsed().as_secs_f32();
        let body = l.body;
        let tw = (body.width() as i32 - m.px(80.0)).min(m.px(820.0));
        let x = body.x() + (body.width() as i32 - tw) / 2;
        let top = body.y() + m.px(20.0);
        let step = ((body.height() as i32 - m.px(40.0)) / 11).min(m.px(62.0)).max(1);
        // The text fits in its row even if the window is low.
        let size = m.size(30.0).min((step * 6 / 10).max(8) as u32);
        let cols = [x + m.px(24.0), x + tw * 30 / 100, x + tw - m.px(24.0)];
        let hs = size * 6 / 10;
        let head = [tr("PUESTO", "RANK"), tr("NOMBRE", "NAME"), tr("PUNTOS", "SCORE")];
        for (i, t) in head.iter().enumerate() {
            let dx = if i == 2 { ui.width_at(Face::Bold, hs, t) } else { 0 };
            let (hl, _) = ui.line_at(Face::Bold, hs);
            ui.text_at(canvas, Face::Bold, hs, cols[i] - dx, top + step - hl - m.px(6.0), t, fade(theme::KHAKI, k_in));
        }
        for (i, sc) in scores.iter().enumerate() {
            let q = ease(t - 0.1 - 0.04 * i as f32, 0.3);
            let y = top + step * (i as i32 + 1) + ((1.0 - q) * m.px(20.0) as f32) as i32;
            let first = i == 0;
            canvas.set_draw_color(fade(if first { Color::RGB(64, 58, 26) } else if i % 2 == 0 { Color::RGB(34, 37, 26) } else { Color::RGB(26, 28, 19) }, q));
            let _ = canvas.fill_rect(Rect::new(x, y, tw as u32, (step - m.px(4.0)).max(1) as u32));
            let c = fade(if first { theme::ACCENT } else { theme::TEXT }, q);
            let (lh, _) = ui.line_at(Face::Bold, size);
            let ty = y + (step - m.px(4.0) - lh) / 2;
            ui.text_at(canvas, Face::Bold, size, cols[0], ty, &sc.rank.to_string(), c);
            ui.text_at(canvas, Face::Bold, size, cols[1], ty, sc.name.trim(), c);
            let p = sc.points.to_string();
            let pw = ui.width_at(Face::Bold, size, &p);
            ui.text_at(canvas, Face::Bold, size, cols[2] - pw, ty, &p, c);
        }
        self.draw_foot(canvas, ui, m, &l, tr("Se guardan solos al jugar (no en red ni al grabar)    ·    Esc  volver", "Saved automatically as you play (not online or while recording)    ·    Esc  back"), k_in);
    }

    /// Panel with a title and a close button (credits and high scores); returns
    /// how far it has come in (0..1). Leaves the drawing window set:
    /// [`Launcher::draw_foot`] removes it.
    #[allow(clippy::too_many_arguments)]
    fn draw_frame(&self, canvas: &mut WindowCanvas, ui: &mut Ui, m: &Metrics, w: u32, h: u32, l: &CreditsLayout, title: &str) -> f32 {
        let t_in = self.set_shown.elapsed().as_secs_f32();
        let k_in = ease(t_in, 0.35);
        canvas.set_draw_color(Color::RGBA(0, 0, 0, (150.0 * k_in) as u8));
        let _ = canvas.fill_rect(Rect::new(0, 0, w, h));
        let lift = ((1.0 - k_in) * m.px(48.0) as f32) as i32;
        canvas.set_viewport(Rect::new(0, lift, w, h));
        let b = m.px(2.0).max(1);
        ui.plate(canvas, l.panel, b, theme::BORDER, Color::RGBA(16, 17, 12, 248));
        canvas.set_draw_color(Color::RGBA(14, 15, 10, 255));
        let _ = canvas.fill_rect(l.header);
        canvas.set_draw_color(theme::BORDER);
        let _ = canvas.fill_rect(Rect::new(l.header.x(), l.header.bottom(), l.header.width(), b as u32));
        let ts = m.size(30.0);
        let (tl, _) = ui.line_at(Face::Stencil, ts);
        ui.text_at(canvas, Face::Stencil, ts, l.header.x() + m.px(22.0), l.header.y() + (l.header.height() as i32 - tl) / 2, title, fade(theme::ACCENT, k_in));
        let hot = l.close.contains_point(self.mouse);
        ui.outline(canvas, l.close, b, if hot { theme::ACCENT } else { theme::BORDER });
        let k = l.close.width() as i32 / 4;
        let (cx, cy) = (l.close.x() + l.close.width() as i32 / 2, l.close.y() + l.close.height() as i32 / 2);
        canvas.set_draw_color(if hot { theme::ACCENT } else { theme::TEXT });
        for t in -(b / 2)..=(b / 2) {
            let _ = canvas.draw_line(Point::new(cx - k + t, cy - k), Point::new(cx + k + t, cy + k));
            let _ = canvas.draw_line(Point::new(cx + k + t, cy - k), Point::new(cx - k + t, cy + k));
        }
        k_in
    }

    /// Footer with the key help of the credits and high score panels.
    fn draw_foot(&self, canvas: &mut WindowCanvas, ui: &mut Ui, m: &Metrics, l: &CreditsLayout, help: &str, k_in: f32) {
        canvas.set_draw_color(Color::RGB(66, 66, 44));
        let _ = canvas.fill_rect(Rect::new(l.footer.x(), l.footer.y(), l.footer.width(), m.px(2.0).max(1) as u32));
        let hs = m.size(18.0);
        let (hl, _) = ui.line_at(Face::Regular, hs);
        ui.text_at(canvas, Face::Regular, hs, l.footer.x() + m.px(24.0), l.footer.y() + (l.footer.height() as i32 - hl) / 2, help, fade(theme::HINT, k_in));
        canvas.set_viewport(None);
    }
}

/// Preview area: at the bottom of the explanation column, with the shape of the
/// game's picture (and room for the caption).
fn preview_rect(d: Rect, m: &Metrics, original_aspect: bool) -> Rect {
    let aspect = if original_aspect { mslug_core::post::PIXEL_ASPECT } else { 1.0 };
    let w = (d.width() as i32).min(m.px(400.0));
    let h = (w as f32 * preview::H as f32 / (preview::W as f32 * aspect)) as i32;
    let foot = m.px(30.0);
    Rect::new(d.x(), d.bottom() - foot - h, w.max(1) as u32, h.max(1) as u32)
}

/// Line types of the credits.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    Title,
    Head,
    Body,
    Gap,
}

/// Text of the credits, in Spanish and English.
const CREDITS: &[(Style, &str, &str)] = &[
    (Style::Title, "METAL SLUG", "METAL SLUG"),
    (Style::Body, "Super Vehicle-001", "Super Vehicle-001"),
    (Style::Gap, "", ""),
    (Style::Head, "JUEGO ORIGINAL", "ORIGINAL GAME"),
    (Style::Body, "Nazca Corporation · 1996", "Nazca Corporation · 1996"),
    (Style::Body, "Publicado por SNK", "Published by SNK"),
    (Style::Gap, "", ""),
    (Style::Head, "PORT", "PORT"),
    (Style::Body, "Decompilación y port", "Decompilation and port"),
    (Style::Body, "Santitub", "Santitub"),
    (Style::Gap, "", ""),
    (Style::Head, "BETA TESTERS", "BETA TESTERS"),
    (Style::Body, "RetroPeri", "RetroPeri"),
    (Style::Gap, "", ""),
    (Style::Head, "TECNOLOGÍA", "TECHNOLOGY"),
    (Style::Body, "Rust · SDL2 · fontdue", "Rust · SDL2 · fontdue"),
    (Style::Body, "miniz_oxide · clap", "miniz_oxide · clap"),
    (Style::Gap, "", ""),
    (Style::Head, "LETRAS DEL MENÚ", "MENU FONTS"),
    (Style::Body, "Barlow Condensed (OFL)", "Barlow Condensed (OFL)"),
    (Style::Body, "The Barlow Project Authors", "The Barlow Project Authors"),
    (Style::Body, "Black Ops One (OFL)", "Black Ops One (OFL)"),
    (Style::Body, "The Black-Ops Project Authors", "The Black-Ops Project Authors"),
    (Style::Gap, "", ""),
    (Style::Head, "AGRADECIMIENTOS", "THANKS TO"),
    (Style::Body, "MAME y la NeoGeo Development Wiki", "MAME and the NeoGeo Development Wiki"),
    (Style::Body, "por documentar el hardware", "for documenting the hardware"),
    (Style::Gap, "", ""),
    (Style::Head, "AVISO", "NOTICE"),
    (Style::Body, "Metal Slug es una marca de SNK.", "Metal Slug is a trademark of SNK."),
    (Style::Body, "Proyecto sin ánimo de lucro", "Non-profit project"),
    (Style::Body, "y sin relación con SNK.", "not affiliated with SNK."),
    (Style::Body, "Las ROM no se distribuyen:", "ROMs are not distributed:"),
    (Style::Body, "usa las tuyas.", "use your own."),
    (Style::Gap, "", ""),
    (Style::Gap, "", ""),
    (Style::Title, "GRACIAS POR JUGAR", "THANKS FOR PLAYING"),
];

/// Positions of the credits panel.
struct CreditsLayout {
    panel: Rect,
    header: Rect,
    close: Rect,
    body: Rect,
    footer: Rect,
}

fn credits_layout(m: &Metrics, w: u32, h: u32) -> CreditsLayout {
    let mx = ((w as i32 - m.px(1240.0)) / 2).max(m.px(30.0));
    let my = m.px(30.0);
    let panel = Rect::new(mx, my, (w as i32 - 2 * mx) as u32, (h as i32 - 2 * my).max(m.px(200.0)) as u32);
    let b = m.px(2.0).max(1);
    let header = Rect::new(panel.x() + b, panel.y() + b, panel.width() - 2 * b as u32, m.px(64.0) as u32);
    let cs = m.px(40.0);
    let close = Rect::new(header.right() - m.px(14.0) - cs, header.y() + (header.height() as i32 - cs) / 2, cs as u32, cs as u32);
    let footer_h = m.px(46.0);
    let footer = Rect::new(header.x(), panel.bottom() - b - footer_h, header.width(), footer_h as u32);
    let body = Rect::new(header.x(), header.bottom() + b, header.width(), (footer.y() - header.bottom() - b).max(10) as u32);
    CreditsLayout { panel, header, close, body, footer }
}

/// Height of a line of the credits.
fn line_height(ui: &mut Ui, m: &Metrics, st: Style) -> i32 {
    match st {
        Style::Gap => m.px(40.0),
        Style::Title => ui.line_at(Face::Stencil, m.size(64.0)).0 + m.px(10.0),
        Style::Head => ui.line_at(Face::Stencil, m.size(26.0)).0 + m.px(12.0),
        Style::Body => ui.line_at(Face::Regular, m.size(25.0)).0 + m.px(4.0),
    }
}

/// Line of the credits, centred (smaller if it does not fit the width).
#[allow(clippy::too_many_arguments)]
fn draw_menu_line(canvas: &mut WindowCanvas, ui: &mut Ui, m: &Metrics, body: Rect, y: i32, st: Style, text: &str, a: f32) {
    let (face, size, color) = match st {
        Style::Title => (Face::Stencil, m.size(64.0), theme::TEXT),
        Style::Head => (Face::Stencil, m.size(26.0), theme::ACCENT),
        _ => (Face::Regular, m.size(25.0), theme::TEXT),
    };
    let max = body.width() as i32 - m.px(40.0);
    let full = ui.width_at(face, size, text);
    let size = if full > max { (size as i32 * max / full.max(1)).max(9) as u32 } else { size };
    let tw = ui.width_at(face, size, text);
    let x = body.x() + (body.width() as i32 - tw) / 2;
    if st == Style::Title {
        stencil_title(canvas, ui, x, y, size, text, a);
    } else {
        ui.text_at(canvas, face, size, x, y, text, fade(color, a));
    }
}

/// Volume bar inside its row.
fn slider_rect(rc: Rect, m: &Metrics) -> Rect {
    let w = m.px(220.0).min(rc.width() as i32 / 2);
    let h = m.px(14.0).max(6);
    Rect::new(rc.right() - m.px(18.0) - w, rc.y() + (rc.height() as i32 - h) / 2, w as u32, h as u32)
}

/// Small framed label (`ROM`, `PAD`) centred on `cy`; returns the width taken.
pub(crate) fn chip_label(canvas: &mut WindowCanvas, ui: &mut Ui, m: &Metrics, x: i32, cy: i32, t: &str) -> i32 {
    let s = m.size(15.0);
    let (l, _) = ui.line_at(Face::Bold, s);
    let w = ui.width_at(Face::Bold, s, t) + m.px(14.0);
    let r = Rect::new(x, cy - (l + m.px(6.0)) / 2, w as u32, (l + m.px(6.0)) as u32);
    canvas.set_draw_color(theme::KHAKI);
    let _ = canvas.fill_rect(r);
    ui.text_at(canvas, Face::Bold, s, x + m.px(7.0), r.y() + m.px(3.0), t, theme::INK);
    w + m.px(10.0)
}

/// Darkens the background: in pause, all of it (the game stays behind); at the
/// start, slightly on the left (where the plate goes) and at the bottom.
fn shade(canvas: &mut WindowCanvas, w: u32, h: u32, in_game: bool, k: f32) {
    if in_game {
        // On pausing, the game darkens in a fade.
        canvas.set_draw_color(Color::RGBA(10, 10, 6, (150.0 * k) as u8));
        let _ = canvas.fill_rect(Rect::new(0, 0, w, h));
        return;
    }
    let n = 48;
    for i in 0..n {
        let t = i as f32 / (n - 1) as f32;
        let a = (120.0 * (1.0 - t).powf(1.6)) as u8;
        canvas.set_draw_color(Color::RGBA(10, 8, 12, a));
        let x0 = w as i32 * i / n;
        let x1 = w as i32 * (i + 1) / n;
        let _ = canvas.fill_rect(Rect::new(x0, 0, (x1 - x0).max(1) as u32, h));
    }
}

/// Title in stencil letters: offset red shadow, dark outline and sand-to-khaki
/// fill from top to bottom.
pub(crate) fn stencil_title(canvas: &mut WindowCanvas, ui: &mut Ui, x: i32, y: i32, size: u32, text: &str, alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    let off = (size as i32 / 16).max(2);
    let o = (size as i32 / 36).max(1);
    // The shadow approaches the letters as they drop (like a stamp).
    let off = off + ((1.0 - alpha) * off as f32 * 2.0) as i32;
    ui.text_at(canvas, Face::Stencil, size, x + off, y + off, text, fade(theme::RED, alpha));
    for (dx, dy) in [(-o, 0), (o, 0), (0, -o), (0, o), (-o, -o), (o, o), (-o, o), (o, -o)] {
        ui.text_at(canvas, Face::Stencil, size, x + dx, y + dy, text, fade(theme::INK, alpha));
    }
    let (lh, base) = ui.line_at(Face::Stencil, size);
    let cap_top = y + base - (size as f32 * 0.72) as i32;
    let cap_bot = y + base;
    let n = 10;
    let clip = canvas.clip_rect();
    let (cw, _) = canvas.output_size().unwrap_or((4096, 4096));
    for i in 0..n {
        let t = i as f32 / (n - 1) as f32;
        let lerp = |a: f32, b: f32| (a + (b - a) * t) as u8;
        let c = Color::RGBA(lerp(250.0, 200.0), lerp(242.0, 172.0), lerp(214.0, 112.0), (255.0 * alpha.min(1.0)) as u8);
        let y0 = if i == 0 { y } else { cap_top + (cap_bot - cap_top) * i / n };
        let y1 = if i == n - 1 { y + lh } else { cap_top + (cap_bot - cap_top) * (i + 1) / n };
        canvas.set_clip_rect(Rect::new(0, y0, cw, (y1 - y0).max(1) as u32));
        ui.text_at(canvas, Face::Stencil, size, x, y, text, c);
    }
    canvas.set_clip_rect(clip);
}

/// Background of the start screen (own pixel art, RGBA).
pub fn background() -> Option<(u32, u32, Vec<u8>)> {
    decode_png(include_bytes!("../assets/background.png"))
}

/// Icon of the window (`tools/ui/icon.py`, RGBA).
pub fn icon() -> Option<(u32, u32, Vec<u8>)> {
    decode_png(include_bytes!("../assets/icon.png"))
}

/// Decodes a non-interlaced 8-bit RGB or RGBA PNG (those of the background and
/// the icon).
fn decode_png(png: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let be = |b: &[u8]| u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
    if png.get(..8)? != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let (mut w, mut h, mut ch) = (0u32, 0u32, 0usize);
    let mut z = Vec::new();
    let mut p = 8;
    while p + 8 <= png.len() {
        let len = be(&png[p..]) as usize;
        let kind = &png[p + 4..p + 8];
        let data = png.get(p + 8..p + 8 + len)?;
        match kind {
            b"IHDR" => {
                w = be(data);
                h = be(&data[4..]);
                // Depth 8, non-interlaced; colour 2 (RGB) or 6 (RGBA).
                if data[8] != 8 || data[12] != 0 {
                    return None;
                }
                ch = match data[9] {
                    2 => 3,
                    6 => 4,
                    _ => return None,
                };
            }
            b"IDAT" => z.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        p += 12 + len;
    }
    let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&z).ok()?;
    let stride = w as usize * ch;
    let mut img = vec![0u8; stride * h as usize];
    for y in 0..h as usize {
        let line = raw.get(y * (stride + 1)..(y + 1) * (stride + 1))?;
        let (f, src) = (line[0], &line[1..]);
        for i in 0..stride {
            let a = if i >= ch { img[y * stride + i - ch] } else { 0 } as i32;
            let b = if y > 0 { img[(y - 1) * stride + i] } else { 0 } as i32;
            let c = if y > 0 && i >= ch { img[(y - 1) * stride + i - ch] } else { 0 } as i32;
            let pred = match f {
                0 => 0,
                1 => a,
                2 => b,
                3 => (a + b) / 2,
                4 => {
                    let pp = a + b - c;
                    let (pa, pb, pc) = ((pp - a).abs(), (pp - b).abs(), (pp - c).abs());
                    if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    }
                }
                _ => return None,
            };
            img[y * stride + i] = (src[i] as i32 + pred) as u8;
        }
    }
    let rgba = if ch == 4 { img } else { img.as_chunks::<3>().0.iter().flat_map(|p| [p[0], p[1], p[2], 255]).collect() };
    Some((w, h, rgba))
}


/// Background of the pause: the game's picture halved and blurred (RGBA,
/// `BACK_W`×`BACK_H`).
pub const BACK_W: usize = 152;
pub const BACK_H: usize = 112;

/// Reduces `fr` (0xRRGGBBAA, `stride` wide, from column `x0`) to
/// `BACK_W`×`BACK_H` and blurs it.
pub fn backdrop(fr: &[u32], stride: usize, x0: usize, out: &mut Vec<[u8; 4]>) {
    let (w, h) = (BACK_W, BACK_H);
    let mut a = vec![[0u32; 3]; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut s = [0u32; 3];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let p = fr[(2 * y + dy) * stride + x0 + 2 * x + dx];
                s[0] += p >> 24;
                s[1] += (p >> 16) & 0xFF;
                s[2] += (p >> 8) & 0xFF;
            }
            a[y * w + x] = [s[0] / 4, s[1] / 4, s[2] / 4];
        }
    }
    // Two box passes of radius 2 on each axis.
    for _ in 0..2 {
        for horiz in [true, false] {
            let src = a.clone();
            for y in 0..h {
                for x in 0..w {
                    let mut s = [0u32; 3];
                    for d in -2i32..=2 {
                        let (xx, yy) = if horiz {
                            ((x as i32 + d).clamp(0, w as i32 - 1) as usize, y)
                        } else {
                            (x, (y as i32 + d).clamp(0, h as i32 - 1) as usize)
                        };
                        for c in 0..3 {
                            s[c] += src[yy * w + xx][c];
                        }
                    }
                    a[y * w + x] = [s[0] / 5, s[1] / 5, s[2] / 5];
                }
            }
        }
    }
    out.clear();
    out.extend(a.iter().map(|p| [p[0] as u8, p[1] as u8, p[2] as u8, 255]));
}

/// Rectangle that covers `w`×`h` with an `iw`×`ih` picture without distorting
/// it (centred).
pub fn cover(iw: u32, ih: u32, w: u32, h: u32) -> Rect {
    let k = (w as f32 / iw as f32).max(h as f32 / ih as f32);
    let (cw, ch) = ((iw as f32 * k).ceil() as u32, (ih as f32 * k).ceil() as u32);
    Rect::new((w as i32 - cw as i32) / 2, (h as i32 - ch as i32) / 2, cw, ch)
}

/// Like [`cover`], but if there is width to spare it is cropped on the left
/// (what the plate covers) and the right side of the background is fully
/// visible.
pub fn cover_right(iw: u32, ih: u32, w: u32, h: u32) -> Rect {
    let r = cover(iw, ih, w, h);
    Rect::new(w as i32 - r.width() as i32, r.y(), r.width(), r.height())
}

impl Drop for Launcher {
    fn drop(&mut self) {
        if let Some(c) = self.dialog.lock().unwrap().as_mut() {
            let _ = c.kill();
        }
    }
}

/// Runs dialog `cmd` (keeping the process in `slot`) and returns the chosen
/// path; `None` if it cannot be launched.
fn run_dialog(cmd: &mut std::process::Command, slot: &Mutex<Option<Child>>) -> Option<Option<PathBuf>> {
    use std::io::Read;
    use std::process::Stdio;
    let child = cmd.stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    *slot.lock().unwrap() = Some(child);
    let status = loop {
        std::thread::sleep(Duration::from_millis(50));
        let mut g = slot.lock().unwrap();
        let c = g.as_mut()?;
        match c.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {}
            Err(_) => return Some(None),
        }
    };
    let mut out = String::new();
    if let Some(mut so) = slot.lock().unwrap().take().and_then(|mut c| c.stdout.take()) {
        let _ = so.read_to_string(&mut out);
    }
    let s = out.trim();
    Some((status.success() && !s.is_empty()).then(|| PathBuf::from(s)))
}

/// System dialog to choose the zip with the BIOSes or the game (blocks; goes in
/// another thread).
fn file_dialog(slot: &Mutex<Option<Child>>, what: Slot) -> Pick {
    use std::process::Command;
    let run = |cmd: &mut Command| run_dialog(cmd, slot);
    let title = match what {
        Slot::Bios => tr("Elige las BIOS de la Neo Geo (neogeo.zip)", "Choose the Neo Geo BIOS (neogeo.zip)"),
        Slot::Game => tr("Elige el romset de Metal Slug (mslug.zip)", "Choose the Metal Slug romset (mslug.zip)"),
    };
    if cfg!(target_os = "windows") {
        let ps = "Add-Type -AssemblyName System.Windows.Forms; \
                  $d = New-Object System.Windows.Forms.OpenFileDialog; \
                  $d.Filter = 'ROM de Neo Geo (*.zip)|*.zip|Todos (*.*)|*.*'; \
                  if ($d.ShowDialog() -eq 'OK') { $d.FileName }";
        return run(crate::console::hidden(Command::new("powershell").args(["-NoProfile", "-Command", ps]))).ok_or(());
    }
    if cfg!(target_os = "macos") {
        let s = format!("POSIX path of (choose file with prompt \"{title}\")");
        return run(Command::new("osascript").args(["-e", &s])).ok_or(());
    }
    run(Command::new("zenity").args([
        "--file-selection",
        &format!("--title={title}"),
        "--file-filter=ROM de Neo Geo (*.zip) | *.zip",
        "--file-filter=Todos | *",
    ]))
    .or_else(|| run(Command::new("kdialog").args(["--title", title, "--getopenfilename", ".", "*.zip"])))
    .ok_or(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(on: bool) -> State {
        State {
            fullscreen: false,
            tweaks: Tweaks::default(),
            tweaks_on: on,
            can_reset: true,
            can_tune: true,
            filter: Preset::None,
            quality: Quality::Medium,
            original_aspect: false,
            volume: 100,
            muted: false,
            sound: true,
            fluid: true,
            region: Region::Europe,
            lang: Choice::Es,
            bezel: Bezel::Off,
            skin: SkinStyle::Classic,
            record_net: false,
            updates: true,
            update_info: String::new(),
            debug: Opts::default(),
            can_force: false,
            takes: takes::View::default(),
        }
    }

    #[test]
    fn cycle_wraps() {
        assert_eq!(cycle(&LIVES, None, -1), Some(99));
        assert_eq!(cycle(&LIVES, Some(99), 1), None);
        assert_eq!(cycle(&Preset::ALL, Preset::None, 1), Preset::ALL[1]);
    }

    #[test]
    fn tweaks_need_the_port() {
        assert_eq!(change(Row::InfLives, &state(false), 1), None);
        let Some(Cmd::Tweaks(t)) = change(Row::InfLives, &state(true), 1) else { panic!() };
        assert!(t.infinite_lives);
        let Some(Cmd::Tweaks(t)) = change(Row::Weapon, &state(true), -1) else { panic!() };
        assert_eq!(t.weapon, Some(2));
    }

    #[test]
    fn game_settings_locked_while_playing() {
        assert_eq!(change(Row::Speed, &state(true), 1), Some(Cmd::Speed));
        assert_eq!(change(Row::Region, &state(true), 1), Some(Cmd::Region(Region::Usa)));
        let s = State { can_tune: false, ..state(true) };
        let mut l = Launcher::new(false);
        l.open_settings(&s);
        l.set_tab(Tab::Game, &s);
        // Recording online games does not affect the current game.
        assert!((0..l.rows().len()).all(|i| l.row_ok(i, &s) == (l.rows()[i] == Row::RecordNet)));
        assert!(l.rows().iter().all(|&r| change(r, &s, 1).is_none() == (r != Row::RecordNet)));
    }

    #[test]
    fn quality_only_with_cabinet() {
        let s = state(true);
        assert_eq!(change(Row::Quality, &s, 1), None);
        let c = State { filter: Preset::Cabinet, ..state(true) };
        assert_eq!(change(Row::Quality, &c, 1), Some(Cmd::Quality(Quality::High)));
        let mut l = Launcher::new(false);
        l.open_settings(&s);
        let i = l.rows().iter().position(|&r| r == Row::Quality).unwrap();
        assert!(!l.row_ok(i, &s) && l.row_ok(i, &c));
    }

    #[test]
    fn main_page_skips_disabled() {
        let mut l = Launcher::new(true);
        let s = state(false);
        // Without files it cannot be played: the first option is LOAD BIOS.
        l.fix_sel(&s, false);
        assert_eq!(l.entries()[l.sel], Entry::Bios);
        l.step(&s, false, 1);
        assert_eq!(l.entries()[l.sel], Entry::Rom);
        l.step(&s, false, 1);
        l.step(&s, false, 1);
        // Without a ROM, MULTIPLAYER and HIGH SCORES are disabled: SETTINGS
        // jumps to CREDITS.
        assert_eq!(l.entries()[l.sel], Entry::Credits);
        l.step(&s, false, 1);
        assert_eq!(l.entries()[l.sel], Entry::Quit);
    }

    #[test]
    fn update_only_when_found() {
        let mut l = Launcher::new(true);
        l.sel = l.entries().iter().position(|&e| e == Entry::Quit).unwrap();
        assert!(!l.entries().contains(&Entry::Update));
        l.update_found("1.1");
        assert!(l.entries()[l.sel] == Entry::Quit);
        l.sel -= 1;
        assert!(matches!(l.activate(&state(true), false, 1), Response::Run(Cmd::Update)));
        l.in_game = true;
        assert!(!l.entries().contains(&Entry::Update));
    }

    #[test]
    fn credits_open_and_close() {
        let mut l = Launcher::new(true);
        let s = state(false);
        l.sel = l.entries().iter().position(|&e| e == Entry::Credits).unwrap();
        l.activate(&s, false, 1);
        assert!(l.page == Page::Credits);
        l.key(Keycode::Escape, &s, false);
        assert!(l.page == Page::Main);
        assert_eq!(l.entries()[l.sel], Entry::Credits);
    }

    #[test]
    fn filter_help_depends_on_filter() {
        let all: std::collections::HashSet<_> = Preset::ALL.iter().map(|&p| filter_help(p)).collect();
        assert_eq!(all.len(), Preset::ALL.len());
    }

    #[test]
    fn rom_entry_keeps_selection_while_picking() {
        let mut l = Launcher::new(true);
        let s = state(false);
        l.sel = 2;
        let (_tx, rx) = mpsc::channel();
        l.picking = Some((Slot::Game, rx));
        l.fix_sel(&s, true);
        assert_eq!(l.entries()[l.sel], Entry::Rom);
    }

    #[test]
    fn settings_tabs_and_rows() {
        let mut l = Launcher::new(true);
        let s = state(false);
        l.open_settings(&s);
        assert_eq!(l.tab, Tab::Display);
        // Up from the first row: to the tabs; right changes them.
        l.key(Keycode::Up, &s, true);
        assert!(l.on_tabs);
        l.key(Keycode::Right, &s, true);
        assert_eq!(l.tab, Tab::Sound);
        l.key(Keycode::Right, &s, true);
        assert_eq!(l.tab, Tab::Game);
        // With --original, in GAME only the speed, the region and
        // recording online games stay enabled.
        assert!((0..l.rows().len()).all(|i| l.row_ok(i, &s) == matches!(l.rows()[i], Row::Speed | Row::Region | Row::RecordNet)));
        l.key(Keycode::E, &s, true);
        assert_eq!(l.tab, Tab::Controls);
        assert_eq!(l.rows()[l.row], Row::Controls);
        assert!(matches!(l.key(Keycode::Return, &s, true), Response::Consumed));
        l.on_tabs = false;
        assert!(matches!(l.key(Keycode::Return, &s, true), Response::Run(Cmd::Controls)));
    }

    #[test]
    fn png_images_decode() {
        let (w, h, px) = background().expect("fondo");
        assert_eq!((w, h), (384, 216));
        assert_eq!(px.len(), (w * h * 4) as usize);
        assert!(icon().is_some());
    }
}
