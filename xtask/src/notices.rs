use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    process::Command,
};

use serde::Deserialize;

use crate::Result;

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    resolve: Resolve,
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    version: String,
    source: Option<String>,
    manifest_path: PathBuf,
    license: Option<String>,
    license_file: Option<PathBuf>,
}

#[derive(Deserialize)]
struct Resolve {
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
struct Node {
    id: String,
    deps: Vec<Dependency>,
}

#[derive(Deserialize)]
struct Dependency {
    pkg: String,
    dep_kinds: Vec<DependencyKind>,
}

#[derive(Deserialize)]
struct DependencyKind {
    kind: Option<String>,
}

pub(crate) fn write(root: &Path, output: &Path, include_updater: bool) -> Result<()> {
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let metadata = Command::new(cargo)
        .current_dir(root)
        .args([
            "metadata",
            "--locked",
            "--format-version",
            "1",
            "--filter-platform",
            "x86_64-pc-windows-msvc",
        ])
        .output()?;
    if !metadata.status.success() {
        return Err(format!(
            "Cargo metadata failed: {}",
            String::from_utf8_lossy(&metadata.stderr)
        )
        .into());
    }
    let metadata: Metadata = serde_json::from_slice(&metadata.stdout)?;
    let app = metadata
        .packages
        .iter()
        .find(|pkg| pkg.name == "crabmon-desktop" && pkg.source.is_none())
        .ok_or("CrabMon package is missing from Cargo metadata")?;
    let mut reachable = dependencies(&app.id, &metadata.resolve.nodes);
    if include_updater {
        let helper = metadata
            .packages
            .iter()
            .find(|pkg| pkg.name == "crabmon-updater" && pkg.source.is_none())
            .ok_or("CrabMon updater is missing from Cargo metadata")?;
        reachable.extend(dependencies(&helper.id, &metadata.resolve.nodes));
    }
    let mut packages = metadata
        .packages
        .iter()
        .filter(|pkg| pkg.source.is_some() && reachable.contains(pkg.id.as_str()))
        .collect::<Vec<_>>();
    packages.sort_by_key(|pkg| (&pkg.name, &pkg.version, &pkg.id));

    let mut notices = BufWriter::new(File::create(output)?);
    io::copy(
        &mut File::open(root.join("THIRD_PARTY_NOTICES.md"))?,
        &mut notices,
    )?;
    writeln!(
        notices,
        "\n\nLicenses and notices bundled with the resolved Windows dependencies\n"
    )?;
    for pkg in packages {
        writeln!(
            notices,
            "{} {} ({})",
            pkg.name,
            pkg.version,
            pkg.license.as_deref().unwrap_or("see below")
        )?;
        for file in license_files(pkg)? {
            let name = file
                .file_name()
                .and_then(|part| part.to_str())
                .unwrap_or("License");
            writeln!(notices, "\n--- {name} ---")?;
            let bytes = fs::read(file)?;
            writeln!(notices, "{}", String::from_utf8_lossy(&bytes))?;
        }
        writeln!(notices)?;
    }
    notices.flush()?;
    Ok(())
}

fn dependencies<'a>(root: &'a str, nodes: &'a [Node]) -> BTreeSet<&'a str> {
    let nodes: BTreeMap<_, _> = nodes.iter().map(|node| (node.id.as_str(), node)).collect();
    let mut reachable = BTreeSet::new();
    let mut pending = vec![root];
    while let Some(id) = pending.pop() {
        if reachable.insert(id)
            && let Some(node) = nodes.get(id)
        {
            pending.extend(
                node.deps
                    .iter()
                    .filter(|dep| {
                        dep.dep_kinds
                            .iter()
                            .any(|kind| kind.kind.as_deref() != Some("dev"))
                    })
                    .map(|dep| dep.pkg.as_str()),
            );
        }
    }
    reachable
}

fn license_files(pkg: &Package) -> Result<BTreeSet<PathBuf>> {
    let package_dir = pkg
        .manifest_path
        .parent()
        .ok_or("Invalid package directory")?;
    let canonical_dir = package_dir.canonicalize()?;
    let mut paths = BTreeSet::new();
    for entry in fs::read_dir(package_dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if entry.file_type()?.is_file()
            && ["license", "notice", "copying", "copyright"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
        {
            paths.insert(entry.path().canonicalize()?);
        }
    }
    if let Some(license_file) = &pkg.license_file {
        let file = package_dir.join(license_file).canonicalize()?;
        if !file.starts_with(&canonical_dir) {
            return Err(format!(
                "Package license path leaves the package directory: {}",
                pkg.name
            )
            .into());
        }
        paths.insert(file);
    }
    if pkg.name == "epaint_default_fonts" {
        for item in [
            "emoji-icon-font-mit-license.txt",
            "Hack-Regular.txt",
            "OFL.txt",
            "UFL.txt",
        ] {
            let file = package_dir.join("fonts").join(item).canonicalize()?;
            if !file.starts_with(&canonical_dir) {
                return Err("Font license path leaves epaint_default_fonts".into());
            }
            paths.insert(file);
        }
    }
    Ok(paths)
}
