use std::{
    io::{self, Read, Write},
    time::Duration,
};

use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use ureq::http::Uri;

const MAX_RELEASE_INFO: usize = 1024 * 1024;
const MAX_MANIFEST: usize = 32 * 1024;
pub const MAX_ASSET_SIZE: u64 = 128 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum UpdateError {
    #[error("Repositorio oficial inválido.")]
    Repository,
    #[error("Conexión a GitHub: {0}")]
    Network(String),
    #[error("Metadatos de actualización inválidos: {0}")]
    Metadata(&'static str),
    #[error("Firma Ed25519 inválida.")]
    Signature,
    #[error("Datos de descarga inválidos o incompletos.")]
    Asset,
    #[error("No hay clave pública de confianza configurada.")]
    Key,
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: String,
    pub notes: String,
    pub download_bytes: Option<u64>,
    pub release_url: String,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub version: String,
    pub channel: String,
    pub platform: String,
    pub architecture: String,
    pub asset_url: String,
    pub asset_size: u64,
    pub sha256: String,
    pub release_date: String,
    pub key_id: String,
    pub minimum_compatible_version: String,
    #[serde(default)]
    pub portable: bool,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    body: Option<String>,
    draft: bool,
    prerelease: bool,
    assets: Vec<GithubAsset>,
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    size: u64,
}

fn valid_repository(repo: &str) -> bool {
    repo.split_once('/').is_some_and(|(owner, name)| {
        let valid = |s: &str| {
            !s.is_empty()
                && s.len() <= 100
                && s != "."
                && s != ".."
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        };
        valid(owner) && valid(name)
    })
}

pub fn configured_repository() -> Option<&'static str> {
    let repository = option_env!("CRABMON_GITHUB_REPOSITORY").unwrap_or("MHAlberto/crabmon");
    valid_repository(repository).then_some(repository)
}

pub fn configured_key() -> Result<VerifyingKey, UpdateError> {
    let bytes = decode_hex(option_env!("CRABMON_UPDATE_PUBLIC_KEY").unwrap_or_default())
        .ok_or(UpdateError::Key)?;
    VerifyingKey::from_bytes(&bytes).map_err(|_| UpdateError::Key)
}

pub fn decode_hex<const N: usize>(source: &str) -> Option<[u8; N]> {
    if source.len() != N * 2 {
        return None;
    }
    let mut bytes = [0; N];
    let digit = |b| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    };
    for (pair, byte) in source.as_bytes().chunks_exact(2).zip(&mut bytes) {
        *byte = digit(pair[0])? << 4 | digit(pair[1])?;
    }
    Some(bytes)
}

pub fn key_id(key: &VerifyingKey) -> String {
    format!("{:x}", Sha256::digest(key.as_bytes()))[..16].to_owned()
}

fn version(value: &str) -> Result<Version, UpdateError> {
    Version::parse(value).map_err(|_| UpdateError::Metadata("versión SemVer"))
}

fn client() -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into()
}

fn download_client() -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(60)))
        .build()
        .into()
}

fn github_api_get(url: &str) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    client()
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", concat!("CrabMon/", env!("CARGO_PKG_VERSION")))
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()
}

fn read_json_body(mut response: ureq::http::Response<ureq::Body>) -> Result<Vec<u8>, UpdateError> {
    if response.status() != 200 {
        return Err(UpdateError::Network(format!("HTTP {}", response.status())));
    }
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_RELEASE_INFO as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_RELEASE_INFO {
        return Err(UpdateError::Metadata("respuesta demasiado grande"));
    }
    Ok(bytes)
}

fn release_info(repo: &str, available: &Version, release: GithubRelease) -> ReleaseInfo {
    let filename = format!("CrabMon-Setup-{available}-win-x64.exe");
    ReleaseInfo {
        version: available.to_string(),
        notes: release
            .body
            .unwrap_or_default()
            .chars()
            .take(16_384)
            .collect(),
        download_bytes: release
            .assets
            .iter()
            .find(|a| a.name == filename)
            .map(|a| a.size),
        release_url: format!("https://github.com/{repo}/releases/tag/v{available}"),
    }
}

fn select_best_release(
    repo: &str,
    current: &Version,
    releases: Vec<GithubRelease>,
) -> Option<ReleaseInfo> {
    let mut best: Option<(Version, GithubRelease)> = None;
    for release in releases {
        if release.draft {
            continue;
        }
        let Some(tag_version) = release.tag_name.strip_prefix('v') else {
            continue;
        };
        let Ok(available) = version(tag_version) else {
            continue;
        };
        if !available.build.is_empty() || available <= *current {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|(best_version, _)| available > *best_version)
        {
            best = Some((available, release));
        }
    }
    best.map(|(available, release)| release_info(repo, &available, release))
}

fn check_releases_fallback(
    repo: &str,
    current: &Version,
) -> Result<Option<ReleaseInfo>, UpdateError> {
    let response = match github_api_get(&format!(
        "https://api.github.com/repos/{repo}/releases?per_page=10"
    )) {
        Ok(response) => response,
        Err(ureq::Error::StatusCode(404)) => {
            return Err(UpdateError::Network(
                "GitHub no encontró un release público para este repositorio.".into(),
            ));
        }
        Err(err) => return Err(UpdateError::Network(err.to_string())),
    };
    let bytes = read_json_body(response)?;
    let releases: Vec<GithubRelease> =
        serde_json::from_slice(&bytes).map_err(|_| UpdateError::Metadata("respuesta GitHub"))?;
    Ok(select_best_release(repo, current, releases))
}

pub fn check_latest(repo: &str, installed: &str) -> Result<Option<ReleaseInfo>, UpdateError> {
    if !valid_repository(repo) {
        return Err(UpdateError::Repository);
    }
    let current = version(installed)?;
    let response = match github_api_get(&format!(
        "https://api.github.com/repos/{repo}/releases/latest"
    )) {
        Ok(response) => response,
        Err(ureq::Error::StatusCode(404)) => {
            return check_releases_fallback(repo, &current);
        }
        Err(err) => return Err(UpdateError::Network(err.to_string())),
    };
    let bytes = read_json_body(response)?;
    let release: GithubRelease =
        serde_json::from_slice(&bytes).map_err(|_| UpdateError::Metadata("respuesta GitHub"))?;
    let Some(tag_version) = release.tag_name.strip_prefix('v') else {
        return Err(UpdateError::Metadata("etiqueta del release"));
    };
    let available = version(tag_version)?;
    if release.draft
        || release.prerelease
        || !available.pre.is_empty()
        || !available.build.is_empty()
        || available <= current
    {
        return Ok(None);
    }
    Ok(Some(release_info(repo, &available, release)))
}

pub fn verify_manifest(
    bytes: &[u8],
    signed: &[u8],
    key: &VerifyingKey,
    repo: &str,
    installed: &str,
    portable: bool,
) -> Result<Manifest, UpdateError> {
    if bytes.len() > MAX_MANIFEST || !valid_repository(repo) {
        return Err(UpdateError::Metadata("origen o tamaño"));
    }
    let signature = Signature::from_slice(signed).map_err(|_| UpdateError::Signature)?;
    key.verify_strict(bytes, &signature)
        .map_err(|_| UpdateError::Signature)?;
    let manifest: Manifest = serde_json::from_slice(bytes)
        .map_err(|_| UpdateError::Metadata("campos del manifiesto"))?;
    let installed = version(installed)?;
    let candidate = version(&manifest.version)?;
    let minimum = version(&manifest.minimum_compatible_version)?;
    if manifest.key_id != key_id(key)
        || manifest.channel != "stable"
        || !candidate.pre.is_empty()
        || !candidate.build.is_empty()
        || candidate <= installed
        || minimum > installed
        || manifest.platform != "windows"
        || manifest.architecture != "x86_64"
        || portable != manifest.portable
        || manifest.asset_size == 0
        || manifest.asset_size > MAX_ASSET_SIZE
        || decode_hex::<32>(&manifest.sha256).is_none()
        || !valid_utc_date(&manifest.release_date)
    {
        return Err(UpdateError::Metadata(
            "plataforma, versión, firma, fecha o tamaño",
        ));
    }
    let name = if portable {
        format!("CrabMon-Portable-{candidate}-win-x64.zip")
    } else {
        format!("CrabMon-Setup-{candidate}-win-x64.exe")
    };
    if manifest.asset_url
        != format!("https://github.com/{repo}/releases/download/v{candidate}/{name}")
    {
        return Err(UpdateError::Metadata("URL de descarga"));
    }
    Ok(manifest)
}

fn valid_utc_date(date: &str) -> bool {
    let bytes = date.as_bytes();
    if bytes.len() != 20 {
        return false;
    }
    let part = |start, end| {
        std::str::from_utf8(&bytes[start..end]).ok().and_then(|s| {
            s.as_bytes()
                .iter()
                .all(u8::is_ascii_digit)
                .then(|| s.parse::<u32>().ok())
                .flatten()
        })
    };
    let Some(year) = part(0, 4) else {
        return false;
    };
    let Some(month) = part(5, 7) else {
        return false;
    };
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        _ => return false,
    };
    bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[10] == b'T'
        && bytes[13] == b':'
        && bytes[16] == b':'
        && bytes[19] == b'Z'
        && part(8, 10).is_some_and(|day| (1..=days).contains(&day))
        && part(11, 13).is_some_and(|hour| hour < 24)
        && part(14, 16).is_some_and(|minute| minute < 60)
        && part(17, 19).is_some_and(|second| second < 60)
}

fn permitted_asset_redirect(location: &str) -> bool {
    location.parse::<Uri>().is_ok_and(|uri| {
        uri.scheme_str() == Some("https")
            && uri.authority().is_some_and(|auth| {
                matches!(
                    auth.as_str(),
                    "release-assets.githubusercontent.com" | "objects.githubusercontent.com"
                )
            })
    })
}

fn request_asset(
    agent: &ureq::Agent,
    url: &str,
) -> Result<ureq::http::Response<ureq::Body>, UpdateError> {
    let request = |url: &str| {
        agent
            .get(url)
            .header("User-Agent", concat!("CrabMon/", env!("CARGO_PKG_VERSION")))
            .call()
            .map_err(|err| UpdateError::Network(err.to_string()))
    };
    let response = request(url)?;
    if response.status() == 200 {
        return Ok(response);
    }
    if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
        return Err(UpdateError::Network(format!("HTTP {}", response.status())));
    }
    let location = response
        .headers()
        .get("location")
        .and_then(|s| s.to_str().ok())
        .filter(|url| permitted_asset_redirect(url))
        .ok_or(UpdateError::Metadata("redirección de descarga"))?;
    let response = request(location)?;
    if response.status() != 200 {
        return Err(UpdateError::Network(format!("HTTP {}", response.status())));
    }
    Ok(response)
}

fn small_asset(url: &str, limit: usize) -> Result<Vec<u8>, UpdateError> {
    let mut response = request_asset(&client(), url)?;
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(UpdateError::Asset);
    }
    Ok(bytes)
}

pub fn fetch_manifest(
    repo: &str,
    available: &str,
    installed: &str,
    portable: bool,
) -> Result<(Vec<u8>, Vec<u8>), UpdateError> {
    let key = configured_key()?;
    if !valid_repository(repo) {
        return Err(UpdateError::Repository);
    }
    let candidate = version(available)?;
    let basename = if portable {
        "update-portable-manifest"
    } else {
        "update-manifest"
    };
    let base = format!("https://github.com/{repo}/releases/download/v{candidate}/{basename}");
    let bytes = small_asset(&format!("{base}.json"), MAX_MANIFEST)?;
    let signed = small_asset(&format!("{base}.sig"), 64)?;
    let verified = verify_manifest(&bytes, &signed, &key, repo, installed, portable)?;
    if verified.version != candidate.to_string() {
        return Err(UpdateError::Metadata("versión anunciada"));
    }
    Ok((bytes, signed))
}

pub fn download_verified(
    bytes: &[u8],
    signed: &[u8],
    repo: &str,
    installed: &str,
    portable: bool,
    destination: impl Write,
    progress: impl FnMut(u64, u64) -> bool,
) -> Result<Manifest, UpdateError> {
    let manifest = verify_manifest(bytes, signed, &configured_key()?, repo, installed, portable)?;
    let mut response = request_asset(&download_client(), &manifest.asset_url)?;
    verify_stream(
        response.body_mut().as_reader(),
        destination,
        &manifest,
        progress,
    )?;
    Ok(manifest)
}

pub fn parse_sha256_for_asset(sums_text: &str, filename: &str) -> Result<String, UpdateError> {
    for line in sums_text.lines() {
        let line = line.trim_end();
        let Some((hash, rest)) = line.split_once(' ') else {
            continue;
        };
        let Some(entry_name) = rest.strip_prefix(' ').or_else(|| rest.strip_prefix('*')) else {
            continue;
        };
        if entry_name != filename {
            continue;
        }
        if hash.len() != 64 || !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(UpdateError::Metadata("suma SHA-256 inválida"));
        }
        return Ok(hash.to_owned());
    }
    Err(UpdateError::Metadata(
        "suma SHA-256 faltante para el instalador",
    ))
}

pub fn download_github_installer(
    repo: &str,
    version: &str,
    installed: &str,
    mut sink: impl Write,
    mut progress: impl FnMut(u64, u64) -> bool,
) -> Result<(), UpdateError> {
    if !valid_repository(repo) {
        return Err(UpdateError::Repository);
    }
    let current = self::version(installed)?;
    let candidate = self::version(version)?;
    if !candidate.build.is_empty() || candidate <= current {
        return Err(UpdateError::Metadata("versión de actualización inválida"));
    }
    let base = format!("https://github.com/{repo}/releases/download/v{candidate}");
    let sums_bytes = small_asset(&format!("{base}/SHA256SUMS.txt"), MAX_MANIFEST)?;
    let sums_text = std::str::from_utf8(&sums_bytes)
        .map_err(|_| UpdateError::Metadata("SHA256SUMS.txt no es UTF-8 válido"))?;
    let filename = format!("CrabMon-Setup-{candidate}-win-x64.exe");
    let expected_hex = parse_sha256_for_asset(sums_text, &filename)?;
    let expected =
        decode_hex::<32>(&expected_hex).ok_or(UpdateError::Metadata("suma SHA-256 inválida"))?;
    let mut response = request_asset(&download_client(), &format!("{base}/{filename}"))?;
    let total = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    if total > MAX_ASSET_SIZE {
        return Err(UpdateError::Asset);
    }
    let mut source = response.body_mut().as_reader();
    let mut hash = Sha256::new();
    let mut received = 0u64;
    let mut buffer = [0u8; 32 * 1024];
    loop {
        let count = source.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        received += count as u64;
        if received > MAX_ASSET_SIZE
            || (total > 0 && received > total)
            || !progress(received, total)
        {
            return Err(UpdateError::Asset);
        }
        hash.update(&buffer[..count]);
        sink.write_all(&buffer[..count])?;
    }
    if received == 0 || (total > 0 && received != total) {
        return Err(UpdateError::Asset);
    }
    let actual: [u8; 32] = hash.finalize().into();
    if actual != expected {
        return Err(UpdateError::Asset);
    }
    Ok(())
}

pub fn verify_stream(
    mut source: impl Read,
    mut destination: impl Write,
    manifest: &Manifest,
    mut progress: impl FnMut(u64, u64) -> bool,
) -> Result<(), UpdateError> {
    let mut hash = Sha256::new();
    let mut read = 0;
    let mut buffer = [0u8; 32 * 1024];
    loop {
        let count = source.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        read += count as u64;
        if read > manifest.asset_size
            || read > MAX_ASSET_SIZE
            || !progress(read, manifest.asset_size)
        {
            return Err(UpdateError::Asset);
        }
        hash.update(&buffer[..count]);
        destination.write_all(&buffer[..count])?;
    }
    if read != manifest.asset_size
        || decode_hex::<32>(&manifest.sha256) != Some(hash.finalize().into())
    {
        return Err(UpdateError::Asset);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn signed_manifest() -> (Manifest, SigningKey) {
        let key = SigningKey::from_bytes(&[71; 32]);
        let manifest = Manifest {
            version: "0.2.0".into(), channel: "stable".into(), platform: "windows".into(),
            architecture: "x86_64".into(), asset_url: "https://github.com/crab/test/releases/download/v0.2.0/CrabMon-Setup-0.2.0-win-x64.exe".into(),
            asset_size: 4, sha256: format!("{:x}", Sha256::digest(b"crab")),
            release_date: "2026-11-28T13:00:00Z".into(), key_id: key_id(&key.verifying_key()),
            minimum_compatible_version: "0.1.0".into(), portable: false,
        };
        (manifest, key)
    }

    #[test]
    fn rejects_modified_bytes_downgrade_and_foreign_urls() {
        let (mut manifest, key) = signed_manifest();
        let mut bytes = serde_json::to_vec(&manifest).unwrap();
        let signature = key.sign(&bytes).to_bytes();
        let verify = |bytes: &[u8], signature: &[u8], installed: &str| {
            verify_manifest(
                bytes,
                signature,
                &key.verifying_key(),
                "crab/test",
                installed,
                false,
            )
        };
        assert_eq!(verify(&bytes, &signature, "0.1.0").unwrap(), manifest);
        assert!(verify(&bytes, &signature, "0.2.0").is_err());
        bytes.push(b' ');
        assert!(verify(&bytes, &signature, "0.1.0").is_err());
        manifest.asset_url = "https://github.com/foreign/test/releases/download/v0.2.0/CrabMon-Setup-0.2.0-win-x64.exe".into();
        let bytes = serde_json::to_vec(&manifest).unwrap();
        assert!(verify(&bytes, &key.sign(&bytes).to_bytes(), "0.1.0").is_err());
    }

    #[test]
    fn validates_exact_download_and_redirect_authority() {
        let (manifest, _) = signed_manifest();
        for bad in [&b"cra"[..], b"crab!", b"grab"] {
            assert!(verify_stream(bad, io::sink(), &manifest, |_, _| true).is_err());
        }
        assert!(verify_stream(&b"crab"[..], io::sink(), &manifest, |_, _| true).is_ok());
        assert!(verify_stream(&b"crab"[..], io::sink(), &manifest, |_, _| false).is_err());
        assert!(permitted_asset_redirect(
            "https://release-assets.githubusercontent.com/path"
        ));
        assert!(!permitted_asset_redirect(
            "https://release-assets.githubusercontent.com@other.test/path"
        ));
        assert!(!permitted_asset_redirect(
            "http://release-assets.githubusercontent.com/path"
        ));
        assert!(!permitted_asset_redirect(
            "https://release-assets.githubusercontent.com.other.test/path"
        ));
    }

    #[test]
    fn fallback_selects_highest_valid_non_draft_release_including_prereleases() {
        let current = version("0.1.0").unwrap();
        let releases = vec![
            GithubRelease {
                tag_name: "v0.3.0".into(),
                body: Some("Draft".into()),
                draft: true,
                prerelease: false,
                assets: Vec::new(),
            },
            GithubRelease {
                tag_name: "v0.2.0+build1".into(),
                body: Some("Build metadata".into()),
                draft: false,
                prerelease: false,
                assets: Vec::new(),
            },
            GithubRelease {
                tag_name: "v0.1.2-beta.1".into(),
                body: Some("Beta 1".into()),
                draft: false,
                prerelease: true,
                assets: Vec::new(),
            },
            GithubRelease {
                tag_name: "v0.1.2-beta.2".into(),
                body: Some("Beta 2".into()),
                draft: false,
                prerelease: true,
                assets: vec![GithubAsset {
                    name: "CrabMon-Setup-0.1.2-beta.2-win-x64.exe".into(),
                    size: 12_345,
                }],
            },
            GithubRelease {
                tag_name: "v0.1.0".into(),
                body: Some("Current".into()),
                draft: false,
                prerelease: false,
                assets: Vec::new(),
            },
        ];
        let best = select_best_release("crab/test", &current, releases).unwrap();
        assert_eq!(best.version, "0.1.2-beta.2");
        assert_eq!(best.notes, "Beta 2");
        assert_eq!(best.download_bytes, Some(12_345));
        assert_eq!(
            best.release_url,
            "https://github.com/crab/test/releases/tag/v0.1.2-beta.2"
        );
    }

    #[test]
    fn parses_sha256sums_for_release_assets() {
        let valid_hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let other_hash = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
        let sums = format!(
            "{other_hash}  CrabMon-Portable-0.2.0-win-x64.zip\n{valid_hash}  CrabMon-Setup-0.2.0-win-x64.exe\r\n"
        );
        assert_eq!(
            parse_sha256_for_asset(&sums, "CrabMon-Setup-0.2.0-win-x64.exe").unwrap(),
            valid_hash
        );

        let star_sums = format!("{valid_hash} *CrabMon-Setup-0.2.0-win-x64.exe\n");
        assert_eq!(
            parse_sha256_for_asset(&star_sums, "CrabMon-Setup-0.2.0-win-x64.exe").unwrap(),
            valid_hash
        );

        assert!(parse_sha256_for_asset(&sums, "CrabMon-Setup-0.3.0-win-x64.exe").is_err());

        let short_hex = "0123456789abcdef  CrabMon-Setup-0.2.0-win-x64.exe\n";
        assert!(parse_sha256_for_asset(short_hex, "CrabMon-Setup-0.2.0-win-x64.exe").is_err());

        let uppercase_hex = format!(
            "{}  CrabMon-Setup-0.2.0-win-x64.exe\n",
            valid_hash.to_ascii_uppercase()
        );
        assert!(parse_sha256_for_asset(&uppercase_hex, "CrabMon-Setup-0.2.0-win-x64.exe").is_err());

        let non_hex = format!("{}g  CrabMon-Setup-0.2.0-win-x64.exe\n", &valid_hash[..63]);
        assert!(parse_sha256_for_asset(&non_hex, "CrabMon-Setup-0.2.0-win-x64.exe").is_err());
    }
}
