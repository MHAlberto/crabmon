use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use crabmon_emulation::{EmulatorCore, VideoFrame};
use image::{ImageFormat, ImageReader};
use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize};

use super::{
    Entry, Settings,
    rom::{MIB, read_bounded},
};

type Result<T> = std::result::Result<T, String>;

const CATALOG: TableDefinition<&str, &[u8]> = TableDefinition::new("catalog_v1");
const MAX_ENTRIES: usize = 4096;
const MAX_BATTERY: u64 = 1024 * 1024;
const MAX_BATTERY_BACKUPS: usize = 3;
const MAX_STATE: u64 = 2 * MIB;
const MAX_STATE_HEADER: usize = 2048;
const STATE_MAGIC: &[u8; 8] = b"CRABST01";

#[derive(Clone)]
pub struct Paths {
    config: PathBuf,
    data: PathBuf,
    cache: PathBuf,
    portable: bool,
}

impl Paths {
    #[cfg(test)]
    pub(super) fn isolated(root: &Path) -> Self {
        Self {
            config: root.join("config"),
            data: root.to_path_buf(),
            cache: root.join("cache"),
            portable: true,
        }
    }

    pub fn new(portable: bool) -> Result<Self> {
        if portable {
            let exe = std::env::current_exe().map_err(display)?;
            let data = exe
                .parent()
                .ok_or_else(|| "No se pudo localizar CrabMon.exe.".to_owned())?
                .join("CrabMonData");
            return Ok(Self {
                config: data.join("config"),
                cache: data.join("cache"),
                data,
                portable,
            });
        }
        let env_dir = |name: &str| {
            std::env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .ok_or_else(|| format!("Falta una ruta absoluta en {name}."))
        };
        let local = env_dir("LOCALAPPDATA")?.join("CrabMon");
        Ok(Self {
            config: env_dir("APPDATA")?.join("CrabMon").join("config"),
            cache: local.join("cache"),
            data: local,
            portable,
        })
    }

    pub(super) fn installer_cache(&self) -> Option<PathBuf> {
        (!self.portable).then(|| self.cache.clone())
    }

    fn prepare(&self) -> Result<()> {
        for dir in [self.config.clone(), self.cache.clone()] {
            fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        for dir in [
            "database",
            "saves",
            "states",
            "backups",
            "covers",
            "screenshots",
            "logs",
        ] {
            fs::create_dir_all(self.data.join(dir)).map_err(display)?;
        }
        Ok(())
    }

    pub fn settings(&self) -> Result<Settings> {
        let path = self.config.join("settings.toml");
        let bytes = match read_bounded(&path, MIB) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Settings::default());
            }
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        let source = std::str::from_utf8(&bytes).map_err(display)?;
        let mut settings: Settings = toml::from_str(source).map_err(display)?;
        settings.normalize();
        Ok(settings)
    }

    pub fn write_settings(&self, settings: &Settings) -> Result<()> {
        atomic_write(
            &self.config.join("settings.toml"),
            toml::to_string_pretty(settings)
                .map_err(display)?
                .as_bytes(),
        )
    }

    fn state_path(&self, entry: &Entry, slot: Option<u8>) -> PathBuf {
        let suffix = slot.map_or_else(|| "recovery".into(), |n| n.to_string());
        self.data
            .join("states")
            .join(format!("{}.{}.crabstate", entry.id, suffix))
    }

    pub fn read_battery(&self, id: &str) -> Result<Option<Vec<u8>>> {
        optional(
            &self.data.join("saves").join(format!("{id}.sav")),
            MAX_BATTERY,
        )
    }

    pub fn write_battery(&self, id: &str, bytes: &[u8]) -> Result<()> {
        if bytes.len() as u64 > MAX_BATTERY {
            return Err("El motor generó un guardado de batería demasiado grande.".into());
        }
        let saves = self.data.join("saves");
        let dest = saves.join(format!("{id}.sav"));
        let backup = self.data.join("backups");
        if let Some(previous) = optional(&dest, MAX_BATTERY)? {
            if previous == bytes {
                return Ok(());
            }
            let eeprom_resize =
                matches!(previous.len(), 512 | 8192) && matches!(bytes.len(), 512 | 8192);
            if previous.len() != bytes.len() && !eeprom_resize {
                return Err(format!(
                    "Formato de guardado incompatible en {}. Se conservó la partida anterior.",
                    dest.display()
                ));
            }
            rotate_battery_backups(&backup, &previous, |n| format!("{id}.{n}.sav"));
            rotate_battery_backups(&saves, &previous, |n| format!("{id}.sav.bak{n}"));
        }
        atomic_write(&dest, bytes)
    }

    pub fn save_state(
        &self,
        core: &mut dyn EmulatorCore,
        entry: &Entry,
        slot: Option<u8>,
    ) -> Result<()> {
        let payload = core.save_state().map_err(display)?;
        if payload.len() as u64 > MAX_STATE {
            return Err("El estado supera el límite de tamaño.".into());
        }
        let header = StateHeader {
            rom: entry.id.clone(),
            engine: core.id().into(),
            engine_version: core.version().into(),
            created_at: unix_time(),
            checksum: blake3::hash(&payload).to_hex().to_string(),
            bytes: payload.len() as u64,
        };
        let json = serde_json::to_vec(&header).map_err(display)?;
        let length = (json.len() as u32).to_le_bytes();
        let dest = self.state_path(entry, slot);
        atomic_parts(&dest, &[STATE_MAGIC, &length, &json, &payload])
    }

    pub fn load_state(
        &self,
        core: &mut dyn EmulatorCore,
        entry: &Entry,
        slot: Option<u8>,
    ) -> Result<bool> {
        let Some(state) = optional(
            &self.state_path(entry, slot),
            MAX_STATE + MAX_STATE_HEADER as u64 + 12,
        )?
        else {
            return Ok(false);
        };
        let payload = state_payload(&state, core, entry)?;
        let battery = core.battery_save().map_err(display)?;
        core.load_state(payload).map_err(display)?;
        if let Some(battery) = battery {
            core.restore_battery(&battery).map_err(display)?;
        }
        Ok(true)
    }

    pub fn cover(&self, id: &str, source: &Path) -> Result<PathBuf> {
        let input = read_bounded(source, 16 * MIB).map_err(display)?;
        let mut reader = ImageReader::new(Cursor::new(input))
            .with_guessed_format()
            .map_err(display)?;
        if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg)) {
            return Err("Usa una imagen PNG o JPEG.".into());
        }
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(80 * MIB);
        reader.limits(limits);
        let image = reader.decode().map_err(display)?.thumbnail(480, 480);
        let mut bytes = Cursor::new(Vec::new());
        image
            .write_to(&mut bytes, ImageFormat::Png)
            .map_err(display)?;
        let path = self.data.join("covers").join(format!("{id}.png"));
        atomic_write(&path, bytes.get_ref())?;
        Ok(path)
    }

    pub fn screenshot(&self, id: &str, frame: &VideoFrame) -> Result<PathBuf> {
        let prefix = id.get(..12).unwrap_or(id);
        let file = tempfile::Builder::new()
            .prefix(&format!("{prefix}-{}-", unix_time()))
            .suffix(".png")
            .tempfile_in(self.data.join("screenshots"))
            .map_err(display)?;
        let mut bytes = Cursor::new(Vec::new());
        let pixels =
            image::RgbaImage::from_raw(frame.width as u32, frame.height as u32, frame.rgba.clone())
                .ok_or_else(|| "El fotograma no tiene el tamaño esperado.".to_owned())?;
        pixels
            .write_to(&mut bytes, ImageFormat::Png)
            .map_err(display)?;
        (&file).write_all(bytes.get_ref()).map_err(display)?;
        file.as_file().sync_all().map_err(display)?;
        let (_, path) = file.keep().map_err(display)?;
        Ok(path)
    }

    pub fn update_checked_at(&self) -> Option<u64> {
        let bytes = read_bounded(&self.cache.join("update-checked-at"), 32).ok()?;
        std::str::from_utf8(&bytes).ok()?.parse().ok()
    }

    pub fn mark_update_checked(&self) -> Result<()> {
        atomic_write(
            &self.cache.join("update-checked-at"),
            unix_time().to_string().as_bytes(),
        )
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StateHeader {
    rom: String,
    engine: String,
    engine_version: String,
    created_at: u64,
    checksum: String,
    bytes: u64,
}

fn state_payload<'a>(state: &'a [u8], core: &dyn EmulatorCore, entry: &Entry) -> Result<&'a [u8]> {
    const INVALID: &str = "El archivo de estado es inválido o está dañado.";
    if !state.starts_with(STATE_MAGIC) || state.len() < 12 {
        return Err(INVALID.into());
    }
    let length = u32::from_le_bytes(state[8..12].try_into().map_err(display)?) as usize;
    if length > MAX_STATE_HEADER || state.len() < 12 + length {
        return Err(INVALID.into());
    }
    let header: StateHeader = serde_json::from_slice(&state[12..12 + length]).map_err(display)?;
    if header.rom != entry.id
        || header.engine != core.id()
        || header.engine_version != core.version()
    {
        return Err(
            "El estado corresponde a otra ROM, motor o versión. Se conservó el archivo.".into(),
        );
    }
    let payload = &state[12 + length..];
    if header.bytes != payload.len() as u64
        || header.checksum != blake3::hash(payload).to_hex().as_str()
    {
        return Err(INVALID.into());
    }
    Ok(payload)
}

fn rotate_battery_backups(dir: &Path, previous: &[u8], format_name: impl Fn(usize) -> String) {
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    for n in (1..MAX_BATTERY_BACKUPS).rev() {
        let src = dir.join(format_name(n));
        let dst = dir.join(format_name(n + 1));
        let _ = fs::rename(&src, &dst);
    }
    let _ = atomic_write(&dir.join(format_name(1)), previous);
}

fn optional(path: &Path, limit: u64) -> Result<Option<Vec<u8>>> {
    match read_bounded(path, limit) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!("{}: {err}", path.display())),
    }
}

pub(super) fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    atomic_parts(path, &[data])
}

fn atomic_parts(path: &Path, parts: &[&[u8]]) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| "Ruta sin directorio padre.".to_owned())?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(display)?;
    for part in parts {
        tmp.write_all(part).map_err(display)?;
    }
    tmp.as_file().sync_all().map_err(display)?;
    tmp.persist(path)
        .map_err(|err| format!("{}: {err}", path.display()))?;
    Ok(())
}

pub(super) fn unix_time() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub(super) fn display(err: impl std::fmt::Display) -> String {
    err.to_string()
}

pub(super) struct Catalog {
    db: Database,
    entries: BTreeMap<String, Entry>,
}

impl Catalog {
    pub fn open(paths: &Paths) -> Result<Self> {
        paths.prepare()?;
        let path = paths.data.join("database/catalog.redb");
        let db = Database::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let transaction = db.begin_write().map_err(display)?;
        transaction.open_table(CATALOG).map_err(display)?;
        transaction.commit().map_err(display)?;
        let mut entries = BTreeMap::new();
        let transaction = db.begin_read().map_err(display)?;
        let table = transaction.open_table(CATALOG).map_err(display)?;
        for item in table.iter().map_err(display)?.take(MAX_ENTRIES + 1) {
            let (key, value) = item.map_err(display)?;
            let id = key.value();
            if id.len() != 64
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                || value.value().len() > 128 * 1024
                || entries.len() == MAX_ENTRIES
            {
                return Err(format!("Registro inválido en {}.", path.display()));
            }
            let mut entry: Entry = serde_json::from_slice(value.value()).map_err(display)?;
            if entry.id != id {
                return Err("Identificador de catálogo incompatible.".into());
            }
            if entry.cover.is_some() {
                entry.cover = Some(paths.data.join("covers").join(format!("{id}.png")));
            }
            entries.insert(id.to_owned(), entry);
        }
        drop(table);
        drop(transaction);
        Ok(Self { db, entries })
    }

    pub fn get(&self, id: &str) -> Result<&Entry> {
        self.entries
            .get(id)
            .ok_or_else(|| "El juego ya no está en la biblioteca.".into())
    }

    pub fn recent(&self) -> Option<Entry> {
        self.entries
            .values()
            .filter(|e| e.last_played.is_some())
            .max_by_key(|e| e.last_played)
            .cloned()
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.entries.values().cloned().collect()
    }

    pub fn upsert(&mut self, entry: Entry) -> Result<()> {
        if self.entries.len() >= MAX_ENTRIES && !self.entries.contains_key(&entry.id) {
            return Err("La biblioteca alcanzó el límite de 4096 juegos.".into());
        }
        let value = serde_json::to_vec(&entry).map_err(display)?;
        let transaction = self.db.begin_write().map_err(display)?;
        transaction
            .open_table(CATALOG)
            .map_err(display)?
            .insert(entry.id.as_str(), value.as_slice())
            .map_err(display)?;
        transaction.commit().map_err(display)?;
        self.entries.insert(entry.id.clone(), entry);
        Ok(())
    }

    pub fn remove(&mut self, id: &str) -> Result<()> {
        let transaction = self.db.begin_write().map_err(display)?;
        transaction
            .open_table(CATALOG)
            .map_err(display)?
            .remove(id)
            .map_err(display)?;
        transaction.commit().map_err(display)?;
        self.entries.remove(id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_paths(test: &Path) -> Paths {
        Paths::isolated(test)
    }

    #[test]
    fn battery_preserves_history_and_rejects_different_size() {
        let dir = tempfile::tempdir().unwrap();
        let paths = test_paths(dir.path());
        paths.prepare().unwrap();
        let id = "a".repeat(64);
        for value in 0..4 {
            paths.write_battery(&id, &[value]).unwrap();
        }
        assert!(paths.write_battery(&id, &[1, 2]).is_err());
        assert_eq!(paths.read_battery(&id).unwrap().unwrap(), [3]);
        for n in 1..=3 {
            assert_eq!(
                fs::read(paths.data.join(format!("backups/{id}.{n}.sav"))).unwrap(),
                [3 - n]
            );
        }
    }

    #[test]
    fn battery_rotates_bak_snapshots_and_preserves_primary_on_backup_error() {
        let dir = tempfile::tempdir().unwrap();
        let paths = test_paths(dir.path());
        paths.prepare().unwrap();
        let id = "b".repeat(64);

        paths.write_battery(&id, &[10]).unwrap();
        paths.write_battery(&id, &[10]).unwrap();
        assert!(!paths.data.join(format!("saves/{id}.sav.bak1")).exists());

        for value in [20u8, 30, 40, 50] {
            paths.write_battery(&id, &[value]).unwrap();
        }

        assert_eq!(paths.read_battery(&id).unwrap().unwrap(), [50]);
        assert_eq!(
            fs::read(paths.data.join(format!("saves/{id}.sav.bak1"))).unwrap(),
            [40]
        );
        assert_eq!(
            fs::read(paths.data.join(format!("saves/{id}.sav.bak2"))).unwrap(),
            [30]
        );
        assert_eq!(
            fs::read(paths.data.join(format!("saves/{id}.sav.bak3"))).unwrap(),
            [20]
        );
        assert!(!paths.data.join(format!("saves/{id}.sav.bak4")).exists());

        // Blocking a backup path must not prevent updating the primary .sav.
        let blocked = paths.data.join(format!("saves/{id}.sav.bak2"));
        fs::remove_file(&blocked).unwrap();
        fs::create_dir(&blocked).unwrap();
        paths.write_battery(&id, &[60]).unwrap();
        assert_eq!(paths.read_battery(&id).unwrap().unwrap(), [60]);
    }

    #[test]
    fn catalog_removal_keeps_source_and_battery() {
        let dir = tempfile::tempdir().unwrap();
        let paths = test_paths(dir.path());
        let mut catalog = Catalog::open(&paths).unwrap();
        let entry = Entry {
            id: "c".repeat(64),
            title: "Test".into(),
            console: crabmon_emulation::Console::Gb,
            path: dir.path().join("test.gb"),
            favorite: true,
            play_seconds: 7,
            last_played: Some(4),
            generation: None,
            cover: None,
            cover_revision: 0,
        };
        fs::write(&entry.path, [1, 2]).unwrap();
        catalog.upsert(entry.clone()).unwrap();
        paths.write_battery(&entry.id, &[3]).unwrap();
        drop(catalog);
        let mut catalog = Catalog::open(&paths).unwrap();
        assert_eq!(catalog.get(&entry.id).unwrap().play_seconds, 7);
        catalog.remove(&entry.id).unwrap();
        assert!(catalog.get(&entry.id).is_err());
        assert_eq!(fs::read(entry.path).unwrap(), [1, 2]);
        assert_eq!(paths.read_battery(&entry.id).unwrap().unwrap(), [3]);
    }

    struct FakeCore {
        version: &'static str,
        state: Vec<u8>,
    }

    impl EmulatorCore for FakeCore {
        fn run_frame(&mut self) {}
        fn frames(&self) -> &[VideoFrame] {
            &[]
        }
        fn drain_audio(&mut self, _output: &mut Vec<[f32; 2]>) {}
        fn sample_rate(&self) -> u32 {
            48_000
        }
        fn set_input(&mut self, _input: crabmon_emulation::Input) {}
        fn capabilities(&self) -> crabmon_emulation::Capabilities {
            crabmon_emulation::Capabilities {
                battery: false,
                states: true,
                rtc: false,
            }
        }
        fn console(&self) -> crabmon_emulation::Console {
            crabmon_emulation::Console::Gb
        }
        fn id(&self) -> &'static str {
            "fake"
        }
        fn version(&self) -> &'static str {
            self.version
        }
        fn fps(&self) -> f64 {
            60.0
        }
        fn battery_save(
            &mut self,
        ) -> std::result::Result<Option<Vec<u8>>, crabmon_emulation::CoreError> {
            Ok(None)
        }
        fn restore_battery(
            &mut self,
            _data: &[u8],
        ) -> std::result::Result<(), crabmon_emulation::CoreError> {
            Ok(())
        }
        fn save_state(&mut self) -> std::result::Result<Vec<u8>, crabmon_emulation::CoreError> {
            Ok(self.state.clone())
        }
        fn load_state(
            &mut self,
            data: &[u8],
        ) -> std::result::Result<(), crabmon_emulation::CoreError> {
            self.state = data.to_vec();
            Ok(())
        }
    }

    #[test]
    fn save_state_overwrites_corrupted_and_older_version_slots() {
        let dir = tempfile::tempdir().unwrap();
        let paths = test_paths(dir.path());
        paths.prepare().unwrap();
        let entry = Entry {
            id: "d".repeat(64),
            title: "Test".into(),
            console: crabmon_emulation::Console::Gb,
            path: dir.path().join("test.gb"),
            favorite: false,
            play_seconds: 0,
            last_played: None,
            generation: None,
            cover: None,
            cover_revision: 0,
        };

        // 1. Overwrite a corrupted .crabstate file.
        let slot_path = paths.state_path(&entry, Some(1));
        fs::write(&slot_path, b"corrupted garbage bytes").unwrap();
        let mut v1 = FakeCore {
            version: "1.0.0",
            state: vec![1, 2, 3, 4],
        };
        paths.save_state(&mut v1, &entry, Some(1)).unwrap();

        // 2. Overwrite an older engine_version .crabstate file.
        let mut v2 = FakeCore {
            version: "2.0.0",
            state: vec![9, 8, 7, 6],
        };
        paths.save_state(&mut v2, &entry, Some(1)).unwrap();

        let mut loaded = FakeCore {
            version: "2.0.0",
            state: Vec::new(),
        };
        assert!(paths.load_state(&mut loaded, &entry, Some(1)).unwrap());
        assert_eq!(loaded.state, vec![9, 8, 7, 6]);
    }

    #[test]
    fn battery_allows_gba_eeprom_512_and_8192_resize_with_backup_rotation() {
        let dir = tempfile::tempdir().unwrap();
        let paths = test_paths(dir.path());
        paths.prepare().unwrap();
        let id = "e".repeat(64);

        let small = vec![0xAA; 512];
        let large = vec![0xBB; 8192];
        let small_next = vec![0xCC; 512];

        paths.write_battery(&id, &small).unwrap();
        paths.write_battery(&id, &large).unwrap();
        assert_eq!(paths.read_battery(&id).unwrap().unwrap(), large);
        assert_eq!(
            fs::read(paths.data.join(format!("saves/{id}.sav.bak1"))).unwrap(),
            small
        );
        assert_eq!(
            fs::read(paths.data.join(format!("backups/{id}.1.sav"))).unwrap(),
            small
        );

        paths.write_battery(&id, &small_next).unwrap();
        assert_eq!(paths.read_battery(&id).unwrap().unwrap(), small_next);
        assert_eq!(
            fs::read(paths.data.join(format!("saves/{id}.sav.bak1"))).unwrap(),
            large
        );
        assert_eq!(
            fs::read(paths.data.join(format!("saves/{id}.sav.bak2"))).unwrap(),
            small
        );
    }
}
