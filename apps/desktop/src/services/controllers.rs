use std::{
    panic::catch_unwind,
    time::{Duration, Instant},
};

use crabmon_emulation::Input;
use gilrs::{Axis, Button, EventType, Gamepad, Gilrs};

use super::{ControllerStatus, model::ControllerDevice};

const REFRESH: Duration = Duration::from_millis(50);
const STICK_DEADZONE: f32 = 0.42;
const DPAD_AXIS_THRESHOLD: f32 = 0.50;
const TRIGGER_THRESHOLD: f32 = 0.45;

pub(super) struct Controllers {
    backend: Option<Gilrs>,
    unavailable: Option<String>,
    preferred: Option<usize>,
    pub watching: bool,
    pub inspect_at: Instant,
}

impl Controllers {
    pub fn new(safe: bool) -> Self {
        Self {
            backend: None,
            unavailable: safe.then(|| "Los mandos están desactivados en modo seguro.".into()),
            preferred: None,
            watching: false,
            inspect_at: Instant::now(),
        }
    }

    pub fn select(&mut self, id: Option<usize>) {
        self.preferred = id;
        self.inspect_at = Instant::now();
    }

    pub fn watch(&mut self, watching: bool) {
        self.watching = watching;
        self.inspect_at = Instant::now();
    }

    /// Pumps OS gamepad events, auto-selecting newly powered-on controllers
    /// (PS5 DualSense, PS4 DualShock 4, Xbox One/Series, Switch Pro) and
    /// returning an optional human-readable connection notice.
    pub fn pump(&mut self) -> Option<String> {
        if self.backend.is_none() && self.unavailable.is_none() {
            match catch_unwind(Gilrs::new) {
                Ok(Ok(backend)) => self.backend = Some(backend),
                Ok(Err(error)) => {
                    self.unavailable =
                        Some(format!("Windows no pudo iniciar los mandos ({error})."))
                }
                Err(_) => self.unavailable = Some("Windows no pudo iniciar los mandos.".into()),
            }
        }
        let mut notice = None;
        if let Some(backend) = &mut self.backend {
            for _ in 0..256 {
                let Some(event) = backend.next_event() else {
                    break;
                };
                match event.event {
                    EventType::Connected => {
                        let id = usize::from(event.id);
                        let pad = backend.gamepad(event.id);
                        let label = friendly_name(&pad);
                        if self.preferred.is_none() || usable(&pad) {
                            self.preferred = Some(id);
                        }
                        notice = Some(format!("Mando conectado: {label}"));
                    }
                    EventType::Disconnected => {
                        let id = usize::from(event.id);
                        if self.preferred == Some(id) {
                            self.preferred = None;
                        }
                        notice = Some("Mando desconectado.".to_owned());
                    }
                    _ => {}
                }
            }
        }
        notice
    }

    fn active(&self) -> Option<(usize, Gamepad<'_>)> {
        let backend = self.backend.as_ref()?;
        let chosen = self.preferred.and_then(|id| {
            backend.gamepads().find(|(device, pad)| {
                usize::from(*device) == id && pad.is_connected() && usable(pad)
            })
        });
        chosen
            .or_else(|| {
                backend
                    .gamepads()
                    .find(|(_, pad)| pad.is_connected() && usable(pad))
            })
            .or_else(|| backend.gamepads().find(|(_, pad)| pad.is_connected()))
            .map(|(id, pad)| (usize::from(id), pad))
    }

    pub fn inspect(&mut self, now: Instant, swap_ab: bool) -> ControllerStatus {
        self.inspect_at = now + REFRESH;
        let _ = self.pump();
        let devices = self
            .backend
            .as_ref()
            .map(|backend| {
                backend
                    .gamepads()
                    .filter(|(_, pad)| pad.is_connected())
                    .take(4)
                    .enumerate()
                    .map(|(slot, (id, pad))| ControllerDevice {
                        id: usize::from(id),
                        name: format!("J{} · {}", slot + 1, friendly_name(&pad)),
                        mapped: usable(&pad),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let active = self.active();
        ControllerStatus {
            devices,
            preferred: self.preferred,
            active: active.as_ref().map(|(id, _)| *id),
            input: active
                .map(|(_, pad)| input(pad, swap_ab).0)
                .unwrap_or_default(),
            unavailable: self.unavailable.clone(),
        }
    }

    /// Reads the active controller (combining with keyboard) and returns
    /// `(combined_input, hold_turbo, optional_hotplug_notice)`.
    pub fn apply(&mut self, keyboard: Input, swap_ab: bool) -> (Input, bool, Option<String>) {
        let notice = self.pump();
        let Some((_, active)) = self.active() else {
            return (keyboard, false, notice);
        };
        let (pad, turbo) = input(active, swap_ab);
        (
            Input {
                up: keyboard.up || pad.up,
                down: keyboard.down || pad.down,
                left: keyboard.left || pad.left,
                right: keyboard.right || pad.right,
                a: keyboard.a || pad.a,
                b: keyboard.b || pad.b,
                l: keyboard.l || pad.l,
                r: keyboard.r || pad.r,
                start: keyboard.start || pad.start,
                select: keyboard.select || pad.select,
            },
            turbo,
            notice,
        )
    }
}

fn friendly_name(pad: &Gamepad<'_>) -> String {
    let raw = pad.name();
    let lower = raw.to_ascii_lowercase();
    let vendor = pad.vendor_id();
    let product = pad.product_id();
    if vendor == Some(0x054C)
        || lower.contains("dualsense")
        || lower.contains("wireless controller")
    {
        if matches!(product, Some(0x0CE6 | 0x0DF2)) || lower.contains("dualsense") {
            return "PlayStation 5 DualSense".to_owned();
        }
        return "PlayStation 4 DualShock 4".to_owned();
    }
    if vendor == Some(0x045E) || lower.contains("xbox") || lower.contains("xinput") {
        return "Xbox One / Series".to_owned();
    }
    if vendor == Some(0x057E) || lower.contains("pro controller") || lower.contains("nintendo") {
        return "Nintendo Switch Pro".to_owned();
    }
    raw.to_owned()
}

fn usable(pad: &Gamepad<'_>) -> bool {
    pad.button_code(Button::South).is_some() && pad.button_code(Button::East).is_some()
}

fn input(pad: Gamepad<'_>, swap_ab: bool) -> (Input, bool) {
    let stick_x = pad.value(Axis::LeftStickX);
    let stick_y = pad.value(Axis::LeftStickY);
    let dpad_x = pad.value(Axis::DPadX);
    let dpad_y = pad.value(Axis::DPadY);
    let pressed = |button| pad.is_pressed(button);
    let (a, b) = if swap_ab {
        (Button::East, Button::South)
    } else {
        (Button::South, Button::East)
    };
    let turbo = pressed(Button::RightTrigger2) || pad.value(Axis::RightZ) > TRIGGER_THRESHOLD;
    let state = Input {
        up: pressed(Button::DPadUp) || dpad_y > DPAD_AXIS_THRESHOLD || stick_y > STICK_DEADZONE,
        down: pressed(Button::DPadDown)
            || dpad_y < -DPAD_AXIS_THRESHOLD
            || stick_y < -STICK_DEADZONE,
        left: pressed(Button::DPadLeft)
            || dpad_x < -DPAD_AXIS_THRESHOLD
            || stick_x < -STICK_DEADZONE,
        right: pressed(Button::DPadRight)
            || dpad_x > DPAD_AXIS_THRESHOLD
            || stick_x > STICK_DEADZONE,
        a: pressed(a),
        b: pressed(b),
        l: pressed(Button::LeftTrigger),
        r: pressed(Button::RightTrigger),
        start: pressed(Button::Start),
        select: pressed(Button::Select),
    };
    (state, turbo)
}
