use std::{collections::BTreeMap, path::PathBuf};

use crabmon_emulation::{Capabilities, Console, Input};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub console: Console,
    pub path: PathBuf,
    pub favorite: bool,
    pub play_seconds: u64,
    pub last_played: Option<u64>,
    pub generation: Option<u8>,
    pub cover: Option<PathBuf>,
    #[serde(default)]
    pub cover_revision: u64,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub enum Theme {
    Light,
    Dark,
    #[default]
    System,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub enum ArcadeSkin {
    #[default]
    Classic,
    Ivory,
    Graphite,
}

impl ArcadeSkin {
    pub const ALL: [Self; 3] = [Self::Classic, Self::Ivory, Self::Graphite];
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    pub volume: f32,
    pub pause_unfocused: bool,
    pub background_controller: bool,
    pub integer_scale: bool,
    pub bilinear: bool,
    pub zoom: f32,
    pub arcade_color: [u8; 3],
    pub arcade_mode: bool,
    pub arcade_skin: ArcadeSkin,
    pub show_arcade_controls: bool,
    pub swap_controller_ab: bool,
    pub game_keys: BTreeMap<String, String>,
    pub command_keys: BTreeMap<String, String>,
    pub show_fps: bool,
    pub always_on_top: bool,
    pub window_size: Option<[f32; 2]>,
    pub window_position: Option<[f32; 2]>,
    pub bios: Option<PathBuf>,
    pub grid_view: bool,
    pub automatic_update_check: bool,
    pub automatic_update_download: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            volume: 0.65,
            pause_unfocused: false,
            background_controller: false,
            integer_scale: false,
            bilinear: false,
            zoom: 1.0,
            arcade_color: [67, 54, 98],
            arcade_mode: false,
            arcade_skin: ArcadeSkin::Classic,
            show_arcade_controls: true,
            swap_controller_ab: false,
            game_keys: BTreeMap::new(),
            command_keys: BTreeMap::new(),
            show_fps: true,
            always_on_top: false,
            window_size: None,
            window_position: None,
            bios: None,
            grid_view: true,
            automatic_update_check: false,
            automatic_update_download: false,
        }
    }
}

impl Settings {
    pub(super) fn normalize(&mut self) {
        self.automatic_update_download &= self.automatic_update_check;
        self.volume = if self.volume.is_finite() {
            self.volume.clamp(0.0, 1.0)
        } else {
            0.65
        };
        self.zoom = if self.zoom.is_finite() {
            self.zoom.clamp(0.8, 2.0)
        } else {
            1.0
        };
        self.window_size = self.window_size.filter(|size| {
            size.iter()
                .all(|v| v.is_finite() && (240.0..=16_384.0).contains(v))
        });
        self.window_position = self
            .window_position
            .filter(|pos| pos.iter().all(|v| v.is_finite() && v.abs() < 65_536.0));
    }
}

#[derive(Clone)]
pub struct Snapshot {
    pub entries: Vec<Entry>,
    pub settings: Settings,
    pub playing: Option<Entry>,
    pub paused: bool,
    pub speed: u8,
    pub capabilities: Capabilities,
    pub slot: u8,
    pub busy: bool,
    pub fps: f64,
    pub controllers: ControllerStatus,
    pub update: Option<UpdateInfo>,
    pub update_status: Option<String>,
    pub update_progress: UpdateProgress,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            settings: Settings::default(),
            playing: None,
            paused: false,
            speed: 1,
            capabilities: Capabilities {
                battery: false,
                states: false,
                rtc: false,
            },
            slot: 1,
            busy: false,
            fps: 0.0,
            controllers: ControllerStatus::default(),
            update: None,
            update_status: None,
            update_progress: UpdateProgress::Unavailable,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ControllerFamily {
    PlayStation,
    Xbox,
    Nintendo,
    #[default]
    Generic,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControllerStatus {
    pub devices: Vec<ControllerDevice>,
    pub preferred: Option<usize>,
    pub active: Option<usize>,
    pub input: Input,
    pub turbo: bool,
    pub unavailable: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControllerDevice {
    pub id: usize,
    pub name: String,
    pub family: ControllerFamily,
    pub mapped: bool,
}

#[derive(Clone)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: String,
    pub download_bytes: Option<u64>,
    pub release_url: String,
}

#[derive(Clone, PartialEq, Eq)]
pub enum UpdateProgress {
    Unavailable,
    Idle,
    Downloading { received: u64, total: u64 },
    Ready,
    Failed(String),
}

pub enum Request {
    Import(Vec<PathBuf>),
    ImportFolder(PathBuf),
    OpenPath(PathBuf),
    Play(String),
    Resume,
    Suspend,
    TogglePause,
    Focus { window: bool, blocked: bool },
    WatchControllers(bool),
    SelectController(Option<usize>),
    Speed(u8),
    Favorite(String),
    Remove(String),
    Relocate(String, PathBuf),
    Cover(String, PathBuf),
    SaveState,
    LoadState,
    Recovery,
    Slot(u8),
    Screenshot,
    Reset,
    CheckUpdates,
    DownloadUpdate,
    CancelUpdate,
}
