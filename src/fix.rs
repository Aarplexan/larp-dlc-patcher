//! Le correctif des add-ons dans `crates/larp-hle/src/modules/xstore.rs`.
//!
//! Au lieu d'un patch `diff` (qui casse dès qu'une ligne voisine change), le
//! correctif cherche les morceaux de code qu'il remplace par leur sens :
//! la fonction `license_for_durables_async` et sa ligne `license_for(false, block)`.
//! Il marche donc sur les fins de ligne Windows (CRLF) comme Unix (LF), et il
//! sait reconnaître un fichier déjà corrigé (il ne met alors à jour que la
//! liste des add-ons).

/// Ultimate Edition Upgrade.
pub const ULTIMATE: &str = "9PN4LLBR8RCH";
/// Vice City Pack.
pub const VICE_CITY: &str = "9PLVSSH8849X";

/// Chemin du fichier dans l'arbre des sources de larp.
pub const XSTORE_PATH: &str = "crates/larp-hle/src/modules/xstore.rs";

/// Pourquoi le correctif ne peut pas s'appliquer. Le code court sert dans le
/// message traduit (« le code de larp a changé à cet endroit (…) »).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixError {
    NoVtableSlot,
    NoFunction,
    NoFunctionEnd,
    UnexpectedBody,
    BadDefault,
    UnexpectedRead,
}

impl FixError {
    pub fn code(self) -> &'static str {
        match self {
            FixError::NoVtableSlot => "vtable 0x238",
            FixError::NoFunction => "license_for_durables_async",
            FixError::NoFunctionEnd => "license_for_durables_async }",
            FixError::UnexpectedBody => "license_for(false, block)",
            FixError::BadDefault => "DEFAULT_OWNED",
            FixError::UnexpectedRead => "LARP_OWNED",
        }
    }
}

impl std::fmt::Display for FixError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Le correctif vient d'être ajouté.
    Applied,
    /// Le fichier était déjà corrigé : la liste des add-ons a été mise à jour.
    Updated,
    /// Le fichier était déjà corrigé avec la même liste.
    Unchanged,
}

const FN_SIG: &str = "extern \"system\" fn license_for_durables_async(";
const VTABLE_ENTRY: &str = "license_for_durables_async as";
const OLD_BODY_START: &str = "tracing::debug!(";
const OLD_BODY_MARK: &str = "durable not owned";
const OLD_BODY_END: &str = "license_for(false, block)";
const OLD_MODULE_DOC: &str = "//! local and active (a full, owned game); the user owns no add-ons; what\n";
const NEW_MODULE_DOC: &str = "//! local and active (a full, owned game); the user owns no add-ons but\n\
//! those named in `LARP_OWNED` (durables the user bought on their console\n\
//! account, whose licences are then valid); what\n";

fn owned_block(ids: &str) -> String {
    format!(
        r#"/// The add-ons owned when `LARP_OWNED` is not set.
const DEFAULT_OWNED: &str = "{ids}";

/// The store ids of add-ons the user owns on their console account
/// (`LARP_OWNED`: ids separated by commas, as the store names them, such as
/// `9PN4LLBR8RCH`, the Ultimate Edition Upgrade). Not set: [`DEFAULT_OWNED`].
/// Only durables named here get a valid licence; nothing is granted by
/// pattern or to every id asked.
fn owned_ids() -> &'static [String] {{
    static OWNED: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    OWNED.get_or_init(|| {{
        // Not set: the add-ons owned on this user's Xbox account. Set but empty: none.
        let ids: Vec<String> = std::env::var("LARP_OWNED")
            .unwrap_or_else(|_| DEFAULT_OWNED.to_owned())
            .split(',')
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .collect();
        tracing::info!(owned = ?ids, "store: add-ons the user owns (LARP_OWNED)");
        ids
    }})
}}

/// A durable's licence is valid if the user owns it ([`owned_ids`]). Every
/// id asked is said once, with the answer, so the ids a title asks for can
/// be read from the log.
"#
    )
}

const NEW_BODY: &str = r#"let id = text(store_id).unwrap_or_default();
    let owned = owned_ids().iter().any(|o| o.eq_ignore_ascii_case(&id));
    static SAID: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if !said.iter().any(|s| s.eq_ignore_ascii_case(&id)) {
        said.push(id.to_string());
        tracing::info!(store_id = %id, owned, "store: durable licence asked");
    }
    drop(said);
    license_for(owned, block)"#;

/// Applique le correctif à `source` (le contenu de `xstore.rs`), avec `ids`
/// comme add-ons possédés par défaut. Rend le nouveau contenu.
pub fn apply(source: &str, ids: &[&str]) -> Result<(String, Outcome), FixError> {
    let crlf = source.contains("\r\n");
    let s = source.replace("\r\n", "\n");
    let ids = ids.join(",");

    let (out, outcome) = if s.contains("fn owned_ids()") {
        update_existing(&s, &ids)?
    } else {
        (patch_fresh(&s, &ids)?, Outcome::Applied)
    };

    let out = if crlf { out.replace('\n', "\r\n") } else { out };
    Ok((out, outcome))
}

/// Fichier déjà corrigé (par nous, ou par la version de CNF sans liste par défaut).
fn update_existing(s: &str, ids: &str) -> Result<(String, Outcome), FixError> {
    const KEY: &str = "const DEFAULT_OWNED: &str = \"";
    if let Some(at) = s.find(KEY) {
        let start = at + KEY.len();
        let end = start + s[start..].find('"').ok_or(FixError::BadDefault)?;
        if &s[start..end] == ids {
            return Ok((s.to_owned(), Outcome::Unchanged));
        }
        let mut out = s.to_owned();
        out.replace_range(start..end, ids);
        return Ok((out, Outcome::Updated));
    }
    // Version « opt-in » (CNF) : owned_ids sans valeur par défaut.
    const READ: &str = "std::env::var(\"LARP_OWNED\")";
    let read = s.find(READ).ok_or(FixError::UnexpectedRead)?;
    let after = read + READ.len();
    let rest = &s[after..];
    let unwrap = rest.find(".unwrap_or_default()").ok_or(FixError::UnexpectedRead)?;
    let mut out = String::with_capacity(s.len() + 200);
    out.push_str(&s[..after]);
    out.push_str(&rest[..unwrap]);
    out.push_str(".unwrap_or_else(|_| DEFAULT_OWNED.to_owned())");
    out.push_str(&rest[unwrap + ".unwrap_or_default()".len()..]);
    // La constante juste avant le commentaire de owned_ids().
    let fn_at = out.find("fn owned_ids()").unwrap();
    let doc_at = doc_start(&out, fn_at);
    out.insert_str(
        doc_at,
        &format!("/// The add-ons owned when `LARP_OWNED` is not set.\nconst DEFAULT_OWNED: &str = \"{ids}\";\n\n"),
    );
    Ok((out, Outcome::Updated))
}

/// Fichier d'origine : la fonction répond « non possédé » à tout.
fn patch_fresh(s: &str, ids: &str) -> Result<String, FixError> {
    if !s.contains(VTABLE_ENTRY) {
        return Err(FixError::NoVtableSlot);
    }
    let fn_at = s.find(FN_SIG).ok_or(FixError::NoFunction)?;
    // Fin de la fonction : la première ligne `}` seule après la signature.
    let body_end = fn_at + s[fn_at..].find("\n}\n").ok_or(FixError::NoFunctionEnd)?;
    let func = &s[fn_at..body_end];

    let start_rel = func.find(OLD_BODY_START).ok_or(FixError::UnexpectedBody)?;
    let end_rel = func.find(OLD_BODY_END).ok_or(FixError::UnexpectedBody)?;
    if end_rel < start_rel || !func[start_rel..end_rel].contains(OLD_BODY_MARK) {
        return Err(FixError::UnexpectedBody);
    }
    let body_start = fn_at + start_rel;
    let body_stop = fn_at + end_rel + OLD_BODY_END.len();

    let doc_at = doc_start(s, fn_at);

    let mut out = String::with_capacity(s.len() + 2048);
    out.push_str(&s[..doc_at]);
    out.push_str(&owned_block(ids));
    out.push_str(&s[fn_at..body_start]);
    out.push_str(NEW_BODY);
    out.push_str(&s[body_stop..]);

    // Le commentaire du module, s'il est encore celui d'origine (sans effet sur le code).
    Ok(out.replacen(OLD_MODULE_DOC, NEW_MODULE_DOC, 1))
}

/// Début des lignes `///` qui précèdent immédiatement la position `at`
/// (le début d'une ligne).
fn doc_start(s: &str, at: usize) -> usize {
    let mut start = at;
    loop {
        let before = &s[..start];
        let Some(prev_end) = before.strip_suffix('\n') else { break };
        let line_start = prev_end.rfind('\n').map_or(0, |i| i + 1);
        if prev_end[line_start..].trim_start().starts_with("///") {
            start = line_start;
        } else {
            break;
        }
    }
    start
}

#[cfg(test)]
mod tests {
    use super::*;

    const UPSTREAM: &str = include_str!("../tests/fixtures/xstore_upstream.rs");
    const PATCHED_CRLF: &str = include_str!("../tests/fixtures/xstore_patched_crlf.rs");

    #[test]
    fn patches_upstream() {
        let (out, o) = apply(UPSTREAM, &[ULTIMATE, VICE_CITY]).unwrap();
        assert_eq!(o, Outcome::Applied);
        assert!(out.contains("const DEFAULT_OWNED: &str = \"9PN4LLBR8RCH,9PLVSSH8849X\";"));
        assert!(out.contains("license_for(owned, block)"));
        assert!(!out.contains("durable not owned"));
        assert!(!out.contains("license_for(false, block)"));
        assert_eq!(out.matches("fn owned_ids()").count(), 1);
        // Le commentaire d'origine est remplacé, pas doublé.
        assert_eq!(out.matches("/// The user owns no durables").count(), 0);
        // Même résultat que la version faite à la main (aux fins de ligne et au commentaire près).
        let manual = PATCHED_CRLF.replace("\r\n", "\n");
        let norm = |t: &str| t.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
        assert_eq!(norm(&out), norm(&manual));
    }

    #[test]
    fn idempotent_and_updates_ids() {
        let (once, _) = apply(UPSTREAM, &[ULTIMATE, VICE_CITY]).unwrap();
        let (twice, o) = apply(&once, &[ULTIMATE, VICE_CITY]).unwrap();
        assert_eq!(o, Outcome::Unchanged);
        assert_eq!(once, twice);
        let (only, o) = apply(&once, &[VICE_CITY]).unwrap();
        assert_eq!(o, Outcome::Updated);
        assert!(only.contains("const DEFAULT_OWNED: &str = \"9PLVSSH8849X\";"));
    }

    #[test]
    fn keeps_crlf() {
        let crlf = UPSTREAM.replace('\n', "\r\n");
        let (out, o) = apply(&crlf, &[ULTIMATE]).unwrap();
        assert_eq!(o, Outcome::Applied);
        assert!(!out.replace("\r\n", "").contains('\n'));
        let (_, o) = apply(PATCHED_CRLF, &[ULTIMATE, VICE_CITY]).unwrap();
        assert_eq!(o, Outcome::Unchanged);
    }

    #[test]
    fn upgrades_cnf_opt_in() {
        let (ours, _) = apply(UPSTREAM, &[ULTIMATE]).unwrap();
        // La version CNF : sans constante, avec unwrap_or_default.
        let cnf = ours
            .replace("/// The add-ons owned when `LARP_OWNED` is not set.\nconst DEFAULT_OWNED: &str = \"9PN4LLBR8RCH\";\n\n", "")
            .replace(".unwrap_or_else(|_| DEFAULT_OWNED.to_owned())", ".unwrap_or_default()")
            .replace("Not set: [`DEFAULT_OWNED`].", "Not set: none, as before.");
        assert!(!cnf.contains("DEFAULT_OWNED"));
        let (out, o) = apply(&cnf, &[ULTIMATE, VICE_CITY]).unwrap();
        assert_eq!(o, Outcome::Updated);
        assert!(out.contains("const DEFAULT_OWNED: &str = \"9PN4LLBR8RCH,9PLVSSH8849X\";"));
        assert!(out.contains(".unwrap_or_else(|_| DEFAULT_OWNED.to_owned())"));
    }

    #[test]
    fn refuses_unknown_code() {
        let changed = UPSTREAM.replace("license_for(false, block)", "license_for(is_owned(store_id), block)");
        assert_eq!(apply(&changed, &[ULTIMATE]).unwrap_err(), FixError::UnexpectedBody);
        assert_eq!(apply("fn main() {}", &[ULTIMATE]).unwrap_err(), FixError::NoVtableSlot);
    }
}
