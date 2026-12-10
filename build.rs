//! Sous Windows : l'icône et les informations du fichier (propriétés de l'exe).
//! Si l'outil de ressources du SDK Windows manque, la compilation continue
//! sans icône plutôt que d'échouer.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon.ico")
        .set("ProductName", "LARP Vice Patcher")
        .set("FileDescription", "LARP Vice Patcher")
        .set("OriginalFilename", "larp-vice-patcher.exe")
        .set("LegalCopyright", "GPL-3.0-or-later");
    if let Err(e) = res.compile() {
        println!("cargo:warning=icône non intégrée à l'exe : {e}");
    }
}
