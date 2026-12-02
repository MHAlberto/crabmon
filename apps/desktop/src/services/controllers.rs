use std::{
    panic::catch_unwind,
    time::{Duration, Instant},
};

use crabmon_emulation::Input;
use gilrs::{Axis, Button, EventType, Gamepad, Gilrs, PowerInfo};

use super::{
    ControllerStatus,
    model::{ControllerDevice, ControllerFamily},
};

const REFRESH: Duration = Duration::from_millis(50);
const IDLE_REFRESH: Duration = Duration::from_millis(300);
const MAX_CONTROLLERS: usize = 4;
const STICK_DEADZONE: f32 = 0.42;
const DPAD_AXIS_THRESHOLD: f32 = 0.50;
const TRIGGER_THRESHOLD: f32 = 0.45;
const WGI_KIND_BUTTON: u32 = 0;
const WGI_KIND_AXIS: u32 = 1;
const WGI_KIND_SWITCH: u32 = 2;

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
            for _ in 0..4096 {
                let Some(event) = backend.next_event() else {
                    break;
                };
                match event.event {
                    EventType::Connected => {
                        let id = usize::from(event.id);
                        let preferred_connected = self.preferred.is_some_and(|pref| {
                            backend.gamepads().any(|(device, pad)| {
                                usize::from(device) == pref && pad.is_connected()
                            })
                        });
                        if !preferred_connected {
                            self.preferred = Some(id);
                        }
                        let pad = backend.gamepad(event.id);
                        self.inspect_at = Instant::now();
                        notice = Some(connection_notice(&pad));
                    }
                    EventType::Disconnected => {
                        let id = usize::from(event.id);
                        let pad = backend.gamepad(event.id);
                        let label = friendly_name(&pad);
                        if self.preferred == Some(id) {
                            self.preferred = None;
                        }
                        self.inspect_at = Instant::now();
                        notice = Some(if label.is_empty() {
                            "Mando desconectado.".to_owned()
                        } else {
                            format!("Mando desconectado: {label}.")
                        });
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
            .or_else(|| {
                self.preferred.and_then(|id| {
                    backend
                        .gamepads()
                        .find(|(device, pad)| usize::from(*device) == id && pad.is_connected())
                })
            })
            .or_else(|| backend.gamepads().find(|(_, pad)| pad.is_connected()))
            .map(|(id, pad)| (usize::from(id), pad))
    }

    pub fn inspect(&mut self, now: Instant, swap_ab: bool) -> (ControllerStatus, Option<String>) {
        self.inspect_at = now + if self.watching { REFRESH } else { IDLE_REFRESH };
        let notice = self.pump();
        let devices = self
            .backend
            .as_ref()
            .map(|backend| {
                backend
                    .gamepads()
                    .filter(|(_, pad)| pad.is_connected())
                    .take(MAX_CONTROLLERS)
                    .enumerate()
                    .map(|(slot, (id, pad))| ControllerDevice {
                        id: usize::from(id),
                        name: format!("J{} · {}", slot + 1, friendly_name(&pad)),
                        family: pad_family(&pad),
                        mapped: usable(&pad),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let active = self.active();
        let (pad_input, turbo) = active
            .map(|(_, pad)| input(pad, swap_ab))
            .unwrap_or_default();
        (
            ControllerStatus {
                devices,
                preferred: self.preferred,
                active: active.as_ref().map(|(id, _)| *id),
                input: pad_input,
                turbo,
                unavailable: self.unavailable.clone(),
            },
            notice,
        )
    }

    /// Reads the active controller (combining with keyboard) and returns
    /// `(combined_input, hold_turbo, optional_hotplug_notice)`.
    pub fn apply(&mut self, keyboard: Input, swap_ab: bool) -> (Input, bool, Option<String>) {
        let notice = self.pump();
        let Some((_, active)) = self.active() else {
            return (clean_socd(keyboard), false, notice);
        };
        let (pad, turbo) = input(active, swap_ab);
        (merge_input(keyboard, pad), turbo, notice)
    }
}

fn detect_family(name: &str, vendor: Option<u16>) -> ControllerFamily {
    match vendor {
        Some(0x054C) => return ControllerFamily::PlayStation,
        Some(0x045E) => return ControllerFamily::Xbox,
        Some(0x057E) => return ControllerFamily::Nintendo,
        _ => {}
    }
    let lower = name.to_ascii_lowercase();
    if lower.contains("xbox") || lower.contains("xinput") {
        return ControllerFamily::Xbox;
    }
    if lower.contains("pro controller") || lower.contains("nintendo") {
        return ControllerFamily::Nintendo;
    }
    if lower.contains("dualsense")
        || lower.contains("dualshock")
        || lower.contains("wireless controller")
        || lower.contains("ps4")
        || lower.contains("ps5")
    {
        return ControllerFamily::PlayStation;
    }
    ControllerFamily::Generic
}

fn friendly_name_from(name: &str, vendor: Option<u16>, product: Option<u16>) -> String {
    match detect_family(name, vendor) {
        ControllerFamily::PlayStation => {
            let lower = name.to_ascii_lowercase();
            if matches!(product, Some(0x0CE6 | 0x0DF2))
                || lower.contains("dualsense")
                || lower.contains("ps5")
            {
                "PlayStation 5 DualSense".to_owned()
            } else {
                "PlayStation 4 DualShock 4".to_owned()
            }
        }
        ControllerFamily::Xbox => "Xbox One / Series".to_owned(),
        ControllerFamily::Nintendo => "Nintendo Switch Pro".to_owned(),
        ControllerFamily::Generic => {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                "Mando genérico".to_owned()
            } else {
                trimmed.to_owned()
            }
        }
    }
}

fn pad_family(pad: &Gamepad<'_>) -> ControllerFamily {
    let primary = detect_family(pad.name(), pad.vendor_id());
    if primary != ControllerFamily::Generic {
        return primary;
    }
    detect_family(pad.os_name(), pad.vendor_id())
}

fn friendly_name(pad: &Gamepad<'_>) -> String {
    let primary_family = detect_family(pad.name(), pad.vendor_id());
    let name = if primary_family != ControllerFamily::Generic {
        pad.name()
    } else if detect_family(pad.os_name(), pad.vendor_id()) != ControllerFamily::Generic
        || pad.name().trim().is_empty()
    {
        pad.os_name()
    } else {
        pad.name()
    };
    friendly_name_from(name, pad.vendor_id(), pad.product_id())
}

fn connection_notice(pad: &Gamepad<'_>) -> String {
    let label = friendly_name(pad);
    match pad.power_info() {
        PowerInfo::Discharging(_) => format!("Mando Bluetooth conectado: {label}"),
        PowerInfo::Wired => format!("Mando USB conectado: {label}"),
        _ => format!("Mando Bluetooth/USB conectado: {label}"),
    }
}

fn standard_mapped(pad: &Gamepad<'_>) -> bool {
    pad.button_code(Button::South).is_some() && pad.button_code(Button::East).is_some()
}

fn has_connected_buttons(pad: &Gamepad<'_>) -> bool {
    const PROBE_BUTTONS: [Button; 13] = [
        Button::South,
        Button::East,
        Button::West,
        Button::North,
        Button::C,
        Button::Z,
        Button::LeftTrigger,
        Button::RightTrigger,
        Button::LeftTrigger2,
        Button::RightTrigger2,
        Button::Start,
        Button::Select,
        Button::Mode,
    ];
    PROBE_BUTTONS
        .iter()
        .any(|&button| pad.button_code(button).is_some())
        || pad.state().buttons().next().is_some()
}

fn usable(pad: &Gamepad<'_>) -> bool {
    if standard_mapped(pad) {
        return true;
    }
    pad_family(pad) != ControllerFamily::Generic && pad.is_connected() && has_connected_buttons(pad)
}

fn analog_button(pad: &Gamepad<'_>, button: Button) -> f32 {
    pad.button_data(button).map_or(0.0, |data| data.value())
}

fn decode_raw_input(
    family: ControllerFamily,
    swap_ab: bool,
    buttons: impl IntoIterator<Item = (u32, bool)>,
    axes: impl IntoIterator<Item = (u32, f32, bool)>,
) -> (Input, bool) {
    let mut south = false;
    let mut east = false;
    let mut l = false;
    let mut r = false;
    let mut start = false;
    let mut select = false;
    let mut turbo = false;

    for (code, pressed) in buttons {
        if !pressed || (code >> 16) != WGI_KIND_BUTTON {
            continue;
        }
        let index = code & 0xFFFF;
        match (family, index) {
            (ControllerFamily::PlayStation, 1) => south = true,
            (ControllerFamily::PlayStation, 2) => east = true,
            (ControllerFamily::PlayStation, 4) => l = true,
            (ControllerFamily::PlayStation, 5) => r = true,
            (ControllerFamily::PlayStation, 7) => turbo = true,
            (ControllerFamily::PlayStation, 8 | 12 | 13) => select = true,
            (ControllerFamily::PlayStation, 9) => start = true,
            (ControllerFamily::PlayStation, _) => {}
            (_, 0) => south = true,
            (_, 1) => east = true,
            (_, 4) => l = true,
            (_, 5) => r = true,
            (_, 6 | 8) => select = true,
            (_, 7 | 9) => start = true,
            _ => {}
        }
    }

    let mut stick_x = 0.0_f32;
    let mut stick_y = 0.0_f32;
    let mut dpad_x = 0.0_f32;
    let mut dpad_y = 0.0_f32;

    for (code, value, unmapped) in axes {
        let kind = code >> 16;
        let index = code & 0xFFFF;
        match (kind, index) {
            (WGI_KIND_AXIS, 0) => stick_x = value,
            (WGI_KIND_AXIS, 1) => stick_y = if unmapped { -value } else { value },
            (WGI_KIND_AXIS, 4) if value > TRIGGER_THRESHOLD => turbo = true,
            (WGI_KIND_SWITCH, 0) => dpad_x = value,
            (WGI_KIND_SWITCH, 1) => dpad_y = if unmapped { -value } else { value },
            _ => {}
        }
    }

    let (a, b) = if swap_ab {
        (east, south)
    } else {
        (south, east)
    };
    let state = clean_socd(Input {
        up: dpad_y > DPAD_AXIS_THRESHOLD || stick_y > STICK_DEADZONE,
        down: dpad_y < -DPAD_AXIS_THRESHOLD || stick_y < -STICK_DEADZONE,
        left: dpad_x < -DPAD_AXIS_THRESHOLD || stick_x < -STICK_DEADZONE,
        right: dpad_x > DPAD_AXIS_THRESHOLD || stick_x > STICK_DEADZONE,
        a,
        b,
        l,
        r,
        start,
        select,
    });
    (state, turbo)
}

fn clean_socd(mut input: Input) -> Input {
    if input.up && input.down {
        input.up = false;
        input.down = false;
    }
    if input.left && input.right {
        input.left = false;
        input.right = false;
    }
    input
}

fn merge_input(base: Input, extra: Input) -> Input {
    clean_socd(Input {
        up: base.up || extra.up,
        down: base.down || extra.down,
        left: base.left || extra.left,
        right: base.right || extra.right,
        a: base.a || extra.a,
        b: base.b || extra.b,
        l: base.l || extra.l,
        r: base.r || extra.r,
        start: base.start || extra.start,
        select: base.select || extra.select,
    })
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
    let mut turbo = pressed(Button::RightTrigger2)
        || analog_button(&pad, Button::RightTrigger2) > TRIGGER_THRESHOLD
        || pad.value(Axis::RightZ) > TRIGGER_THRESHOLD;
    let mut state = Input {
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

    if !standard_mapped(&pad) {
        let fallback_south = pressed(Button::South) || pressed(Button::C);
        let fallback_east = pressed(Button::East) || pressed(Button::Z);
        if swap_ab {
            state.a |= fallback_east;
            state.b |= fallback_south;
        } else {
            state.a |= fallback_south;
            state.b |= fallback_east;
        }
        state.select |= pressed(Button::Mode);

        let (raw_state, raw_turbo) = decode_raw_input(
            pad_family(&pad),
            swap_ab,
            pad.state()
                .buttons()
                .map(|(code, data)| (code.into_u32(), data.is_pressed())),
            pad.state().axes().map(|(code, data)| {
                (
                    code.into_u32(),
                    data.value(),
                    pad.axis_or_btn_name(code).is_none(),
                )
            }),
        );
        state = merge_input(state, raw_state);
        turbo |= raw_turbo;
    }

    (clean_socd(state), turbo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_playstation_dualsense_and_dualshock_families_and_names() {
        assert_eq!(
            detect_family("DualSense Wireless Controller", Some(0x054C)),
            ControllerFamily::PlayStation
        );
        assert_eq!(
            friendly_name_from("Wireless Controller", Some(0x054C), Some(0x0CE6)),
            "PlayStation 5 DualSense"
        );
        assert_eq!(
            friendly_name_from("DualSense Edge", None, Some(0x0DF2)),
            "PlayStation 5 DualSense"
        );
        assert_eq!(
            detect_family("Wireless Controller", Some(0x054C)),
            ControllerFamily::PlayStation
        );
        assert_eq!(
            friendly_name_from("Wireless Controller", Some(0x054C), Some(0x09CC)),
            "PlayStation 4 DualShock 4"
        );
        assert_eq!(
            detect_family("PS4 Gamepad", None),
            ControllerFamily::PlayStation
        );
        assert_eq!(
            friendly_name_from("PS5 Controller", None, None),
            "PlayStation 5 DualSense"
        );
    }

    #[test]
    fn detects_xbox_nintendo_and_generic_families_and_names() {
        assert_eq!(
            detect_family("Xbox Wireless Controller", Some(0x045E)),
            ControllerFamily::Xbox
        );
        assert_eq!(
            friendly_name_from("XInput Controller", None, None),
            "Xbox One / Series"
        );
        assert_eq!(
            detect_family("Pro Controller", Some(0x057E)),
            ControllerFamily::Nintendo
        );
        assert_eq!(
            friendly_name_from("Nintendo Switch Pro Controller", None, None),
            "Nintendo Switch Pro"
        );
        assert_eq!(
            detect_family("8BitDo SN30", Some(0x2DC8)),
            ControllerFamily::Generic
        );
        assert_eq!(
            friendly_name_from("8BitDo SN30", Some(0x2DC8), None),
            "8BitDo SN30"
        );
        assert_eq!(friendly_name_from("   ", None, None), "Mando genérico");
    }

    #[test]
    fn decodes_raw_bluetooth_playstation_buttons_axes_and_turbo() {
        let buttons = [
            ((WGI_KIND_BUTTON << 16) | 1, true), // Cross -> A
            ((WGI_KIND_BUTTON << 16) | 4, true), // L1 -> L
            ((WGI_KIND_BUTTON << 16) | 9, true), // Options -> Start
            ((WGI_KIND_BUTTON << 16) | 7, true), // R2 -> Turbo
        ];
        let axes = [
            ((WGI_KIND_AXIS << 16) | 1, -0.8, true), // Raw Y up
            ((WGI_KIND_SWITCH << 16), 1.0, true),    // DPad right
            ((WGI_KIND_AXIS << 16) | 4, 0.0, true),  // R2 axis idle
        ];
        let (input, turbo) = decode_raw_input(ControllerFamily::PlayStation, false, buttons, axes);
        assert!(input.a);
        assert!(!input.b);
        assert!(input.l);
        assert!(input.start);
        assert!(input.up);
        assert!(input.right);
        assert!(turbo);

        let (swapped, analog_turbo) = decode_raw_input(
            ControllerFamily::PlayStation,
            true,
            [((WGI_KIND_BUTTON << 16) | 1, true)],
            [((WGI_KIND_AXIS << 16) | 4, 0.9, true)],
        );
        assert!(!swapped.a);
        assert!(swapped.b);
        assert!(analog_turbo);
    }

    #[test]
    fn playstation_raw_unmapped_buttons_do_not_fall_through() {
        let buttons = [
            ((WGI_KIND_BUTTON << 16), true),     // Square (index 0)
            ((WGI_KIND_BUTTON << 16) | 6, true), // L2 (index 6)
        ];
        let (input, turbo) = decode_raw_input(ControllerFamily::PlayStation, false, buttons, []);
        assert!(!input.a);
        assert!(!input.b);
        assert!(!input.select);
        assert!(!input.start);
        assert!(!turbo);
    }

    #[test]
    fn socd_cleaning_neutralizes_opposite_directions() {
        let cleaned = clean_socd(Input {
            up: true,
            down: true,
            left: true,
            right: true,
            a: true,
            ..Input::default()
        });
        assert!(!cleaned.up);
        assert!(!cleaned.down);
        assert!(!cleaned.left);
        assert!(!cleaned.right);
        assert!(cleaned.a);

        let merged = merge_input(
            Input {
                up: true,
                left: true,
                ..Input::default()
            },
            Input {
                down: true,
                b: true,
                ..Input::default()
            },
        );
        assert!(!merged.up);
        assert!(!merged.down);
        assert!(merged.left);
        assert!(!merged.right);
        assert!(merged.b);
    }
}
