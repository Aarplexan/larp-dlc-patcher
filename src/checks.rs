//! Le diagnostic : tout ce qu'il faut pour compiler larp et l'installer.
//! Chaque vérification tourne dans son propre fil et envoie son résultat dès
//! qu'il est prêt.

use std::path::PathBuf;
use std::sync::mpsc::Sender;

use crate::config::Config;
use crate::i18n::{Lang, Tr, f, size};
use crate::util::{cmd, existing_ancestor};
use crate::{github, larp};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CheckId {
    Cargo,
    Host,
    Msvc,
    Sdk,
    Larp,
    Game,
    Github,
    Disk,
}

impl CheckId {
    pub const ALL: [CheckId; 8] = [
        CheckId::Cargo,
        CheckId::Host,
        CheckId::Msvc,
        CheckId::Sdk,
        CheckId::Larp,
        CheckId::Game,
        CheckId::Github,
        CheckId::Disk,
    ];
    pub fn label(self, t: &Tr) -> &'static str {
        match self {
            CheckId::Cargo => t.chk_cargo,
            CheckId::Host => t.chk_host,
            CheckId::Msvc => t.chk_msvc,
            CheckId::Sdk => t.chk_sdk,
            CheckId::Larp => t.chk_larp,
            CheckId::Game => t.chk_game,
            CheckId::Github => t.chk_github,
            CheckId::Disk => t.chk_disk,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CheckState {
    Running,
    Pass,
    Warn,
    Fail,
    NotApplicable,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FixKind {
    Install,
    Open,
}

#[derive(Clone, Debug)]
pub struct Check {
    pub id: CheckId,
    pub state: CheckState,
    pub detail: String,
    /// Bouton proposé : (sorte, adresse web ou dossier).
    pub fix: Option<(FixKind, String)>,
}

impl Check {
    pub fn running(id: CheckId, t: &Tr) -> Self {
        Check { id, state: CheckState::Running, detail: t.chk_running.into(), fix: None }
    }
    fn new(id: CheckId, state: CheckState, detail: impl Into<String>) -> Self {
        Check { id, state, detail: detail.into(), fix: None }
    }
    fn with_fix(mut self, kind: FixKind, target: &str) -> Self {
        self.fix = Some((kind, target.into()));
        self
    }
}

const RUSTUP_URL: &str = "https://rustup.rs";
const BUILD_TOOLS_URL: &str = "https://visualstudio.microsoft.com/visual-cpp-build-tools/";
const SDK_URL: &str = "https://developer.microsoft.com/windows/downloads/windows-sdk/";

pub fn spawn(cfg: Config, lang: Lang, tx: Sender<Check>, repaint: impl Fn() + Send + Sync + 'static) {
    std::thread::spawn(move || {
        let t = lang.t();
        std::thread::scope(|s| {
            for id in CheckId::ALL {
                let (cfg, tx, repaint) = (&cfg, tx.clone(), &repaint);
                s.spawn(move || {
                    let _ = tx.send(run_one(id, cfg, t));
                    repaint();
                });
            }
        });
    });
}

fn toolchain_env(c: &mut std::process::Command, cfg: &Config) {
    if !cfg.toolchain.trim().is_empty() {
        c.env("RUSTUP_TOOLCHAIN", cfg.toolchain.trim());
    }
}

fn first_line(b: &[u8]) -> String {
    String::from_utf8_lossy(b).lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_owned()
}

fn run_one(id: CheckId, cfg: &Config, t: &Tr) -> Check {
    use CheckState::*;
    match id {
        CheckId::Cargo => {
            let mut c = cmd("cargo");
            c.arg("--version");
            toolchain_env(&mut c, cfg);
            match c.output() {
                Ok(o) if o.status.success() => Check::new(id, Pass, first_line(&o.stdout)),
                Ok(o) => Check::new(id, Fail, first_line(&o.stderr)).with_fix(FixKind::Install, RUSTUP_URL),
                Err(_) => Check::new(id, Fail, t.d_not_found).with_fix(FixKind::Install, RUSTUP_URL),
            }
        }
        CheckId::Host => {
            let mut c = cmd("rustc");
            c.arg("-vV");
            toolchain_env(&mut c, cfg);
            let host = c.output().ok().and_then(|o| {
                String::from_utf8_lossy(&o.stdout).lines().find_map(|l| l.strip_prefix("host: ").map(str::to_owned))
            });
            match host {
                None => Check::new(id, Fail, t.d_not_found).with_fix(FixKind::Install, RUSTUP_URL),
                Some(h) if h.contains("windows-msvc") => Check::new(id, Pass, h),
                Some(h) if !cfg!(windows) => Check::new(id, NotApplicable, format!("{h} · {}", t.d_not_windows)),
                Some(h) => Check::new(id, Fail, f(t.d_host_bad, &[&h])).with_fix(FixKind::Install, RUSTUP_URL),
            }
        }
        CheckId::Msvc => {
            if !cfg!(windows) {
                return Check::new(id, NotApplicable, t.d_not_windows);
            }
            let pf = std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into());
            let vswhere = PathBuf::from(pf).join(r"Microsoft Visual Studio\Installer\vswhere.exe");
            let name = cmd(&vswhere)
                .args([
                    "-latest",
                    "-products",
                    "*",
                    "-requires",
                    "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
                    "-property",
                    "displayName",
                ])
                .output()
                .ok()
                .map(|o| first_line(&o.stdout))
                .filter(|s| !s.is_empty());
            match name {
                Some(n) => Check::new(id, Pass, n),
                None => Check::new(id, Fail, t.d_msvc_missing).with_fix(FixKind::Install, BUILD_TOOLS_URL),
            }
        }
        CheckId::Sdk => {
            if let Ok(d) = std::env::var("DXC")
                && PathBuf::from(&d).is_file()
            {
                return Check::new(id, Pass, format!("DXC = {d}"));
            }
            if !cfg!(windows) {
                return Check::new(id, NotApplicable, t.d_not_windows);
            }
            let pf = std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into());
            let kits = PathBuf::from(pf).join(r"Windows Kits\10\bin");
            let mut found: Vec<String> = std::fs::read_dir(&kits)
                .map(|rd| {
                    rd.filter_map(Result::ok)
                        .filter(|e| e.path().join(r"x64\dxc.exe").is_file())
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default();
            found.sort_by(|a, b| github::compare_versions(a, b));
            if let Some(v) = found.last() {
                return Check::new(id, Pass, format!("Windows Kits {v}"));
            }
            match cmd("where").arg("dxc").output() {
                Ok(o) if o.status.success() => Check::new(id, Pass, first_line(&o.stdout)),
                _ => Check::new(id, Fail, t.d_sdk_missing).with_fix(FixKind::Install, SDK_URL),
            }
        }
        CheckId::Larp => match cfg.larp() {
            None => Check::new(id, Warn, t.d_larp_missing),
            Some(dir) => match larp::inspect(&dir) {
                None => Check::new(id, Warn, t.d_larp_missing).with_fix(FixKind::Open, &dir.display().to_string()),
                Some(i) => {
                    let v = i.version.clone().unwrap_or_else(|| t.unknown.into());
                    Check::new(id, Pass, format!("{v} · {}", addons_text(t, &i)))
                        .with_fix(FixKind::Open, &dir.display().to_string())
                }
            },
        },
        CheckId::Game => {
            if !cfg!(windows) {
                return Check::new(id, NotApplicable, t.d_not_windows);
            }
            let out = cmd("tasklist").args(["/FI", "IMAGENAME eq larp.exe", "/NH", "/FO", "CSV"]).output();
            match out {
                Ok(o) if String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains("\"larp.exe\"") => {
                    Check::new(id, Warn, t.d_game_running)
                }
                _ => Check::new(id, Pass, t.d_game_closed),
            }
        }
        CheckId::Github => match github::rate_limit(&github::agent()) {
            Ok((rem, lim)) => Check::new(id, if rem < 5 { Warn } else { Pass }, f(t.d_github_ok, &[&rem, &lim])),
            Err(e) => Check::new(id, Fail, f(t.github_error, &[&e])),
        },
        CheckId::Disk => {
            let work = cfg.work();
            match existing_ancestor(&work).map(fs4::available_space) {
                Some(Result::Ok(free)) => {
                    let text = size(t, free);
                    if free < 10 << 30 {
                        Check::new(id, Warn, f(t.d_disk_low, &[&text]))
                    } else {
                        Check::new(id, Pass, f(t.d_disk, &[&text]))
                    }
                }
                _ => Check::new(id, NotApplicable, work.display().to_string()),
            }
        }
    }
}

/// « Add-ons actifs : Ultimate Edition + Vice City Pack », ou l'absence de correctif.
pub fn addons_text(t: &Tr, i: &larp::Installed) -> String {
    if !i.patched {
        return t.no_addons_in_exe.into();
    }
    if i.addons.is_empty() {
        return t.addons_env_only.into();
    }
    f(t.addons_in_exe, &[&addon_names(&i.addons)])
}

pub fn addon_names(ids: &[&str]) -> String {
    ids.iter()
        .map(|i| if *i == crate::fix::ULTIMATE { "Ultimate Edition" } else { "Vice City Pack" })
        .collect::<Vec<_>>()
        .join(" + ")
}
