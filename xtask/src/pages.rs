use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
};

use semver::Version;
use serde::Deserialize;

use crate::{
    Result,
    packages::{installer_name, portable_name},
};

const STATUS: &str = r#"<p id="downloads-status">No hay una versión publicada.</p>"#;
const PROJECT_SOURCE: &str = r#"<span id="project-source">Código fuente en GitHub</span>"#;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    body: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: u64,
    browser_download_url: String,
}

pub(crate) fn build(root: &Path, repository: &str, release: &Path, output: &Path) -> Result<()> {
    check_repository(repository)?;
    let release = serde_json::from_slice::<Option<Release>>(&fs::read(release)?)?;
    let site = root.join("website");
    let index = fs::read_to_string(site.join("index.html"))?;
    if index.matches(STATUS).count() != 1 || index.matches(PROJECT_SOURCE).count() != 1 {
        return Err("Expected one downloads and one source marker in website/index.html".into());
    }
    if output.exists() {
        return Err(format!(
            "Website output must be a new directory: {}",
            output.display()
        )
        .into());
    }
    copy_site(&site, output)?;
    let out = index.replace(PROJECT_SOURCE, &format!(
        r#"<a id="project-source" href="https://github.com/{repository}">Código fuente en GitHub</a>"#,
    ));
    let out = if let Some(release) = release {
        out.replace(STATUS, &download_links(repository, release)?)
    } else {
        out
    };
    fs::write(output.join("index.html"), out)?;
    let assets = output.join("assets");
    fs::create_dir_all(&assets)?;
    fs::copy(
        root.join("assets/branding/crabmon.png"),
        assets.join("crabmon.png"),
    )?;
    check_links(output, output)?;
    Ok(())
}

fn download_links(repository: &str, release: Release) -> Result<String> {
    let version = Version::parse(
        release
            .tag_name
            .strip_prefix('v')
            .ok_or("Invalid release tag")?,
    )?;
    if release.draft || release.prerelease || !version.pre.is_empty() || !version.build.is_empty() {
        return Err("Pages only accepts a published stable release".into());
    }
    let tag = format!("v{version}");
    if release.tag_name != tag {
        return Err("Release tag is not canonical".into());
    }
    let installer = installer_name(&version.to_string());
    let portable = portable_name(&version.to_string());
    let required = [
        &installer[..],
        &portable[..],
        "CrabMon.exe",
        "SHA256SUMS.txt",
        "THIRD_PARTY_NOTICES.txt",
        "SBOM.spdx.json",
    ];
    let mut names = BTreeSet::new();
    for asset in release.assets {
        let expected = format!(
            "https://github.com/{repository}/releases/download/{tag}/{}",
            asset.name
        );
        if asset.state == "uploaded" && asset.size > 0 && asset.browser_download_url == expected {
            names.insert(asset.name);
        }
    }
    if required.into_iter().any(|name| !names.contains(name)) {
        return Err("Latest published release is missing validated Windows assets".into());
    }
    let notes = escape_html(release.body.as_deref().unwrap_or(""));
    Ok(format!(
        r#"<div id="downloads-status">
        <p>Versión {version} para Windows x64.</p>
        <p><a href="https://github.com/{repository}/releases/download/{tag}/{installer}">Descargar para Windows</a>
        <a href="https://github.com/{repository}/releases/download/{tag}/{portable}">Versión portátil</a></p>
        <p><a href="https://github.com/{repository}/releases/tag/{tag}">Notas de la versión y archivos de verificación</a></p>
        <details><summary>Notas de la versión</summary><pre>{notes}</pre></details>
        </div>"#,
    ))
}

pub(crate) fn check_repository(repository: &str) -> Result<()> {
    let Some((owner, name)) = repository.split_once('/') else {
        return Err("Expected GitHub repository OWNER/REPO".into());
    };
    for part in [owner, name] {
        if part.is_empty()
            || matches!(part, "." | "..")
            || !part
                .bytes()
                .all(|ch| ch.is_ascii_alphanumeric() || b"-_.".contains(&ch))
        {
            return Err("Invalid GitHub repository component".into());
        }
    }
    Ok(())
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn copy_site(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for child in fs::read_dir(from)? {
        let child = child?;
        let kind = child.file_type()?;
        let out = to.join(child.file_name());
        if kind.is_dir() {
            copy_site(&child.path(), &out)?;
        } else if kind.is_file() {
            fs::copy(child.path(), &out)?;
        } else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Unsupported website entry",
            ));
        }
    }
    Ok(())
}

fn check_links(root: &Path, current: &Path) -> Result<()> {
    for child in fs::read_dir(current)? {
        let path = child?.path();
        if path.is_dir() {
            check_links(root, &path)?;
        } else if path.extension().is_some_and(|ext| ext == "html") {
            let html = fs::read_to_string(&path)?;
            for attr in ["href=\"", "src=\""] {
                for tail in html.split(attr).skip(1) {
                    let link = tail.split('"').next().expect("attribute value");
                    if link.starts_with("https://") || link.starts_with("mailto:") {
                        continue;
                    }
                    if link.contains(':') || link.contains('\\') || link.starts_with('/') {
                        return Err(format!("Unexpected link {link} in {}", path.display()).into());
                    }
                    let (rel, fragment) = link.split_once('#').unwrap_or((link, ""));
                    let target = if rel.is_empty() {
                        path.clone()
                    } else {
                        current.join(rel)
                    };
                    let target: PathBuf = if target.is_dir() {
                        target.join("index.html")
                    } else {
                        target
                    };
                    if !target.is_file()
                        || !target.canonicalize()?.starts_with(root.canonicalize()?)
                    {
                        return Err(
                            format!("Broken local link {link} in {}", path.display()).into()
                        );
                    }
                    if !fragment.is_empty()
                        && !fs::read_to_string(&target)?.contains(&format!(r#"id="{fragment}""#))
                    {
                        return Err(
                            format!("Missing link target {link} in {}", path.display()).into()
                        );
                    }
                }
            }
        }
    }
    Ok(())
}
