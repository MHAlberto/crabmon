use std::{
    panic::catch_unwind,
    time::{Duration, Instant},
};

use crabmon_emulation::Input;
use gilrs::{Axis, Button, Gamepad, Gilrs};

use super::{ControllerStatus, model::ControllerDevice};

const REFRESH: Duration = Duration::from_millis(50);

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

    fn pump(&mut self) {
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
        if let Some(backend) = &mut self.backend {
            for _ in 0..256 {
                if backend.next_event().is_none() {
                    break;
                }
            }
        }
    }

    fn active(&self) -> Option<(usize, Gamepad<'_>)> {
        let backend = self.backend.as_ref()?;
        let chosen = self.preferred.and_then(|id| {
            backend
                .gamepads()
                .find(|(device, pad)| usize::from(*device) == id && usable(pad))
        });
        chosen
            .or_else(|| backend.gamepads().find(|(_, pad)| usable(pad)))
            .map(|(id, pad)| (usize::from(id), pad))
    }

    pub fn inspect(&mut self, now: Instant, swap_ab: bool) -> ControllerStatus {
        self.inspect_at = now + REFRESH;
        self.pump();
        let devices = self
            .backend
            .as_ref()
            .map(|backend| {
                backend
                    .gamepads()
                    .map(|(id, pad)| ControllerDevice {
                        id: usize::from(id),
                        name: pad.name().to_owned(),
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
                .map(|(_, pad)| input(pad, swap_ab))
                .unwrap_or_default(),
            unavailable: self.unavailable.clone(),
        }
    }

    pub fn apply(&mut self, keyboard: Input, swap_ab: bool) -> Input {
        self.pump();
        let Some((_, active)) = self.active() else {
            return keyboard;
        };
        let pad = input(active, swap_ab);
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
        }
    }
}

fn usable(pad: &Gamepad<'_>) -> bool {
    pad.button_code(Button::South).is_some() && pad.button_code(Button::East).is_some()
}

fn input(pad: Gamepad<'_>, swap_ab: bool) -> Input {
    let horizontal = pad.value(Axis::LeftStickX);
    let vertical = pad.value(Axis::LeftStickY);
    let pressed = |button| pad.is_pressed(button);
    let (a, b) = if swap_ab {
        (Button::East, Button::South)
    } else {
        (Button::South, Button::East)
    };
    Input {
        up: pressed(Button::DPadUp) || vertical > 0.55,
        down: pressed(Button::DPadDown) || vertical < -0.55,
        left: pressed(Button::DPadLeft) || horizontal < -0.55,
        right: pressed(Button::DPadRight) || horizontal > 0.55,
        a: pressed(a),
        b: pressed(b),
        l: pressed(Button::LeftTrigger),
        r: pressed(Button::RightTrigger),
        start: pressed(Button::Start),
        select: pressed(Button::Select),
    }
}
