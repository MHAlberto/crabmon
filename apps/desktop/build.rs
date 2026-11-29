use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let crate_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest directory"));
    let packaging = crate_dir.join("../../packaging/windows");
    let icon = packaging.join("crabmon.ico");
    let manifest = packaging.join("app.manifest");
    for source in [&icon, &manifest] {
        println!("cargo:rerun-if-changed={}", source.display());
    }
    let rc =
        PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory")).join("CrabMon.rc");
    let version = env!("CARGO_PKG_VERSION");
    let major = env!("CARGO_PKG_VERSION_MAJOR");
    let minor = env!("CARGO_PKG_VERSION_MINOR");
    let patch = env!("CARGO_PKG_VERSION_PATCH");
    let icon = rc_path(&icon);
    let manifest = rc_path(&manifest);

    fs::write(
        &rc,
        format!(
            r#"#pragma code_page(65001)
1 ICON "{icon}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEOS 0x40004
FILETYPE 1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "CompanyName", "CrabMon project"
            VALUE "FileDescription", "CrabMon desktop emulator"
            VALUE "FileVersion", "{version}"
            VALUE "InternalName", "CrabMon"
            VALUE "LegalCopyright", "Copyright CrabMon contributors"
            VALUE "OriginalFilename", "CrabMon.exe"
            VALUE "ProductName", "CrabMon"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#
        ),
    )
    .expect("write Windows resource file");

    embed_resource::compile_for(&rc, ["CrabMon"], embed_resource::NONE)
        .manifest_required()
        .expect("compile Windows manifest, icon and version resource");
}

fn rc_path(path: &Path) -> String {
    path.to_str()
        .expect("Unicode Windows resource path")
        .replace('\\', "/")
}
