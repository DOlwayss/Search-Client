//! Icône et informations de version de `Search.exe` (ressources Windows).

fn main() {
    println!("cargo:rerun-if-changed=search.rc");
    println!("cargo:rerun-if-changed=assets/search.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        if let Err(e) =
            embed_resource::compile("search.rc", embed_resource::NONE).manifest_optional()
        {
            panic!("ressources Windows : {e}");
        }
    }
}
