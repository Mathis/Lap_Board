//! Backup button: copies every file of the app's data folder (drivers, cars,
//! photos, statistics, tracks, settings…) into a new dated folder under
//! `LapBoard\Backups`. Older backups are kept.

use super::*;
use std::path::{Path, PathBuf};

/// The app's data folder (`%APPDATA%\LapBoard`).
pub(crate) fn data_dir() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("LapBoard"))
}

/// Where the backups go (`%APPDATA%\LapBoard\Backups`).
pub(crate) fn backup_dir() -> Option<PathBuf> {
    data_dir().map(|d| d.join("Backups"))
}

/// Copy everything in `from` to `to` (with sub-folders), leaving out the folder `skip`.
/// Returns how many files were copied.
fn copy_dir(from: &Path, to: &Path, skip: &Path) -> std::io::Result<usize> {
    std::fs::create_dir_all(to)?;
    let mut n = 0;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let path = entry.path();
        if path == skip {
            continue;
        }
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            n += copy_dir(&path, &target, skip)?;
        } else {
            std::fs::copy(&path, &target)?;
            n += 1;
        }
    }
    Ok(n)
}

/// Copy the data folder `data` into a new folder named `stamp` under `data\Backups`.
fn backup_into(data: &Path, stamp: &str) -> Result<(PathBuf, usize), String> {
    if !data.exists() {
        return Err("There is no data to back up yet.".into());
    }
    let root = data.join("Backups");
    // two backups in the same second get their own folders
    let mut dest = root.join(stamp);
    let mut k = 2;
    while dest.exists() {
        dest = root.join(format!("{stamp}_{k}"));
        k += 1;
    }
    let n = copy_dir(data, &dest, &root).map_err(|e| e.to_string())?;
    Ok((dest, n))
}

/// Make a backup now. Returns its folder and the number of files.
pub(crate) fn make_backup() -> Result<(PathBuf, usize), String> {
    let data = data_dir().ok_or_else(|| "The data folder was not found.".to_string())?;
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    backup_into(&data, &stamp)
}

/// Name of the newest backup folder (its date and time), if there is one.
pub(crate) fn last_backup() -> Option<String> {
    let dir = backup_dir()?;
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .max()
}

/// "2026-11-26_10-15-03" → "26.11.2026 10:15"
fn nice(stamp: &str) -> String {
    let p: Vec<&str> = stamp.split(['-', '_']).collect();
    if p.len() >= 5 {
        format!("{}.{}.{} {}:{}", p[2], p[1], p[0], p[3], p[4])
    } else {
        stamp.to_string()
    }
}

impl App {
    /// The 💾 button in the header: a click makes a backup, a right-click opens the backup folder.
    pub(crate) fn backup_button(&mut self, ui: &mut egui::Ui) {
        let flash = self.backup_flash.filter(|(t, _)| t.elapsed().as_secs() < 3);
        let (icon, fill) = match flash {
            Some((_, true)) => ("✔", Color32::from_rgb(40, 130, 70)),
            Some((_, false)) => ("✖", Color32::from_rgb(140, 40, 40)),
            None => ("💾", Color32::from_rgb(36, 40, 52)),
        };
        if flash.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
        let last = self.backup_last.clone().map(|s| nice(&s)).unwrap_or_else(|| tr("never"));
        let resp = ui
            .add(egui::Button::new(RichText::new(icon).size(15.0).color(TEXT)).fill(fill).min_size(Vec2::new(30.0, 22.0)))
            .on_hover_text(tr(format!(
                "Backup: copies all data (drivers, cars, photos, statistics, tracks, settings) into a new folder under LapBoard\\Backups.\nLast backup: {last}\nRight-click: open the backup folder"
            )));
        if resp.clicked() {
            self.backup_now();
        }
        resp.context_menu(|ui| {
            if ui.button(tr("💾 Make a backup now")).clicked() {
                self.backup_now();
                ui.close_menu();
            }
            if ui.button(tr("📂 Open the backup folder")).clicked() {
                self.open_backup_folder();
                ui.close_menu();
            }
        });
    }

    pub(crate) fn backup_now(&mut self) {
        if self.screenshot.is_some() {
            return;
        }
        // the newest state of the files first
        self.garage.save();
        match make_backup() {
            Ok((dir, n)) => {
                self.backup_last = dir.file_name().map(|s| s.to_string_lossy().to_string());
                self.backup_flash = Some((Instant::now(), true));
                self.push_log(format!("Backup saved: {n} files in {}", dir.display()));
            }
            Err(e) => {
                self.backup_flash = Some((Instant::now(), false));
                self.push_log(format!("Backup failed: {e}"));
            }
        }
    }

    fn open_backup_folder(&mut self) {
        let Some(dir) = backup_dir() else { return };
        let _ = std::fs::create_dir_all(&dir);
        #[cfg(windows)]
        let _ = std::process::Command::new("explorer").arg(&dir).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_copies_everything_but_older_backups() {
        let data = std::env::temp_dir().join(format!("lapboard-backup-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(data.join("photos")).unwrap();
        std::fs::write(data.join("garage.txt"), "driver\tMia\n").unwrap();
        std::fs::write(data.join("photos").join("car.png"), [1u8, 2, 3]).unwrap();
        let (first, n) = backup_into(&data, "2026-11-26_10-00-00").unwrap();
        assert_eq!(n, 2);
        assert_eq!(std::fs::read_to_string(first.join("garage.txt")).unwrap(), "driver\tMia\n");
        assert!(first.join("photos").join("car.png").exists());
        // a second backup does not copy the first one into itself
        let (second, n) = backup_into(&data, "2026-11-26_10-00-00").unwrap();
        assert_eq!(n, 2);
        assert!(second.ends_with("2026-11-26_10-00-00_2"));
        assert!(!second.join("Backups").exists());
        assert_eq!(nice("2026-11-26_10-15-03"), "26.11.2026 10:15");
        let _ = std::fs::remove_dir_all(&data);
    }
}
