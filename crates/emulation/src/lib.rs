#![forbid(unsafe_code)]

pub mod header;
use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

mod gb;
mod gba;

/// Both upstreams use large inline hardware buffers during construction or
/// state restore. Run the core on a worker with this stack reservation.
pub const WORKER_STACK_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub enum Console {
    Gb,
    Gbc,
    Gba,
    Nds,
    ThreeDs,
}

impl fmt::Display for Console {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Gb => "Game Boy",
            Self::Gbc => "Game Boy Color",
            Self::Gba => "Game Boy Advance",
            Self::Nds => "Nintendo DS",
            Self::ThreeDs => "Nintendo 3DS",
        })
    }
}

#[derive(Clone, Debug)]
pub struct VideoFrame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl VideoFrame {
    fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            rgba: [0, 0, 0, 255].repeat(width * height),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Input {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub a: bool,
    pub b: bool,
    pub l: bool,
    pub r: bool,
    pub start: bool,
    pub select: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub battery: bool,
    pub states: bool,
    pub rtc: bool,
}

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("No emulation engine is available for {0}.")]
    Unsupported(Console),
    #[error("Invalid cartridge: {0}")]
    InvalidRom(String),
    #[error("Invalid firmware: {0}")]
    InvalidBios(String),
    #[error("Invalid save data: {0}")]
    Save(String),
    #[error("Invalid save state: {0}")]
    State(String),
}

/// Demarcates the emulation thread from native windows, host input and storage.
pub trait EmulatorCore: Send {
    fn run_frame(&mut self);
    fn frames(&self) -> &[VideoFrame];
    /// Append samples from the most recent frame as normalized stereo pairs.
    fn drain_audio(&mut self, output: &mut Vec<[f32; 2]>);
    fn sample_rate(&self) -> u32;
    fn set_input(&mut self, input: Input);
    fn capabilities(&self) -> Capabilities;
    fn console(&self) -> Console;
    fn id(&self) -> &'static str;
    fn version(&self) -> &'static str;
    fn fps(&self) -> f64;
    fn battery_save(&mut self) -> Result<Option<Vec<u8>>, CoreError>;
    fn restore_battery(&mut self, data: &[u8]) -> Result<(), CoreError>;
    fn save_state(&mut self) -> Result<Vec<u8>, CoreError>;
    fn load_state(&mut self, data: &[u8]) -> Result<(), CoreError>;
}

pub fn load(
    console: Console,
    rom: Vec<u8>,
    bios: Option<Vec<u8>>,
) -> Result<Box<dyn EmulatorCore>, CoreError> {
    match console {
        Console::Gb | Console::Gbc => Ok(Box::new(gb::Gb::new(console, &rom)?)),
        Console::Gba => Ok(Box::new(gba::Gba::new(rom, bios)?)),
        Console::Nds | Console::ThreeDs => Err(CoreError::Unsupported(console)),
    }
}
