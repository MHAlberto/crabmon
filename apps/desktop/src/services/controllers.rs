use std::{
    panic::catch_unwind,
    time::{Duration, Instant},
};

#[cfg(windows)]
use std::ffi::CString;

use crabmon_emulation::Input;
use gilrs::{Axis, Button, EventType, Gamepad, Gilrs, PowerInfo};
#[cfg(windows)]
use hidapi::{HidApi, HidDevice};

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

const SONY_VENDOR_ID: u16 = 0x054C;
const DUALSENSE_PID: u16 = 0x0CE6;
const DUALSENSE_EDGE_PID: u16 = 0x0DF2;
const DUALSHOCK4_V1_PID: u16 = 0x05C4;
const DUALSHOCK4_V2_PID: u16 = 0x09CC;
const HID_STICK_MIN: u8 = 128 - 52;
const HID_STICK_MAX: u8 = 128 + 52;
const HID_TRIGGER_THRESHOLD: u8 = 115;
const HID_ACTIVITY_TIMEOUT: Duration = Duration::from_millis(2500);

#[cfg(windows)]
const HID_ID_BASE: usize = 10_000;
#[cfg(windows)]
const HID_SCAN_INTERVAL: Duration = Duration::from_millis(500);
#[cfg(windows)]
const HID_REPORT_BUF_LEN: usize = 128;
#[cfg(windows)]
const HID_MAX_DRAIN_READS: usize = 64;

#[cfg(windows)]
struct SonyHidDevice {
    id: usize,
    path: CString,
    product_id: u16,
    is_bluetooth: bool,
    name: &'static str,
    device: HidDevice,
    last_report: Option<([u8; HID_REPORT_BUF_LEN], usize)>,
    last_activity: Option<Instant>,
    is_active: bool,
}

#[cfg(windows)]
impl SonyHidDevice {
    fn read_input(&self, swap_ab: bool) -> (Input, bool) {
        self.last_report
            .and_then(|(buf, len)| {
                decode_sony_hid_report(self.product_id, self.is_bluetooth, &buf[..len], swap_ab)
            })
            .unwrap_or_default()
    }
}

#[cfg(windows)]
struct SonyHidPollEvents {
    connected: Vec<(usize, &'static str)>,
    disconnected: Vec<(usize, &'static str)>,
}

#[cfg(windows)]
struct SonyHidManager {
    api: HidApi,
    devices: Vec<SonyHidDevice>,
    next_id: usize,
    last_scan: Option<Instant>,
}

#[cfg(windows)]
impl SonyHidManager {
    fn new() -> Option<Self> {
        let api = catch_unwind(HidApi::new).ok()?.ok()?;
        Some(Self {
            api,
            devices: Vec::new(),
            next_id: HID_ID_BASE,
            last_scan: None,
        })
    }

    fn poll(&mut self, now: Instant) -> SonyHidPollEvents {
        let mut connected = Vec::new();
        let mut disconnected = Vec::new();

        if self
            .last_scan
            .is_none_or(|last| now.saturating_duration_since(last) >= HID_SCAN_INTERVAL)
        {
            self.last_scan = Some(now);
            if self.api.refresh_devices().is_ok() {
                let mut present = Vec::new();
                for info in self.api.device_list() {
                    if info.vendor_id() != SONY_VENDOR_ID
                        || !is_supported_sony_pid(info.product_id())
                    {
                        continue;
                    }
                    let usage_page = info.usage_page();
                    let usage = info.usage();
                    if usage_page != 0 && !(usage_page == 0x01 && matches!(usage, 0x04 | 0x05)) {
                        continue;
                    }
                    let path = info.path().to_owned();
                    let path_lower = path.to_string_lossy().to_ascii_lowercase();
                    let is_bluetooth = matches!(info.bus_type(), hidapi::BusType::Bluetooth)
                        || path_lower.contains("bthenum")
                        || path_lower.contains("00001124-0000-1000-8000-00805f9b34fb");
                    if !present.iter().any(|(existing, _, _)| existing == &path) {
                        present.push((path, info.product_id(), is_bluetooth));
                    }
                }

                self.devices.retain(|dev| {
                    if present.iter().any(|(path, _, _)| path == &dev.path) {
                        true
                    } else {
                        if dev.is_active {
                            disconnected.push((dev.id, dev.name));
                        }
                        false
                    }
                });

                for (path, product_id, is_bluetooth) in present {
                    if self.devices.len() >= MAX_CONTROLLERS {
                        break;
                    }
                    if self.devices.iter().any(|dev| dev.path == path) {
                        continue;
                    }
                    let Ok(device) = self.api.open_path(path.as_c_str()) else {
                        continue;
                    };
                    if device.set_blocking_mode(false).is_err() {
                        continue;
                    }
                    let id = self.next_id;
                    self.next_id = self.next_id.saturating_add(1);
                    let name = sony_hid_name(product_id);
                    self.devices.push(SonyHidDevice {
                        id,
                        path,
                        product_id,
                        is_bluetooth,
                        name,
                        device,
                        last_report: None,
                        last_activity: None,
                        is_active: false,
                    });
                }
            }
        }

        let mut failed_ids = Vec::new();
        for dev in &mut self.devices {
            let mut latest_valid = None;
            let mut failed = false;
            let mut buf = [0u8; HID_REPORT_BUF_LEN];
            for _ in 0..HID_MAX_DRAIN_READS {
                match dev.device.read(&mut buf) {
                    Ok(0) => break,
                    Ok(len) => {
                        let clamped = len.min(HID_REPORT_BUF_LEN);
                        if decode_sony_hid_report(
                            dev.product_id,
                            dev.is_bluetooth,
                            &buf[..clamped],
                            false,
                        )
                        .is_some()
                        {
                            latest_valid = Some((buf, clamped));
                        }
                    }
                    Err(_) => {
                        failed = true;
                        failed_ids.push(dev.id);
                        break;
                    }
                }
            }
            if !failed {
                if let Some(report) = latest_valid {
                    dev.last_activity = Some(now);
                    dev.last_report = Some(report);
                    if !dev.is_active {
                        dev.is_active = true;
                        connected.push((dev.id, dev.name));
                    }
                } else if dev.is_active && !is_hid_active(dev.last_activity, now) {
                    dev.is_active = false;
                    dev.last_report = None;
                    dev.last_activity = None;
                    disconnected.push((dev.id, dev.name));
                }
            }
        }

        if !failed_ids.is_empty() {
            self.devices.retain(|dev| {
                if failed_ids.contains(&dev.id) {
                    if dev.is_active {
                        disconnected.push((dev.id, dev.name));
                    }
                    false
                } else {
                    true
                }
            });
        }

        SonyHidPollEvents {
            connected,
            disconnected,
        }
    }
}

enum ActiveController<'a> {
    #[cfg(windows)]
    SonyHid(usize, &'a SonyHidDevice),
    Gilrs(usize, Gamepad<'a>),
}

impl ActiveController<'_> {
    fn id(&self) -> usize {
        match self {
            #[cfg(windows)]
            Self::SonyHid(id, _) => *id,
            Self::Gilrs(id, _) => *id,
        }
    }

    fn read_input(&self, swap_ab: bool) -> (Input, bool) {
        match self {
            #[cfg(windows)]
            Self::SonyHid(_, dev) => dev.read_input(swap_ab),
            Self::Gilrs(_, pad) => input(*pad, swap_ab),
        }
    }
}

pub(super) struct Controllers {
    safe: bool,
    backend: Option<Gilrs>,
    backend_attempted: bool,
    #[cfg(windows)]
    sony_hid: Option<SonyHidManager>,
    #[cfg(windows)]
    sony_hid_attempted: bool,
    unavailable: Option<String>,
    preferred: Option<usize>,
    pub watching: bool,
    pub inspect_at: Instant,
}

impl Controllers {
    pub fn new(safe: bool) -> Self {
        Self {
            safe,
            backend: None,
            backend_attempted: false,
            #[cfg(windows)]
            sony_hid: None,
            #[cfg(windows)]
            sony_hid_attempted: false,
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

    fn has_sony_hid(&self) -> bool {
        #[cfg(windows)]
        {
            self.sony_hid
                .as_ref()
                .is_some_and(|hid| hid.devices.iter().any(|dev| dev.is_active))
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    fn is_shadowed_by_hid(&self, pad: &Gamepad<'_>) -> bool {
        self.has_sony_hid() && pad.vendor_id() == Some(SONY_VENDOR_ID)
    }

    fn is_preferred_connected(&self) -> bool {
        let Some(pref) = self.preferred else {
            return false;
        };
        #[cfg(windows)]
        if self.sony_hid.as_ref().is_some_and(|hid| {
            hid.devices
                .iter()
                .any(|dev| dev.is_active && dev.id == pref)
        }) {
            return true;
        }
        self.backend.as_ref().is_some_and(|backend| {
            backend.gamepads().any(|(device, pad)| {
                usize::from(device) == pref && pad.is_connected() && !self.is_shadowed_by_hid(&pad)
            })
        })
    }

    /// Pumps OS gamepad events, auto-selecting newly powered-on controllers
    /// (PS5 DualSense, PS4 DualShock 4, Xbox One/Series, Switch Pro) and
    /// returning an optional human-readable connection notice.
    pub fn pump(&mut self) -> Option<String> {
        if self.safe {
            return None;
        }

        let mut backend_error = None;
        if !self.backend_attempted {
            self.backend_attempted = true;
            match catch_unwind(Gilrs::new) {
                Ok(Ok(backend)) => self.backend = Some(backend),
                Ok(Err(error)) => {
                    backend_error = Some(format!("Windows no pudo iniciar los mandos ({error})."))
                }
                Err(_) => backend_error = Some("Windows no pudo iniciar los mandos.".into()),
            }
        }

        #[cfg(windows)]
        if !self.sony_hid_attempted {
            self.sony_hid_attempted = true;
            self.sony_hid = SonyHidManager::new();
        }

        #[cfg(windows)]
        let hid_ready = self.sony_hid.is_some();
        #[cfg(not(windows))]
        let hid_ready = false;

        if let Some(error) = backend_error
            && !hid_ready
        {
            self.unavailable = Some(error);
        }

        let mut notice = None;

        #[cfg(windows)]
        if let Some(hid) = &mut self.sony_hid {
            let events = hid.poll(Instant::now());
            for (id, name) in events.disconnected {
                if self.preferred == Some(id) {
                    self.preferred = None;
                }
                self.inspect_at = Instant::now();
                notice = Some(format!("Mando desconectado: {name}."));
            }
            for (id, name) in events.connected {
                if !self.is_preferred_connected() {
                    self.preferred = Some(id);
                }
                self.inspect_at = Instant::now();
                notice = Some(format!("Mando Bluetooth conectado: {name}"));
            }
        }

        let has_sony_hid = self.has_sony_hid();
        let preferred_hid_connected = {
            #[cfg(windows)]
            {
                self.preferred.is_some_and(|pref| {
                    self.sony_hid.as_ref().is_some_and(|hid| {
                        hid.devices
                            .iter()
                            .any(|dev| dev.is_active && dev.id == pref)
                    })
                })
            }
            #[cfg(not(windows))]
            {
                false
            }
        };

        if let Some(backend) = &mut self.backend {
            for _ in 0..4096 {
                let Some(event) = backend.next_event() else {
                    break;
                };
                match event.event {
                    EventType::Connected => {
                        let id = usize::from(event.id);
                        let pad = backend.gamepad(event.id);
                        if has_sony_hid && pad.vendor_id() == Some(SONY_VENDOR_ID) {
                            continue;
                        }
                        let preferred_connected = preferred_hid_connected
                            || self.preferred.is_some_and(|pref| {
                                backend.gamepads().any(|(device, existing)| {
                                    usize::from(device) == pref
                                        && existing.is_connected()
                                        && !(has_sony_hid
                                            && existing.vendor_id() == Some(SONY_VENDOR_ID))
                                })
                            });
                        if !preferred_connected {
                            self.preferred = Some(id);
                        }
                        self.inspect_at = Instant::now();
                        notice = Some(connection_notice(&pad));
                    }
                    EventType::Disconnected => {
                        let id = usize::from(event.id);
                        let pad = backend.gamepad(event.id);
                        if has_sony_hid && pad.vendor_id() == Some(SONY_VENDOR_ID) {
                            if self.preferred == Some(id) {
                                self.preferred = None;
                            }
                            continue;
                        }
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

    fn active(&self) -> Option<ActiveController<'_>> {
        let has_sony_hid = self.has_sony_hid();

        if let Some(pref) = self.preferred {
            #[cfg(windows)]
            if let Some(dev) = self.sony_hid.as_ref().and_then(|hid| {
                hid.devices
                    .iter()
                    .find(|dev| dev.is_active && dev.id == pref)
            }) {
                return Some(ActiveController::SonyHid(dev.id, dev));
            }

            if let Some((id, pad)) = self.backend.as_ref().and_then(|backend| {
                backend.gamepads().find(|(device, pad)| {
                    usize::from(*device) == pref
                        && pad.is_connected()
                        && usable(pad)
                        && !(has_sony_hid && pad.vendor_id() == Some(SONY_VENDOR_ID))
                })
            }) {
                return Some(ActiveController::Gilrs(usize::from(id), pad));
            }
        }

        #[cfg(windows)]
        if let Some(dev) = self
            .sony_hid
            .as_ref()
            .and_then(|hid| hid.devices.iter().find(|dev| dev.is_active))
        {
            return Some(ActiveController::SonyHid(dev.id, dev));
        }

        let backend = self.backend.as_ref()?;
        backend
            .gamepads()
            .find(|(_, pad)| {
                pad.is_connected()
                    && usable(pad)
                    && !(has_sony_hid && pad.vendor_id() == Some(SONY_VENDOR_ID))
            })
            .or_else(|| {
                self.preferred.and_then(|id| {
                    backend.gamepads().find(|(device, pad)| {
                        usize::from(*device) == id
                            && pad.is_connected()
                            && !(has_sony_hid && pad.vendor_id() == Some(SONY_VENDOR_ID))
                    })
                })
            })
            .or_else(|| {
                backend.gamepads().find(|(_, pad)| {
                    pad.is_connected() && !(has_sony_hid && pad.vendor_id() == Some(SONY_VENDOR_ID))
                })
            })
            .map(|(id, pad)| ActiveController::Gilrs(usize::from(id), pad))
    }

    pub fn inspect(&mut self, now: Instant, swap_ab: bool) -> (ControllerStatus, Option<String>) {
        self.inspect_at = now + if self.watching { REFRESH } else { IDLE_REFRESH };
        let notice = self.pump();
        let has_sony_hid = self.has_sony_hid();
        let mut devices = Vec::with_capacity(MAX_CONTROLLERS);

        #[cfg(windows)]
        if let Some(hid) = &self.sony_hid {
            for dev in hid
                .devices
                .iter()
                .filter(|dev| dev.is_active)
                .take(MAX_CONTROLLERS)
            {
                let slot = devices.len() + 1;
                devices.push(ControllerDevice {
                    id: dev.id,
                    name: format!("J{slot} · {}", dev.name),
                    family: ControllerFamily::PlayStation,
                    mapped: true,
                });
            }
        }

        if let Some(backend) = &self.backend {
            for (id, pad) in backend.gamepads().filter(|(_, pad)| {
                pad.is_connected() && !(has_sony_hid && pad.vendor_id() == Some(SONY_VENDOR_ID))
            }) {
                if devices.len() >= MAX_CONTROLLERS {
                    break;
                }
                let slot = devices.len() + 1;
                devices.push(ControllerDevice {
                    id: usize::from(id),
                    name: format!("J{slot} · {}", friendly_name(&pad)),
                    family: pad_family(&pad),
                    mapped: usable(&pad),
                });
            }
        }

        let active = self.active();
        let (pad_input, turbo) = active
            .as_ref()
            .map(|controller| controller.read_input(swap_ab))
            .unwrap_or_default();
        (
            ControllerStatus {
                devices,
                preferred: self.preferred,
                active: active.as_ref().map(ActiveController::id),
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
        let Some(active) = self.active() else {
            return (clean_socd(keyboard), false, notice);
        };
        let (pad, turbo) = active.read_input(swap_ab);
        (merge_input(keyboard, pad), turbo, notice)
    }
}

#[cfg(windows)]
fn is_supported_sony_pid(product_id: u16) -> bool {
    matches!(
        product_id,
        DUALSENSE_PID | DUALSENSE_EDGE_PID | DUALSHOCK4_V1_PID | DUALSHOCK4_V2_PID
    )
}

#[cfg(windows)]
fn sony_hid_name(product_id: u16) -> &'static str {
    match product_id {
        DUALSENSE_PID => "PlayStation 5 DualSense",
        DUALSENSE_EDGE_PID => "PlayStation 5 DualSense Edge",
        DUALSHOCK4_V1_PID | DUALSHOCK4_V2_PID => "PlayStation 4 DualShock 4",
        _ => "PlayStation Controller",
    }
}

fn is_hid_active(last_activity: Option<Instant>, now: Instant) -> bool {
    last_activity.is_some_and(|t| now.saturating_duration_since(t) < HID_ACTIVITY_TIMEOUT)
}

fn decode_sony_hid_report(
    product_id: u16,
    is_bluetooth: bool,
    report: &[u8],
    swap_ab: bool,
) -> Option<(Input, bool)> {
    let report_id = *report.first()?;
    let (lx, ly, b1, b2, r2) = match (product_id, is_bluetooth, report_id, report.len()) {
        // DualSense Bluetooth basic report 0x01 (10 bytes payload, Windows may zero-pad to 78 bytes!)
        (DUALSENSE_PID | DUALSENSE_EDGE_PID, true, 0x01, 10..) => {
            (report[1], report[2], report[5], report[6], report[9])
        }
        // DualSense Bluetooth extended report 0x31 (78 bytes)
        (DUALSENSE_PID | DUALSENSE_EDGE_PID, true, 0x31, 12..) => {
            (report[2], report[3], report[9], report[10], report[7])
        }
        // DualSense USB report 0x01 (64 bytes)
        (DUALSENSE_PID | DUALSENSE_EDGE_PID, false, 0x01, 48..) => {
            (report[1], report[2], report[8], report[9], report[6])
        }
        // DualSense short 0x01 fallback
        (DUALSENSE_PID | DUALSENSE_EDGE_PID, false, 0x01, 10..=16) => {
            (report[1], report[2], report[5], report[6], report[9])
        }
        // DualShock 4 USB / Bluetooth basic report 0x01 (>= 10 bytes, may be zero-padded on Windows)
        (DUALSHOCK4_V1_PID | DUALSHOCK4_V2_PID, _, 0x01, 10..) => {
            (report[1], report[2], report[5], report[6], report[9])
        }
        // DualShock 4 Bluetooth extended report 0x11 (>= 12 bytes)
        (DUALSHOCK4_V1_PID | DUALSHOCK4_V2_PID, _, 0x11, 12..) => {
            (report[3], report[4], report[7], report[8], report[11])
        }
        _ => return None,
    };

    let hat = b1 & 0x0F;
    let dpad_up = matches!(hat, 0 | 1 | 7);
    let dpad_right = matches!(hat, 1..=3);
    let dpad_down = matches!(hat, 3..=5);
    let dpad_left = matches!(hat, 5..=7);

    let square = (b1 & 0x10) != 0;
    let cross = (b1 & 0x20) != 0;
    let circle = (b1 & 0x40) != 0;
    let triangle = (b1 & 0x80) != 0;
    let (a, b) = if swap_ab {
        (circle || square, cross)
    } else {
        (cross, circle || square)
    };

    let l = (b2 & 0x01) != 0;
    let r = (b2 & 0x02) != 0;
    let turbo = (b2 & 0x08) != 0 || r2 > HID_TRIGGER_THRESHOLD;
    let select = (b2 & 0x10) != 0;
    let start = (b2 & 0x20) != 0 || triangle;

    let state = clean_socd(Input {
        up: dpad_up || ly < HID_STICK_MIN,
        down: dpad_down || ly > HID_STICK_MAX,
        left: dpad_left || lx < HID_STICK_MIN,
        right: dpad_right || lx > HID_STICK_MAX,
        a,
        b,
        l,
        r,
        start,
        select,
    });
    Some((state, turbo))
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

    #[test]
    fn decodes_dualsense_bluetooth_basic_0x01_report() {
        let mut report = [0u8; 10];
        report[0] = 0x01;
        report[1] = 128; // lx centered
        report[2] = 128; // ly centered
        report[5] = 0x08 | 0x20; // neutral hat (8) + Cross
        report[6] = 0x01 | 0x20; // L1 + Options (start)
        report[9] = 200; // R2 analog > 115 -> turbo

        let (input, turbo) =
            decode_sony_hid_report(DUALSENSE_PID, true, &report, false).expect("valid report");
        assert!(input.a);
        assert!(!input.b);
        assert!(input.l);
        assert!(!input.r);
        assert!(input.start);
        assert!(!input.select);
        assert!(!input.up && !input.down && !input.left && !input.right);
        assert!(turbo);

        // Windows zero-pads Bluetooth 0x01 reports to 78 bytes: must NOT misread byte[8]==0 as D-pad Up!
        let mut padded = [0u8; 78];
        padded[0] = 0x01;
        padded[1] = 128;
        padded[2] = 128;
        padded[5] = 0x08 | 0x10 | 0x80; // neutral hat + Square (B) + Triangle (Start)
        padded[6] = 0x02 | 0x10; // R1 + Create (Select)
        padded[9] = 0;
        let (padded_in, padded_turbo) = decode_sony_hid_report(DUALSENSE_PID, true, &padded, false)
            .expect("valid padded bt report");
        assert!(!padded_in.up && !padded_in.down && !padded_in.left && !padded_in.right);
        assert!(!padded_in.a);
        assert!(padded_in.b);
        assert!(padded_in.start);
        assert!(padded_in.select);
        assert!(padded_in.r);
        assert!(!padded_turbo);

        // swap_ab flips Cross/Circle between A and B
        report[5] = 0x08 | 0x40; // neutral hat + Circle
        report[9] = 115; // threshold is strictly > 115
        let (swapped, swapped_turbo) =
            decode_sony_hid_report(DUALSENSE_EDGE_PID, true, &report, true).expect("valid report");
        assert!(swapped.a);
        assert!(!swapped.b);
        assert!(!swapped_turbo);
    }

    #[test]
    fn decodes_dualsense_bluetooth_extended_0x31_report() {
        let mut report = [0u8; 78];
        report[0] = 0x31;
        report[2] = 40; // lx < 76 -> left
        report[3] = 210; // ly > 180 -> down
        report[7] = 120; // r2 > 115 -> turbo
        report[9] = 0x08 | 0x40; // neutral hat + Circle
        report[10] = 0x02 | 0x10; // R1 + Create (select)

        let (input, turbo) =
            decode_sony_hid_report(DUALSENSE_PID, true, &report, false).expect("valid report");
        assert!(input.left);
        assert!(input.down);
        assert!(!input.up && !input.right);
        assert!(!input.a);
        assert!(input.b);
        assert!(input.r);
        assert!(input.select);
        assert!(turbo);
    }

    #[test]
    fn decodes_dualsense_usb_0x01_report() {
        let mut report = [0u8; 64];
        report[0] = 0x01;
        report[1] = 220; // lx > 180 -> right
        report[2] = 30; // ly < 76 -> up
        report[6] = 0; // r2 analog idle
        report[8] = 0x08 | 0x20; // neutral hat + Cross
        report[9] = 0x08 | 0x01 | 0x02; // R2 digital + L1 + R1

        let (input, turbo) =
            decode_sony_hid_report(DUALSENSE_PID, false, &report, false).expect("valid report");
        assert!(input.up);
        assert!(input.right);
        assert!(input.a);
        assert!(input.l);
        assert!(input.r);
        assert!(turbo);
    }

    #[test]
    fn decodes_dualshock4_bluetooth_0x11_and_basic_0x01_reports() {
        let mut bt = [0u8; 78];
        bt[0] = 0x11;
        bt[3] = 128; // lx centered
        bt[4] = 128; // ly centered
        bt[7] = 0x01 | 0x20; // NE hat (up + right) + Cross
        bt[8] = 0x10 | 0x20; // Share (select) + Options (start)
        bt[11] = 180; // R2 > 115 -> turbo

        let (input, turbo) =
            decode_sony_hid_report(DUALSHOCK4_V2_PID, true, &bt, false).expect("valid ds4 bt");
        assert!(input.up);
        assert!(input.right);
        assert!(!input.down && !input.left);
        assert!(input.a);
        assert!(input.select);
        assert!(input.start);
        assert!(turbo);

        let mut usb = [0u8; 64];
        usb[0] = 0x01;
        usb[1] = 128;
        usb[2] = 128;
        usb[5] = 0x05 | 0x40; // SW hat (down + left) + Circle
        usb[6] = 0x08; // R2 digital
        usb[9] = 0;

        let (usb_input, usb_turbo) =
            decode_sony_hid_report(DUALSHOCK4_V1_PID, false, &usb, true).expect("valid ds4 usb");
        assert!(usb_input.down);
        assert!(usb_input.left);
        assert!(usb_input.a);
        assert!(!usb_input.b);
        assert!(usb_turbo);
    }

    #[test]
    fn decodes_sony_hid_dpad_hat_stick_deadzone_and_rejects_invalid_reports() {
        let cases = [
            (0, (true, false, false, false)),
            (1, (true, false, false, true)),
            (2, (false, false, false, true)),
            (3, (false, true, false, true)),
            (4, (false, true, false, false)),
            (5, (false, true, true, false)),
            (6, (false, false, true, false)),
            (7, (true, false, true, false)),
            (8, (false, false, false, false)),
            (15, (false, false, false, false)),
        ];
        for (hat, (up, down, left, right)) in cases {
            let report = [0x01, 128, 128, 128, 128, hat, 0, 0, 0, 0];
            let (input, _) =
                decode_sony_hid_report(DUALSENSE_PID, true, &report, false).expect("valid report");
            assert_eq!(
                (input.up, input.down, input.left, input.right),
                (up, down, left, right),
                "hat={hat}"
            );
        }

        // Stick deadzone edges: 76..=180 neutral, 75 and 181 active
        let neutral = [0x01, 76, 180, 128, 128, 0x08, 0, 0, 0, 0];
        let (n_in, _) =
            decode_sony_hid_report(DUALSENSE_PID, true, &neutral, false).expect("neutral");
        assert!(!n_in.up && !n_in.down && !n_in.left && !n_in.right);

        // SOCD cleaning when D-pad up + stick down cancel out
        let conflict = [0x01, 128, 200, 128, 128, 0x00, 0, 0, 0, 0];
        let (c_in, _) =
            decode_sony_hid_report(DUALSENSE_PID, true, &conflict, false).expect("socd");
        assert!(!c_in.up && !c_in.down);

        // Invalid / unrecognized / truncated reports
        assert!(decode_sony_hid_report(DUALSENSE_PID, true, &[], false).is_none());
        assert!(decode_sony_hid_report(DUALSENSE_PID, true, &[0x01, 128, 128], false).is_none());
        assert!(decode_sony_hid_report(DUALSENSE_PID, false, &[0x01; 20], false).is_none());
        assert!(decode_sony_hid_report(DUALSENSE_PID, true, &[0x99; 64], false).is_none());
        assert!(decode_sony_hid_report(0x1234, true, &[0x01; 64], false).is_none());
    }

    #[test]
    fn hid_activity_tracks_powered_off_active_and_timed_out_states() {
        let base = Instant::now();
        // Paired in Windows Bluetooth but powered off (never emitted a report)
        assert!(!is_hid_active(None, base));
        // Emitted a valid report 100ms ago -> active
        assert!(is_hid_active(Some(base), base + Duration::from_millis(100)));
        // Exactly at timeout boundary -> inactive
        assert!(!is_hid_active(Some(base), base + HID_ACTIVITY_TIMEOUT));
        // Powered off / 3000ms without reports -> inactive
        assert!(!is_hid_active(
            Some(base),
            base + Duration::from_millis(3000)
        ));
    }
}
