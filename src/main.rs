//! LARP Vice Patcher : récupère une version de larp, y ajoute le correctif des
//! add-ons (Ultimate Edition, Vice City Pack), la compile et l'installe.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod checks;
mod config;
mod fix;
mod github;
mod hints;
mod i18n;
mod larp;
mod theme;
mod util;
mod work;

use std::sync::mpsc::channel;

use config::Config;
use i18n::Lang;
use work::{Job, Msg, Outcome, StepState};

fn arg_value(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let lang = arg_value(&args, "--lang").and_then(|l| Lang::from_code(&l));

    // `--no-gui` : même travail, sans fenêtre (tâche planifiée, script).
    if args.iter().any(|a| a == "--no-gui" || a == "--sans-gui") {
        let cfg = Config::load();
        let lang = lang.unwrap_or_else(|| cfg.lang());
        let t = lang.t();
        let (tx, rx) = channel();
        work::spawn(Job { cfg, lang, release: None }, tx, || {});
        for m in rx {
            match m {
                Msg::Log(_, text) => println!("{text}"),
                Msg::Step(i, StepState::Done | StepState::Skipped, d) => {
                    println!("== {} : {d}", work::step_label(i, t))
                }
                Msg::Hint(h) => println!("➜ {}", h.text(t)),
                Msg::Done(o) => std::process::exit(match o {
                    Outcome::Ok(_) => 0,
                    Outcome::Cancelled => 2,
                    Outcome::Failed(_) => 1,
                }),
                _ => {}
            }
        }
        return Ok(());
    }

    let page = arg_value(&args, "--page").and_then(|p| app::Page::from_name(&p));
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("LARP Vice Patcher")
            .with_inner_size([1220.0, 840.0])
            .with_min_inner_size([1040.0, 700.0])
            .with_icon(theme::icon()),
        ..Default::default()
    };
    eframe::run_native("LARP Vice Patcher", options, Box::new(move |cc| Ok(Box::new(app::App::new(cc, lang, page)))))
}
