//! L'application : état, barre latérale et pages (Compiler, Diagnostic,
//! Sauvegardes, Journal, Paramètres, À propos).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, pos2, vec2,
};

use crate::checks::{self, Check, CheckId, CheckState, FixKind};
use crate::config::{self, Config};
use crate::github::{self, Release};
use crate::hints::Hint;
use crate::i18n::{Lang, Tr, f, size};
use crate::larp::{self, Backup, Installed};
use crate::theme::*;
use crate::util::{duration, open_path};
use crate::work::{self, Job, Level, Msg, Outcome, STEP_COUNT, STEP_WEIGHTS, StepState, Summary, step_label};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Build,
    Diag,
    Backups,
    Log,
    Settings,
    About,
}

impl Page {
    const ALL: [Page; 6] = [Page::Build, Page::Diag, Page::Backups, Page::Log, Page::Settings, Page::About];
    fn label(self, t: &Tr) -> &'static str {
        match self {
            Page::Build => t.nav_build,
            Page::Diag => t.nav_diag,
            Page::Backups => t.nav_backups,
            Page::Log => t.nav_log,
            Page::Settings => t.nav_settings,
            Page::About => t.nav_about,
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Page::Build => "🔨",
            Page::Diag => "🔍",
            Page::Backups => "💾",
            Page::Log => "📜",
            Page::Settings => "⚙",
            Page::About => "ℹ",
        }
    }
    pub fn from_name(s: &str) -> Option<Page> {
        Some(match s {
            "build" => Page::Build,
            "diag" => Page::Diag,
            "backups" => Page::Backups,
            "log" => Page::Log,
            "settings" => Page::Settings,
            "about" => Page::About,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LogFilter {
    All,
    Warn,
    Err,
    Steps,
}

enum Remote<T> {
    Idle,
    Loading,
    Ready(T),
    Failed(String),
}

enum JobEnd {
    Ok(Summary),
    Failed(String),
    Cancelled,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum UpdateState {
    Unknown,
    Available,
    UpToDate,
    Newer,
}

struct Toast {
    text: String,
    color: Color32,
    born: Instant,
}

pub struct App {
    cfg: Config,
    saved_cfg: Config,
    dirty_since: Option<Instant>,
    lang: Lang,
    page: Page,
    script_font: bool,
    fonts_lang: Lang,
    t0: Instant,

    det_rx: Option<Receiver<Vec<PathBuf>>>,
    detected: Option<Vec<PathBuf>>,

    job_rx: Option<Receiver<Msg>>,
    cancel: Option<Arc<AtomicBool>>,
    steps: Vec<(StepState, String)>,
    step_progress: Option<f32>,
    started: Option<Instant>,
    finished: Option<f32>,
    end: Option<JobEnd>,
    hints: Vec<Hint>,
    log: Vec<(Level, String)>,

    rel_rx: Option<Receiver<Result<Vec<Release>, String>>>,
    releases: Remote<Vec<Release>>,
    update_toasted: bool,
    show_notes: bool,

    inst_rx: Option<Receiver<Option<Installed>>>,
    installed: Option<Installed>,

    chk_rx: Option<Receiver<Check>>,
    checks: Vec<Check>,

    backups: Vec<Backup>,
    zips: Vec<Backup>,
    confirm_restore: Option<Backup>,

    log_filter: LogFilter,
    log_search: String,
    toasts: Vec<Toast>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, lang: Option<Lang>, page: Option<Page>) -> Self {
        let mut cfg = Config::load();
        if lang.is_some() {
            cfg.lang = lang;
        }
        let lang = cfg.lang();
        let script_font = setup_fonts(&cc.egui_ctx, lang);
        setup_style(&cc.egui_ctx);
        let mut app = Self {
            saved_cfg: cfg.clone(),
            cfg,
            dirty_since: None,
            lang,
            page: page.unwrap_or(Page::Build),
            script_font,
            fonts_lang: lang,
            t0: Instant::now(),
            det_rx: None,
            detected: None,
            job_rx: None,
            cancel: None,
            steps: vec![(StepState::Waiting, String::new()); STEP_COUNT],
            step_progress: None,
            started: None,
            finished: None,
            end: None,
            hints: Vec::new(),
            log: vec![(Level::Info, lang.t().log_ready.to_owned())],
            rel_rx: None,
            releases: Remote::Idle,
            update_toasted: false,
            show_notes: false,
            inst_rx: None,
            installed: None,
            chk_rx: None,
            checks: Vec::new(),
            backups: Vec::new(),
            zips: Vec::new(),
            confirm_restore: None,
            log_filter: LogFilter::All,
            log_search: String::new(),
            toasts: Vec::new(),
        };
        let ctx = cc.egui_ctx.clone();
        app.refresh_installed(&ctx);
        app.refresh_files();
        app.run_checks(&ctx);
        if app.cfg.larp().is_none() {
            app.detect_larp(&ctx);
        }
        if app.cfg.check_on_start {
            app.fetch_releases(&ctx);
        }
        app
    }

    fn t(&self) -> &'static Tr {
        self.lang.t()
    }

    fn running(&self) -> bool {
        self.job_rx.is_some()
    }

    fn toast(&mut self, text: impl Into<String>, color: Color32) {
        self.toasts.push(Toast { text: text.into(), color, born: Instant::now() });
    }

    // ── Tâches de fond ───────────────────────────────────────────────────────
    fn fetch_releases(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let repo = self.cfg.repo();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(github::releases(&github::agent(), &repo));
            ctx.request_repaint();
        });
        self.rel_rx = Some(rx);
        self.releases = Remote::Loading;
    }

    fn refresh_installed(&mut self, ctx: &egui::Context) {
        let Some(dir) = self.cfg.larp() else {
            self.installed = None;
            return;
        };
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(larp::inspect(&dir));
            ctx.request_repaint();
        });
        self.inst_rx = Some(rx);
    }

    fn detect_larp(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(larp::detect());
            ctx.request_repaint();
        });
        self.det_rx = Some(rx);
        self.detected = None;
    }

    /// Choisit le dossier Larp (première étape) et l'enregistre tout de suite.
    fn set_larp_dir(&mut self, ctx: &egui::Context, dir: &std::path::Path) {
        self.cfg.larp_dir = dir.display().to_string();
        self.cfg.save();
        self.saved_cfg = self.cfg.clone();
        self.refresh_installed(ctx);
        self.refresh_files();
        self.run_checks(ctx);
    }

    fn run_checks(&mut self, ctx: &egui::Context) {
        let t = self.t();
        self.checks = CheckId::ALL.iter().map(|id| Check::running(*id, t)).collect();
        let (tx, rx) = channel();
        let c = ctx.clone();
        checks::spawn(self.cfg.clone(), self.lang, tx, move || c.request_repaint());
        self.chk_rx = Some(rx);
    }

    fn refresh_files(&mut self) {
        self.backups = self.cfg.larp().map(|d| larp::backups(&d)).unwrap_or_default();
        self.zips = larp::zips(&self.cfg.release_dir());
    }

    fn latest(&self) -> Option<&Release> {
        match &self.releases {
            Remote::Ready(l) => github::latest_in(l),
            _ => None,
        }
    }

    /// La release à compiler : celle épinglée dans le menu, sinon la dernière stable.
    fn target_release(&self) -> Option<&Release> {
        let Remote::Ready(list) = &self.releases else { return None };
        match &self.cfg.pinned {
            Some(tag) => list.iter().find(|r| &r.tag_name == tag),
            None => github::latest_in(list),
        }
    }

    fn update_state(&self) -> UpdateState {
        let (Some(latest), Some(v)) = (self.latest(), self.installed.as_ref().and_then(|i| i.version.as_ref())) else {
            return UpdateState::Unknown;
        };
        match github::compare_versions(&latest.tag_name, v) {
            std::cmp::Ordering::Greater => UpdateState::Available,
            std::cmp::Ordering::Equal => UpdateState::UpToDate,
            std::cmp::Ordering::Less => UpdateState::Newer,
        }
    }

    fn start(&mut self, ctx: &egui::Context) {
        self.cfg.save();
        self.saved_cfg = self.cfg.clone();
        let (tx, rx) = channel();
        let job = Job { cfg: self.cfg.clone(), lang: self.lang, release: self.target_release().cloned() };
        let c = ctx.clone();
        self.cancel = Some(work::spawn(job, tx, move || c.request_repaint()));
        self.job_rx = Some(rx);
        self.steps = vec![(StepState::Waiting, String::new()); STEP_COUNT];
        self.step_progress = None;
        self.end = None;
        self.hints.clear();
        self.log.clear();
        self.started = Some(Instant::now());
        self.finished = None;
    }

    fn cancel_job(&mut self) {
        if let Some(c) = &self.cancel {
            c.store(true, Ordering::Relaxed);
        }
    }

    fn cancelling(&self) -> bool {
        self.cancel.as_ref().is_some_and(|c| c.load(Ordering::Relaxed))
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let t = self.t();
        while let Some(m) = self.job_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            match m {
                Msg::Log(l, text) => {
                    self.log.push((l, text));
                    if self.log.len() > 20_000 {
                        self.log.drain(..5_000);
                    }
                }
                Msg::Step(i, s, d) => {
                    if s != StepState::Running || self.steps[i].0 != StepState::Running {
                        self.step_progress = None;
                    }
                    self.steps[i] = (s, d);
                }
                Msg::Progress(p) => self.step_progress = p,
                Msg::Hint(h) => self.hints.push(h),
                Msg::Done(outcome) => {
                    let failed_state =
                        if matches!(outcome, Outcome::Cancelled) { StepState::Skipped } else { StepState::Failed };
                    for st in &mut self.steps {
                        if st.0 == StepState::Running {
                            st.0 = failed_state;
                        }
                    }
                    self.end = Some(match outcome {
                        Outcome::Ok(s) => {
                            self.toast(f(t.toast_done, &[&s.tag]), GREEN);
                            JobEnd::Ok(s)
                        }
                        Outcome::Failed(e) => {
                            self.toast(t.toast_failed, HOT);
                            JobEnd::Failed(e)
                        }
                        Outcome::Cancelled => JobEnd::Cancelled,
                    });
                    self.job_rx = None;
                    self.cancel = None;
                    self.finished = self.started.map(|s| s.elapsed().as_secs_f32());
                    if self.cfg.notify && !ctx.input(|i| i.focused) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                            egui::UserAttentionType::Informational,
                        ));
                    }
                    self.refresh_installed(ctx);
                    self.refresh_files();
                    break;
                }
            }
        }
        if let Some(r) = self.rel_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.rel_rx = None;
            self.releases = match r {
                Ok(l) => Remote::Ready(l),
                Err(e) => Remote::Failed(e),
            };
            self.maybe_toast_update();
        }
        if let Some(d) = self.det_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.det_rx = None;
            self.detected = Some(d);
        }
        if let Some(i) = self.inst_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.inst_rx = None;
            self.installed = i;
            self.maybe_toast_update();
        }
        while let Some(c) = self.chk_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            if let Some(slot) = self.checks.iter_mut().find(|x| x.id == c.id) {
                *slot = c;
            }
        }
        if self.chk_rx.is_some() && self.checks.iter().all(|c| c.state != CheckState::Running) {
            self.chk_rx = None;
        }
    }

    fn maybe_toast_update(&mut self) {
        if !self.update_toasted && self.update_state() == UpdateState::Available {
            self.update_toasted = true;
            let tag = self.latest().map(|r| r.tag_name.clone()).unwrap_or_default();
            self.toast(f(self.t().toast_update, &[&tag]), CYAN);
        }
    }

    /// Enregistre les réglages un instant après la dernière modification.
    fn autosave(&mut self, ctx: &egui::Context) {
        self.lang = self.cfg.lang();
        if self.cfg == self.saved_cfg {
            self.dirty_since = None;
            return;
        }
        let since = *self.dirty_since.get_or_insert_with(Instant::now);
        if since.elapsed() < Duration::from_millis(600) {
            ctx.request_repaint_after(Duration::from_millis(650));
            return;
        }
        let repo_changed = self.cfg.repo != self.saved_cfg.repo;
        let larp_changed = self.cfg.larp_dir != self.saved_cfg.larp_dir;
        let work_changed = self.cfg.work_dir != self.saved_cfg.work_dir;
        self.cfg.save();
        self.saved_cfg = self.cfg.clone();
        self.dirty_since = None;
        if repo_changed {
            self.update_toasted = false;
            self.fetch_releases(ctx);
        }
        if larp_changed {
            self.refresh_installed(ctx);
        }
        if larp_changed || work_changed {
            self.refresh_files();
        }
    }
}

// ── Affichage ──────────────────────────────────────────────────────────────────
fn fmt_time(t: &Tr, st: Option<SystemTime>) -> String {
    st.map(|s| chrono::DateTime::<chrono::Local>::from(s).format(t.datetime_fmt).to_string()).unwrap_or_default()
}

fn level_color(l: Level) -> Color32 {
    match l {
        Level::Info => TEXT,
        Level::Good => GREEN,
        Level::Warn => YELLOW,
        Level::Error => HOT,
        Level::Cargo => MUTED,
        Level::Step => CYAN,
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        self.autosave(&ctx);
        if self.lang != self.fonts_lang {
            self.fonts_lang = self.lang;
            setup_fonts(&ctx, self.lang);
        }
        let t = self.t();
        let running = self.running();
        if running || !self.toasts.is_empty() || self.chk_rx.is_some() || self.rel_rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(33));
        }

        let full = ui.max_rect();
        paint_background(ui.painter(), full, if running { self.t0.elapsed().as_secs_f32() } else { 0.0 });

        let header = Rect::from_min_size(full.min, vec2(full.width(), 84.0));
        let side = Rect::from_min_max(pos2(full.left(), header.bottom()), pos2(full.left() + 216.0, full.bottom()));
        let content = Rect::from_min_max(pos2(side.right(), header.bottom()), full.max);
        self.header_ui(ui, header, t);
        self.sidebar_ui(ui, side, t);

        let inner = Rect::from_min_max(content.min + vec2(18.0, 14.0), content.max - vec2(18.0, 14.0));
        ui.scope_builder(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)), |ui| {
            if self.page == Page::Log {
                self.page_log(ui, t);
            } else {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(ui.available_width() - 6.0);
                    match self.page {
                        Page::Build => self.page_build(ui, &ctx, t),
                        Page::Diag => self.page_diag(ui, &ctx, t),
                        Page::Backups => self.page_backups(ui, &ctx, t),
                        Page::Settings => self.page_settings(ui, t),
                        Page::About => self.page_about(ui, t),
                        Page::Log => {}
                    }
                });
            }
        });

        if self.page == Page::Build && !running && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter))
        {
            self.start(&ctx);
        }
        self.modal_ui(&ctx, t);
        self.toasts_ui(&ctx);
    }

    fn on_exit(&mut self) {
        self.cfg.save();
        self.cancel_job();
    }
}

impl App {
    // ── En-tête ─────────────────────────────────────────────────────────────────
    fn header_ui(&mut self, ui: &mut Ui, r: Rect, t: &'static Tr) {
        let p = ui.painter();
        p.rect_filled(r, 0.0, rgba(8, 0, 20, 150));
        p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, alpha(PINK, 120)));
        let x = r.left() + 26.0;
        let title_font = if self.script_font { script(50.0) } else { bold(38.0) };
        let pos = pos2(x, r.top() + 34.0);
        let title = "Vice Patcher";
        p.text(pos + vec2(3.0, 3.0), Align2::LEFT_CENTER, title, title_font.clone(), alpha(CYAN, 190));
        for k in 0..12 {
            let a = k as f32 / 12.0 * std::f32::consts::TAU;
            p.text(pos + vec2(a.cos(), a.sin()) * 3.0, Align2::LEFT_CENTER, title, title_font.clone(), alpha(PINK, 26));
        }
        let title_rect = p.text(pos, Align2::LEFT_CENTER, title, title_font, Color32::from_rgb(255, 120, 200));
        p.text(
            pos2(x + 4.0, r.bottom() - 15.0),
            Align2::LEFT_CENTER,
            spaced("LARP  ·  ULTIMATE EDITION  +  VICE CITY PACK"),
            FontId::proportional(11.5),
            CYAN,
        );
        p.text(
            pos2(title_rect.right() + 12.0, title_rect.bottom() - 10.0),
            Align2::LEFT_BOTTOM,
            concat!("v", env!("CARGO_PKG_VERSION")),
            bold(12.0),
            alpha(YELLOW, 220),
        );

        let right = Rect::from_min_max(pos2(r.right() - 460.0, r.top()), pos2(r.right() - 22.0, r.bottom()));
        ui.scope_builder(UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)), |ui| {
            let (label, color) = match (&self.end, self.running()) {
                (_, true) if self.cancelling() => (t.btn_cancelling.trim_end_matches('…'), YELLOW),
                (_, true) => (t.status_running, YELLOW),
                (Some(JobEnd::Ok(_)), _) => (t.status_done, GREEN),
                (Some(JobEnd::Failed(_)), _) => (t.status_failed, HOT),
                (Some(JobEnd::Cancelled), _) => (t.status_cancelled, MUTED),
                _ => (t.status_ready, CYAN),
            };
            status_pill(ui, label, color);
            ui.add_space(6.0);
            self.lang_combo(ui, t, 180.0);
        });
    }

    fn lang_combo(&mut self, ui: &mut Ui, t: &Tr, width: f32) {
        let current = match self.cfg.lang {
            None => f(t.set_lang_auto, &[&Lang::detect().native()]),
            Some(l) => l.native().to_owned(),
        };
        egui::ComboBox::from_id_salt("lang").width(width).selected_text(format!("🌐  {current}")).show_ui(ui, |ui| {
            ui.selectable_value(&mut self.cfg.lang, None, f(t.set_lang_auto, &[&Lang::detect().native()]));
            for l in Lang::ALL {
                ui.selectable_value(&mut self.cfg.lang, Some(l), format!("{}  ·  {}", l.code(), l.native()));
            }
        });
    }

    // ── Barre latérale ──────────────────────────────────────────────────────────
    fn sidebar_ui(&mut self, ui: &mut Ui, r: Rect, t: &'static Tr) {
        ui.painter().rect_filled(r, 0.0, rgba(8, 0, 22, 175));
        ui.painter().line_segment([r.right_top(), r.right_bottom()], Stroke::new(1.0, alpha(PINK, 70)));
        let fails = self.checks.iter().filter(|c| c.state == CheckState::Fail).count();
        let errors = self.log.iter().filter(|(l, _)| *l == Level::Error).count();
        let inner = r.shrink2(vec2(12.0, 14.0));
        ui.scope_builder(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)), |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for page in Page::ALL {
                let selected = self.page == page;
                let (rect, resp) = ui.allocate_exact_size(vec2(inner.width(), 42.0), Sense::click());
                let p = ui.painter();
                if selected {
                    gradient_rect(p, rect, 10.0, alpha(HOT, 150), alpha(PURPLE, 120));
                    p.rect_filled(
                        Rect::from_min_size(rect.min + vec2(0.0, 8.0), vec2(3.0, rect.height() - 16.0)),
                        2.0,
                        YELLOW,
                    );
                } else if resp.hovered() {
                    p.rect_filled(rect, 10.0, rgba(255, 255, 255, 14));
                }
                let fg = if selected { Color32::WHITE } else { TEXT };
                p.text(
                    pos2(rect.left() + 18.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    page.icon(),
                    FontId::proportional(16.0),
                    fg,
                );
                // Les libellés longs (« Резервные копии ») rétrécissent pour laisser la place au compteur.
                let room = rect.width() - 46.0 - 34.0;
                let mut font = bold(14.5);
                let w = p.layout_no_wrap(page.label(t).to_owned(), font.clone(), fg).size().x;
                if w > room {
                    font.size = (14.5 * room / w).max(11.0);
                }
                p.text(pos2(rect.left() + 46.0, rect.center().y), Align2::LEFT_CENTER, page.label(t), font, fg);
                // Indicateurs à droite.
                let right = pos2(rect.right() - 16.0, rect.center().y);
                match page {
                    Page::Build if self.running() => {
                        let a = self.t0.elapsed().as_secs_f32() * 6.0;
                        p.circle_stroke(right, 6.0, Stroke::new(2.0, alpha(YELLOW, 70)));
                        let pts: Vec<_> = (0..12)
                            .map(|k| {
                                let ang = a + k as f32 * 0.2;
                                right + vec2(ang.cos(), ang.sin()) * 6.0
                            })
                            .collect();
                        p.add(egui::Shape::line(pts, Stroke::new(2.0, YELLOW)));
                    }
                    Page::Diag if fails > 0 => count_dot(p, right, fails, HOT),
                    Page::Diag if self.chk_rx.is_none() && !self.checks.is_empty() => {
                        p.text(right, Align2::CENTER_CENTER, "✔", FontId::proportional(13.0), GREEN);
                    }
                    Page::Log if errors > 0 => count_dot(p, right, errors, HOT),
                    Page::Backups if !self.backups.is_empty() => {
                        count_dot(p, right, self.backups.len(), alpha(MUTED, 200))
                    }
                    _ => {}
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.page = page;
                    if page == Page::Backups {
                        self.refresh_files();
                    }
                }
            }

            // En bas : la version installée.
            {
                let free = ui.available_height();
                ui.add_space((free - 118.0).max(8.0));
                Frame::new()
                    .fill(rgba(255, 255, 255, 8))
                    .stroke(Stroke::new(1.0, alpha(CYAN, 60)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(RichText::new(t.installed).size(11.5).color(MUTED));
                            match &self.installed {
                                Some(i) => {
                                    ui.label(
                                        RichText::new(i.version.as_deref().unwrap_or(t.unknown))
                                            .font(bold(18.0))
                                            .color(TEXT),
                                    );
                                    let (txt, c) = if i.patched && !i.addons.is_empty() {
                                        (checks::addon_names(&i.addons), GREEN)
                                    } else if i.patched {
                                        ("LARP_OWNED".to_owned(), CYAN)
                                    } else {
                                        (t.no_addons_in_exe.to_owned(), YELLOW)
                                    };
                                    ui.label(RichText::new(txt).size(11.5).color(c));
                                }
                                None => {
                                    ui.label(RichText::new(t.none_installed).font(bold(18.0)).color(MUTED));
                                }
                            }
                        });
                    });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(concat!("LARP Vice Patcher v", env!("CARGO_PKG_VERSION")))
                        .size(11.0)
                        .color(alpha(MUTED, 160)),
                );
            }
        });
    }

    // ── Page Compiler ────────────────────────────────────────────────────────────
    fn page_build(&mut self, ui: &mut Ui, ctx: &egui::Context, t: &'static Tr) {
        let w = ui.available_width();
        let gap = 14.0;
        if self.cfg.larp().is_none() {
            self.setup_ui(ui, ctx, t);
            ui.add_space(gap);
        }
        let lw = ((w - gap) * 0.56).floor();
        let row_h = 204.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(vec2(lw, row_h), Layout::top_down(Align::Min), |ui| {
                card(ui, t.card_versions, CYAN, |ui| {
                    ui.set_min_height(row_h - 58.0);
                    self.versions_ui(ui, ctx, t);
                });
            });
            ui.allocate_ui_with_layout(vec2(w - gap - lw, row_h), Layout::top_down(Align::Min), |ui| {
                card(ui, t.card_addons, PINK, |ui| {
                    ui.set_min_height(row_h - 58.0);
                    self.addons_ui(ui, t);
                });
            });
        });
        if self.show_notes {
            ui.add_space(gap);
            self.notes_ui(ui, t);
        }
        ui.add_space(gap);
        card(ui, t.card_progress, YELLOW, |ui| self.progress_ui(ui, ctx, t));
        ui.add_space(gap);
        card(ui, t.card_recent, alpha(MUTED, 220), |ui| self.recent_ui(ui, t));
    }

    /// Première étape : choisir le dossier Larp (détecté ou à parcourir).
    fn setup_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, t: &'static Tr) {
        let mut chosen: Option<PathBuf> = None;
        card(ui, t.setup_title, YELLOW, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t.setup_body).size(15.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ghost_button(ui, &format!("📂 {}", t.browse)).clicked()
                        && let Some(p) = rfd::FileDialog::new().pick_folder()
                    {
                        chosen = Some(p);
                    }
                });
            });
            match &self.detected {
                None => {
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().size(14.0).color(YELLOW));
                        ui.label(RichText::new(t.checking).size(13.0).color(MUTED));
                    });
                }
                Some(list) if list.is_empty() => {
                    ui.label(RichText::new(t.setup_none).size(13.0).color(MUTED));
                }
                Some(list) => {
                    ui.label(RichText::new(t.setup_found).size(13.0).color(MUTED));
                    for p in list {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(p.display().to_string()).monospace().color(TEXT));
                            if let Some(v) =
                                std::fs::read_to_string(p.join("BUILD.txt")).ok().and_then(|b| larp::version_in(&b))
                            {
                                badge(ui, &v, CYAN);
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(format!("✔ {}", t.setup_use)).font(bold(13.5)).color(NIGHT),
                                    )
                                    .fill(YELLOW)
                                    .corner_radius(CornerRadius::same(8)),
                                )
                                .clicked()
                            {
                                chosen = Some(p.clone());
                            }
                        });
                    }
                }
            }
        });
        if let Some(p) = chosen {
            self.set_larp_dir(ctx, &p);
        }
    }

    fn versions_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, t: &'static Tr) {
        let half = (ui.available_width() - 36.0) / 2.0;
        ui.horizontal_top(|ui| {
            // Installée
            let (inst_v, inst_sub, inst_c) = match &self.installed {
                Some(i) => (
                    i.version.clone().unwrap_or_else(|| t.unknown.into()),
                    checks::addons_text(t, i),
                    if i.patched { GREEN } else { YELLOW },
                ),
                None => (t.none_installed.into(), String::new(), MUTED),
            };
            stat_block(ui, half, t.installed, &inst_v, &inst_sub, inst_c);
            ui.add_sized([16.0, 74.0], egui::Label::new(RichText::new("➜").size(18.0).color(PINK)));
            // Dernière stable
            let (lat_v, lat_sub, lat_c) = match &self.releases {
                Remote::Ready(_) => match self.latest() {
                    Some(r) => (
                        r.tag_name.clone(),
                        r.published().map(|d| d.format(t.date_fmt).to_string()).unwrap_or_default(),
                        MUTED,
                    ),
                    None => ("—".into(), String::new(), MUTED),
                },
                Remote::Loading => ("…".into(), t.checking.into(), MUTED),
                Remote::Failed(e) => ("—".into(), f(t.github_error, &[&first_words(e, 6)]), HOT),
                Remote::Idle => ("—".into(), String::new(), MUTED),
            };
            stat_block(ui, half, t.latest_stable, &lat_v, &lat_sub, lat_c);
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            match self.update_state() {
                UpdateState::Available => {
                    badge(ui, &format!("⬆ {}", t.update_available), PINK);
                }
                UpdateState::UpToDate => {
                    badge(ui, &format!("✔ {}", t.up_to_date), GREEN);
                }
                UpdateState::Newer => {
                    badge(ui, t.newer_than_latest, CYAN);
                }
                UpdateState::Unknown => {}
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(r) = self.latest()
                    && !r.html_url.is_empty()
                    && ghost_button(ui, t.open_on_github).clicked()
                {
                    ctx.open_url(egui::OpenUrl::new_tab(&r.html_url));
                }
                let notes = if self.show_notes {
                    format!("▴ {}", t.release_notes)
                } else {
                    format!("▾ {}", t.release_notes)
                };
                if ghost_button(ui, &notes).clicked() {
                    self.show_notes = !self.show_notes;
                }
                if matches!(self.releases, Remote::Loading) {
                    ui.add(egui::Spinner::new().size(16.0).color(CYAN));
                } else if ghost_button(ui, "⟳").on_hover_text(t.check_now).clicked() {
                    self.fetch_releases(ctx);
                    self.refresh_installed(ctx);
                }
            });
        });
    }

    fn notes_ui(&mut self, ui: &mut Ui, t: &'static Tr) {
        let rel = self.target_release().cloned();
        let title = rel
            .as_ref()
            .map(|r| format!("{} · {}", t.release_notes, r.title()))
            .unwrap_or_else(|| t.release_notes.into());
        card(ui, &title.to_uppercase(), CYAN, |ui| {
            let body = rel.and_then(|r| r.body).filter(|b| !b.trim().is_empty()).unwrap_or_else(|| t.no_notes.into());
            egui::ScrollArea::vertical().id_salt("notes").max_height(190.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                for line in body.lines() {
                    let l = line.trim_end();
                    if let Some(h) =
                        l.strip_prefix("## ").or_else(|| l.strip_prefix("### ")).or_else(|| l.strip_prefix("# "))
                    {
                        ui.add_space(4.0);
                        ui.label(RichText::new(h).font(bold(14.0)).color(PINK));
                    } else if let Some(item) =
                        l.trim_start().strip_prefix("- ").or_else(|| l.trim_start().strip_prefix("* "))
                    {
                        ui.label(RichText::new(format!("  •  {}", item.replace("**", ""))).size(13.0));
                    } else if !l.trim().is_empty() {
                        ui.label(RichText::new(l.replace("**", "")).size(13.0).color(MUTED));
                    }
                }
            });
        });
    }

    fn addons_ui(&mut self, ui: &mut Ui, t: &'static Tr) {
        let enabled = !self.running();
        ui.horizontal(|ui| {
            chip(ui, &mut self.cfg.ultimate, "Ultimate Edition", crate::fix::ULTIMATE, enabled);
            chip(ui, &mut self.cfg.vice_city, "Vice City Pack", crate::fix::VICE_CITY, enabled);
        });
        ui.label(RichText::new(format!("ⓘ  {}", t.addons_hint)).size(12.0).color(MUTED));
        ui.add_space(6.0);
        field_label(ui, t.target_version);
        let latest = self.latest().map(|r| r.tag_name.clone());
        let latest_label = f(t.latest_stable_opt, &[&latest.as_deref().unwrap_or("…")]);
        let selected = match &self.cfg.pinned {
            Some(tag) => tag.clone(),
            None => latest_label.clone(),
        };
        let list: Vec<(String, bool)> = match &self.releases {
            Remote::Ready(l) => l.iter().map(|r| (r.tag_name.clone(), r.prerelease)).collect(),
            _ => Vec::new(),
        };
        ui.add_enabled_ui(enabled, |ui| {
            egui::ComboBox::from_id_salt("target").width(ui.available_width()).selected_text(selected).show_ui(
                ui,
                |ui| {
                    ui.selectable_value(&mut self.cfg.pinned, None, latest_label);
                    for (tag, pre) in list {
                        let text = if pre { format!("{tag}  ·  {}", t.prerelease) } else { tag.clone() };
                        ui.selectable_value(&mut self.cfg.pinned, Some(tag), text);
                    }
                },
            );
        });
    }

    fn overall(&self) -> f32 {
        if matches!(self.end, Some(JobEnd::Ok(_))) {
            return 1.0;
        }
        let mut p = 0.0;
        for (i, (s, _)) in self.steps.iter().enumerate() {
            p += match s {
                StepState::Done | StepState::Skipped => STEP_WEIGHTS[i],
                StepState::Running => STEP_WEIGHTS[i] * self.step_progress.unwrap_or(0.0),
                _ => 0.0,
            };
        }
        p.clamp(0.0, 1.0)
    }

    fn progress_ui(&mut self, ui: &mut Ui, ctx: &egui::Context, t: &'static Tr) {
        let w = ui.available_width();
        let left_w = (w * 0.54).floor();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(left_w, 200.0), Layout::top_down(Align::Min), |ui| {
                for i in 0..STEP_COUNT {
                    let (state, detail) = self.steps[i].clone();
                    ui.horizontal(|ui| {
                        ui.set_min_height(27.0);
                        match state {
                            StepState::Running => {
                                ui.add_sized([22.0, 22.0], egui::Spinner::new().size(15.0).color(YELLOW));
                            }
                            s => {
                                let (icon, c) = match s {
                                    StepState::Done => ("✔", GREEN),
                                    StepState::Skipped => ("➜", CYAN),
                                    StepState::Failed => ("✖", HOT),
                                    _ => ("○", alpha(MUTED, 130)),
                                };
                                ui.add_sized([22.0, 22.0], egui::Label::new(RichText::new(icon).size(15.0).color(c)));
                            }
                        }
                        let c = match state {
                            StepState::Waiting => MUTED,
                            StepState::Running => YELLOW,
                            StepState::Failed => HOT,
                            _ => TEXT,
                        };
                        ui.label(RichText::new(step_label(i, t)).size(14.5).color(c));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(detail).size(12.5).monospace().color(MUTED));
                        });
                    });
                }
            });
            ui.add_space(10.0);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 200.0), Layout::top_down(Align::Min), |ui| {
                let running = self.running();
                let pct = self.overall();
                ui.horizontal(|ui| {
                    // Au repos : la version qui sera compilée ; ensuite : le pourcentage.
                    let big = if running || self.end.is_some() {
                        format!("{:.0} %", pct * 100.0)
                    } else {
                        self.target_release().map(|r| r.tag_name.clone()).unwrap_or_else(|| "—".into())
                    };
                    ui.label(RichText::new(big).font(bold(34.0)).color(if running { YELLOW } else { TEXT }));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(s) = self.finished.or_else(|| self.started.map(|s| s.elapsed().as_secs_f32())) {
                            ui.label(RichText::new(f(t.elapsed, &[&duration(s)])).size(13.0).color(MUTED));
                        }
                    });
                });
                bar(ui, pct, running);
                ui.add_space(4.0);
                let current = self.steps.iter().position(|(s, _)| *s == StepState::Running);
                let line = match current {
                    Some(i) => step_label(i, t).to_owned(),
                    None if !running && self.end.is_none() => checks::addon_names(&self.cfg.ids()),
                    None => String::new(),
                };
                ui.label(RichText::new(line).size(12.5).color(MUTED));
                ui.add_space(ui.available_height() - 60.0);
                let (label, kind) = if self.cancelling() {
                    (t.btn_cancelling, BigKind::Disabled)
                } else if running {
                    (t.btn_cancel, BigKind::Cancel)
                } else if self.cfg.ids().is_empty() {
                    (t.btn_launch, BigKind::Disabled)
                } else {
                    (t.btn_launch, BigKind::Launch)
                };
                let r = big_button(ui, label, kind);
                if r.clicked() {
                    if running {
                        self.cancel_job();
                    } else {
                        self.start(ctx);
                    }
                }
                if kind == BigKind::Disabled && !running {
                    r.on_hover_text(t.w_no_addons);
                }
            });
        });

        // Résultat
        match &self.end {
            Some(JobEnd::Ok(s)) if !self.running() => {
                let s = s.clone();
                ui.add_space(10.0);
                result_frame(ui, GREEN, |ui| {
                    ui.label(
                        RichText::new(format!("★  {}", f(t.result_ok, &[&s.tag, &s.addons])))
                            .font(bold(15.5))
                            .color(GREEN),
                    );
                    if s.verified {
                        ui.label(RichText::new(format!("✔ {}", t.w_verified)).size(12.5).color(MUTED));
                    }
                    ui.label(
                        RichText::new(format!("larp.exe  SHA-256  {}", s.exe_sha))
                            .size(11.5)
                            .monospace()
                            .color(alpha(MUTED, 200)),
                    )
                    .on_hover_text(s.exe.display().to_string());
                    ui.horizontal(|ui| {
                        if !s.zips.is_empty() && ghost_button(ui, &format!("📂 {}", t.open_zips)).clicked() {
                            open_path(&s.release_dir);
                        }
                        if let Some(dst) = &s.installed
                            && ghost_button(ui, &format!("📂 {}", t.open_larp)).clicked()
                            && let Some(dir) = dst.parent().and_then(|b| b.parent())
                        {
                            open_path(dir);
                        }
                        if ghost_button(ui, &format!("📜 {}", t.show_log)).clicked() {
                            self.page = Page::Log;
                        }
                    });
                });
            }
            Some(JobEnd::Failed(e)) if !self.running() => {
                let e = e.clone();
                ui.add_space(10.0);
                result_frame(ui, HOT, |ui| {
                    ui.label(RichText::new(format!("✖  {}", f(t.result_fail, &[&e]))).font(bold(14.5)).color(HOT));
                    if !self.hints.is_empty() {
                        ui.add_space(4.0);
                        ui.label(RichText::new(t.hints_title).font(bold(13.0)).color(YELLOW));
                        for h in &self.hints {
                            ui.label(RichText::new(format!("➜  {}", h.text(t))).size(13.5));
                        }
                    }
                    if ghost_button(ui, &format!("📜 {}", t.show_log)).clicked() {
                        self.page = Page::Log;
                    }
                });
            }
            Some(JobEnd::Cancelled) if !self.running() => {
                ui.add_space(8.0);
                ui.label(RichText::new(t.result_cancelled).color(MUTED));
            }
            _ => {}
        }
    }

    fn recent_ui(&mut self, ui: &mut Ui, t: &'static Tr) {
        let n = 6;
        let start = self.log.len().saturating_sub(n);
        let row = ui.text_style_height(&egui::TextStyle::Monospace) + 2.0;
        ui.allocate_ui_with_layout(vec2(ui.available_width(), row * n as f32), Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (l, text) in &self.log[start..] {
                ui.add(egui::Label::new(RichText::new(text).monospace().color(level_color(*l))).truncate());
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if ghost_button(ui, &format!("📜 {}", t.show_log)).clicked() {
                self.page = Page::Log;
            }
        });
    }

    // ── Page Diagnostic ──────────────────────────────────────────────────────────
    fn page_diag(&mut self, ui: &mut Ui, ctx: &egui::Context, t: &'static Tr) {
        card(ui, t.diag_title, CYAN, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t.diag_intro).color(MUTED));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.chk_rx.is_some() {
                        ui.add(egui::Spinner::new().size(16.0).color(CYAN));
                    } else if ghost_button(ui, &format!("⟳ {}", t.diag_run)).clicked() {
                        self.run_checks(ctx);
                    }
                    let ok = self
                        .checks
                        .iter()
                        .filter(|c| matches!(c.state, CheckState::Pass | CheckState::NotApplicable))
                        .count();
                    let fails = self.checks.iter().filter(|c| c.state == CheckState::Fail).count();
                    let color = if fails > 0 {
                        HOT
                    } else if ok == self.checks.len() {
                        GREEN
                    } else {
                        YELLOW
                    };
                    badge(ui, &format!("{ok}/{}", self.checks.len()), color);
                });
            });
            ui.add_space(6.0);
            let checks = self.checks.clone();
            for (i, c) in checks.iter().enumerate() {
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                if i > 0 {
                    ui.painter().line_segment(
                        [rect.left_center(), rect.right_center()],
                        Stroke::new(1.0, rgba(255, 255, 255, 14)),
                    );
                }
                ui.horizontal(|ui| {
                    ui.set_min_height(40.0);
                    match c.state {
                        CheckState::Running => {
                            ui.add_sized([24.0, 24.0], egui::Spinner::new().size(16.0).color(CYAN));
                        }
                        s => {
                            let (icon, col) = match s {
                                CheckState::Pass => ("✔", GREEN),
                                CheckState::Warn => ("⚠", YELLOW),
                                CheckState::Fail => ("✖", HOT),
                                _ => ("–", MUTED),
                            };
                            ui.add_sized([24.0, 24.0], egui::Label::new(RichText::new(icon).size(17.0).color(col)));
                        }
                    }
                    ui.allocate_ui_with_layout(vec2(250.0, 26.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.set_width(250.0);
                        ui.label(RichText::new(c.id.label(t)).font(bold(14.5)));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some((kind, target)) = &c.fix {
                            let label = match kind {
                                FixKind::Install => t.fix_install,
                                FixKind::Open => t.fix_open,
                            };
                            if ghost_button(ui, label).clicked() {
                                match kind {
                                    FixKind::Install => ctx.open_url(egui::OpenUrl::new_tab(target)),
                                    FixKind::Open => open_path(&PathBuf::from(target)),
                                }
                            }
                        }
                        let col = match c.state {
                            CheckState::Fail => HOT,
                            CheckState::Warn => YELLOW,
                            _ => MUTED,
                        };
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(egui::Label::new(RichText::new(&c.detail).size(13.0).color(col)).truncate());
                        });
                    });
                });
            }
        });
    }

    // ── Page Sauvegardes ─────────────────────────────────────────────────────────
    fn page_backups(&mut self, ui: &mut Ui, ctx: &egui::Context, t: &'static Tr) {
        card(ui, t.bk_title, PINK, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t.bk_intro).color(MUTED));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(dir) = self.cfg.larp()
                        && ghost_button(ui, &format!("📂 {}", t.bk_open)).clicked()
                    {
                        open_path(&dir.join("bin"));
                    }
                    if ghost_button(ui, &format!("⟳ {}", t.refresh)).clicked() {
                        self.refresh_files();
                        self.refresh_installed(ctx);
                    }
                });
            });
            ui.add_space(6.0);
            let Some(dir) = self.cfg.larp() else {
                ui.label(RichText::new(t.d_larp_missing).color(YELLOW));
                return;
            };
            egui::Grid::new("backups").num_columns(4).striped(true).spacing(vec2(18.0, 10.0)).min_col_width(80.0).show(
                ui,
                |ui| {
                    for h in [t.col_file, t.col_date, t.col_size, ""] {
                        ui.label(RichText::new(h).font(bold(12.5)).color(MUTED));
                    }
                    ui.end_row();
                    if let Some(i) = &self.installed {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("bin\\larp.exe").monospace());
                            badge(ui, t.bk_current, GREEN);
                            ui.label(
                                RichText::new(format!(
                                    "{} · {}",
                                    i.version.as_deref().unwrap_or(t.unknown),
                                    checks::addons_text(t, i)
                                ))
                                .size(12.5)
                                .color(MUTED),
                            );
                        });
                        ui.label(fmt_time(t, i.modified));
                        ui.label(size(t, i.size));
                        ui.label("");
                        ui.end_row();
                    }
                    if self.backups.is_empty() {
                        ui.label(RichText::new(t.bk_none).color(MUTED));
                        ui.end_row();
                    }
                    for b in self.backups.clone() {
                        ui.label(RichText::new(&b.name).monospace());
                        ui.label(fmt_time(t, b.modified));
                        ui.label(size(t, b.size));
                        if ui.add_enabled(!self.running(), egui::Button::new(format!("⟲ {}", t.bk_restore))).clicked()
                        {
                            self.confirm_restore = Some(b.clone());
                        }
                        ui.end_row();
                    }
                },
            );
            let _ = dir;
        });
        ui.add_space(14.0);
        card(ui, t.zips_title, CYAN, |ui| {
            if self.zips.is_empty() {
                ui.label(RichText::new(t.zips_none).color(MUTED));
                return;
            }
            egui::Grid::new("zips").num_columns(4).striped(true).spacing(vec2(18.0, 10.0)).show(ui, |ui| {
                for h in [t.col_file, t.col_date, t.col_size, ""] {
                    ui.label(RichText::new(h).font(bold(12.5)).color(MUTED));
                }
                ui.end_row();
                for z in self.zips.clone() {
                    ui.label(RichText::new(&z.name).monospace());
                    ui.label(fmt_time(t, z.modified));
                    ui.label(size(t, z.size));
                    if ghost_button(ui, &format!("📂 {}", t.fix_open)).clicked() {
                        open_path(&z.path);
                    }
                    ui.end_row();
                }
            });
        });
    }

    // ── Page Journal ─────────────────────────────────────────────────────────────
    fn page_log(&mut self, ui: &mut Ui, t: &'static Tr) {
        let h = ui.available_height();
        card(ui, t.log_title, YELLOW, |ui| {
            ui.set_min_height(h - 60.0);
            ui.horizontal(|ui| {
                for (v, label) in [
                    (LogFilter::All, t.filter_all),
                    (LogFilter::Warn, t.filter_warn),
                    (LogFilter::Err, t.filter_err),
                    (LogFilter::Steps, t.filter_steps),
                ] {
                    ui.selectable_value(&mut self.log_filter, v, label);
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.log_search)
                        .hint_text(format!("🔍 {}", t.search))
                        .desired_width(200.0),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ghost_button(ui, t.clear).clicked() && !self.running() {
                        self.log.clear();
                    }
                    if ghost_button(ui, &format!("💾 {}", t.save)).clicked() {
                        let text: String = self.log.iter().map(|(_, l)| format!("{l}\r\n")).collect();
                        if let Some(p) = rfd::FileDialog::new().set_file_name("larp-vice-patcher.log").save_file()
                            && std::fs::write(&p, text).is_ok()
                        {
                            self.toast(f(t.saved, &[&p.display()]), GREEN);
                        }
                    }
                    if ghost_button(ui, &format!("📋 {}", t.copy)).clicked() {
                        let text: String = self.log.iter().map(|(_, l)| format!("{l}\n")).collect();
                        ui.ctx().copy_text(text);
                        self.toast(t.copied, CYAN);
                    }
                });
            });
            let needle = self.log_search.to_lowercase();
            let rows: Vec<usize> = self
                .log
                .iter()
                .enumerate()
                .filter(|(_, (l, text))| {
                    let kind = match self.log_filter {
                        LogFilter::All => true,
                        LogFilter::Warn => matches!(l, Level::Warn | Level::Error),
                        LogFilter::Err => *l == Level::Error,
                        LogFilter::Steps => matches!(l, Level::Step | Level::Good),
                    };
                    kind && (needle.is_empty() || text.to_lowercase().contains(&needle))
                })
                .map(|(i, _)| i)
                .collect();
            ui.label(RichText::new(f(t.lines, &[&rows.len()])).size(12.0).color(MUTED));
            Frame::new()
                .fill(rgba(4, 0, 12, 170))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    let row = ui.text_style_height(&egui::TextStyle::Monospace) + 2.0;
                    egui::ScrollArea::both()
                        .id_salt("log")
                        .stick_to_bottom(true)
                        .auto_shrink([false, false])
                        .show_rows(ui, row, rows.len(), |ui, range| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for &i in &rows[range] {
                                let (l, text) = &self.log[i];
                                ui.add(
                                    egui::Label::new(RichText::new(text).monospace().color(level_color(*l))).extend(),
                                );
                            }
                        });
                });
        });
    }

    // ── Page Paramètres ──────────────────────────────────────────────────────────
    fn page_settings(&mut self, ui: &mut Ui, t: &'static Tr) {
        let enabled = !self.running();
        card(ui, t.lang_label.to_uppercase().as_str(), YELLOW, |ui| {
            self.lang_combo(ui, t, 300.0);
        });
        ui.add_space(14.0);
        ui.add_enabled_ui(enabled, |ui| {
            card(ui, t.set_folders, CYAN, |ui| {
                ui.columns(2, |cols| {
                    field_label(&mut cols[0], t.set_repo);
                    cols[0].add(
                        egui::TextEdit::singleline(&mut self.cfg.repo)
                            .hint_text("larpcity/larp")
                            .desired_width(f32::INFINITY),
                    );
                    field_label(&mut cols[1], t.set_toolchain);
                    cols[1].add(
                        egui::TextEdit::singleline(&mut self.cfg.toolchain)
                            .hint_text(t.set_toolchain_hint)
                            .desired_width(f32::INFINITY),
                    );
                });
                ui.add_space(4.0);
                field_label(ui, t.set_work);
                folder_row(ui, &mut self.cfg.work_dir, t.browse);
                field_label(ui, t.set_larp);
                folder_row(ui, &mut self.cfg.larp_dir, t.browse);
            });
            ui.add_space(14.0);
            card(ui, t.set_options, PINK, |ui| {
                ui.checkbox(&mut self.cfg.install, t.opt_install);
                ui.checkbox(&mut self.cfg.zips, t.opt_zips);
                ui.checkbox(&mut self.cfg.shared_cache, t.opt_cache);
                ui.checkbox(&mut self.cfg.fresh, t.opt_fresh);
                ui.checkbox(&mut self.cfg.check_on_start, t.opt_check_start);
                ui.checkbox(&mut self.cfg.notify, t.opt_notify);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ghost_button(ui, &format!("↺ {}", t.set_reset)).clicked() {
                        let lang = self.cfg.lang;
                        self.cfg = Config { lang, ..Config::default() };
                    }
                    if self.cfg != self.saved_cfg {
                        ui.add(egui::Spinner::new().size(12.0).color(MUTED));
                    } else {
                        ui.label(RichText::new(format!("✔ {}", t.set_saved)).size(12.0).color(alpha(GREEN, 200)));
                    }
                });
            });
        });
    }

    // ── Page À propos ────────────────────────────────────────────────────────────
    fn page_about(&mut self, ui: &mut Ui, t: &'static Tr) {
        card(ui, t.about_title, PINK, |ui| {
            let font = if self.script_font { script(46.0) } else { bold(34.0) };
            ui.label(RichText::new("Vice Patcher").font(font).color(Color32::from_rgb(255, 120, 200)));
            ui.label(RichText::new(f(t.about_version, &[&env!("CARGO_PKG_VERSION")])).font(bold(13.0)).color(YELLOW));
            ui.add_space(6.0);
            ui.label(RichText::new(t.about_desc).size(15.0));
        });
        ui.add_space(14.0);
        Frame::new()
            .fill(alpha(YELLOW, 18))
            .stroke(Stroke::new(1.2, alpha(YELLOW, 150)))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(format!("⚠  {}", t.about_note)).size(14.0).color(TEXT));
            });
        ui.add_space(14.0);
        card(ui, "", CYAN, |ui| {
            ui.label(RichText::new(t.about_credits).color(MUTED));
            ui.label(RichText::new(t.about_cli).monospace().color(MUTED));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let repo = self.cfg.repo();
                let home = env!("CARGO_PKG_REPOSITORY");
                ui.hyperlink_to("LARP Vice Patcher", home);
                ui.label(RichText::new("·").color(MUTED));
                ui.hyperlink_to(format!("github.com/{repo}"), format!("https://github.com/{repo}"));
                ui.label(RichText::new("·").color(MUTED));
                ui.hyperlink_to("egui", "https://github.com/emilk/egui");
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ghost_button(ui, &format!("📂 {}", t.set_work.split(" (").next().unwrap_or(t.set_work))).clicked()
                {
                    let w = self.cfg.work();
                    let _ = std::fs::create_dir_all(&w);
                    open_path(&w);
                }
                if ghost_button(ui, "📂 LARP Vice Patcher").clicked() {
                    open_path(&config::exe_dir());
                }
            });
        });
    }

    // ── Fenêtre de confirmation et notifications ────────────────────────────────
    fn modal_ui(&mut self, ctx: &egui::Context, t: &'static Tr) {
        let Some(b) = self.confirm_restore.clone() else { return };
        let mut close = false;
        let resp =
            egui::Modal::new(egui::Id::unique("confirm_restore")).backdrop_color(rgba(4, 0, 12, 170)).show(ctx, |ui| {
                ui.set_width(460.0);
                ui.label(RichText::new(t.bk_confirm_title).font(bold(19.0)).color(PINK));
                ui.add_space(6.0);
                ui.label(f(t.bk_confirm_body, &[&b.name]));
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ghost_button(ui, t.cancel).clicked() {
                        close = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let go = ui.add(
                            egui::Button::new(
                                RichText::new(format!("⟲ {}", t.bk_restore)).font(bold(14.0)).color(NIGHT),
                            )
                            .fill(PINK)
                            .corner_radius(CornerRadius::same(9)),
                        );
                        if go.clicked() {
                            if let Some(dir) = self.cfg.larp() {
                                match larp::restore(&dir, &b.path) {
                                    Ok(_) => {
                                        self.toast(f(t.bk_restored, &[&b.name]), GREEN);
                                    }
                                    Err(e) => self.toast(e, HOT),
                                }
                            }
                            close = true;
                        }
                    });
                });
            });
        if close || resp.should_close() {
            self.confirm_restore = None;
            self.refresh_files();
            self.refresh_installed(ctx);
        }
    }

    fn toasts_ui(&mut self, ctx: &egui::Context) {
        const LIFE: f32 = 5.0;
        self.toasts.retain(|x| x.born.elapsed().as_secs_f32() < LIFE);
        if self.toasts.is_empty() {
            return;
        }
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("toasts")));
        let screen = ctx.content_rect();
        let mut y = screen.bottom() - 22.0;
        for toast in self.toasts.iter().rev() {
            let age = toast.born.elapsed().as_secs_f32();
            let fade = ((LIFE - age) / 0.6).clamp(0.0, 1.0) * (age / 0.2).clamp(0.0, 1.0);
            let a = |v: u8| (v as f32 * fade) as u8;
            let galley = p.layout(toast.text.clone(), FontId::proportional(14.0), alpha(TEXT, a(255)), 330.0);
            let h = galley.size().y + 24.0;
            let rect = Rect::from_min_max(pos2(screen.right() - 22.0 - 380.0, y - h), pos2(screen.right() - 22.0, y));
            p.rect_filled(rect.expand(2.0), 12.0, alpha(toast.color, a(40)));
            p.rect_filled(rect, 11.0, rgba(18, 5, 40, a(245)));
            p.rect_stroke(rect, 11.0, Stroke::new(1.2, alpha(toast.color, a(200))), StrokeKind::Inside);
            p.rect_filled(
                Rect::from_min_size(rect.min + vec2(0.0, 8.0), vec2(4.0, h - 16.0)),
                2.0,
                alpha(toast.color, a(255)),
            );
            p.galley(rect.min + vec2(20.0, 12.0), galley, TEXT);
            y -= h + 10.0;
        }
    }
}

// ── Petits éléments propres à l'application ──────────────────────────────────────
fn status_pill(ui: &mut Ui, label: &str, color: Color32) {
    let galley = ui.painter().layout_no_wrap(spaced(label), bold(13.0), color);
    let size = vec2(galley.size().x + 30.0, 34.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect.expand(3.0), 20.0, alpha(color, 26));
    p.rect_filled(rect, 17.0, rgba(13, 2, 33, 215));
    p.rect_stroke(rect, 17.0, Stroke::new(1.5, color), StrokeKind::Inside);
    p.galley(rect.center() - galley.size() / 2.0, galley, color);
}

fn count_dot(p: &egui::Painter, at: egui::Pos2, n: usize, color: Color32) {
    let text = if n > 99 { "99+".to_owned() } else { n.to_string() };
    let w = 10.0 + text.len() as f32 * 6.0;
    let r = Rect::from_center_size(at, vec2(w.max(20.0), 18.0));
    p.rect_filled(r, 9.0, color);
    p.text(r.center(), Align2::CENTER_CENTER, text, bold(11.0), NIGHT);
}

fn stat_block(ui: &mut Ui, width: f32, label: &str, value: &str, sub: &str, sub_color: Color32) {
    Frame::new()
        .fill(rgba(255, 255, 255, 9))
        .stroke(Stroke::new(1.0, rgba(255, 255, 255, 18)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 9))
        .show(ui, |ui| {
            ui.set_width(width - 24.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(label).size(12.0).color(MUTED));
                ui.label(RichText::new(value).font(bold(26.0)).color(TEXT));
                ui.add(
                    egui::Label::new(RichText::new(if sub.is_empty() { " " } else { sub }).size(12.0).color(sub_color))
                        .truncate(),
                )
                .on_hover_text(sub);
            });
        });
}

fn bar(ui: &mut Ui, pct: f32, running: bool) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 12.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 6.0, rgba(255, 255, 255, 18));
    if pct > 0.0 {
        let fill = Rect::from_min_size(rect.min, vec2((rect.width() * pct).max(12.0), rect.height()));
        gradient_rect(p, fill, 6.0, HOT, if running { YELLOW } else { ORANGE });
    }
}

fn result_frame(ui: &mut Ui, color: Color32, body: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(alpha(color, 16))
        .stroke(Stroke::new(1.2, alpha(color, 140)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui);
        });
}

fn first_words(s: &str, n: usize) -> String {
    let words: Vec<&str> = s.split_whitespace().take(n).collect();
    let mut out = words.join(" ");
    if s.split_whitespace().count() > n {
        out.push('…');
    }
    out
}
