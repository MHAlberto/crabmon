use std::{
    env,
    ffi::{OsStr, OsString},
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Component, Path, PathBuf, Prefix},
    process::{self, Command, Stdio},
};

use crabmon_update::{configured_key, configured_repository, verify_manifest, verify_stream};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_SHARE_READ,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const MANIFEST: &str = "manifest.json";
const SIGNATURE: &str = "manifest.sig";
const INSTALLER: &str = "installer.exe";
const FILES: [&str; 3] = [MANIFEST, SIGNATURE, INSTALLER];

pub fn apply(path: PathBuf, parent: &OsStr) -> Result<()> {
    let repo = configured_repository().ok_or("Falta el repositorio oficial de CrabMon.")?;
    let key = configured_key()?;
    let parent = parent_pid(parent)?;
    let local =
        PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("Windows no proporcionó LOCALAPPDATA.")?);
    let cache = local.join("CrabMon").join("cache");
    let path = stage_path(&cache, &path)?;
    let (path, directories) = pin_directories(&local, &path)?;
    check_members(&path)?;
    let bytes = read_small(&path.join(MANIFEST), 32 * 1024)?;
    let sig = read_small(&path.join(SIGNATURE), 64)?;
    let manifest = verify_manifest(&bytes, &sig, &key, repo, env!("CARGO_PKG_VERSION"), false)?;

    let installer_path = path.join(INSTALLER);
    let mut installer = open_locked(&installer_path, false)?;
    if installer.metadata()?.len() != manifest.asset_size {
        return Err("El instalador no coincide con el tamaño firmado.".into());
    }
    verify_stream(&mut installer, io::sink(), &manifest, |_, _| true)?;
    validate_pe(&mut installer)?;
    native::wait_for_parent(parent, 45_000)?;
    check_members(&path)?;
    let status = Command::new(installer_path)
        .current_dir(native::system_directory()?)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    drop(installer);
    if status.success() {
        for filename in FILES {
            // The stage and its ancestors remain pinned while removing its known files.
            let _ = fs::remove_file(path.join(filename));
        }
        drop(directories);
        let _ = fs::remove_dir(path);
        Ok(())
    } else {
        Err(format!("El instalador terminó con el código {status}.").into())
    }
}

fn parent_pid(value: &OsStr) -> Result<u32> {
    let pid = value
        .to_str()
        .filter(|s| !s.is_empty() && s.len() <= 10 && s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|&pid| pid != 0 && pid != process::id());
    pid.ok_or_else(|| "El identificador del proceso de CrabMon es inválido.".into())
}

fn stage_path(cache: &Path, requested: &Path) -> Result<PathBuf> {
    let leaf = requested
        .file_name()
        .and_then(OsStr::to_str)
        .ok_or("Ruta temporal inválida.")?;
    let tail = leaf
        .strip_prefix("update-")
        .ok_or("Nombre de actualización inválido.")?;
    if tail.is_empty()
        || tail.len() > 57
        || !tail.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err("Nombre de actualización inválido.".into());
    }
    let path = cache.join(leaf);
    if requested != path || !path.is_absolute() {
        return Err("La actualización no está en la caché local de CrabMon.".into());
    }
    Ok(path)
}

fn pin_directories(base: &Path, path: &Path) -> Result<(PathBuf, Vec<File>)> {
    let relative = path.strip_prefix(base)?;
    let mut directory = fs::canonicalize(base)?;
    if !matches!(directory.components().next(),
        Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
    {
        return Err("La ruta de actualización requiere una unidad local.".into());
    }
    let mut guards = vec![open_locked(&directory, true)?];
    for component in relative.components() {
        let Component::Normal(part) = component else {
            return Err("Componente de ruta temporal inválido.".into());
        };
        let part_text = part.to_string_lossy();
        if part_text.contains(':') || part_text.ends_with(['.', ' ']) {
            return Err("Componente de ruta temporal inválido.".into());
        }
        directory.push(part);
        guards.push(open_locked(&directory, true)?);
    }
    Ok((directory, guards))
}

fn open_locked(path: &Path, directory: bool) -> Result<File> {
    let flags = FILE_FLAG_OPEN_REPARSE_POINT
        | if directory {
            FILE_FLAG_BACKUP_SEMANTICS
        } else {
            0
        };
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(flags)
        .open(path)
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))?;
    let meta = file.metadata()?;
    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || if directory {
            !meta.is_dir()
        } else {
            !meta.is_file()
        }
    {
        return Err("La actualización contiene un enlace o un archivo inesperado.".into());
    }
    Ok(file)
}

fn check_members(path: &Path) -> Result<()> {
    let allowed = FILES.map(OsString::from);
    for entry in fs::read_dir(path)? {
        if !allowed.contains(&entry?.file_name()) {
            return Err("El directorio de actualización contiene archivos inesperados.".into());
        }
    }
    Ok(())
}

fn read_small(path: &Path, max: u64) -> Result<Vec<u8>> {
    let file = open_locked(path, false)?;
    let mut result = Vec::new();
    file.take(max + 1).read_to_end(&mut result)?;
    if result.len() as u64 > max {
        return Err("Los metadatos firmados superan el límite de tamaño.".into());
    }
    Ok(result)
}

fn validate_pe(file: &mut (impl Read + Seek)) -> Result<()> {
    const BAD_PE: &str = "El instalador firmado no es un ejecutable PE de Windows x64.";
    file.seek(SeekFrom::Start(0))?;
    let mut dos = [0; 64];
    file.read_exact(&mut dos)?;
    let offset = u32::from_le_bytes(dos[60..64].try_into()?);
    if !dos.starts_with(b"MZ") || !(64..=1024 * 1024).contains(&offset) {
        return Err(BAD_PE.into());
    }
    file.seek(SeekFrom::Start(u64::from(offset)))?;
    let mut header = [0; 26];
    file.read_exact(&mut header)?;
    let machine = u16::from_le_bytes(header[4..6].try_into()?);
    let opt_size = u16::from_le_bytes(header[20..22].try_into()?);
    let flags = u16::from_le_bytes(header[22..24].try_into()?);
    let magic = u16::from_le_bytes(header[24..26].try_into()?);
    if !header.starts_with(b"PE\0\0")
        || machine != 0x8664
        || opt_size < 2
        || flags & 0x2002 != 0x0002
        || magic != 0x020b
    {
        return Err(BAD_PE.into());
    }
    Ok(())
}

pub use native::show_error;

#[allow(unsafe_code)]
mod native {
    use std::{
        ffi::OsString,
        io,
        os::windows::{ffi::OsStringExt, io::FromRawHandle},
        path::PathBuf,
        ptr,
    };

    use windows_sys::Win32::{
        Foundation::{ERROR_INVALID_PARAMETER, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
        UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
    };

    pub fn wait_for_parent(pid: u32, timeout_ms: u32) -> io::Result<()> {
        // Request only the right required by WaitForSingleObject. The handle is not inherited.
        let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
        if handle.is_null() {
            let error = io::Error::last_os_error();
            return if error.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32) {
                Ok(())
            } else {
                Err(error)
            };
        }
        // OpenProcess returned a valid owning handle. Close it after the single wait.
        let _process = unsafe { std::os::windows::io::OwnedHandle::from_raw_handle(handle) };
        // The owned process handle above remains open for this call.
        match unsafe { WaitForSingleObject(handle, timeout_ms) } {
            WAIT_OBJECT_0 => Ok(()),
            WAIT_TIMEOUT => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "CrabMon sigue abierto. No se inició el instalador.",
            )),
            WAIT_FAILED => Err(io::Error::last_os_error()),
            _ => Err(io::Error::other("Resultado de espera inesperado.")),
        }
    }

    pub fn system_directory() -> io::Result<PathBuf> {
        // A fixed buffer exceeding MAX_PATH permits the system path and its terminating NUL.
        let mut buffer = [0u16; 1024];
        let len = unsafe {
            windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
                buffer.as_mut_ptr(),
                buffer.len() as u32,
            )
        } as usize;
        if len == 0 {
            return Err(io::Error::last_os_error());
        }
        if len >= buffer.len() {
            return Err(io::Error::other(
                "Ruta del sistema de Windows demasiado larga.",
            ));
        }
        Ok(PathBuf::from(OsString::from_wide(&buffer[..len])))
    }

    pub fn show_error(message: &str) {
        let wide = |s: &str| {
            s.encode_utf16()
                .filter(|&c| c != 0)
                .chain(Some(0))
                .collect::<Vec<_>>()
        };
        let title = wide("CrabMon · Actualización");
        let message = wide(message);
        // The owned buffers are NUL-terminated and remain valid through the modal call.
        unsafe {
            MessageBoxW(
                ptr::null_mut(),
                message.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR,
            )
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_one_safe_child_of_the_configured_cache() {
        let root = Path::new(r"C:\CrabMon\cache");
        assert!(stage_path(root, &root.join("update-TempABC")).is_ok());
        for path in [
            root.join(r"../update-Test"),
            root.join(r"other/update-Test"),
            root.join("update-Abc:stream"),
            root.join("update-"),
            root.join("update-Test."),
            PathBuf::from(r"D:\CrabMon\cache\update-Test"),
        ] {
            assert!(stage_path(root, &path).is_err(), "{}", path.display());
        }
    }

    #[test]
    fn verifies_image_type_and_rejects_a_dll() {
        let mut image = vec![0; 90];
        image[..2].copy_from_slice(b"MZ");
        image[60] = 64;
        image[64..70].copy_from_slice(b"PE\0\0\x64\x86");
        image[84] = 2;
        image[86] = 2;
        image[88..90].copy_from_slice(&[0x0b, 0x02]);
        assert!(validate_pe(&mut io::Cursor::new(&image)).is_ok());
        image[87] = 0x20;
        assert!(validate_pe(&mut io::Cursor::new(&image)).is_err());
        assert!(validate_pe(&mut io::Cursor::new(&image[..65])).is_err());
    }

    #[test]
    fn file_share_rejects_write_and_delete_until_verifier_releases_handle() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(INSTALLER);
        fs::write(&path, b"good").unwrap();
        let guard = open_locked(&path, false).unwrap();
        assert!(fs::write(&path, b"bad").is_err());
        assert!(fs::remove_file(&path).is_err());
        drop(guard);
        assert_eq!(fs::read(&path).unwrap(), b"good");
        assert!(fs::remove_file(&path).is_ok());
    }

    #[test]
    fn windows_loads_the_locked_executable_without_write_access() {
        let folder = tempfile::tempdir().unwrap();
        let stage = folder.path().join("update-Test");
        fs::create_dir(&stage).unwrap();
        let path = stage.join(INSTALLER);
        fs::copy(env::current_exe().unwrap(), &path).unwrap();
        let (stage, directories) = pin_directories(folder.path(), &stage).unwrap();
        let path = stage.join(INSTALLER);
        let mut guard = open_locked(&path, false).unwrap();
        validate_pe(&mut guard).unwrap();
        let status = Command::new(&path)
            .arg("--list")
            .current_dir(native::system_directory().unwrap())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        assert!(fs::remove_file(&path).is_err());
        drop(guard);
        assert!(fs::remove_file(&path).is_ok());
        drop(directories);
    }

    #[test]
    fn waits_for_running_process_to_exit() {
        let shell = native::system_directory().unwrap().join("cmd.exe");
        let mut child = Command::new(shell)
            .args(["/d", "/c", "pause"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        let waiting = native::wait_for_parent(pid, 0);
        drop(child.stdin.take());
        assert!(native::wait_for_parent(pid, 5_000).is_ok());
        child.wait().unwrap();
        assert_eq!(waiting.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(native::wait_for_parent(pid, 0).is_ok());
    }
}
