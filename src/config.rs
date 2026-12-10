//! Les réglages, enregistrés dans `vice-patcher.json` à côté du programme.
//! Les champs absents (fichier de la v1) prennent leur valeur par défaut.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::fix;
use crate::i18n::Lang;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Dépôt GitHub `propriétaire/nom`.
    pub repo: String,
    /// Où télécharger, extraire et compiler.
    pub work_dir: String,
    /// Le dossier Larp installé (base du ZIP FULL, cible de l'installation).
    pub larp_dir: String,
    pub ultimate: bool,
    pub vice_city: bool,
    /// Copier le nouveau larp.exe dans le dossier Larp (avec sauvegarde).
    pub install: bool,
    /// Créer les ZIP FULL et UPDATE.
    pub zips: bool,
    /// Retélécharger et réextraire même si la version est déjà là.
    pub fresh: bool,
    /// Un seul dossier `target` pour toutes les versions : les suivantes ne
    /// recompilent que ce qui a changé.
    pub shared_cache: bool,
    /// Toolchain passée à cargo (`RUSTUP_TOOLCHAIN`) ; vide : celle du projet.
    pub toolchain: String,
    /// Faire clignoter la fenêtre à la fin.
    pub notify: bool,
    /// Chercher une nouvelle version au démarrage.
    pub check_on_start: bool,
    /// Langue choisie ; `None` : celle du système.
    pub lang: Option<Lang>,
    /// Version à compiler ; `None` : la dernière stable.
    pub pinned: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            repo: "larpcity/larp".into(),
            work_dir: exe_dir().join("builds").display().to_string(),
            // Aucun dossier ni add-on imposé : la page Compiler propose de
            // choisir le dossier Larp, et chacun coche ce qu'il possède.
            larp_dir: String::new(),
            ultimate: false,
            vice_city: false,
            install: true,
            zips: true,
            fresh: false,
            shared_cache: true,
            toolchain: "stable".into(),
            notify: true,
            check_on_start: true,
            lang: None,
            pinned: None,
        }
    }
}

pub fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."))
}

impl Config {
    pub fn ids(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        if self.ultimate {
            v.push(fix::ULTIMATE);
        }
        if self.vice_city {
            v.push(fix::VICE_CITY);
        }
        v
    }

    pub fn lang(&self) -> Lang {
        self.lang.unwrap_or_else(Lang::detect)
    }

    pub fn repo(&self) -> String {
        self.repo.trim().trim_matches('/').to_owned()
    }

    /// Toujours absolu : cargo travaille depuis le dossier des sources, un
    /// chemin relatif y désignerait un autre endroit.
    pub fn work(&self) -> PathBuf {
        let p = PathBuf::from(self.work_dir.trim());
        std::path::absolute(&p).unwrap_or(p)
    }

    pub fn larp(&self) -> Option<PathBuf> {
        let p = PathBuf::from(self.larp_dir.trim());
        let p = std::path::absolute(&p).unwrap_or(p);
        (!self.larp_dir.trim().is_empty() && p.join("bin").is_dir()).then_some(p)
    }

    pub fn release_dir(&self) -> PathBuf {
        self.work().join("release")
    }

    fn path() -> PathBuf {
        exe_dir().join("vice-patcher.json")
    }

    pub fn load() -> Self {
        fs::read_to_string(Self::path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let _ = fs::write(Self::path(), t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_dir_is_absolute() {
        let c = Config { work_dir: "builds".into(), ..Config::default() };
        assert!(c.work().is_absolute());
    }

    #[test]
    fn defaults_are_neutral() {
        let c = Config::default();
        assert!(c.larp_dir.is_empty());
        assert!(c.ids().is_empty());
        assert_eq!(c.repo, "larpcity/larp");
    }

    #[test]
    fn v1_settings_still_load() {
        let v1 = r#"{"repo":"larpcity/larp","work_dir":"E:\\b","larp_dir":"E:\\larp","ultimate":true,"vice_city":false,"install":true,"zips":false,"fresh":false}"#;
        let c: Config = serde_json::from_str(v1).unwrap();
        assert!(!c.vice_city && !c.zips);
        assert!(c.shared_cache && c.check_on_start);
        assert_eq!(c.toolchain, "stable");
        assert_eq!(c.lang, None);
        let with_lang: Config = serde_json::from_str(r#"{"lang":"de"}"#).unwrap();
        assert_eq!(with_lang.lang, Some(Lang::De));
    }
}
