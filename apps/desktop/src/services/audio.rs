use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use cpal::{
    Device, FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use rtrb::{Consumer, Producer, RingBuffer};

type Stereo = [f32; 2];

pub(super) struct Audio {
    _stream: Stream,
    tx: Producer<Stereo>,
    sample_rate: f64,
    max_pending: usize,
    phase: f64,
    previous: Stereo,
    paused: Arc<AtomicBool>,
    failed: Arc<AtomicBool>,
}

impl Audio {
    pub fn open() -> Result<Self, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("No se encontró una salida de audio.")?;
        let output = device.default_output_config().map_err(|e| e.to_string())?;
        let config: StreamConfig = output.clone().into();
        let max_pending = (config.sample_rate as usize / 12).max(64);
        let (tx, rx) = RingBuffer::new(max_pending);
        let paused = Arc::new(AtomicBool::new(true));
        let failed = Arc::new(AtomicBool::new(false));
        let stream = match output.sample_format() {
            SampleFormat::F32 => stream::<f32>(&device, config, rx, &paused, &failed),
            SampleFormat::F64 => stream::<f64>(&device, config, rx, &paused, &failed),
            SampleFormat::I16 => stream::<i16>(&device, config, rx, &paused, &failed),
            SampleFormat::I24 => stream::<cpal::I24>(&device, config, rx, &paused, &failed),
            SampleFormat::I32 => stream::<i32>(&device, config, rx, &paused, &failed),
            SampleFormat::U16 => stream::<u16>(&device, config, rx, &paused, &failed),
            other => return Err(format!("Formato de audio sin soporte: {other}.")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self {
            _stream: stream,
            tx,
            sample_rate: f64::from(output.sample_rate()),
            max_pending,
            phase: 0.0,
            previous: [0.0; 2],
            paused,
            failed,
        })
    }

    pub fn silence(&mut self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
        if paused {
            self.phase = 0.0;
            self.previous = [0.0; 2];
        }
    }

    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }

    pub fn push(&mut self, samples: &[Stereo], from_rate: u32, speed: u8, volume: f32) {
        if from_rate == 0 || speed == 0 || volume == 0.0 {
            return;
        }
        let pending = self.max_pending - self.tx.slots();
        // Follow the hardware clock gradually so small clock drift does not accumulate.
        let fill = pending as f64 / self.max_pending as f64;
        let scale = 1.0 + (fill - 0.3) * 0.01;
        let ratio = f64::from(from_rate) / self.sample_rate * f64::from(speed) * scale;
        for &sample in samples {
            while self.phase < 1.0 {
                let t = self.phase as f32;
                let stereo = std::array::from_fn(|i| {
                    (self.previous[i] * (1.0 - t) + sample[i] * t) * volume
                });
                let _ = self.tx.push(stereo);
                self.phase += ratio;
            }
            self.phase -= 1.0;
            self.previous = sample;
        }
    }
}

fn stream<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: StreamConfig,
    mut rx: Consumer<Stereo>,
    paused: &Arc<AtomicBool>,
    failed: &Arc<AtomicBool>,
) -> Result<Stream, cpal::Error> {
    let channels = usize::from(config.channels);
    let paused = Arc::clone(paused);
    let failed = Arc::clone(failed);
    device.build_output_stream(
        config,
        move |out: &mut [T], _| {
            let silent = paused.load(Ordering::Relaxed);
            for frame in out.chunks_mut(channels) {
                let [left, right] = rx.pop().unwrap_or_default();
                for (i, value) in frame.iter_mut().enumerate() {
                    *value = T::from_sample(if silent {
                        0.0
                    } else {
                        match (channels, i) {
                            (1, _) => (left + right) * 0.5,
                            (_, 0) => left,
                            (_, 1) => right,
                            _ => 0.0,
                        }
                    });
                }
            }
        },
        move |_| {
            failed.store(true, Ordering::Relaxed);
        },
        None,
    )
}
