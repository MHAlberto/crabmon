use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

use semver::Version;
use serde::Deserialize;

use crate::{
    Result,
    packages::{installer_name, portable_name},
};

const STATUS: &str = r#"<p id="downloads-status">Todavía no hay una versión disponible para descargar en GitHub.</p>"#;
const HISTORY: &str =
    r#"<p id="release-history">Todavía no hay versiones publicadas en GitHub Releases.</p>"#;

struct Page {
    directory: &'static str,
    title: &'static str,
    description: &'static str,
    navigation: Option<&'static str>,
}

const PAGES: &[Page] = &[
    Page {
        directory: "",
        title: "Open. Play. Nothing else.",
        description: "CrabMon es un emulador nativo para Windows con biblioteca local y modo Zen.",
        navigation: None,
    },
    Page {
        directory: "descargas",
        title: "Descargas",
        description: "Consulta la disponibilidad y los paquetes oficiales de CrabMon para Windows x64.",
        navigation: Some("Descargas"),
    },
    Page {
        directory: "guia",
        title: "Guía de uso",
        description: "Aprende a importar cartuchos, usar el modo Zen y controlar CrabMon con el teclado.",
        navigation: Some("Guía"),
    },
    Page {
        directory: "compatibilidad",
        title: "Compatibilidad",
        description: "Conoce los sistemas probados con CrabMon y las verificaciones pendientes.",
        navigation: Some("Compatibilidad"),
    },
    Page {
        directory: "versiones",
        title: "Historial de versiones",
        description: "Consulta las publicaciones oficiales y los cambios de CrabMon.",
        navigation: Some("Versiones"),
    },
    Page {
        directory: "hoja-de-ruta",
        title: "Hoja de ruta",
        description: "Sigue los hitos de CrabMon hasta la versión 1.0.0.",
        navigation: Some("Hoja de ruta"),
    },
    Page {
        directory: "seguridad",
        title: "Seguridad y privacidad",
        description: "Conoce cómo CrabMon verifica sus paquetes y protege tus datos locales.",
        navigation: None,
    },
];

#[derive(Deserialize)]
#[serde(untagged)]
enum ReleaseInput {
    Snapshot {
        latest: Option<Release>,
        preview: Option<Release>,
        history: Vec<Publication>,
    },
    Latest(Option<Release>),
}

#[derive(Deserialize)]
struct Release {
    #[serde(flatten)]
    publication: Publication,
    body: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Publication {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    published_at: Option<String>,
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
    let (latest, preview, history) = match serde_json::from_slice(&fs::read(release)?)? {
        ReleaseInput::Snapshot {
            latest,
            preview,
            history,
        } => (latest, preview, history),
        ReleaseInput::Latest(latest) => (latest, None, Vec::new()),
    };
    let release_history = history
        .iter()
        .chain(latest.as_ref().map(|release| &release.publication))
        .chain(preview.as_ref().map(|release| &release.publication));
    let history = publication_history(repository, release_history);
    let downloads = [(latest, false), (preview, true)]
        .into_iter()
        .filter_map(|(release, preview)| {
            release.map(|release| download_links(repository, release, preview))
        })
        .collect::<Result<Vec<_>>>()?;
    let status = if downloads.is_empty() {
        STATUS.to_owned()
    } else {
        format!(
            r#"<div id="downloads-status">{}</div>"#,
            downloads.join("\n")
        )
    };
    let site = root.join("website");
    let layout = fs::read_to_string(site.join("_layout.html"))?;
    if output.exists() {
        return Err(format!(
            "Website output must be a new directory: {}",
            output.display()
        )
        .into());
    }
    let assets = output.join("assets");
    copy_site(&site.join("assets"), &assets)?;
    fs::copy(site.join(".nojekyll"), output.join(".nojekyll"))?;
    fs::copy(
        root.join("assets/branding/crabmon.png"),
        assets.join("crabmon.png"),
    )?;
    fs::copy(
        root.join("assets/branding/crabmon-mascot.png"),
        assets.join("crabmon-mascot.png"),
    )?;
    fs::copy(
        root.join("packaging/windows/crabmon.ico"),
        output.join("favicon.ico"),
    )?;
    for page in PAGES {
        let relative = Path::new(page.directory).join("index.html");
        let mut content =
            fs::read_to_string(site.join(&relative))?.replace("{{repository}}", repository);
        match page.directory {
            "descargas" => {
                content = fill_marker(&content, STATUS, &status)?;
            }
            "versiones" => {
                content = fill_marker(&content, HISTORY, history.as_deref().unwrap_or(HISTORY))?;
            }
            _ => {}
        }
        let root_path = if page.directory.is_empty() { "" } else { "../" };
        let home = if root_path.is_empty() {
            "./"
        } else {
            root_path
        };
        let rendered = layout
            .replace("{{title}}", page.title)
            .replace("{{description}}", page.description)
            .replace("{{root}}", root_path)
            .replace("{{home}}", home)
            .replace("{{navigation}}", &navigation(page, root_path))
            .replace("{{repository}}", repository)
            .replace("{{content}}", &content);
        fs::create_dir_all(output.join(page.directory))?;
        fs::write(output.join(relative), rendered)?;
    }
    check_links(output, output)?;
    Ok(())
}

fn fill_marker(content: &str, marker: &str, replacement: &str) -> Result<String> {
    if content.matches(marker).count() != 1 {
        return Err(format!("Expected exactly one website marker: {marker}").into());
    }
    Ok(content.replace(marker, replacement))
}

fn navigation(current: &Page, root: &str) -> String {
    PAGES
        .iter()
        .filter_map(|page| {
            let label = page.navigation?;
            let active = if current.directory == page.directory {
                r#" aria-current="page""#
            } else {
                ""
            };
            Some(format!(
                r#"<a href="{root}{}/"{active}>{label}</a>"#,
                page.directory
            ))
        })
        .collect::<Vec<_>>()
        .join("\n      ")
}

fn publication_history<'a>(
    repository: &str,
    releases: impl IntoIterator<Item = &'a Publication>,
) -> Option<String> {
    let mut published = BTreeMap::new();
    for release in releases {
        let Some(version) = release
            .tag_name
            .strip_prefix('v')
            .and_then(|tag| Version::parse(tag).ok())
        else {
            continue;
        };
        if release.draft || release.tag_name != format!("v{version}") {
            continue;
        }
        published.entry(version).or_insert(release);
    }
    if published.is_empty() {
        return None;
    }
    let mut items = String::new();
    for (version, release) in published.into_iter().rev() {
        let kind = if release.prerelease || !version.pre.is_empty() {
            "Versión previa"
        } else {
            "Versión estable"
        };
        let date = release
            .published_at
            .as_deref()
            .and_then(|stamp| stamp.get(..10))
            .filter(|date| {
                date.bytes().enumerate().all(|(i, byte)| match i {
                    4 | 7 => byte == b'-',
                    _ => byte.is_ascii_digit(),
                })
            })
            .map(|date| format!(r#" · <time datetime="{date}">{date}</time>"#))
            .unwrap_or_default();
        items.push_str(&format!(
            r#"<li><span class="version-number">{version}</span><div><h3><a href="https://github.com/{repository}/releases/tag/v{version}">{kind}</a></h3><p>GitHub Releases{date}</p></div></li>"#,
        ));
    }
    Some(format!(
        r#"<ol id="release-history" class="timeline">{items}</ol>"#
    ))
}

fn download_links(repository: &str, release: Release, preview: bool) -> Result<String> {
    let publication = release.publication;
    let version = Version::parse(
        publication
            .tag_name
            .strip_prefix('v')
            .ok_or("Invalid release tag")?,
    )?;
    if publication.draft
        || publication.prerelease != preview
        || (!preview && !version.pre.is_empty())
        || !version.build.is_empty()
    {
        return Err("Pages downloads require a published release for the requested channel".into());
    }
    let tag = format!("v{version}");
    if publication.tag_name != tag {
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
    let channel = if preview {
        "Versión previa"
    } else {
        "Versión estable"
    };
    Ok(format!(
        r#"<div>
        <h3>{channel} {version} para Windows x64</h3>
        <div class="download-buttons"><a class="button" href="https://github.com/{repository}/releases/download/{tag}/{installer}">Descargar instalador</a>
        <a class="button button-outline" href="https://github.com/{repository}/releases/download/{tag}/{portable}">Descargar ZIP portable</a></div>
        <p><a href="https://github.com/{repository}/releases/download/{tag}/SHA256SUMS.txt">Sumas SHA-256</a> · <a href="https://github.com/{repository}/releases/tag/{tag}">Ver publicación en GitHub</a></p>
        <details><summary>Notas de la versión</summary><pre class="release-notes">{notes}</pre></details>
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const REPOSITORY: &str = "test-owner/crabmon";

    fn preview(input: &Value) -> Result<tempfile::TempDir> {
        let preview = tempfile::tempdir()?;
        let data = preview.path().join("releases.json");
        fs::write(&data, serde_json::to_vec(input)?)?;
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        build(root, REPOSITORY, &data, &preview.path().join("site"))?;
        Ok(preview)
    }

    #[test]
    fn builds_all_routes_without_a_publication() {
        let preview = preview(&json!({ "latest": null, "history": [] })).unwrap();
        let site = preview.path().join("site");
        for page in PAGES {
            let html = fs::read_to_string(site.join(page.directory).join("index.html")).unwrap();
            assert!(html.contains("<!doctype html>"));
            assert!(!html.contains("{{"));
        }
        assert!(!site.join("_layout.html").exists());
        let downloads = fs::read_to_string(site.join("descargas/index.html")).unwrap();
        assert!(downloads.contains(STATUS));
        assert!(downloads.contains(r#"href="../descargas/" aria-current="page""#));
        assert!(!downloads.contains("/releases/download/"));
        let versions = fs::read_to_string(site.join("versiones/index.html")).unwrap();
        assert!(versions.contains(HISTORY));
        let roadmap = fs::read_to_string(site.join("hoja-de-ruta/index.html")).unwrap();
        assert!(roadmap.contains(r#"id="version-1""#));
    }

    #[test]
    fn lists_publications_and_only_links_verified_downloads() {
        let tag = "v0.2.0";
        let names = [
            installer_name("0.2.0"),
            portable_name("0.2.0"),
            "CrabMon.exe".into(),
            "SHA256SUMS.txt".into(),
            "THIRD_PARTY_NOTICES.txt".into(),
            "SBOM.spdx.json".into(),
        ];
        let assets: Vec<_> = names
            .iter()
            .map(|name| {
                json!({
                    "name": name,
                    "state": "uploaded",
                    "size": 123,
                    "browser_download_url": format!("https://github.com/{REPOSITORY}/releases/download/{tag}/{name}"),
                })
            })
            .collect();
        let mut input = json!({
            "latest": {
                "tag_name": tag,
                "draft": false,
                "prerelease": false,
                "body": "<script>note</script>",
                "assets": assets,
            },
            "history": [
                {"tag_name": "v1.0.0", "draft": true, "prerelease": false},
                {"tag_name": "v0.1.0", "draft": false, "prerelease": false, "published_at": "2026-01-02T03:04:05Z"},
                {"tag_name": "v0.3.0-beta.1", "draft": false, "prerelease": true},
                {"tag_name": tag, "draft": false, "prerelease": false},
            ],
        });

        let site = preview(&input).unwrap();
        let versions = fs::read_to_string(site.path().join("site/versiones/index.html")).unwrap();
        assert!(versions.contains("Versión previa"));
        assert!(versions.contains(r#"<time datetime="2026-01-02">2026-01-02</time>"#));
        assert!(!versions.contains("/tag/v1.0.0"));
        assert_eq!(versions.matches("/tag/v0.2.0").count(), 1);
        assert!(versions.find("/tag/v0.2.0").unwrap() < versions.find("/tag/v0.1.0").unwrap());
        let downloads = fs::read_to_string(site.path().join("site/descargas/index.html")).unwrap();
        assert!(downloads.contains("/releases/download/v0.2.0/CrabMon-Setup-0.2.0-win-x64.exe"));
        assert!(!downloads.contains("/releases/download/v0.3.0-beta.1/"));
        assert!(downloads.contains("&lt;script&gt;note&lt;/script&gt;"));

        let mut preview_input = input.clone();
        preview_input["preview"] = preview_input["latest"].take();
        preview_input["preview"]["prerelease"] = json!(true);
        let site = preview(&preview_input).unwrap();
        let downloads = fs::read_to_string(site.path().join("site/descargas/index.html")).unwrap();
        assert!(downloads.contains("Versión previa 0.2.0 para Windows x64"));
        assert!(downloads.contains("/releases/download/v0.2.0/CrabMon-Portable-0.2.0-win-x64.zip"));
        preview_input["preview"]["draft"] = json!(true);
        assert!(preview(&preview_input).is_err());

        input["latest"]["assets"][0]["browser_download_url"] = json!("https://example.com/bad.exe");
        let error = preview(&input).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("missing validated Windows assets")
        );
    }
}
