//! Repère, dans les messages d'erreur, les causes courantes d'un échec et
//! propose la solution (traduite).

use crate::i18n::Tr;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hint {
    Msvc,
    Sdk,
    Toolchain,
    Locked,
    Stale,
    Disk,
    Network,
    Fix,
}

impl Hint {
    pub fn text(self, t: &Tr) -> &'static str {
        match self {
            Hint::Msvc => t.h_msvc,
            Hint::Sdk => t.h_sdk,
            Hint::Toolchain => t.h_toolchain,
            Hint::Locked => t.h_locked,
            Hint::Stale => t.h_stale,
            Hint::Disk => t.h_disk,
            Hint::Network => t.h_network,
            Hint::Fix => t.h_fix,
        }
    }
}

/// La piste que donne une ligne de journal (cargo, rustc, Windows), s'il y en a une.
pub fn hint_for(line: &str) -> Option<Hint> {
    let l = line.to_ascii_lowercase();
    let has = |s: &str| l.contains(s);
    if (has("link.exe") && (has("not found") || has("introuvable")))
        || has("linker `link.exe`")
        || has("msvc targets depend on the msvc linker")
        || has("cl.exe")
        || has("vcvarsall")
    {
        return Some(Hint::Msvc);
    }
    if has("dxc") && (has("did not start") || has("not found") || has("cannot find")) {
        return Some(Hint::Sdk);
    }
    if (has("toolchain") && (has("is not installed") || has("not installed"))) || has("override toolchain") {
        return Some(Hint::Toolchain);
    }
    if has("found at both") || has("e0761") {
        return Some(Hint::Stale);
    }
    if has("os error 112") || has("no space left") || has("not enough space") || has("espace insuffisant") {
        return Some(Hint::Disk);
    }
    if has("os error 32")
        || has("os error 5)")
        || has("access is denied")
        || has("accès refusé")
        || has("being used by another process")
    {
        return Some(Hint::Locked);
    }
    if has("dns")
        || has("timed out")
        || has("connection refused")
        || has("rate limit")
        || has("http status: 403")
        || has("http status: 429")
    {
        return Some(Hint::Network);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_errors() {
        assert_eq!(hint_for("error: linker `link.exe` not found"), Some(Hint::Msvc));
        assert_eq!(hint_for("dxc (dxc) did not start: program not found; name the compiler in DXC"), Some(Hint::Sdk));
        assert_eq!(
            hint_for("error: toolchain 'stable-x86_64-pc-windows-msvc' is not installed"),
            Some(Hint::Toolchain)
        );
        assert_eq!(hint_for("error[E0761]: file for module `pix` found at both \"a\" and \"b\""), Some(Hint::Stale));
        assert_eq!(
            hint_for(
                "Le processus ne peut pas accéder au fichier car ce fichier est utilisé par un autre processus. (os error 32)"
            ),
            Some(Hint::Locked)
        );
        assert_eq!(hint_for("io: timed out reading response"), Some(Hint::Network));
        assert_eq!(hint_for("   Compiling larp v0.1.0"), None);
    }
}
