use std::{collections::BTreeMap, path::PathBuf};

use crabmon_emulation::{Capabilities, Console};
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

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    pub volume: f32,
    pub pause_unfocused: bool,
    pub integer_scale: bool,
    pub bilinear: bool,
    pub zoom: f32,
    pub arcade_color: [u8; 3],
    pub show_arcade_controls: bool,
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
            pause_unfocused: true,
            integer_scale: false,
            bilinear: false,
            zoom: 1.0,
            arcade_color: [67, 54, 98],
            show_arcade_controls: true,
            game_keys: BTreeMap::new(),
            command_keys: BTreeMap::new(),
            show_fps: false,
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
    pub update: Option<UpdateInfo>,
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
            update: None,
            update_progress: UpdateProgress::Unavailable,
        }
    }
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
    Stop,
    TogglePause,
    Focus(bool),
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
