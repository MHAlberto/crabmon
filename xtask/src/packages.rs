use std::{
    env,
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    process::Command,
};

use semver::Version;
use serde::Serialize;
use sha2::{Digest, Sha256};
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{Result, command, notices, pages::check_repository};

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
const EXE: &str = "CrabMon.exe";
const UPDATER: &str = "CrabMonUpdater.exe";
const MARKER: &str = "CrabMon.portable";
const NOTICES: &str = "THIRD_PARTY_NOTICES.txt";
const SUMS: &str = "SHA256SUMS.txt";
const MANIFEST: &str = "update-manifest.json";
const SIGNATURE: &str = "update-manifest.sig";

pub(crate) fn installer_name(version: &str) -> String {
    format!("CrabMon-Setup-{version}-win-x64.exe")
}

pub(crate) fn portable_name(version: &str) -> String {
    format!("CrabMon-Portable-{version}-win-x64.zip")
}

pub(crate) fn check_tag(tag: &str) -> Result<()> {
    let expected = format!("v{VERSION}");
    if tag != expected
        || !Version::parse(VERSION)?.pre.is_empty()
        || !Version::parse(VERSION)?.build.is_empty()
    {
        return Err(format!("Expected stable workspace tag {expected}, got {tag}").into());
    }
    Ok(())
}

pub(crate) fn package_windows(
    root: &Path,
    exe: &Path,
    iscc: &Path,
    updater: Option<&Path>,
    signing: Option<&Authenticode<'_>>,
) -> Result<()> {
    check_tag(&format!("v{VERSION}"))?;
    check_pe(exe, true)?;
    let iscc = iscc.canonicalize()?;
    let tools_stage = root.join("target");
    fs::create_dir_all(&tools_stage)?;
    let work = tempfile::Builder::new()
        .prefix("crabmon-package-")
        .tempdir_in(tools_stage)?;
    let stage = work.path();

    fs::copy(exe, stage.join(EXE))?;
    if let Some(updater) = updater {
        check_pe(updater, false)?;
        fs::copy(updater, stage.join(UPDATER))?;
    }
    if let Some(signing) = signing {
        signing.sign(&stage.join(EXE))?;
        if updater.is_some() {
            signing.sign(&stage.join(UPDATER))?;
        }
    }
    fs::copy(root.join("LICENSE"), stage.join("LICENSE.txt"))?;
    notices::write(root, &stage.join(NOTICES), updater.is_some())?;
    fs::copy(
        root.join("packaging/windows/portable/README.txt"),
        stage.join("README.txt"),
    )?;
    File::create(stage.join(MARKER))?;

    let mut compiler = Command::new(iscc);
    compiler
        .arg("--no-ide-signtools")
        .arg(format!("/DAppVersion={VERSION}"))
        .arg(format!("/DStageDir={}", stage.display()))
        .arg(format!("/O{}", stage.display()));
    if let Some(signing) = signing {
        compiler
            .arg("/DCrabMonAuthenticode")
            .arg(signing.inno_tool());
    }
    command(compiler.arg(root.join("packaging/windows/installer.iss")))?;
    let installer = installer_name(VERSION);
    check_pe(&stage.join(&installer), true)?;
    if let Some(signing) = signing {
        signing.verify(&stage.join(&installer))?;
    }

    let portable = portable_name(VERSION);
    let mut zip = ZipWriter::new(File::create(stage.join(&portable))?);
    for name in [EXE, MARKER, "LICENSE.txt", NOTICES, "README.txt"] {
        let path = stage.join(name);
        zip.start_file(
            name,
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
        )?;
        io::copy(&mut File::open(path)?, &mut zip)?;
    }
    zip.finish()?;
    check_portable(stage, &portable)?;

    let dist = root.join("dist");
    fs::create_dir_all(&dist)?;
    for name in [EXE, installer.as_str(), portable.as_str(), NOTICES] {
        fs::copy(stage.join(name), dist.join(name))?;
    }
    hash_release(&dist)?;
    println!("Windows packages created in {}", dist.display());
    Ok(())
}

pub(crate) struct Authenticode<'a> {
    tool: PathBuf,
    thumbprint: &'a str,
    timestamp_url: &'a str,
}

impl<'a> Authenticode<'a> {
    pub(crate) fn new(tool: &Path, thumbprint: &'a str, timestamp_url: &'a str) -> Result<Self> {
        let tool = fs::canonicalize(tool)?;
        let tool_path = tool.to_str().ok_or("SignTool path must be Unicode")?;
        if !tool.is_file()
            || !tool
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("signtool.exe"))
            || tool_path.contains(['"', '$', '%', '\r', '\n'])
        {
            return Err("Expected a Windows SDK SignTool executable path".into());
        }
        if thumbprint.len() != 40 || !thumbprint.bytes().all(|part| part.is_ascii_hexdigit()) {
            return Err("Expected a 40-hex-digit certificate thumbprint".into());
        }
        if !timestamp_url
            .strip_prefix("https://")
            .is_some_and(|suffix| {
                !suffix.is_empty()
                    && suffix
                        .bytes()
                        .all(|part| part.is_ascii_alphanumeric() || b".-_/:".contains(&part))
            })
        {
            return Err("Expected an HTTPS RFC 3161 timestamp server address".into());
        }
        Ok(Self {
            tool,
            thumbprint,
            timestamp_url,
        })
    }

    fn sign(&self, file: &Path) -> Result<()> {
        command(
            Command::new(&self.tool)
                .args([
                    "sign",
                    "/sha1",
                    self.thumbprint,
                    "/fd",
                    "SHA256",
                    "/tr",
                    self.timestamp_url,
                    "/td",
                    "SHA256",
                ])
                .arg(file),
        )?;
        self.verify(file)
    }

    fn verify(&self, file: &Path) -> Result<()> {
        command(
            Command::new(&self.tool)
                .args(["verify", "/pa", "/v", "/tw"])
                .arg(file),
        )
    }

    fn inno_tool(&self) -> String {
        format!(
            "--signtool=crabmon=$q{}$q sign /sha1 {} /fd SHA256 /tr {} /td SHA256 $f",
            self.tool.display(),
            self.thumbprint,
            self.timestamp_url,
        )
    }
}

fn check_pe(path: &Path, gui: bool) -> Result<()> {
    let mut file = File::open(path)?;
    let mut dos = [0; 64];
    file.read_exact(&mut dos)?;
    let pe_offset = u32::from_le_bytes(dos[60..64].try_into()?);
    file.seek(SeekFrom::Start(u64::from(pe_offset)))?;
    let mut pe = [0; 94];
    file.read_exact(&mut pe)?;
    let valid = dos.starts_with(b"MZ")
        && pe.starts_with(b"PE\0\0")
        && pe[4..6] == [0x64, 0x86]
        && pe[24..26] == [0x0b, 0x02]
        && (!gui || pe[92..94] == [0x02, 0x00]);
    if !valid {
        return Err(format!(
            "Invalid x64 Windows {} executable: {}",
            if gui { "GUI" } else { "PE" },
            path.display()
        )
        .into());
    }
    Ok(())
}

fn check_portable(root: &Path, filename: &str) -> Result<()> {
    let archive = File::open(root.join(filename))?;
    if archive.metadata()?.len() > 128 * 1024 * 1024 {
        return Err("Portable archive exceeds the package size limit".into());
    }
    let mut zip = ZipArchive::new(archive)?;
    let names = zip
        .file_names_raw()
        .collect::<std::collections::BTreeSet<_>>();
    let required = [EXE, MARKER, "LICENSE.txt", NOTICES, "README.txt"];
    if zip.len() != required.len()
        || required
            .into_iter()
            .any(|name| !names.contains(name.as_bytes()))
    {
        return Err("Unexpected portable archive contents".into());
    }
    if zip.by_name(MARKER)?.size() != 0 {
        return Err("Malformed portable marker".into());
    }
    for name in [EXE, NOTICES] {
        let mut dist_file = File::open(root.join(name))?;
        let entry = zip.by_name(name)?;
        let expected = dist_file.metadata()?.len();
        if entry.size() != expected || !entry.is_file() {
            return Err(format!("Portable archive has an unexpected entry for {name}").into());
        }
        let bundled = digest_reader(&mut entry.take(expected + 1))?;
        let dist = digest_reader(&mut dist_file)?;
        if bundled != dist {
            return Err(format!("Portable archive mismatch for {name}").into());
        }
    }
    Ok(())
}

fn expected_sums(root: &Path) -> Result<String> {
    let mut names = vec![
        EXE.to_owned(),
        installer_name(VERSION),
        portable_name(VERSION),
        NOTICES.to_owned(),
    ];
    let manifest = root.join(MANIFEST).is_file();
    let signature = root.join(SIGNATURE).is_file();
    if manifest != signature || (signature && root.join(SIGNATURE).metadata()?.len() != 64) {
        return Err("A release must include a complete signed manifest or omit both files".into());
    }
    if signature {
        names.extend([MANIFEST.to_owned(), SIGNATURE.to_owned()]);
    }
    if root.join("SBOM.spdx.json").is_file() {
        names.push("SBOM.spdx.json".to_owned());
    }
    names.sort();
    let mut sums = String::new();
    for name in names {
        let sha = digest_reader(&mut File::open(root.join(&name))?)?;
        sums.push_str(&format!("{sha}  {name}\n"));
    }
    Ok(sums)
}

pub(crate) fn hash_release(root: &Path) -> Result<()> {
    fs::write(root.join(SUMS), expected_sums(root)?)?;
    Ok(())
}

pub(crate) fn verify_release(root: &Path) -> Result<()> {
    check_pe(&root.join(EXE), true)?;
    check_pe(&root.join(installer_name(VERSION)), true)?;
    check_portable(root, &portable_name(VERSION))?;
    if fs::read_to_string(root.join(SUMS))? != expected_sums(root)? {
        return Err("Release SHA-256 list does not match artifacts".into());
    }
    println!("Release checksums, Windows architecture and portable layout verified");
    Ok(())
}

fn digest_reader(input: &mut impl Read) -> Result<String> {
    let mut hasher = Sha256::new();
    io::copy(input, &mut hasher)?;
    Ok(format!("{:x}", hasher.finalize()))
}

#[derive(Serialize)]
struct UpdateManifest<'a> {
    version: &'a str,
    channel: &'a str,
    platform: &'a str,
    architecture: &'a str,
    asset_url: String,
    asset_size: u64,
    sha256: String,
    release_date: &'a str,
    key_id: &'a str,
    minimum_compatible_version: &'a str,
    portable: bool,
}

pub(crate) fn write_update_manifest(
    root: &Path,
    repository: &str,
    release_date: &str,
) -> Result<()> {
    check_repository(repository)?;
    let public_key = env::var("CRABMON_UPDATE_PUBLIC_KEY")?;
    if public_key.len() != 64 || !public_key.bytes().all(|part| part.is_ascii_hexdigit()) {
        return Err("Expected CRABMON_UPDATE_PUBLIC_KEY with 64 hex digits".into());
    }
    let mut raw_key = [0; 32];
    for (i, output) in raw_key.iter_mut().enumerate() {
        *output = u8::from_str_radix(&public_key[i * 2..i * 2 + 2], 16)?;
    }
    let key_hash = format!("{:x}", Sha256::digest(raw_key));
    let installer = installer_name(VERSION);
    let mut asset = File::open(root.join(&installer))?;
    let manifest = UpdateManifest {
        version: VERSION,
        channel: "stable",
        platform: "windows",
        architecture: "x86_64",
        asset_url: format!(
            "https://github.com/{repository}/releases/download/v{VERSION}/{installer}"
        ),
        asset_size: asset.metadata()?.len(),
        sha256: digest_reader(&mut asset)?,
        release_date,
        key_id: &key_hash[..16],
        minimum_compatible_version: "0.1.0",
        portable: false,
    };
    fs::write(root.join(MANIFEST), serde_json::to_vec_pretty(&manifest)?)?;
    Ok(())
}
