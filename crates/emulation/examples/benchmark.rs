#[path = "../tests/common/mod.rs"]
mod common;

use std::{hint::black_box, io, thread, time::Instant};

use crabmon_emulation::{WORKER_STACK_BYTES, load};

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let frames = std::env::args()
        .nth(1)
        .map(|arg| arg.parse::<u32>())
        .transpose()?
        .unwrap_or(600);
    if frames == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "one or more frames are required",
        )
        .into());
    }
    thread::Builder::new()
        .stack_size(WORKER_STACK_BYTES)
        .spawn(move || measure(frames))?
        .join()
        .map_err(|_| io::Error::other("benchmark worker panicked"))?
}

fn measure(frames: u32) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut audio = Vec::with_capacity(1024);
    for (_, console) in common::FILES {
        let rom = common::make(console);
        let mut loads = [0.0f64; 21];
        // ROM generation and cloning are outside the timed region.
        for sample in &mut loads {
            let copy = rom.clone();
            let start = Instant::now();
            let core = black_box(load(console, copy, None)?);
            *sample = start.elapsed().as_secs_f64() * 1_000.0;
            drop(core);
        }
        loads.sort_by(f64::total_cmp);
        let mut core = load(console, rom, None)?;
        for _ in 0..30 {
            core.run_frame();
            core.drain_audio(&mut audio);
            audio.clear();
        }
        let start = Instant::now();
        for _ in 0..frames {
            core.run_frame();
            core.drain_audio(&mut audio);
            black_box(core.frames());
            black_box(&audio);
            audio.clear();
        }
        let elapsed = start.elapsed().as_secs_f64();
        let fps = f64::from(frames) / elapsed;
        println!(
            "{console:<20}  median load {:>6.3} ms  {:>6.2} frames/s  {:>5.2}× real time  ({frames} frames)",
            loads[loads.len() / 2],
            fps,
            fps / core.fps(),
        );
    }
    Ok(())
}
