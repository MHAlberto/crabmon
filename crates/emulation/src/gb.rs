use gbc::{
    cycles::MachineCycles, game_boy::GameBoy, header::CartType, joypad::JoypadButtonState,
    model::Model,
};

use crate::{Capabilities, Console, CoreError, EmulatorCore, Input, VideoFrame};

const SAMPLE_RATE: u32 = 48_000;
const FRAME_CYCLES: MachineCycles = MachineCycles::PER_FRAME;
const MAX_STATE_SIZE: usize = 2 * 1024 * 1024;

pub(super) struct Gb {
    console: Console,
    engine: GameBoy,
    video: [VideoFrame; 1],
    audio: [f32; 2_048],
    capabilities: Capabilities,
    cycle_carry: MachineCycles,
}

impl Gb {
    pub(super) fn new(console: Console, rom: &[u8]) -> Result<Self, CoreError> {
        if !(0x150..=8 * 1024 * 1024).contains(&rom.len()) {
            return Err(CoreError::InvalidRom(
                "Game Boy length is out of range".into(),
            ));
        }
        let model = match console {
            Console::Gb => Model::Dmg,
            Console::Gbc => Model::Cgb,
            _ => return Err(CoreError::Unsupported(console)),
        };
        let mut engine = GameBoy::try_new(rom, model)
            .map_err(|error| CoreError::InvalidRom(error.to_string()))?;
        let memory = engine.core_mut().mmu_mut();
        memory.audio_mut().set_output_sample_rate(SAMPLE_RATE);
        let kind = memory.header().cart_type();
        let battery = matches!(
            kind,
            CartType::MBC1RamBattery
                | CartType::MBC2Battery
                | CartType::MBC3TimerRamBattery
                | CartType::MBC3RamBattery
                | CartType::MBC5RamBattery
                | CartType::MBC5RumbleRamBattery
                | CartType::HuC1RamBattery
        ) && memory.header().ram_banks() > 0;
        Ok(Self {
            console,
            engine,
            video: [VideoFrame::new(160, 144)],
            audio: [0.0; 2_048],
            capabilities: Capabilities {
                battery,
                states: true,
                rtc: kind.has_rtc(),
            },
            cycle_carry: MachineCycles::ZERO,
        })
    }

    fn update_frame(&mut self) {
        let pixels = self.engine.core().mmu().display();
        for (destination, pixel) in self.video[0].rgba.chunks_exact_mut(4).zip(pixels) {
            destination[..3].copy_from_slice(&pixel.to_rgb().0);
            destination[3] = 255;
        }
    }
}

impl EmulatorCore for Gb {
    fn run_frame(&mut self) {
        // Small chunks bound the effect of CGB speed switches within a frame.
        // Carry instruction overshoot forward in units of single-speed time.
        let mut remaining = FRAME_CYCLES.saturating_sub(self.cycle_carry);
        while remaining > MachineCycles::ZERO {
            let scale = if self.engine.core().mmu().is_double_speed() {
                2
            } else {
                1
            };
            let request = remaining.min(MachineCycles::from_m(64));
            let ran = self.engine.run(request * scale);
            let elapsed = MachineCycles::from_m(ran.m_cycles() / scale);
            self.cycle_carry = elapsed.saturating_sub(remaining);
            remaining = remaining.saturating_sub(elapsed);
        }
        self.update_frame();
    }

    fn frames(&self) -> &[VideoFrame] {
        &self.video
    }

    fn drain_audio(&mut self, output: &mut Vec<[f32; 2]>) {
        for _ in 0..16 {
            let frames = self
                .engine
                .core_mut()
                .mmu_mut()
                .audio_mut()
                .read_samples_f32(&mut self.audio);
            if frames == 0 {
                break;
            }
            output.extend(
                self.audio[..frames * 2]
                    .chunks_exact(2)
                    .map(|lr| [lr[0], lr[1]]),
            );
        }
    }

    fn sample_rate(&self) -> u32 {
        SAMPLE_RATE
    }

    fn set_input(&mut self, input: Input) {
        self.engine.hold_buttons(JoypadButtonState {
            up: input.up,
            down: input.down,
            left: input.left,
            right: input.right,
            a: input.a,
            b: input.b,
            start: input.start,
            select: input.select,
        });
    }

    fn capabilities(&self) -> Capabilities {
        self.capabilities
    }

    fn console(&self) -> Console {
        self.console
    }

    fn id(&self) -> &'static str {
        "gbc"
    }

    fn version(&self) -> &'static str {
        "0.1.1"
    }

    fn fps(&self) -> f64 {
        MachineCycles::CPU_FREQ as f64 / FRAME_CYCLES.t_cycles() as f64
    }

    fn battery_save(&mut self) -> Result<Option<Vec<u8>>, CoreError> {
        Ok(self.capabilities.battery.then(|| self.engine.dump_sram()))
    }

    fn restore_battery(&mut self, data: &[u8]) -> Result<(), CoreError> {
        if !self.capabilities.battery {
            return Err(CoreError::Save(
                "cartridge has no battery-backed RAM".into(),
            ));
        }
        self.engine.restore_sram(data).map_err(CoreError::Save)
    }

    fn save_state(&mut self) -> Result<Vec<u8>, CoreError> {
        self.engine.save_state().map_err(CoreError::State)
    }

    fn load_state(&mut self, data: &[u8]) -> Result<(), CoreError> {
        // The pinned upstream format puts the LZ4 allocation size at offset
        // six. Check it before invoking the decoder.
        let Some(encoded_length) = data.get(6..10).and_then(|bytes| bytes.try_into().ok()) else {
            return Err(CoreError::State("GB/GBC state header is incomplete".into()));
        };
        if data.len() > MAX_STATE_SIZE
            || u32::from_le_bytes(encoded_length) as usize > MAX_STATE_SIZE
        {
            return Err(CoreError::State("GB/GBC state is too large".into()));
        }
        self.engine.load_state(data).map_err(CoreError::State)?;
        self.cycle_carry = MachineCycles::ZERO;
        for _ in 0..16 {
            let frames = self
                .engine
                .core_mut()
                .mmu_mut()
                .audio_mut()
                .read_samples_f32(&mut self.audio);
            if frames == 0 {
                break;
            }
        }
        self.update_frame();
        Ok(())
    }
}
