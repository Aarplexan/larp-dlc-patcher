//! Ce qu'on demande à GitHub : la liste des releases, la limite de requêtes,
//! et le téléchargement d'une archive de code source.

use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    pub zipball_url: String,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub body: Option<String>,
}

impl Release {
    pub fn title(&self) -> &str {
        self.name.as_deref().filter(|n| !n.trim().is_empty()).unwrap_or(&self.tag_name)
    }
    pub fn published(&self) -> Option<chrono::DateTime<chrono::Local>> {
        let p = self.published_at.as_deref()?;
        chrono::DateTime::parse_from_rfc3339(p).ok().map(|d| d.with_timezone(&chrono::Local))
    }
}

pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(concat!("larp-vice-patcher/", env!("CARGO_PKG_VERSION")))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(900)))
        // Les certificats du système (Windows), pas une liste figée : marche
        // aussi derrière un antivirus ou un proxy qui inspecte le HTTPS.
        .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .build()
        .into()
}

/// Adresse de l'API : GitHub, ou un miroir compatible (`LVP_GITHUB_API`).
fn api() -> String {
    std::env::var("LVP_GITHUB_API")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "https://api.github.com".into())
        .trim_end_matches('/')
        .to_owned()
}

fn get_json<T: serde::de::DeserializeOwned>(agent: &ureq::Agent, url: &str) -> Result<T, String> {
    agent
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .call()
        .map_err(|e| e.to_string())?
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_json()
        .map_err(|e| e.to_string())
}

/// Les releases publiées du dépôt, de la plus récente à la plus ancienne
/// (sans les brouillons).
pub fn releases(agent: &ureq::Agent, repo: &str) -> Result<Vec<Release>, String> {
    let url = format!("{}/repos/{repo}/releases?per_page=30", api());
    let mut list: Vec<Release> = get_json(agent, &url)?;
    list.retain(|r| !r.draft);
    Ok(list)
}

/// La dernière release stable : celle que GitHub marque « Latest ».
pub fn latest(agent: &ureq::Agent, repo: &str) -> Result<Release, String> {
    get_json(agent, &format!("{}/repos/{repo}/releases/latest", api()))
}

/// La dernière stable d'une liste déjà chargée (pas de pré-version).
pub fn latest_in(list: &[Release]) -> Option<&Release> {
    list.iter()
        .filter(|r| !r.prerelease)
        .max_by(|a, b| a.published_at.cmp(&b.published_at).then_with(|| compare_versions(&a.tag_name, &b.tag_name)))
}

#[derive(Deserialize)]
struct RateLimit {
    resources: Resources,
}
#[derive(Deserialize)]
struct Resources {
    core: Core,
}
#[derive(Deserialize)]
struct Core {
    limit: u32,
    remaining: u32,
}

/// (restantes, limite) des requêtes de l'heure en cours.
pub fn rate_limit(agent: &ureq::Agent) -> Result<(u32, u32), String> {
    let r: RateLimit = get_json(agent, &format!("{}/rate_limit", api()))?;
    Ok((r.resources.core.remaining, r.resources.core.limit))
}

pub enum DownloadError {
    Cancelled,
    Failed(String),
}

/// Télécharge `url` dans `to` (via un fichier `.part`), en appelant
/// `progress(octets, total)` régulièrement. S'arrête si `cancel` passe à vrai.
pub fn download(
    agent: &ureq::Agent,
    url: &str,
    to: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<u64, DownloadError> {
    let fail = |e: &dyn std::fmt::Display| DownloadError::Failed(e.to_string());
    let resp = agent.get(url).call().map_err(|e| fail(&e))?;
    let total: Option<u64> =
        resp.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
    let mut reader = resp.into_body().into_reader();
    let tmp = to.with_extension("part");
    let mut out = fs::File::create(&tmp).map_err(|e| fail(&e))?;
    let mut buf = vec![0u8; 256 * 1024];
    let mut done = 0u64;
    let mut last = std::time::Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(out);
            let _ = fs::remove_file(&tmp);
            return Err(DownloadError::Cancelled);
        }
        let n = reader.read(&mut buf).map_err(|e| fail(&e))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| fail(&e))?;
        done += n as u64;
        if last.elapsed() > Duration::from_millis(100) {
            last = std::time::Instant::now();
            progress(done, total);
        }
    }
    out.flush().map_err(|e| fail(&e))?;
    drop(out);
    fs::rename(&tmp, to).map_err(|e| fail(&e))?;
    progress(done, total);
    Ok(done)
}

/// Les nombres d'une version (`v1.2.10-rc1` → `[1, 2, 10]`).
pub fn version_numbers(tag: &str) -> Vec<u32> {
    let core = tag.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+', ' ']).next().unwrap_or("");
    core.split('.').map_while(|p| p.parse().ok()).collect()
}

pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let (va, vb) = (version_numbers(a), version_numbers(b));
    let n = va.len().max(vb.len());
    for i in 0..n {
        let (x, y) = (va.get(i).copied().unwrap_or(0), vb.get(i).copied().unwrap_or(0));
        if x != y {
            return x.cmp(&y);
        }
    }
    std::cmp::Ordering::Equal
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering::*;

    #[test]
    fn versions() {
        assert_eq!(version_numbers("v1.2.10-rc1"), [1, 2, 10]);
        assert_eq!(compare_versions("v1.3.0", "v1.2.10"), Greater);
        assert_eq!(compare_versions("v1.3", "1.3.0"), Equal);
        assert_eq!(compare_versions("v1.2.1", "v1.2.2"), Less);
    }

    #[test]
    fn parses_github_releases() {
        let json = r#"[
          {"tag_name":"v1.3.1-rc1","name":"v1.3.1 RC","zipball_url":"z1","html_url":"h1","published_at":"2026-12-09T20:00:00Z","prerelease":true,"draft":false,"body":"rc"},
          {"tag_name":"v1.3.0","name":"v1.3.0 - Windows (NVIDIA) [Stable]","zipball_url":"z2","html_url":"h2","published_at":"2026-12-08T21:10:00Z","prerelease":false,"draft":false,"body":"notes"},
          {"tag_name":"v1.2.2","name":null,"zipball_url":"z3","html_url":"h3","published_at":"2026-12-06T10:00:00Z","prerelease":false,"draft":false,"body":null},
          {"tag_name":"draft","zipball_url":"z4","draft":true}
        ]"#;
        let mut list: Vec<Release> = serde_json::from_str(json).unwrap();
        list.retain(|r| !r.draft);
        assert_eq!(list.len(), 3);
        assert_eq!(latest_in(&list).unwrap().tag_name, "v1.3.0");
        assert_eq!(list[2].title(), "v1.2.2");
        assert!(list[1].published().is_some());
    }
}
