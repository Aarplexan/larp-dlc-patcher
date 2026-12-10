//! Le dossier Larp installé : quelle version, avec ou sans le correctif, et
//! les sauvegardes de `bin\larp.exe`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::fix;

/// Texte que seul un larp.exe corrigé contient (message de journal de owned_ids()).
const PATCH_MARK: &[u8] = b"store: add-ons the user owns (LARP_OWNED)";

#[derive(Clone, Debug, Default)]
pub struct Installed {
    /// Version lue dans BUILD.txt (`v1.3.0`).
    pub version: Option<String>,
    /// Le correctif est présent dans larp.exe.
    pub patched: bool,
    /// Add-ons activés par défaut dans larp.exe (ids du store).
    pub addons: Vec<&'static str>,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

pub fn exe(larp: &Path) -> PathBuf {
    larp.join("bin").join("larp.exe")
}

/// Regarde le dossier Larp. `None` s'il n'y a pas de bin\larp.exe.
pub fn inspect(larp: &Path) -> Option<Installed> {
    let exe = exe(larp);
    let meta = fs::metadata(&exe).ok()?;
    let bytes = fs::read(&exe).ok()?;
    let (patched, addons) = scan_exe(&bytes);
    let version = fs::read_to_string(larp.join("BUILD.txt")).ok().and_then(|t| version_in(&t));
    Some(Installed { version, patched, addons, size: meta.len(), modified: meta.modified().ok() })
}

/// (correctif présent, add-ons activés par défaut) d'après le contenu d'un larp.exe.
pub fn scan_exe(bytes: &[u8]) -> (bool, Vec<&'static str>) {
    let patched = find(bytes, PATCH_MARK);
    let mut addons = Vec::new();
    if patched {
        for id in [fix::ULTIMATE, fix::VICE_CITY] {
            if find(bytes, id.as_bytes()) {
                addons.push(id);
            }
        }
    }
    (patched, addons)
}

fn find(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

/// La première version `vX.Y…` d'un BUILD.txt (« LARP v1.2.1 (UPDATE … »).
pub fn version_in(text: &str) -> Option<String> {
    for line in text.lines().take(5) {
        for word in line.split(|c: char| c.is_whitespace() || c == '(' || c == ',') {
            let w = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '.');
            let mut chars = w.chars();
            if matches!(chars.next(), Some('v' | 'V'))
                && chars.next().is_some_and(|c| c.is_ascii_digit())
                && w.contains('.')
            {
                return Some(format!("v{}", &w[1..]));
            }
        }
    }
    None
}

/// Dossiers Larp probables sur ce PC (ceux qui contiennent bin\larp.exe),
/// pour la première étape : racines des disques, dossiers de jeux, Bureau,
/// Téléchargements, Documents ; jusqu'à deux niveaux sous un dossier dont le
/// nom contient « larp » (un ZIP FULL extrait donne `larp-vX-FULL\Larp`).
pub fn detect() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        for d in b'C'..=b'Z' {
            let drive = PathBuf::from(format!("{}:\\", d as char));
            if drive.is_dir() {
                for sub in ["", "Games", "Jeux", "Juegos", "Spiele", "Giochi", "Gry", "Oyunlar"] {
                    roots.push(if sub.is_empty() { drive.clone() } else { drive.join(sub) });
                }
            }
        }
    }
    if let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        let home = PathBuf::from(home);
        for sub in ["", "Desktop", "Downloads", "Documents", "Games"] {
            roots.push(if sub.is_empty() { home.clone() } else { home.join(sub) });
        }
    }
    let mut found: Vec<PathBuf> = Vec::new();
    let add = |p: PathBuf, found: &mut Vec<PathBuf>| {
        if exe(&p).is_file() && !found.contains(&p) {
            found.push(p);
        }
    };
    for root in roots {
        let Ok(rd) = fs::read_dir(&root) else { continue };
        for e in rd.filter_map(Result::ok).take(500) {
            if !e.file_name().to_string_lossy().to_ascii_lowercase().contains("larp") || !e.path().is_dir() {
                continue;
            }
            let p = e.path();
            add(p.clone(), &mut found);
            if let Ok(inner) = fs::read_dir(&p) {
                for e2 in inner.filter_map(Result::ok).take(50) {
                    add(e2.path(), &mut found);
                }
            }
        }
    }
    found.truncate(6);
    found
}

#[derive(Clone, Debug)]
pub struct Backup {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// Les sauvegardes `bin\larp.exe.bak*`, les plus récentes d'abord.
pub fn backups(larp: &Path) -> Vec<Backup> {
    let Ok(rd) = fs::read_dir(larp.join("bin")) else { return Vec::new() };
    let mut v: Vec<Backup> = rd
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().to_ascii_lowercase().starts_with("larp.exe.bak"))
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            meta.is_file().then(|| Backup {
                path: e.path(),
                name: e.file_name().to_string_lossy().into_owned(),
                size: meta.len(),
                modified: meta.modified().ok(),
            })
        })
        .collect();
    v.sort_by_key(|b| std::cmp::Reverse(b.modified));
    v
}

/// Remplace bin\larp.exe par la sauvegarde, après avoir sauvegardé l'actuel.
/// Rend le nom de la sauvegarde de l'actuel.
pub fn restore(larp: &Path, backup: &Path) -> Result<Option<PathBuf>, String> {
    let dst = exe(larp);
    let mut saved = None;
    if dst.is_file() {
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let keep = larp.join("bin").join(format!("larp.exe.bak-before-restore-{stamp}"));
        fs::copy(&dst, &keep).map_err(|e| e.to_string())?;
        saved = Some(keep);
    }
    fs::copy(backup, &dst).map_err(|e| e.to_string())?;
    Ok(saved)
}

/// Les fichiers .zip d'un dossier, les plus récents d'abord.
pub fn zips(dir: &Path) -> Vec<Backup> {
    let Ok(rd) = fs::read_dir(dir) else { return Vec::new() };
    let mut v: Vec<Backup> = rd
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().to_ascii_lowercase().ends_with(".zip"))
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            Some(Backup {
                path: e.path(),
                name: e.file_name().to_string_lossy().into_owned(),
                size: meta.len(),
                modified: meta.modified().ok(),
            })
        })
        .collect();
    v.sort_by_key(|b| std::cmp::Reverse(b.modified));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_versions() {
        assert_eq!(version_in("LARP v1.2.1 (UPDATE — Windows NVIDIA (main))\nBranch: main").as_deref(), Some("v1.2.1"));
        assert_eq!(version_in("larp v1.1.6 - Community Enhanced Fork").as_deref(), Some("v1.1.6"));
        assert_eq!(version_in("LARP v1.3.0 (local build - Windows NVIDIA)\r\n").as_deref(), Some("v1.3.0"));
        assert_eq!(version_in("larp.exe built 2026-12-05 18:12:45; checkout at commit 67a25de"), None);
    }

    #[test]
    fn detects_the_fix_in_an_exe() {
        let plain = b"....store: durable licence ... LARP_TRAINER ...".to_vec();
        assert_eq!(scan_exe(&plain), (false, vec![]));
        let mut ours = plain.clone();
        ours.extend_from_slice(b"\0store: add-ons the user owns (LARP_OWNED)\09PN4LLBR8RCH,9PLVSSH8849X\0");
        assert_eq!(scan_exe(&ours), (true, vec![fix::ULTIMATE, fix::VICE_CITY]));
        let mut cnf = plain;
        cnf.extend_from_slice(b"store: add-ons the user owns (LARP_OWNED)");
        assert_eq!(scan_exe(&cnf), (true, vec![]));
    }

    #[test]
    fn detects_larp_folders_in_home() {
        let home = std::env::temp_dir().join(format!("lvp-home-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("Downloads/larp-v1.3.0-windows-FULL/Larp/bin")).unwrap();
        fs::write(home.join("Downloads/larp-v1.3.0-windows-FULL/Larp/bin/larp.exe"), "x").unwrap();
        fs::create_dir_all(home.join("Desktop/Larp/bin")).unwrap();
        fs::write(home.join("Desktop/Larp/bin/larp.exe"), "x").unwrap();
        fs::create_dir_all(home.join("Desktop/other/bin")).unwrap();
        let old = (std::env::var_os("HOME"), std::env::var_os("USERPROFILE"));
        // SAFETY : test isolé, pas d'autre fil qui lit ces variables pendant ce test.
        unsafe {
            std::env::set_var("HOME", &home);
            std::env::set_var("USERPROFILE", &home);
        }
        let found = detect();
        unsafe {
            for (k, v) in [("HOME", old.0), ("USERPROFILE", old.1)] {
                match v {
                    Some(v) => std::env::set_var(k, v),
                    None => std::env::remove_var(k),
                }
            }
        }
        assert!(found.contains(&home.join("Desktop/Larp")));
        assert!(found.contains(&home.join("Downloads/larp-v1.3.0-windows-FULL/Larp")));
        assert!(!found.iter().any(|p| p.ends_with("other")));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn backups_and_restore() {
        let dir = std::env::temp_dir().join(format!("lvp-bk-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::write(dir.join("bin/larp.exe"), "NEW").unwrap();
        fs::write(dir.join("bin/larp.exe.bak-before-v1.3.0"), "OLD").unwrap();
        fs::write(dir.join("bin/launch.ps1.bak"), "x").unwrap();
        let b = backups(&dir);
        assert_eq!(b.len(), 1);
        let saved = restore(&dir, &b[0].path).unwrap().unwrap();
        assert_eq!(fs::read_to_string(dir.join("bin/larp.exe")).unwrap(), "OLD");
        assert_eq!(fs::read_to_string(saved).unwrap(), "NEW");
        assert_eq!(backups(&dir).len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }
}
