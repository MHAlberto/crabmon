use termboy_core::{Buttons, Core, Rgb};
use termboy_gba::{CLOCK_HZ, CYCLES_PER_FRAME, GbaCore};

use crate::{Capabilities, Console, CoreError, EmulatorCore, Input, VideoFrame};

const SAMPLE_RATE: u32 = 48_000;
const MAX_STATE_SIZE: usize = 2 * 1024 * 1024;
const EEPROM_SIZES: [usize; 2] = [512, 8192];

pub(super) struct Gba {
    engine: GbaCore,
    video: [VideoFrame; 1],
    audio: Vec<(f32, f32)>,
    input: Buttons,
    battery: bool,
}

impl Gba {
    pub(super) fn new(rom: Vec<u8>, bios: Option<Vec<u8>>) -> Result<Self, CoreError> {
        if bios.is_some() {
            return Err(CoreError::InvalidBios("this core uses an HLE BIOS".into()));
        }
        if !(0xC0..=32 * 1024 * 1024).contains(&rom.len()) {
            return Err(CoreError::InvalidRom("GBA length is out of range".into()));
        }
        let mut engine = GbaCore::new(rom).map_err(CoreError::InvalidRom)?;
        engine.set_audio_rate(SAMPLE_RATE);
        let battery = engine.save_ram().is_some();
        Ok(Self {
            engine,
            video: [VideoFrame::new(240, 160)],
            audio: Vec::with_capacity(1024),
            input: Buttons::default(),
            battery,
        })
    }
}

impl EmulatorCore for Gba {
    fn run_frame(&mut self) {
        let frame = self.engine.run_frame(self.input);
        for (destination, &Rgb(red, green, blue)) in
            self.video[0].rgba.chunks_exact_mut(4).zip(&frame.pixels)
        {
            destination.copy_from_slice(&[red, green, blue, 255]);
        }
        self.audio.clear();
        self.engine.drain_audio(&mut self.audio);
    }

    fn frames(&self) -> &[VideoFrame] {
        &self.video
    }

    fn drain_audio(&mut self, output: &mut Vec<[f32; 2]>) {
        output.extend(self.audio.drain(..).map(|(left, right)| [left, right]));
    }

    fn sample_rate(&self) -> u32 {
        SAMPLE_RATE
    }

    fn set_input(&mut self, input: Input) {
        self.input = Buttons::default();
        for (pressed, button) in [
            (input.up, Buttons::UP),
            (input.down, Buttons::DOWN),
            (input.left, Buttons::LEFT),
            (input.right, Buttons::RIGHT),
            (input.a, Buttons::A),
            (input.b, Buttons::B),
            (input.l, Buttons::L),
            (input.r, Buttons::R),
            (input.start, Buttons::START),
            (input.select, Buttons::SELECT),
        ] {
            if pressed {
                self.input = self.input.with(button);
            }
        }
    }

    fn capabilities(&self) -> Capabilities {
        Capabilities {
            battery: self.battery,
            states: true,
            rtc: false,
        }
    }

    fn console(&self) -> Console {
        Console::Gba
    }

    fn id(&self) -> &'static str {
        "termboy-gba"
    }

    fn version(&self) -> &'static str {
        "0.5.0"
    }

    fn fps(&self) -> f64 {
        CLOCK_HZ as f64 / CYCLES_PER_FRAME as f64
    }

    fn battery_save(&mut self) -> Result<Option<Vec<u8>>, CoreError> {
        Ok(self.engine.save_ram())
    }

    fn restore_battery(&mut self, data: &[u8]) -> Result<(), CoreError> {
        let current = self
            .engine
            .save_ram()
            .ok_or_else(|| CoreError::Save("cartridge has no recognized GBA save chip".into()))?;
        if data.len() != current.len()
            && !(EEPROM_SIZES.contains(&current.len()) && EEPROM_SIZES.contains(&data.len()))
        {
            return Err(CoreError::Save(format!(
                "cartridge expects a {}-byte save, but the file has {} bytes",
                current.len(),
                data.len()
            )));
        }
        self.engine.load_ram(data);
        Ok(())
    }

    fn save_state(&mut self) -> Result<Vec<u8>, CoreError> {
        Ok(self.engine.save_state())
    }

    fn load_state(&mut self, data: &[u8]) -> Result<(), CoreError> {
        if data.len() > MAX_STATE_SIZE {
            return Err(CoreError::State("GBA state is too large".into()));
        }
        // The upstream parser mutates the machine in place. Restore the
        // previous state if a malformed section fails after decoding begins.
        let previous = self.engine.save_state();
        if let Err(error) = self.engine.load_state(data) {
            self.engine.load_state(&previous).map_err(|restore| {
                CoreError::State(format!(
                    "{error:?}. Rolling back the state failed ({restore:?})."
                ))
            })?;
            return Err(CoreError::State(format!("{error:?}")));
        }
        self.audio.clear();
        Ok(())
    }
}
