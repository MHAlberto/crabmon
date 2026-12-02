use std::{
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    thread,
    time::{Duration, Instant},
};

use eframe::egui;

use super::{Shared, UpdateProgress, lock, storage::display};

pub(super) struct Download {
    cancel: Arc<AtomicBool>,
    pub result: Receiver<Result<tempfile::TempDir, String>>,
}

impl Drop for Download {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Download {
    pub fn start(
        cache: PathBuf,
        repo: &'static str,
        version: String,
        shared: Arc<Shared>,
        ctx: egui::Context,
    ) -> Result<Self, String> {
        let (tx, result) = mpsc::sync_channel(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let at_start = Arc::clone(&cancel);
        thread::Builder::new()
            .name("crabmon-update-download".into())
            .spawn(move || {
                let mut last = Instant::now();
                let outcome = stage(&cache, repo, &version, |received, total| {
                    if last.elapsed() >= Duration::from_millis(70) || received == total {
                        lock(&shared.snapshot).update_progress =
                            UpdateProgress::Downloading { received, total };
                        ctx.request_repaint();
                        last = Instant::now();
                    }
                    !at_start.load(Ordering::Relaxed)
                });
                let outcome = if at_start.load(Ordering::Relaxed) {
                    Err("Descarga cancelada.".into())
                } else {
                    outcome
                };
                let _ = tx.send(outcome);
                ctx.request_repaint();
            })
            .map_err(display)?;
        Ok(Self { cancel, result })
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn stage(
    cache: &Path,
    repo: &str,
    version: &str,
    progress: impl FnMut(u64, u64) -> bool,
) -> Result<tempfile::TempDir, String> {
    let installed = env!("CARGO_PKG_VERSION");
    let create_staging = || {
        tempfile::Builder::new()
            .prefix("update-")
            .tempdir_in(cache)
            .map_err(display)
    };
    let open_new = |dir: &Path, name: &str| {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dir.join(name))
            .map_err(display)
    };
    if crabmon_update::configured_key().is_ok() {
        let (manifest, signature) =
            crabmon_update::fetch_manifest(repo, version, installed, false).map_err(display)?;
        let staging = create_staging()?;
        let mut executable = open_new(staging.path(), "installer.exe")?;
        crabmon_update::download_verified(
            &manifest,
            &signature,
            repo,
            installed,
            false,
            &mut executable,
            progress,
        )
        .map_err(display)?;
        executable.sync_all().map_err(display)?;
        for (name, content) in [("manifest.json", manifest), ("manifest.sig", signature)] {
            let mut file = open_new(staging.path(), name)?;
            file.write_all(&content).map_err(display)?;
            file.sync_all().map_err(display)?;
        }
        Ok(staging)
    } else {
        let staging = create_staging()?;
        let mut executable = open_new(staging.path(), "installer.exe")?;
        crabmon_update::download_github_installer(
            repo,
            version,
            installed,
            &mut executable,
            progress,
        )
        .map_err(display)?;
        executable.sync_all().map_err(display)?;
        Ok(staging)
    }
}
