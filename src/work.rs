//! Le travail, dans un fil à part : version, téléchargement du code,
//! extraction, correctif, `cargo build`, ZIP et installation. Il parle à
//! l'interface par des messages ([`Msg`]) et s'arrête proprement si on
//! l'annule.

use std::cell::RefCell;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use crate::checks::addon_names;
use crate::config::Config;
use crate::github::{self, DownloadError, Release};
use crate::hints::{Hint, hint_for};
use crate::i18n::{Lang, Tr, f, size};
use crate::util::{cmd, sha256};
use crate::{fix, larp};

pub const STEP_COUNT: usize = 6;
/// Part de chaque étape dans la barre de progression générale.
pub const STEP_WEIGHTS: [f32; STEP_COUNT] = [0.02, 0.10, 0.04, 0.01, 0.78, 0.05];

pub fn step_label(i: usize, t: &Tr) -> &'static str {
    [t.step_release, t.step_download, t.step_extract, t.step_fix, t.step_build, t.step_package][i]
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StepState {
    Waiting,
    Running,
    Done,
    Skipped,
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Info,
    Good,
    Warn,
    Error,
    Cargo,
    Step,
}

pub enum Msg {
    Log(Level, String),
    Step(usize, StepState, String),
    /// Avancement de l'étape en cours, de 0 à 1 (None : indéterminé).
    Progress(Option<f32>),
    Hint(Hint),
    Done(Outcome),
}

pub enum Outcome {
    /// En boîte : le résumé est bien plus gros que les autres variantes.
    Ok(Box<Summary>),
    Failed(String),
    Cancelled,
}

#[derive(Clone, Default)]
pub struct Summary {
    pub tag: String,
    pub exe: PathBuf,
    pub exe_sha: String,
    pub zips: Vec<(PathBuf, u64, String)>,
    pub installed: Option<PathBuf>,
    pub verified: bool,
    pub addons: String,
    pub release_dir: PathBuf,
    pub log_file: Option<PathBuf>,
}

pub struct Job {
    pub cfg: Config,
    pub lang: Lang,
    /// La release choisie dans l'interface ; `None` : à chercher (épinglée ou dernière stable).
    pub release: Option<Release>,
}

enum Stop {
    Fail(String),
    Cancelled,
}
impl From<String> for Stop {
    fn from(s: String) -> Self {
        Stop::Fail(s)
    }
}

struct Ctx {
    tx: Sender<Msg>,
    repaint: Box<dyn Fn() + Send>,
    cancel: Arc<AtomicBool>,
    t: &'static Tr,
    record: RefCell<Vec<String>>,
    hints: RefCell<Vec<Hint>>,
}

impl Ctx {
    fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        (self.repaint)();
    }
    fn log(&self, l: Level, text: impl Into<String>) {
        let text = text.into();
        if matches!(l, Level::Error | Level::Warn | Level::Cargo)
            && let Some(h) = hint_for(&text)
        {
            self.hint(h);
        }
        self.record.borrow_mut().push(text.clone());
        self.send(Msg::Log(l, text));
    }
    fn hint(&self, h: Hint) {
        if !self.hints.borrow().contains(&h) {
            self.hints.borrow_mut().push(h);
            self.send(Msg::Hint(h));
        }
    }
    fn step(&self, i: usize, s: StepState, detail: impl Into<String>) {
        let detail = detail.into();
        if s == StepState::Running && detail.is_empty() {
            self.log(Level::Step, format!("▶ {}", step_label(i, self.t)));
        }
        self.send(Msg::Step(i, s, detail));
    }
    fn progress(&self, p: Option<f32>) {
        self.send(Msg::Progress(p));
    }
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    fn check(&self) -> Result<(), Stop> {
        if self.cancelled() { Err(Stop::Cancelled) } else { Ok(()) }
    }
    fn io(&self, what: &Path, e: impl std::fmt::Display) -> Stop {
        Stop::Fail(f(self.t.w_io, &[&what.display(), &e]))
    }
}

/// Lance le travail ; rend le drapeau à mettre à vrai pour l'annuler.
pub fn spawn(job: Job, tx: Sender<Msg>, repaint: impl Fn() + Send + 'static) -> Arc<AtomicBool> {
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    std::thread::spawn(move || {
        let ctx = Ctx {
            tx,
            repaint: Box::new(repaint),
            cancel: flag,
            t: job.lang.t(),
            record: RefCell::new(Vec::new()),
            hints: RefCell::new(Vec::new()),
        };
        let started = Instant::now();
        let res = run(&job, &ctx);
        match &res {
            Err(Stop::Cancelled) => ctx.log(Level::Warn, ctx.t.w_cancelled),
            Err(Stop::Fail(e)) => ctx.log(Level::Error, format!("✖ {e}")),
            Ok(_) => {}
        }
        let log_file = save_log(&job.cfg, &ctx, &res, started);
        let outcome = match res {
            Ok(mut s) => {
                s.log_file = log_file;
                Outcome::Ok(Box::new(s))
            }
            Err(Stop::Cancelled) => Outcome::Cancelled,
            Err(Stop::Fail(e)) => Outcome::Failed(e),
        };
        ctx.send(Msg::Done(outcome));
    });
    cancel
}

fn run(job: &Job, ctx: &Ctx) -> Result<Summary, Stop> {
    let (cfg, t) = (&job.cfg, ctx.t);
    let ids = cfg.ids();
    if ids.is_empty() {
        return Err(t.w_no_addons.to_owned().into());
    }
    if cfg.work_dir.trim().is_empty() {
        return Err(t.w_no_workdir.to_owned().into());
    }
    let work = cfg.work();
    fs::create_dir_all(&work).map_err(|e| ctx.io(&work, e))?;
    let names = addon_names(&ids);

    // Rust est-il là ?
    let mut c = cmd("cargo");
    c.arg("--version");
    if !cfg.toolchain.trim().is_empty() {
        c.env("RUSTUP_TOOLCHAIN", cfg.toolchain.trim());
    }
    match c.output() {
        Ok(o) if o.status.success() => ctx.log(Level::Info, String::from_utf8_lossy(&o.stdout).trim().to_owned()),
        Ok(o) => {
            let msg = String::from_utf8_lossy(&o.stderr).trim().to_owned();
            ctx.log(Level::Error, msg.clone());
            return Err(Stop::Fail(if msg.is_empty() { t.w_cargo_missing.into() } else { msg }));
        }
        Err(_) => return Err(t.w_cargo_missing.to_owned().into()),
    }

    // 1. Version
    ctx.step(0, StepState::Running, "");
    let agent = github::agent();
    let repo = cfg.repo();
    let rel = match &job.release {
        Some(r) => r.clone(),
        None => {
            let fetch = |e: String| {
                ctx.log(Level::Error, e.clone());
                Stop::Fail(f(t.w_github_fail, &[&repo, &e]))
            };
            match &cfg.pinned {
                Some(tag) => github::releases(&agent, &repo)
                    .map_err(fetch)?
                    .into_iter()
                    .find(|r| &r.tag_name == tag)
                    .ok_or_else(|| Stop::Fail(f(t.w_tag_not_found, &[tag, &repo])))?,
                None => github::latest(&agent, &repo).map_err(fetch)?,
            }
        }
    };
    let tag = rel.tag_name.clone();
    let date = rel.published().map(|d| d.format(t.date_fmt).to_string()).unwrap_or_default();
    ctx.log(Level::Good, f(t.w_selected, &[&rel.title(), &date]));
    ctx.step(0, StepState::Done, if rel.prerelease { format!("{tag} · {}", t.prerelease) } else { tag.clone() });
    ctx.check()?;

    let safe_tag: String =
        tag.chars().map(|c| if c.is_ascii_alphanumeric() || ".-_".contains(c) { c } else { '_' }).collect();
    let src = work.join(format!("larp-{safe_tag}"));
    let zip_path = work.join("downloads").join(format!("larp-{safe_tag}-source.zip"));
    let reuse = !cfg.fresh && src.join("Cargo.toml").is_file() && src.join(fix::XSTORE_PATH).is_file();

    // 2. Téléchargement
    if reuse {
        ctx.step(1, StepState::Skipped, t.d_skipped);
        ctx.log(Level::Info, f(t.w_reuse, &[&src.display()]));
    } else {
        ctx.step(1, StepState::Running, "");
        let dl = zip_path.parent().unwrap();
        fs::create_dir_all(dl).map_err(|e| ctx.io(dl, e))?;
        ctx.log(Level::Info, f(t.w_downloading, &[&rel.zipball_url]));
        let got = github::download(&agent, &rel.zipball_url, &zip_path, &ctx.cancel, |done, total| {
            ctx.progress(total.map(|tot| done as f32 / tot.max(1) as f32));
            ctx.send(Msg::Step(1, StepState::Running, size(t, done)));
        });
        let bytes = match got {
            Ok(b) => b,
            Err(DownloadError::Cancelled) => return Err(Stop::Cancelled),
            Err(DownloadError::Failed(e)) => {
                ctx.log(Level::Error, e.clone());
                return Err(Stop::Fail(f(t.w_github_fail, &[&repo, &e])));
            }
        };
        ctx.step(1, StepState::Done, size(t, bytes));
    }

    // 3. Extraction, toujours dans un dossier neuf : pas de fichiers d'une autre version.
    if reuse {
        ctx.step(2, StepState::Skipped, t.d_skipped);
    } else {
        ctx.step(2, StepState::Running, "");
        if src.exists() {
            fs::remove_dir_all(&src).map_err(|e| ctx.io(&src, e))?;
        }
        let n = extract(&zip_path, &src, ctx)?;
        ctx.log(Level::Info, f(t.w_extracted, &[&src.display()]));
        ctx.step(2, StepState::Done, f(t.d_files, &[&n]));
    }

    // 4. Correctif
    ctx.step(3, StepState::Running, "");
    let xs = src.join(fix::XSTORE_PATH);
    let text = fs::read_to_string(&xs).map_err(|e| ctx.io(&xs, e))?;
    let (patched, outcome) = fix::apply(&text, &ids).map_err(|e| {
        ctx.hint(Hint::Fix);
        Stop::Fail(f(t.w_fix_fail, &[&e]))
    })?;
    if patched != text {
        fs::write(&xs, patched).map_err(|e| ctx.io(&xs, e))?;
    }
    let (msg, detail) = match outcome {
        fix::Outcome::Applied => (t.w_fix_applied, t.d_applied),
        fix::Outcome::Updated => (t.w_fix_updated, t.d_updated),
        fix::Outcome::Unchanged => (t.w_fix_unchanged, t.d_unchanged),
    };
    ctx.log(Level::Good, f(msg, &[&names]));
    ctx.step(3, StepState::Done, detail);
    ctx.check()?;

    // 5. Compilation
    ctx.step(4, StepState::Running, "");
    ctx.progress(None);
    let target = if cfg.shared_cache { work.join("target") } else { src.join("target") };
    let t0 = Instant::now();
    build(&src, &target, cfg, ctx)?;
    let exe = target.join("release").join(format!("larp{}", std::env::consts::EXE_SUFFIX));
    if !exe.is_file() {
        return Err(Stop::Fail(f(t.w_exe_missing, &[&exe.display()])));
    }
    ctx.step(4, StepState::Done, crate::util::duration(t0.elapsed().as_secs_f32()));

    // 6. ZIP et installation
    ctx.step(5, StepState::Running, "");
    let exe_bytes = fs::read(&exe).map_err(|e| ctx.io(&exe, e))?;
    let exe_sha = sha256(&exe_bytes);
    ctx.log(Level::Info, format!("larp.exe  SHA-256 {exe_sha}"));
    let build_txt = format!(
        "LARP {tag} (local build - Windows NVIDIA)\r\nAdd-ons on by default: {names}\r\nlarp.exe SHA-256: {exe_sha}\r\nBuilt by larp-vice-patcher {}\r\n",
        env!("CARGO_PKG_VERSION")
    );
    let release_dir = cfg.release_dir();
    let mut summary = Summary {
        tag: tag.clone(),
        exe: exe.clone(),
        exe_sha: exe_sha.clone(),
        addons: names.clone(),
        release_dir: release_dir.clone(),
        ..Default::default()
    };

    let larp_dir = cfg.larp();
    if (cfg.zips || cfg.install) && larp_dir.is_none() {
        ctx.log(Level::Warn, t.w_no_larp_dir);
    }
    if cfg.zips {
        fs::create_dir_all(&release_dir).map_err(|e| ctx.io(&release_dir, e))?;
        let upd = release_dir.join(format!("larp-{safe_tag}-windows-UPDATE.zip"));
        write_zip(&upd, |z| {
            z.file("Larp/bin/larp.exe", &exe_bytes)?;
            z.file("Larp/BUILD.txt", build_txt.as_bytes())
        })
        .map_err(|e| ctx.io(&upd, e))?;
        summary.zips.push(zip_info(&upd));
        if let Some(larp) = &larp_dir {
            let full = release_dir.join(format!("larp-{safe_tag}-windows-FULL.zip"));
            write_zip(&full, |z| {
                z.tree(larp, "Larp", &keep_in_full)?;
                z.file("Larp/bin/larp.exe", &exe_bytes)?;
                z.file("Larp/BUILD.txt", build_txt.as_bytes())
            })
            .map_err(|e| ctx.io(&full, e))?;
            summary.zips.push(zip_info(&full));
        }
        for (p, bytes, sha) in &summary.zips {
            ctx.log(Level::Good, format!("{}  {}  {sha}", p.file_name().unwrap().to_string_lossy(), size(t, *bytes)));
        }
    }
    if cfg.install
        && let Some(larp) = &larp_dir
    {
        let dst = larp::exe(larp);
        if dst.is_file() {
            let bak = larp.join("bin").join(format!("larp.exe.bak-before-{safe_tag}"));
            if !bak.exists() {
                fs::copy(&dst, &bak).map_err(|e| ctx.io(&bak, e))?;
                ctx.log(Level::Info, f(t.w_backup, &[&bak.display()]));
            }
        }
        if let Err(e) = fs::write(&dst, &exe_bytes) {
            let msg = e.to_string();
            ctx.log(Level::Error, msg.clone());
            if let Some(h) = hint_for(&msg) {
                ctx.hint(h);
            }
            return Err(Stop::Fail(f(t.w_install_fail, &[&dst.display(), &msg])));
        }
        let _ = fs::write(larp.join("BUILD.txt"), build_txt.as_bytes());
        ctx.log(Level::Good, f(t.w_installed, &[&dst.display()]));
        // Relecture : même contenu, et le correctif est bien dedans.
        let back = fs::read(&dst).unwrap_or_default();
        let (has_fix, _) = larp::scan_exe(&back);
        if sha256(&back) == exe_sha && has_fix {
            ctx.log(Level::Good, t.w_verified);
            summary.verified = true;
        } else {
            ctx.log(Level::Warn, t.w_verify_fail);
        }
        summary.installed = Some(dst);
    }
    ctx.step(5, StepState::Done, if summary.installed.is_some() { t.d_installed } else { t.d_ready });
    ctx.log(Level::Good, format!("★ {}", f(t.w_done, &[&tag, &names])));
    Ok(summary)
}

/// Ce que le ZIP FULL reprend du dossier Larp : tout sauf les données du joueur
/// et les sauvegardes.
fn keep_in_full(rel: &str) -> bool {
    let top = rel.split('/').next().unwrap_or("");
    let lower = rel.to_ascii_lowercase();
    !["cache", "data", "logs", "game-dir.txt", "controls.ini"].contains(&top)
        && !lower.ends_with(".bak")
        && !lower.ends_with(".orig")
        && !lower.contains(".bak-")
        && rel != "bin/larp.exe"
        && rel != "BUILD.txt"
}

/// Extrait l'archive de GitHub (un dossier racine `proprio-depot-sha/`) dans `to`.
fn extract(zip: &Path, to: &Path, ctx: &Ctx) -> Result<usize, Stop> {
    let t = ctx.t;
    let file = fs::File::open(zip).map_err(|e| ctx.io(zip, e))?;
    let mut a = zip::ZipArchive::new(file).map_err(|e| Stop::Fail(f(t.w_archive_bad, &[&e])))?;
    let total = a.len();
    let mut files = 0;
    for i in 0..total {
        if i % 64 == 0 {
            ctx.check()?;
            ctx.progress(Some(i as f32 / total.max(1) as f32));
        }
        let mut e = a.by_index(i).map_err(|e| Stop::Fail(f(t.w_archive_bad, &[&e])))?;
        let Some(name) = e.enclosed_name() else { continue };
        let rel: PathBuf = name.components().skip(1).collect();
        if rel.as_os_str().is_empty() {
            continue;
        }
        let out = to.join(&rel);
        if e.is_dir() {
            fs::create_dir_all(&out).map_err(|err| ctx.io(&out, err))?;
            continue;
        }
        if let Some(p) = out.parent() {
            fs::create_dir_all(p).map_err(|err| ctx.io(p, err))?;
        }
        let mut w = fs::File::create(&out).map_err(|err| ctx.io(&out, err))?;
        std::io::copy(&mut e, &mut w).map_err(|err| ctx.io(&out, err))?;
        files += 1;
    }
    ctx.progress(None);
    Ok(files)
}

/// Lit un flux en coupant aux `\n` **et** aux `\r` : la barre de progression de
/// cargo se réécrit avec des `\r`.
fn pump(mut r: impl Read + Send + 'static, tx: mpsc::Sender<String>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        let mut cur: Vec<u8> = Vec::new();
        let flush = |cur: &mut Vec<u8>| -> bool {
            let text = String::from_utf8_lossy(cur).trim_end().to_owned();
            cur.clear();
            text.trim().is_empty() || tx.send(text).is_ok()
        };
        loop {
            let n = match r.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            for &b in &buf[..n] {
                if b == b'\n' || b == b'\r' {
                    if !cur.is_empty() && !flush(&mut cur) {
                        return;
                    }
                } else {
                    cur.push(b);
                }
            }
        }
        if !cur.is_empty() {
            flush(&mut cur);
        }
    })
}

/// `    Building [=====>   ] 93/94: larp(bin)` → (93, 94).
pub fn cargo_progress(line: &str) -> Option<(u32, u32)> {
    let rest = line.trim_start().strip_prefix("Building [")?;
    let after = &rest[rest.find(']')? + 1..];
    let frac = after.trim_start().split([':', ' ']).next()?;
    let (a, b) = frac.split_once('/')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

fn build(src: &Path, target: &Path, cfg: &Config, ctx: &Ctx) -> Result<(), Stop> {
    let t = ctx.t;
    ctx.log(Level::Info, t.w_building);
    let mut c = cmd("cargo");
    c.args(["build", "--release", "-p", "larp"])
        .current_dir(src)
        .env("CARGO_TARGET_DIR", target)
        .env("CARGO_TERM_COLOR", "never")
        .env("CARGO_TERM_PROGRESS_WHEN", "always")
        .env("CARGO_TERM_PROGRESS_WIDTH", "100")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if !cfg.toolchain.trim().is_empty() {
        c.env("RUSTUP_TOOLCHAIN", cfg.toolchain.trim());
    }
    let mut child = c.spawn().map_err(|e| Stop::Fail(f(t.w_cargo_start_fail, &[&e])))?;
    let (ltx, lrx) = mpsc::channel();
    let p1 = pump(child.stdout.take().unwrap(), ltx.clone());
    let p2 = pump(child.stderr.take().unwrap(), ltx);
    let mut last_progress = Instant::now() - Duration::from_secs(1);
    loop {
        if ctx.cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Stop::Cancelled);
        }
        match lrx.recv_timeout(Duration::from_millis(100)) {
            Ok(text) => {
                if let Some((done, total)) = cargo_progress(&text) {
                    if last_progress.elapsed() > Duration::from_millis(150) || done == total {
                        last_progress = Instant::now();
                        ctx.progress(Some(done as f32 / total.max(1) as f32));
                        ctx.send(Msg::Step(4, StepState::Running, format!("{done}/{total}")));
                    }
                    continue;
                }
                let tr = text.trim_start();
                let level = if tr.starts_with("error") {
                    Level::Error
                } else if tr.starts_with("warning") {
                    Level::Warn
                } else {
                    Level::Cargo
                };
                ctx.log(level, text);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let _ = p1.join();
    let _ = p2.join();
    let status = child.wait().map_err(|e| Stop::Fail(e.to_string()))?;
    if !status.success() {
        return Err(t.w_build_fail.to_owned().into());
    }
    ctx.progress(None);
    Ok(())
}

fn save_log(cfg: &Config, ctx: &Ctx, res: &Result<Summary, Stop>, started: Instant) -> Option<PathBuf> {
    let dir = cfg.work().join("logs");
    fs::create_dir_all(&dir).ok()?;
    let tag = match res {
        Ok(s) => s.tag.clone(),
        Err(Stop::Cancelled) => "cancelled".into(),
        Err(Stop::Fail(_)) => "failed".into(),
    };
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let path = dir.join(format!("build-{tag}-{stamp}.log"));
    let mut text = ctx.record.borrow().join("\r\n");
    text.push_str(&format!("\r\n({})\r\n", crate::util::duration(started.elapsed().as_secs_f32())));
    fs::write(&path, text).ok()?;
    ctx.log(Level::Info, f(ctx.t.w_log_saved, &[&path.display()]));
    Some(path)
}

struct ZipOut {
    z: zip::ZipWriter<fs::File>,
}
impl ZipOut {
    fn opts() -> zip::write::SimpleFileOptions {
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true)
    }
    fn file(&mut self, name: &str, data: &[u8]) -> Result<(), String> {
        self.z.start_file(name, Self::opts()).map_err(|e| e.to_string())?;
        self.z.write_all(data).map_err(|e| e.to_string())
    }
    /// Ajoute l'arbre `dir` sous `prefix`, sauf ce que `keep` refuse (chemins relatifs avec `/`).
    fn tree(&mut self, dir: &Path, prefix: &str, keep: &dyn Fn(&str) -> bool) -> Result<(), String> {
        fn walk(
            z: &mut ZipOut,
            root: &Path,
            dir: &Path,
            prefix: &str,
            keep: &dyn Fn(&str) -> bool,
        ) -> Result<(), String> {
            let mut entries: Vec<_> = fs::read_dir(dir).map_err(|e| e.to_string())?.filter_map(Result::ok).collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                let p = e.path();
                let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                if !keep(&rel) {
                    continue;
                }
                if p.is_dir() {
                    walk(z, root, &p, prefix, keep)?;
                } else {
                    let data = fs::read(&p).map_err(|e| format!("{} : {e}", p.display()))?;
                    z.file(&format!("{prefix}/{rel}"), &data)?;
                }
            }
            Ok(())
        }
        walk(self, dir, dir, prefix, keep)
    }
}

fn write_zip(path: &Path, fill: impl FnOnce(&mut ZipOut) -> Result<(), String>) -> Result<(), String> {
    let file = fs::File::create(path).map_err(|e| e.to_string())?;
    let mut z = ZipOut { z: zip::ZipWriter::new(file) };
    fill(&mut z)?;
    z.z.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn zip_info(p: &Path) -> (PathBuf, u64, String) {
    let data = fs::read(p).unwrap_or_default();
    (p.to_owned(), data.len() as u64, sha256(&data))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_ctx() -> (Ctx, mpsc::Receiver<Msg>) {
        let (tx, rx) = mpsc::channel();
        let ctx = Ctx {
            tx,
            repaint: Box::new(|| {}),
            cancel: Arc::new(AtomicBool::new(false)),
            t: Lang::Fr.t(),
            record: RefCell::new(Vec::new()),
            hints: RefCell::new(Vec::new()),
        };
        (ctx, rx)
    }

    #[test]
    fn reads_cargo_progress() {
        assert_eq!(cargo_progress("    Building [=========>      ] 93/94: larp(bin)        "), Some((93, 94)));
        assert_eq!(cargo_progress("    Building [                ] 0/8: serde_core(build.rs)"), Some((0, 8)));
        assert_eq!(cargo_progress("   Compiling larp v0.1.0"), None);
    }

    #[test]
    fn pump_splits_carriage_returns() {
        let data = b"   Compiling a\n    Building [=> ] 1/2: a\r    Building [==>] 2/2: b\r    Finished\n".to_vec();
        let (tx, rx) = mpsc::channel();
        pump(std::io::Cursor::new(data), tx).join().unwrap();
        let lines: Vec<String> = rx.try_iter().collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(cargo_progress(&lines[2]), Some((2, 2)));
    }

    #[test]
    fn extract_github_zip_then_fix() {
        let dir = std::env::temp_dir().join(format!("lvp-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let zp = dir.join("src.zip");
        write_zip(&zp, |z| {
            z.file("larpcity-larp-54c5a3d/Cargo.toml", b"[workspace]\n")?;
            z.file(
                "larpcity-larp-54c5a3d/crates/larp-hle/src/modules/xstore.rs",
                include_bytes!("../tests/fixtures/xstore_upstream.rs"),
            )
        })
        .unwrap();
        let (ctx, _rx) = test_ctx();
        let out = dir.join("larp-v9.9.9");
        assert_eq!(extract(&zp, &out, &ctx).ok().unwrap(), 2);
        let text = fs::read_to_string(out.join(fix::XSTORE_PATH)).unwrap();
        let (patched, o) = fix::apply(&text, &[fix::ULTIMATE, fix::VICE_CITY]).unwrap();
        assert_eq!(o, fix::Outcome::Applied);
        assert!(patched.contains("9PN4LLBR8RCH,9PLVSSH8849X"));
        // Une annulation arrête l'extraction.
        ctx.cancel.store(true, Ordering::Relaxed);
        assert!(matches!(extract(&zp, &dir.join("again"), &ctx), Err(Stop::Cancelled)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn hints_are_sent_once() {
        let (ctx, rx) = test_ctx();
        ctx.log(Level::Error, "error: linker `link.exe` not found");
        ctx.log(Level::Error, "error: linker `link.exe` not found");
        let hints = rx.try_iter().filter(|m| matches!(m, Msg::Hint(_))).count();
        assert_eq!(hints, 1);
    }

    #[test]
    fn full_zip_skips_user_data() {
        for (p, keep) in [
            ("series-x.cmd", true),
            ("bin/SDL3.dll", true),
            ("bin/larp.exe", false),
            ("bin/launch.ps1.bak", false),
            ("bin/larp.exe.bak-before-v1.3.0", false),
            ("data", false),
            ("data/save/s.sav", false),
            ("cache", false),
            ("logs", false),
            ("game-dir.txt", false),
            ("BUILD.txt", false),
        ] {
            assert_eq!(keep_in_full(p), keep, "{p}");
        }
    }
}
