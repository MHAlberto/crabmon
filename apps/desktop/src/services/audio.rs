use std::{
    cmp::Ordering as SampleOrder,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
};

use cpal::{
    Device, FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use rtrb::{Consumer, Producer, RingBuffer};

type Stereo = [f32; 2];

struct QueuedSample {
    epoch: u64,
    stereo: Stereo,
}

struct Transport {
    // Odd epochs are silent. Each transition invalidates samples from earlier epochs.
    epoch: AtomicU64,
    volume: AtomicU32,
    failed: AtomicBool,
}

pub(super) struct Audio {
    _stream: Stream,
    tx: Producer<QueuedSample>,
    sample_rate: f64,
    max_pending: usize,
    phase: f64,
    previous: Stereo,
    transport: Arc<Transport>,
}

impl Audio {
    pub fn open() -> Result<Self, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("No se encontró una salida de audio.")?;
        let output = device.default_output_config().map_err(|e| e.to_string())?;
        let config: StreamConfig = output.into();
        let max_pending = (config.sample_rate as usize / 12).max(64);
        let (tx, rx) = RingBuffer::new(max_pending);
        let transport = Arc::new(Transport {
            epoch: AtomicU64::new(1),
            volume: AtomicU32::new(0),
            failed: AtomicBool::new(false),
        });
        let stream = match output.sample_format() {
            SampleFormat::F32 => stream::<f32>(&device, config, rx, &transport),
            SampleFormat::F64 => stream::<f64>(&device, config, rx, &transport),
            SampleFormat::I16 => stream::<i16>(&device, config, rx, &transport),
            SampleFormat::I24 => stream::<cpal::I24>(&device, config, rx, &transport),
            SampleFormat::I32 => stream::<i32>(&device, config, rx, &transport),
            SampleFormat::U16 => stream::<u16>(&device, config, rx, &transport),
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
            transport,
        })
    }

    pub fn configure(&mut self, silent: bool, volume: f32) {
        self.transport
            .volume
            .store(volume.to_bits(), Ordering::Relaxed);
        let was_silent = self.transport.epoch.load(Ordering::Relaxed) % 2 == 1;
        if silent != was_silent {
            self.advance_epoch(1);
        }
    }

    pub fn flush(&mut self) {
        self.advance_epoch(2);
    }

    fn advance_epoch(&mut self, increment: u64) {
        self.phase = 0.0;
        self.previous = [0.0; 2];
        self.transport.epoch.fetch_add(increment, Ordering::Release);
    }

    pub fn failed(&self) -> bool {
        self.transport.failed.load(Ordering::Relaxed)
    }

    pub fn push(&mut self, samples: &[Stereo], from_rate: u32, speed: u8) {
        let epoch = self.transport.epoch.load(Ordering::Relaxed);
        if from_rate == 0 || speed == 0 || epoch % 2 == 1 {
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
                let stereo = std::array::from_fn(|i| self.previous[i] * (1.0 - t) + sample[i] * t);
                let _ = self.tx.push(QueuedSample { epoch, stereo });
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
    mut rx: Consumer<QueuedSample>,
    transport: &Arc<Transport>,
) -> Result<Stream, cpal::Error> {
    let channels = usize::from(config.channels);
    let output = Arc::clone(transport);
    let errors = Arc::clone(transport);
    device.build_output_stream(
        config,
        move |out: &mut [T], _| {
            let epoch = output.epoch.load(Ordering::Acquire);
            let volume = f32::from_bits(output.volume.load(Ordering::Relaxed));
            for frame in out.chunks_mut(channels) {
                let [left, right] = sample_for(&mut rx, epoch);
                for (i, value) in frame.iter_mut().enumerate() {
                    *value = T::from_sample(
                        volume
                            * match (channels, i) {
                                (1, _) => (left + right) * 0.5,
                                (_, 0) => left,
                                (_, 1) => right,
                                _ => 0.0,
                            },
                    );
                }
            }
        },
        move |_| {
            errors.failed.store(true, Ordering::Relaxed);
        },
        None,
    )
}

fn sample_for(rx: &mut Consumer<QueuedSample>, epoch: u64) -> Stereo {
    while let Ok(next) = rx.peek() {
        match next.epoch.cmp(&epoch) {
            SampleOrder::Less => {
                let _ = rx.pop();
            }
            SampleOrder::Equal => return rx.pop().map(|sample| sample.stereo).unwrap_or_default(),
            SampleOrder::Greater => break,
        }
    }
    [0.0; 2]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_samples_are_discarded_and_new_samples_wait_for_their_epoch() {
        let (mut tx, mut rx) = RingBuffer::new(4);
        assert!(
            tx.push(QueuedSample {
                epoch: 2,
                stereo: [0.9, 0.8]
            })
            .is_ok()
        );
        assert!(
            tx.push(QueuedSample {
                epoch: 4,
                stereo: [0.2, 0.3]
            })
            .is_ok()
        );
        assert_eq!(sample_for(&mut rx, 3), [0.0; 2]);
        assert_eq!(sample_for(&mut rx, 4), [0.2, 0.3]);
        assert_eq!(sample_for(&mut rx, 4), [0.0; 2]);
    }
}
