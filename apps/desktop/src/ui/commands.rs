use crate::services::{Settings, Snapshot};
use eframe::egui::{Key, Modifiers};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Command {
    Open,
    Import,
    Folder,
    Library,
    Resume,
    Palette,
    Shortcuts,
    Controls,
    View,
    Save,
    Slot,
    Load,
    Recovery,
    Screen,
    Zen,
    Fullscreen,
    Screenshot,
    Speed,
    Pause,
    Theme,
    Updates,
    Settings,
    Reset,
    Quit,
}

pub(super) struct Spec {
    pub command: Command,
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub category: &'static str,
    pub shortcut: Option<&'static str>,
    pub fixed: bool,
    pub confirms: bool,
}

macro_rules! spec {
    ($command:ident, $id:literal, $label:literal, $description:literal, $category:literal, $shortcut:expr) => {
        Spec {
            command: Command::$command,
            id: $id,
            label: $label,
            description: $description,
            category: $category,
            shortcut: $shortcut,
            fixed: matches!(Command::$command, Command::Zen),
            confirms: matches!(Command::$command, Command::Reset),
        }
    };
}

pub(super) const SPECS: &[Spec] = &[
    spec!(
        Open,
        "open",
        "Abrir ROM",
        "Importar y ejecutar un archivo",
        "Biblioteca",
        Some("Ctrl+O")
    ),
    spec!(
        Import,
        "import",
        "Importar ROMs",
        "Añadir uno o varios archivos a la biblioteca",
        "Biblioteca",
        None
    ),
    spec!(
        Folder,
        "import_folder",
        "Importar carpeta",
        "Añadir ROMs de una carpeta",
        "Biblioteca",
        Some("Ctrl+Shift+O")
    ),
    spec!(
        Library,
        "library",
        "Biblioteca",
        "Volver a la colección",
        "Biblioteca",
        Some("Ctrl+L")
    ),
    spec!(
        Resume,
        "resume",
        "Continuar última sesión",
        "Abrir el último juego de la biblioteca",
        "Biblioteca",
        None
    ),
    spec!(
        Palette,
        "palette",
        "Paleta de comandos",
        "Buscar y ejecutar acciones",
        "Aplicación",
        Some("Ctrl+Shift+P")
    ),
    spec!(
        Shortcuts,
        "shortcuts",
        "Todos los atajos",
        "Consultar los atajos de la aplicación",
        "Aplicación",
        Some("F1")
    ),
    spec!(
        Controls,
        "controls",
        "Controles",
        "Configurar el teclado de juego y comprobar el mando",
        "Partida",
        None
    ),
    spec!(
        View,
        "view",
        "Cambiar modo visual",
        "Alternar entre el reproductor estándar y estudio",
        "Vista",
        Some("F2")
    ),
    spec!(
        Save,
        "save",
        "Guardar estado",
        "Guardar en la ranura activa",
        "Guardados",
        Some("F5")
    ),
    spec!(
        Slot,
        "slot",
        "Seleccionar ranura",
        "Elegir una ranura de guardado",
        "Guardados",
        Some("F6")
    ),
    spec!(
        Load,
        "load",
        "Cargar estado",
        "Restaurar el estado de la ranura activa",
        "Guardados",
        Some("F8")
    ),
    spec!(
        Recovery,
        "recovery",
        "Cargar recuperación",
        "Restaurar el punto de recuperación de este juego",
        "Guardados",
        None
    ),
    spec!(
        Screen,
        "screen",
        "Cambiar pantalla",
        "Cambiar la pantalla principal en un juego con varias pantallas",
        "Vista",
        Some("F9")
    ),
    spec!(
        Zen,
        "zen",
        "Modo Zen",
        "Mostrar solo el juego. F10 recupera la interfaz",
        "Vista",
        Some("F10")
    ),
    spec!(
        Fullscreen,
        "fullscreen",
        "Pantalla completa",
        "Mostrar solo el juego a pantalla completa. F11 restaura la ventana",
        "Vista",
        Some("F11")
    ),
    spec!(
        Screenshot,
        "screenshot",
        "Captura de pantalla",
        "Guardar el fotograma actual",
        "Partida",
        Some("F12")
    ),
    spec!(
        Speed,
        "speed",
        "Aceleración",
        "Alternar entre la velocidad normal y 2×",
        "Partida",
        Some("Tab")
    ),
    spec!(
        Pause,
        "pause",
        "Pausar o reanudar",
        "Alternar el estado de la partida",
        "Partida",
        Some("Escape")
    ),
    spec!(
        Theme,
        "theme",
        "Cambiar tema",
        "Alternar entre el tema del sistema, claro y oscuro",
        "Aplicación",
        Some("Ctrl+T")
    ),
    spec!(
        Updates,
        "updates",
        "Buscar actualizaciones",
        "Consultar la versión publicada en GitHub",
        "Aplicación",
        Some("Ctrl+U")
    ),
    spec!(
        Settings,
        "settings",
        "Configuración",
        "Cambiar preferencias y controles",
        "Aplicación",
        Some("Ctrl+Comma")
    ),
    spec!(
        Reset,
        "reset",
        "Reiniciar juego",
        "Volver al inicio del juego",
        "Partida",
        Some("Ctrl+R")
    ),
    spec!(
        Quit,
        "quit",
        "Salir",
        "Guardar la partida y cerrar CrabMon",
        "Aplicación",
        Some("Ctrl+Q")
    ),
];

pub(super) fn spec(command: Command) -> &'static Spec {
    SPECS
        .iter()
        .find(|spec| spec.command == command)
        .expect("registered command")
}

impl Command {
    pub fn enabled(self, snap: &Snapshot, frame_count: usize) -> bool {
        let playing = snap.playing.is_some();
        match self {
            Self::Resume => {
                !snap.busy && snap.entries.iter().any(|entry| entry.last_played.is_some())
            }
            Self::Library => playing && !snap.busy,
            Self::Save | Self::Slot | Self::Load | Self::Recovery => {
                playing && snap.capabilities.states && !snap.busy
            }
            Self::Screen => playing && frame_count > 1,
            Self::Screenshot => playing && frame_count > 0,
            Self::Zen | Self::View | Self::Speed | Self::Pause | Self::Reset => {
                playing && !snap.busy
            }
            Self::Open | Self::Import | Self::Folder => !snap.busy,
            _ => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Chord {
    pub key: Key,
    pub mods: Modifiers,
}

impl Chord {
    pub fn parse(value: &str) -> Option<Self> {
        let mut parts = value.split('+').peekable();
        let mut mods = Modifiers::NONE;
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                let key = Key::from_name(part)?;
                return Some(Self { key, mods });
            }
            match part {
                "Ctrl" => mods.ctrl = true,
                "Alt" => mods.alt = true,
                "Shift" => mods.shift = true,
                "Cmd" => mods.mac_cmd = true,
                _ => return None,
            }
        }
        None
    }

    pub fn from_event(key: Key, mods: Modifiers) -> Self {
        Self {
            key,
            mods: Modifiers {
                command: false,
                ..mods
            },
        }
    }

    pub fn storage(self) -> String {
        self.format(self.key.name(), "+")
    }

    pub fn label(self) -> String {
        self.format(key_label(self.key), " + ")
    }

    pub fn navigates_text(self) -> bool {
        !self.mods.ctrl && !self.mods.alt && !self.mods.mac_cmd && !is_function(self.key)
    }

    fn format(self, key: &str, separator: &str) -> String {
        let mut words = Vec::with_capacity(5);
        for (held, name) in [
            (self.mods.ctrl, "Ctrl"),
            (self.mods.alt, "Alt"),
            (self.mods.shift, "Shift"),
            (self.mods.mac_cmd, "Cmd"),
        ] {
            if held {
                words.push(name);
            }
        }
        words.push(key);
        words.join(separator)
    }
}

pub(super) fn is_function(key: Key) -> bool {
    key.name()
        .strip_prefix('F')
        .is_some_and(|suffix| !suffix.is_empty())
}

pub(super) fn key_label(key: Key) -> &'static str {
    match key {
        Key::ArrowUp => "Arriba",
        Key::ArrowDown => "Abajo",
        Key::ArrowLeft => "Izquierda",
        Key::ArrowRight => "Derecha",
        Key::Escape => "Esc",
        Key::Space => "Espacio",
        _ => key.symbol_or_name(),
    }
}

impl Spec {
    pub fn binding(&self, settings: &Settings) -> Option<Chord> {
        if !self.fixed
            && let Some(saved) = settings.command_keys.get(self.id)
        {
            if saved.is_empty() {
                return None;
            }
            if let Some(chord) = Chord::parse(saved)
                && chord.key != Key::F10
                && (chord.key != Key::Escape || self.command == Command::Pause)
            {
                return Some(chord);
            }
        }
        self.shortcut.and_then(Chord::parse)
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum GameKey {
    Key(Key),
    RightShift,
}

impl GameKey {
    pub fn parse(value: &str) -> Option<Self> {
        if value == "RightShift" {
            Some(Self::RightShift)
        } else {
            Key::from_name(value).map(Self::Key)
        }
    }

    pub fn storage(self) -> &'static str {
        match self {
            Self::RightShift => "RightShift",
            Self::Key(key) => key.name(),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::RightShift => "Shift derecho",
            Self::Key(key) => key_label(key),
        }
    }
}

pub(super) struct Control {
    pub id: &'static str,
    pub label: &'static str,
    pub default: GameKey,
}

impl Control {
    pub fn binding(&self, settings: &Settings) -> GameKey {
        settings
            .game_keys
            .get(self.id)
            .and_then(|name| GameKey::parse(name))
            .filter(|key| !matches!(key, GameKey::Key(Key::F10 | Key::Escape)))
            .unwrap_or(self.default)
    }
}

pub(super) const CONTROLS: &[Control] = &[
    Control {
        id: "up",
        label: "Arriba",
        default: GameKey::Key(Key::ArrowUp),
    },
    Control {
        id: "down",
        label: "Abajo",
        default: GameKey::Key(Key::ArrowDown),
    },
    Control {
        id: "left",
        label: "Izquierda",
        default: GameKey::Key(Key::ArrowLeft),
    },
    Control {
        id: "right",
        label: "Derecha",
        default: GameKey::Key(Key::ArrowRight),
    },
    Control {
        id: "a",
        label: "A",
        default: GameKey::Key(Key::Z),
    },
    Control {
        id: "b",
        label: "B",
        default: GameKey::Key(Key::X),
    },
    Control {
        id: "l",
        label: "L",
        default: GameKey::Key(Key::Q),
    },
    Control {
        id: "r",
        label: "R",
        default: GameKey::Key(Key::E),
    },
    Control {
        id: "start",
        label: "Start",
        default: GameKey::Key(Key::Enter),
    },
    Control {
        id: "select",
        label: "Select",
        default: GameKey::RightShift,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_chords_round_trip_and_are_unique() {
        let settings = Settings::default();
        let mut seen = Vec::new();
        for binding in SPECS.iter().filter_map(|spec| spec.binding(&settings)) {
            assert_eq!(Chord::parse(&binding.storage()), Some(binding));
            assert!(!seen.contains(&binding));
            seen.push(binding);
        }
    }

    #[test]
    fn zen_keeps_its_recovery_key_in_a_legacy_settings_file() {
        let mut settings = Settings::default();
        settings.command_keys.insert("zen".into(), "F3".into());
        settings.command_keys.insert("pause".into(), "F10".into());
        assert_eq!(spec(Command::Zen).binding(&settings).unwrap().key, Key::F10);
        assert_eq!(
            spec(Command::Pause).binding(&settings).unwrap().key,
            Key::Escape
        );
    }
}
