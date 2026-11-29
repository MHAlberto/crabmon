use crabmon_emulation::{Console, CoreError, Input, WORKER_STACK_BYTES, load};

mod common;

#[test]
fn all_three_cores_execute_original_programs_and_restore_saves() {
    run_on_core_stack(check_three_cores);
}

fn check_three_cores() {
    for (console, dimensions) in [
        (Console::Gb, (160, 144)),
        (Console::Gbc, (160, 144)),
        (Console::Gba, (240, 160)),
    ] {
        let rom = common::make(console);
        let mut emulator = load(console, rom.clone(), None).unwrap();
        assert_eq!(emulator.console(), console);
        assert_eq!(emulator.capabilities().rtc, console == Console::Gbc);
        assert_eq!(emulator.sample_rate(), 48_000);
        assert!((59.72..59.74).contains(&emulator.fps()));

        let mut samples = Vec::new();
        for _ in 0..8 {
            emulator.run_frame();
            emulator.drain_audio(&mut samples);
        }
        let frame = &emulator.frames()[0];
        assert_eq!((frame.width, frame.height), dimensions);
        assert_eq!(frame.rgba.len(), frame.width * frame.height * 4);
        assert!(frame.rgba.chunks_exact(4).all(|p| p[3] == 255));
        assert!(
            frame
                .rgba
                .chunks_exact(4)
                .any(|pixel| pixel != &frame.rgba[..4])
        );
        assert!(
            samples.len() >= 3_000,
            "{console} yielded {} samples",
            samples.len()
        );
        assert!(samples.iter().flatten().all(|sample| sample.is_finite()));
        assert!(
            samples.iter().flatten().any(|sample| sample.abs() > 0.01),
            "{console} fixture was silent"
        );

        let mut battery = emulator.battery_save().unwrap().expect("fixture uses RAM");
        assert_eq!(battery[0], 0x42, "{console} did not execute the RAM write");
        battery[1] = 0x37;
        let mut fresh = load(console, rom, None).unwrap();
        assert!(fresh.restore_battery(&battery[..2]).is_err());
        fresh.restore_battery(&battery).unwrap();
        assert_eq!(fresh.battery_save().unwrap().unwrap(), battery);

        let state = emulator.save_state().unwrap();
        assert!(!state.is_empty());
        emulator.set_input(Input {
            a: true,
            ..Input::default()
        });
        emulator.run_frame();
        assert!(emulator.load_state(&state[..state.len() / 2]).is_err());
        if console != Console::Gba {
            let mut excessive = state.clone();
            excessive[6..10].copy_from_slice(&u32::MAX.to_le_bytes());
            assert!(emulator.load_state(&excessive).is_err());
        }
        emulator.load_state(&state).unwrap();
        assert_eq!(emulator.battery_save().unwrap().unwrap()[0], 0x42);
    }
}

#[test]
fn gba_flash_and_eeprom_sizes_round_trip_without_an_implicit_conversion() {
    run_on_core_stack(|| {
        for (signature, lengths) in [
            (&b"FLASH1M_V"[..], &[131_072][..]),
            (&b"FLASH512_V"[..], &[65_536][..]),
            (&b"EEPROM_V"[..], &[512, 8192][..]),
        ] {
            let mut rom = common::make(Console::Gba);
            rom[0x160..0x170].fill(0);
            rom[0x160..0x160 + signature.len()].copy_from_slice(signature);
            let mut emulator = load(Console::Gba, rom, None).unwrap();
            for &len in lengths {
                let data = vec![0x53; len];
                emulator.restore_battery(&data).unwrap();
                assert_eq!(emulator.battery_save().unwrap().unwrap(), data);
            }
            assert!(emulator.restore_battery(&[0; 513]).is_err());
        }
    });
}

fn run_on_core_stack(test: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(WORKER_STACK_BYTES)
        .spawn(test)
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn invalid_inputs_are_rejected() {
    for console in [Console::Gb, Console::Gbc, Console::Gba] {
        assert!(matches!(
            load(console, Vec::new(), None),
            Err(CoreError::InvalidRom(_))
        ));
    }
    assert!(matches!(
        load(Console::Nds, Vec::new(), None),
        Err(CoreError::Unsupported(Console::Nds))
    ));
    assert!(matches!(
        load(Console::Gba, common::make(Console::Gba), Some(vec![0])),
        Err(CoreError::InvalidBios(_))
    ));
}

#[test]
fn fixture_headers_match_the_format_the_library_imports() {
    for (name, console) in common::FILES {
        let rom = common::make(console);
        assert_eq!(
            crabmon_emulation::header::detect(&rom).unwrap(),
            console,
            "{name}"
        );
    }
}
