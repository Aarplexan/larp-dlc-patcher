//! L'habillage « Vice City » : couleurs, polices, décor (coucher de soleil,
//! soleil rayé, grille néon, palmiers) et les éléments d'interface maison.

use std::f32::consts::PI;
use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, Mesh, Painter,
    Pos2, Rect, Response, RichText, Sense, Shadow, Shape, Stroke, StrokeKind, TextStyle, Ui, pos2, vec2,
};

// ── Palette ─────────────────────────────────────────────────────────────────
pub const NIGHT: Color32 = Color32::from_rgb(13, 2, 33);
pub const PURPLE: Color32 = Color32::from_rgb(42, 15, 77);
pub const PINK: Color32 = Color32::from_rgb(255, 60, 172);
pub const HOT: Color32 = Color32::from_rgb(255, 42, 109);
pub const CYAN: Color32 = Color32::from_rgb(5, 217, 232);
pub const ORANGE: Color32 = Color32::from_rgb(255, 126, 95);
pub const YELLOW: Color32 = Color32::from_rgb(255, 211, 25);
pub const TEXT: Color32 = Color32::from_rgb(245, 233, 255);
pub const MUTED: Color32 = Color32::from_rgb(185, 166, 214);
pub const GREEN: Color32 = Color32::from_rgb(57, 255, 170);
pub const PANEL: Color32 = Color32::from_rgba_premultiplied(12, 3, 28, 222);

pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}
pub fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}
pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}

/// Lettres légèrement espacées, pour les titres en capitales.
pub fn spaced(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 {
            out.push('\u{2009}');
        }
        out.push(c);
    }
    out
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn script(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("script".into()))
}

// ── Polices et style ────────────────────────────────────────────────────────
/// Une police CJK trouvée sur le système (chargée une seule fois).
struct CjkFont {
    key: &'static str,
    data: Arc<FontData>,
}

/// Polices chinoise, japonaise et coréenne de Windows (ou Noto CJK ailleurs).
fn cjk_fonts() -> &'static [CjkFont] {
    static CACHE: std::sync::OnceLock<Vec<CjkFont>> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| {
        let dir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
        let win = |n: &str| std::path::Path::new(&dir).join("Fonts").join(n);
        let noto = std::path::PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc");
        let candidates: [(&'static str, Vec<(std::path::PathBuf, u32)>); 3] = [
            ("cjk-zh", vec![(win("msyh.ttc"), 0), (win("simhei.ttf"), 0), (win("simsun.ttc"), 0), (noto.clone(), 2)]),
            (
                "cjk-ja",
                vec![(win("YuGothM.ttc"), 0), (win("meiryo.ttc"), 0), (win("msgothic.ttc"), 0), (noto.clone(), 0)],
            ),
            ("cjk-ko", vec![(win("malgun.ttf"), 0), (win("gulim.ttc"), 0), (noto, 1)]),
        ];
        candidates
            .into_iter()
            .filter_map(|(key, paths)| {
                paths.into_iter().find_map(|(p, index)| {
                    let bytes = std::fs::read(p).ok()?;
                    let mut data = FontData::from_owned(bytes);
                    data.index = index;
                    Some(CjkFont { key, data: Arc::new(data) })
                })
            })
            .collect()
    })
}

/// Segoe UI pour le texte, Segoe UI Semibold pour les titres, une police
/// manuscrite (Brush Script ou Segoe Script) pour le logo, et les polices CJK
/// en secours, dans l'ordre qui convient à `lang` (les idéogrammes n'ont pas
/// la même forme en chinois et en japonais). Rend vrai si la police manuscrite
/// a été trouvée.
pub fn setup_fonts(ctx: &egui::Context, lang: crate::i18n::Lang) -> bool {
    use crate::i18n::Lang;
    let mut fonts = FontDefinitions::default();
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    let read = |names: &[&str]| -> Option<Vec<u8>> {
        names.iter().find_map(|n| std::fs::read(std::path::Path::new(&dir).join("Fonts").join(n)).ok())
    };
    let add = |fonts: &mut FontDefinitions, key: &str, bytes: Vec<u8>| {
        fonts.font_data.insert(key.into(), Arc::new(FontData::from_owned(bytes)));
    };
    if let Some(b) = read(&["segoeui.ttf"]) {
        add(&mut fonts, "body", b);
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "body".into());
    }
    if let Some(b) = read(&["seguisym.ttf"]) {
        add(&mut fonts, "symbols", b);
        fonts.families.entry(FontFamily::Proportional).or_default().push("symbols".into());
    }

    // Polices CJK en dernier recours, pour le texte comme pour le journal.
    let order: [&str; 3] = match lang {
        Lang::Ja => ["cjk-ja", "cjk-zh", "cjk-ko"],
        Lang::Ko => ["cjk-ko", "cjk-zh", "cjk-ja"],
        _ => ["cjk-zh", "cjk-ja", "cjk-ko"],
    };
    for key in order {
        if let Some(f) = cjk_fonts().iter().find(|f| f.key == key) {
            fonts.font_data.insert(key.into(), f.data.clone());
            for fam in [FontFamily::Proportional, FontFamily::Monospace] {
                fonts.families.entry(fam).or_default().push(key.into());
            }
        }
    }
    let prop = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();

    let mut bold_family = Vec::new();
    if let Some(b) = read(&["seguisb.ttf", "segoeuib.ttf"]) {
        add(&mut fonts, "bold", b);
        bold_family.push("bold".to_owned());
    }
    bold_family.extend(prop.iter().cloned());
    fonts.families.insert(FontFamily::Name("bold".into()), bold_family);

    let script_bytes = read(&["BRUSHSCI.TTF", "brushsci.ttf", "segoesc.ttf", "segoescb.ttf"]);
    let found = script_bytes.is_some();
    let mut script_family = Vec::new();
    if let Some(b) = script_bytes {
        add(&mut fonts, "script", b);
        script_family.push("script".to_owned());
    }
    script_family.extend(prop);
    fonts.families.insert(FontFamily::Name("script".into()), script_family);
    ctx.set_fonts(fonts);
    found
}

pub fn setup_style(ctx: &egui::Context) {
    ctx.global_style_mut(|s| {
        s.visuals = egui::Visuals::dark();
        let v = &mut s.visuals;
        v.panel_fill = Color32::TRANSPARENT;
        v.window_fill = rgba(20, 6, 44, 250);
        v.window_stroke = Stroke::new(1.5, alpha(PINK, 160));
        v.window_corner_radius = CornerRadius::same(16);
        v.window_shadow = Shadow { offset: [0, 10], blur: 40, spread: 0, color: alpha(PINK, 60) };
        v.popup_shadow = Shadow { offset: [0, 6], blur: 18, spread: 0, color: rgba(0, 0, 0, 120) };
        v.menu_corner_radius = CornerRadius::same(10);
        v.override_text_color = Some(TEXT);
        v.extreme_bg_color = rgba(8, 1, 22, 235);
        v.faint_bg_color = rgba(255, 255, 255, 8);
        v.selection.bg_fill = alpha(PINK, 190);
        v.selection.stroke = Stroke::new(1.0, TEXT);
        v.hyperlink_color = CYAN;
        v.warn_fg_color = YELLOW;
        v.error_fg_color = HOT;
        let w = &mut v.widgets;
        w.noninteractive.bg_stroke = Stroke::new(1.0, rgba(255, 255, 255, 20));
        w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        w.inactive.weak_bg_fill = rgba(58, 20, 98, 210);
        w.inactive.bg_fill = rgba(58, 20, 98, 210);
        w.inactive.bg_stroke = Stroke::new(1.0, alpha(PINK, 80));
        w.inactive.fg_stroke = Stroke::new(1.5, TEXT);
        w.hovered.weak_bg_fill = rgba(92, 30, 140, 240);
        w.hovered.bg_fill = rgba(92, 30, 140, 240);
        w.hovered.bg_stroke = Stroke::new(1.5, PINK);
        w.hovered.fg_stroke = Stroke::new(1.5, Color32::WHITE);
        w.active.weak_bg_fill = PINK;
        w.active.bg_fill = PINK;
        w.active.bg_stroke = Stroke::new(1.5, YELLOW);
        w.active.fg_stroke = Stroke::new(1.5, NIGHT);
        w.open.weak_bg_fill = rgba(92, 30, 140, 240);
        for x in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            x.corner_radius = CornerRadius::same(9);
        }
        s.spacing.item_spacing = vec2(10.0, 7.0);
        s.spacing.button_padding = vec2(12.0, 5.0);
        s.spacing.interact_size.y = 26.0;
        s.spacing.combo_width = 220.0;
        s.text_styles.insert(TextStyle::Body, FontId::proportional(14.5));
        s.text_styles.insert(TextStyle::Button, FontId::proportional(14.5));
        s.text_styles.insert(TextStyle::Small, FontId::proportional(12.0));
        s.text_styles.insert(TextStyle::Monospace, FontId::monospace(12.5));
        s.text_styles.insert(TextStyle::Heading, bold(20.0));
    });
}

// ── Éléments ─────────────────────────────────────────────────────────────────
/// Une carte : fond sombre translucide, bord néon, titre en capitales.
pub fn card<R>(ui: &mut Ui, title: &str, accent: Color32, body: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.2, alpha(accent, 120)))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(16))
        .shadow(Shadow { offset: [0, 6], blur: 24, spread: 0, color: alpha(accent, 40) })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if !title.is_empty() {
                section_title(ui, title, accent);
                ui.add_space(4.0);
            }
            body(ui)
        })
        .inner
}

pub fn section_title(ui: &mut Ui, title: &str, accent: Color32) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(4.0, 15.0), Sense::hover());
        ui.painter().rect_filled(r, 2.0, accent);
        ui.label(RichText::new(spaced(title)).font(bold(12.5)).color(accent));
    });
}

pub fn field_label(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).size(12.5).color(MUTED));
}

/// Champ de dossier + bouton « Parcourir ». Rend vrai si la valeur a changé.
pub fn folder_row(ui: &mut Ui, value: &mut String, browse: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let b = ui.add_sized([104.0, 26.0], egui::Button::new(browse));
            changed |= ui.add(egui::TextEdit::singleline(value).desired_width(ui.available_width())).changed();
            if b.clicked() {
                let mut d = rfd::FileDialog::new();
                if !value.trim().is_empty() && std::path::Path::new(value.trim()).is_dir() {
                    d = d.set_directory(value.trim());
                }
                if let Some(p) = d.pick_folder() {
                    *value = p.display().to_string();
                    changed = true;
                }
            }
        });
    });
    changed
}

/// Une pastille à cocher (add-on).
pub fn chip(ui: &mut Ui, on: &mut bool, name: &str, sub: &str, enabled: bool) -> Response {
    let size = vec2(((ui.available_width() - 10.0) / 2.0).clamp(150.0, 260.0), 52.0);
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let hovered = enabled && resp.hovered();
    let p = ui.painter();
    if *on {
        p.rect_filled(rect.expand(3.0), 16.0, alpha(PINK, if hovered { 60 } else { 35 }));
        gradient_rect(p, rect, 13.0, HOT, PINK);
        p.rect_stroke(rect, 13.0, Stroke::new(1.5, alpha(YELLOW, 220)), StrokeKind::Inside);
    } else {
        p.rect_filled(rect, 13.0, rgba(58, 20, 98, if hovered { 240 } else { 200 }));
        p.rect_stroke(rect, 13.0, Stroke::new(1.2, alpha(PINK, if hovered { 200 } else { 90 })), StrokeKind::Inside);
    }
    let (fg, sub_c) = if *on { (NIGHT, rgba(40, 0, 40, 200)) } else { (TEXT, MUTED) };
    if !enabled {
        // Grisé pendant la compilation : un voile sur la pastille.
        p.rect_filled(rect, 13.0, rgba(13, 2, 33, 110));
    }
    let mark = if *on { "✔" } else { "○" };
    p.text(pos2(rect.left() + 16.0, rect.center().y), Align2::LEFT_CENTER, mark, FontId::proportional(18.0), fg);
    p.text(pos2(rect.left() + 42.0, rect.top() + 18.0), Align2::LEFT_CENTER, name, bold(15.0), fg);
    p.text(pos2(rect.left() + 42.0, rect.bottom() - 15.0), Align2::LEFT_CENTER, sub, FontId::monospace(11.0), sub_c);
    if resp.clicked() {
        *on = !*on;
    }
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// Rectangle arrondi en dégradé horizontal (un seul maillage, sans raccord).
pub fn gradient_rect(p: &Painter, r: Rect, radius: f32, a: Color32, b: Color32) {
    let rad = radius.min(r.height() / 2.0).min(r.width() / 2.0);
    let mut mesh = Mesh::default();
    // Contour : coins arrondis échantillonnés ; chaque point prend la couleur de son x.
    let mut pts: Vec<Pos2> = Vec::new();
    let corners = [
        (pos2(r.right() - rad, r.top() + rad), -PI / 2.0),
        (pos2(r.right() - rad, r.bottom() - rad), 0.0),
        (pos2(r.left() + rad, r.bottom() - rad), PI / 2.0),
        (pos2(r.left() + rad, r.top() + rad), PI),
    ];
    for (c, start) in corners {
        for k in 0..=8 {
            let ang = start + PI / 2.0 * k as f32 / 8.0;
            pts.push(pos2(c.x + ang.cos() * rad, c.y + ang.sin() * rad));
        }
    }
    let color_at = |x: f32| lerp(a, b, (x - r.left()) / r.width().max(1.0));
    let center = r.center();
    mesh.colored_vertex(center, color_at(center.x));
    for p_ in &pts {
        mesh.colored_vertex(*p_, color_at(p_.x));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(Shape::mesh(mesh));
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BigKind {
    Launch,
    Cancel,
    Disabled,
}

/// Le gros bouton du bas : dégradé rose → orange (lancer) ou rouge (annuler).
pub fn big_button(ui: &mut Ui, label: &str, kind: BigKind) -> Response {
    let size = vec2(ui.available_width(), 54.0);
    let enabled = kind != BigKind::Disabled;
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    let hovered = enabled && resp.hovered();
    let (a, b, glow_c, txt) = match kind {
        BigKind::Launch => (HOT, ORANGE, PINK, NIGHT),
        BigKind::Cancel => (rgba(120, 20, 60, 255), rgba(170, 30, 70, 255), HOT, TEXT),
        BigKind::Disabled => (rgba(80, 36, 104, 255), rgba(100, 52, 100, 255), PURPLE, MUTED),
    };
    if enabled {
        let g = if hovered { 70 } else { 38 };
        for k in 1..=3u8 {
            p.rect_filled(rect.expand(k as f32 * 3.0), 30.0, alpha(glow_c, g / k));
        }
    }
    gradient_rect(p, rect, 27.0, a, b);
    if hovered {
        p.rect_stroke(rect, 27.0, Stroke::new(2.0, YELLOW), StrokeKind::Outside);
    }
    p.text(rect.center(), Align2::CENTER_CENTER, spaced(label), bold(18.0), txt);
    if enabled { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
}

/// Une étiquette arrondie colorée (« À jour », « Mise à jour disponible »…).
pub fn badge(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_owned(), bold(12.0), color);
    let size = galley.size() + vec2(18.0, 8.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 11.0, alpha(color, 30));
    p.rect_stroke(rect, 11.0, Stroke::new(1.2, alpha(color, 200)), StrokeKind::Inside);
    p.galley(rect.center() - galley.size() / 2.0, galley, color);
    resp
}

/// Bouton secondaire discret.
pub fn ghost_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(text).size(13.5))
            .fill(rgba(255, 255, 255, 10))
            .stroke(Stroke::new(1.0, alpha(CYAN, 110)))
            .corner_radius(CornerRadius::same(8)),
    )
}

// ── Décor ────────────────────────────────────────────────────────────────────
fn vgradient(p: &Painter, rect: Rect, stops: &[(f32, Color32)]) {
    let mut mesh = Mesh::default();
    for (i, (t, c)) in stops.iter().enumerate() {
        let y = rect.top() + rect.height() * t;
        mesh.colored_vertex(pos2(rect.left(), y), *c);
        mesh.colored_vertex(pos2(rect.right(), y), *c);
        if i > 0 {
            let n = (i * 2) as u32;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// Coucher de soleil, étoiles, soleil rayé, grille en perspective (qui défile
/// si `t` avance) et palmiers.
pub fn paint_background(p: &Painter, r: Rect, t: f32) {
    let horizon = r.top() + r.height() * 0.58;
    vgradient(
        p,
        Rect::from_min_max(r.min, pos2(r.right(), horizon)),
        &[
            (0.0, NIGHT),
            (0.42, PURPLE),
            (0.74, Color32::from_rgb(122, 31, 107)),
            (0.92, Color32::from_rgb(214, 54, 112)),
            (1.0, ORANGE),
        ],
    );
    let mut seed: u32 = 0x9E37_79B9;
    let mut rnd = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed as f32) / (u32::MAX as f32)
    };
    for _ in 0..110 {
        let x = r.left() + rnd() * r.width();
        let y = r.top() + rnd() * r.height() * 0.40;
        let tw = 0.55 + 0.45 * ((t * 1.7 + x * 0.05).sin() * 0.5 + 0.5);
        p.circle_filled(pos2(x, y), 0.6 + rnd() * 1.1, alpha(Color32::WHITE, (tw * 170.0) as u8));
    }

    let rad = (r.height() * 0.22).clamp(110.0, 230.0);
    let c = pos2(r.right() - r.width() * 0.20, horizon);
    for k in 1..=4 {
        p.circle_filled(c, rad + k as f32 * 16.0, alpha(PINK, 9));
    }
    let mut y = c.y - rad;
    while y < c.y {
        let dy = c.y - y;
        let tt = 1.0 - dy / rad;
        let half = (rad * rad - dy * dy).max(0.0).sqrt();
        let gap = if tt > 0.45 { (tt - 0.45) * 13.0 } else { 0.0 };
        if ((c.y - y) % 13.0) >= gap {
            p.rect_filled(
                Rect::from_min_max(pos2(c.x - half, y), pos2(c.x + half, y + 1.6)),
                0.0,
                lerp(YELLOW, HOT, tt.powf(0.9)),
            );
        }
        y += 1.5;
    }

    let ground = Rect::from_min_max(pos2(r.left(), horizon), r.max);
    vgradient(p, ground, &[(0.0, Color32::from_rgb(40, 6, 64)), (1.0, Color32::from_rgb(8, 1, 20))]);
    let n = 14;
    let scroll = (t * 0.35).fract();
    for i in 0..n {
        let f = ((i as f32 + scroll) / n as f32).powf(2.2);
        let yy = horizon + ground.height() * f;
        p.line_segment(
            [pos2(r.left(), yy), pos2(r.right(), yy)],
            Stroke::new(1.0 + f * 1.2, alpha(PINK, (40.0 + f * 120.0) as u8)),
        );
    }
    let vx = r.center().x;
    for k in -26..=26 {
        let xb = vx + k as f32 * r.width() * 0.09;
        let xt = vx + k as f32 * r.width() * 0.006;
        p.line_segment([pos2(xt, horizon), pos2(xb, r.bottom())], Stroke::new(1.2, alpha(PINK, 110)));
    }
    p.line_segment(
        [pos2(r.left(), horizon), pos2(r.right(), horizon)],
        Stroke::new(2.5, alpha(Color32::from_rgb(255, 160, 200), 220)),
    );

    let dark = Color32::from_rgb(14, 2, 28);
    palm(p, pos2(r.left() + r.width() * 0.03, horizon + 40.0), r.height() * 0.55, 0.30, dark);
    palm(p, pos2(r.left() + r.width() * 0.11, horizon + 22.0), r.height() * 0.38, -0.22, dark);
    palm(p, pos2(r.right() - r.width() * 0.04, horizon + 30.0), r.height() * 0.46, -0.30, dark);
    p.rect_filled(r, 0.0, rgba(8, 0, 20, 80));
}

fn bezier(a: Pos2, ctrl: Pos2, b: Pos2, n: usize) -> Vec<Pos2> {
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let u = 1.0 - t;
            pos2(u * u * a.x + 2.0 * u * t * ctrl.x + t * t * b.x, u * u * a.y + 2.0 * u * t * ctrl.y + t * t * b.y)
        })
        .collect()
}

fn palm(p: &Painter, base: Pos2, h: f32, lean: f32, color: Color32) {
    let top = pos2(base.x + lean * h, base.y - h);
    let ctrl = pos2(base.x + lean * h * 0.15, base.y - h * 0.55);
    for (i, w) in bezier(base, ctrl, top, 24).windows(2).enumerate() {
        p.line_segment([w[0], w[1]], Stroke::new((13.0 - i as f32 * 0.32).max(5.0), color));
    }
    let fronds: [(f32, f32); 8] =
        [(-2.9, 1.0), (-2.4, 0.9), (-1.9, 0.75), (-0.5, 0.8), (-0.05, 0.95), (0.4, 0.85), (-1.2, 0.6), (-3.1, 0.7)];
    for (ang, len) in fronds {
        let l = h * 0.42 * len;
        let end = pos2(top.x + ang.cos() * l, top.y + ang.sin() * l * 0.55 + l * 0.38);
        let mid = pos2(top.x + ang.cos() * l * 0.55, top.y + ang.sin() * l * 0.55 - l * 0.12);
        for (i, w) in bezier(top, mid, end, 16).windows(2).enumerate() {
            p.line_segment([w[0], w[1]], Stroke::new((7.0 - i as f32 * 0.4).max(1.5), color));
        }
    }
    p.circle_filled(top, 6.0, color);
}

/// Le logo : soleil rayé sur la nuit, arrondi (pour l'icône de la fenêtre).
pub fn icon_rgba(n: usize) -> Vec<u8> {
    let mut px = vec![0u8; n * n * 4];
    let nf = n as f32;
    let c = (nf / 2.0, nf * 0.62);
    let rad = nf * 0.38;
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let r = nf * 0.22;
            let dx = (r - fx).max(fx - (nf - r)).max(0.0);
            let dy = (r - fy).max(fy - (nf - r)).max(0.0);
            if dx * dx + dy * dy > r * r {
                continue;
            }
            let mut col = lerp(NIGHT, Color32::from_rgb(150, 30, 110), fy / nf);
            let d = ((fx - c.0).powi(2) + (fy - c.1).powi(2)).sqrt();
            if d < rad && fy < c.1 {
                let tt = 1.0 - (c.1 - fy) / rad;
                let band = nf / 9.0;
                if !(tt > 0.45 && ((c.1 - fy) % band) < (tt - 0.45) * band) {
                    col = lerp(YELLOW, HOT, tt);
                }
            }
            if fy >= c.1 {
                col = lerp(Color32::from_rgb(40, 6, 64), NIGHT, (fy - c.1) / (nf - c.1));
                let row = ((fy - c.1) / (nf / 16.0)).fract() < 0.18;
                let colm = ((fx - c.0) / (nf / 21.0 + (fy - c.1) * 0.9)).fract().abs() < 0.12;
                if row || colm {
                    col = PINK;
                }
            }
            let i = (y * n + x) * 4;
            px[i..i + 4].copy_from_slice(&[col.r(), col.g(), col.b(), 255]);
        }
    }
    px
}

pub fn icon() -> egui::IconData {
    egui::IconData { rgba: icon_rgba(64), width: 64, height: 64 }
}

#[cfg(test)]
mod tests {
    /// `LVP_DUMP_ICON=chemin cargo test dump_icon -- --ignored` : écrit l'icône
    /// 256×256 en RGBA brut (pour fabriquer assets/icon.ico).
    #[test]
    #[ignore]
    fn dump_icon() {
        if let Ok(p) = std::env::var("LVP_DUMP_ICON") {
            std::fs::write(p, super::icon_rgba(256)).unwrap();
        }
    }
}
