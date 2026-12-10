//! Les textes de l'interface, en 13 langues (un fichier par langue).
//!
//! Chaque langue est une valeur de [`Tr`] : si une clé manque dans une langue,
//! le programme ne compile pas. Les `{0}`, `{1}`… sont remplacés par [`f`]; un
//! test vérifie que chaque traduction garde les mêmes que le français.

use serde::{Deserialize, Serialize};
use std::fmt::Display;

mod de;
mod en;
mod es;
mod fr;
mod it;
mod ja;
mod ko;
mod pl;
mod pt;
mod ru;
mod tr;
mod uk;
mod zh;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    Fr,
    En,
    Es,
    De,
    Pt,
    It,
    Pl,
    Tr,
    Ru,
    Uk,
    Zh,
    Ja,
    Ko,
}

impl Lang {
    /// Dans l'ordre du menu.
    pub const ALL: [Lang; 13] = [
        Lang::En,
        Lang::Fr,
        Lang::Es,
        Lang::De,
        Lang::Pt,
        Lang::It,
        Lang::Pl,
        Lang::Tr,
        Lang::Ru,
        Lang::Uk,
        Lang::Zh,
        Lang::Ja,
        Lang::Ko,
    ];

    pub fn native(self) -> &'static str {
        match self {
            Lang::Fr => "Français",
            Lang::En => "English",
            Lang::Es => "Español",
            Lang::De => "Deutsch",
            Lang::Pt => "Português (BR)",
            Lang::It => "Italiano",
            Lang::Pl => "Polski",
            Lang::Tr => "Türkçe",
            Lang::Ru => "Русский",
            Lang::Uk => "Українська",
            Lang::Zh => "简体中文",
            Lang::Ja => "日本語",
            Lang::Ko => "한국어",
        }
    }
    /// Code affiché dans le menu (UA pour l'ukrainien, pour ne pas le confondre avec le Royaume-Uni).
    pub fn code(self) -> &'static str {
        match self {
            Lang::Fr => "FR",
            Lang::En => "EN",
            Lang::Es => "ES",
            Lang::De => "DE",
            Lang::Pt => "PT",
            Lang::It => "IT",
            Lang::Pl => "PL",
            Lang::Tr => "TR",
            Lang::Ru => "RU",
            Lang::Uk => "UA",
            Lang::Zh => "ZH",
            Lang::Ja => "JA",
            Lang::Ko => "KO",
        }
    }
    /// Codes BCP 47 ou ISO (`fr-FR`, `zh_CN`, `pt-BR`, `ua`…).
    pub fn from_code(s: &str) -> Option<Lang> {
        let s = s.trim().to_ascii_lowercase();
        let p = s.get(..2)?;
        Some(match p {
            "fr" => Lang::Fr,
            "en" => Lang::En,
            "es" => Lang::Es,
            "de" => Lang::De,
            "pt" => Lang::Pt,
            "it" => Lang::It,
            "pl" => Lang::Pl,
            "tr" => Lang::Tr,
            "ru" => Lang::Ru,
            "uk" | "ua" => Lang::Uk,
            "zh" => Lang::Zh,
            "ja" => Lang::Ja,
            "ko" => Lang::Ko,
            _ => return None,
        })
    }
    /// La langue du système, si elle est traduite ; sinon l'anglais.
    pub fn detect() -> Lang {
        sys_locale::get_locales().find_map(|l| Lang::from_code(&l)).unwrap_or(Lang::En)
    }
    pub fn t(self) -> &'static Tr {
        match self {
            Lang::Fr => &fr::TR,
            Lang::En => &en::TR,
            Lang::Es => &es::TR,
            Lang::De => &de::TR,
            Lang::Pt => &pt::TR,
            Lang::It => &it::TR,
            Lang::Pl => &pl::TR,
            Lang::Tr => &tr::TR,
            Lang::Ru => &ru::TR,
            Lang::Uk => &uk::TR,
            Lang::Zh => &zh::TR,
            Lang::Ja => &ja::TR,
            Lang::Ko => &ko::TR,
        }
    }
}

/// Remplace `{0}`, `{1}`… par les arguments.
pub fn f(s: &str, args: &[&dyn Display]) -> String {
    let mut out = s.to_owned();
    for (i, a) in args.iter().enumerate() {
        out = out.replace(&format!("{{{i}}}"), &a.to_string());
    }
    out
}

macro_rules! tr_struct {
    ($($k:ident),* $(,)?) => {
        pub struct Tr { $(pub $k: &'static str),* }
        impl Tr {
            #[allow(dead_code)]
            pub fn entries(&self) -> Vec<(&'static str, &'static str)> {
                vec![$((stringify!($k), self.$k)),*]
            }
        }
    };
}

tr_struct! {
    status_ready, status_running, status_done, status_failed, status_cancelled,
    nav_build, nav_diag, nav_backups, nav_log, nav_settings, nav_about,
    lang_label,
    card_versions, installed, latest_stable, none_installed, unknown,
    addons_in_exe, no_addons_in_exe, addons_env_only,
    update_available, up_to_date, newer_than_latest, checking, check_now,
    release_notes, no_notes, open_on_github, github_error,
    card_addons, addons_hint, target_version, latest_stable_opt, prerelease,
    card_progress, step_release, step_download, step_extract, step_fix, step_build, step_package,
    btn_launch, btn_cancel, btn_cancelling, elapsed,
    result_ok, result_fail, result_cancelled, open_zips, open_larp, show_log, hints_title,
    card_recent,
    diag_title, diag_intro, diag_run,
    chk_cargo, chk_host, chk_msvc, chk_sdk, chk_larp, chk_game, chk_github, chk_disk, chk_running,
    d_not_found, d_host_bad, d_msvc_missing, d_sdk_missing, d_larp_missing,
    d_game_running, d_game_closed, d_github_ok, d_disk, d_disk_low, d_not_windows,
    fix_install, fix_open,
    bk_title, bk_intro, bk_none, bk_restore, bk_confirm_title, bk_confirm_body, bk_restored,
    bk_open, bk_current, zips_title, zips_none, refresh,
    col_file, col_date, col_size, col_addons, cancel,
    log_title, filter_all, filter_warn, filter_err, filter_steps, search, copy, save, clear,
    lines, copied, saved, log_ready,
    set_title, set_lang_auto, set_repo, set_toolchain, set_toolchain_hint, set_work, set_larp,
    browse, set_options, set_folders, opt_install, opt_zips, opt_fresh, opt_cache, opt_notify,
    opt_check_start, set_reset, set_saved,
    about_title, about_desc, about_note, about_credits, about_version, about_cli,
    w_cargo_missing, w_no_addons, w_no_workdir, w_github_fail, w_github_bad, w_tag_not_found,
    w_selected, w_reuse, w_downloading, w_extracted, w_archive_bad,
    w_fix_fail, w_fix_applied, w_fix_updated, w_fix_unchanged,
    d_applied, d_updated, d_unchanged, d_skipped, d_files, d_installed, d_ready,
    w_building, w_cargo_start_fail, w_build_fail, w_exe_missing, w_no_larp_dir,
    w_backup, w_install_fail, w_installed, w_verified, w_verify_fail, w_done, w_cancelled,
    w_log_saved, w_io,
    h_msvc, h_sdk, h_toolchain, h_locked, h_stale, h_disk, h_network, h_fix,
    setup_title, setup_body, setup_found, setup_none, setup_use,
    toast_update, toast_done, toast_failed,
    date_fmt, datetime_fmt, decimal, unit_mb, unit_gb,
}

/// Taille lisible, avec l'unité et le séparateur décimal de la langue.
pub fn size(t: &Tr, bytes: u64) -> String {
    let (v, unit) = if bytes >= 1 << 30 {
        (bytes as f64 / (1u64 << 30) as f64, t.unit_gb)
    } else {
        (bytes as f64 / (1u64 << 20) as f64, t.unit_mb)
    };
    format!("{v:.2} {unit}").replace('.', t.decimal)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholders(s: &str) -> Vec<String> {
        let mut v: Vec<String> = (0..6).map(|i| format!("{{{i}}}")).filter(|p| s.contains(p.as_str())).collect();
        v.sort();
        v
    }

    #[test]
    fn every_language_keeps_the_placeholders() {
        let fr = fr::TR.entries();
        for lang in Lang::ALL {
            let other = lang.t().entries();
            assert_eq!(fr.len(), other.len());
            for ((k, a), (_, b)) in fr.iter().zip(other.iter()) {
                assert!(!b.trim().is_empty(), "{lang:?}.{k} est vide");
                assert_eq!(placeholders(a), placeholders(b), "{lang:?}.{k} : {b}");
            }
        }
    }

    #[test]
    fn codes_and_sizes() {
        assert_eq!(Lang::from_code("fr-FR"), Some(Lang::Fr));
        assert_eq!(Lang::from_code("pt_BR"), Some(Lang::Pt));
        assert_eq!(Lang::from_code("ja-JP"), Some(Lang::Ja));
        assert_eq!(Lang::from_code("vi-VN"), None);
        assert_eq!(f("a {0} b {1}", &[&1, &"x"]), "a 1 b x");
        assert_eq!(size(&fr::TR, 127 * 1024 * 1024 + 400 * 1024), "127,39 Mo");
        assert_eq!(size(&en::TR, 3 << 30), "3.00 GB");
        assert_eq!(Lang::from_code("zh-Hans-CN"), Some(Lang::Zh));
        assert_eq!(Lang::from_code("uk-UA"), Some(Lang::Uk));
    }
}
