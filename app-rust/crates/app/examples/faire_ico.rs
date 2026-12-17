//! Outil de build ponctuel : assemble `assets/search.ico` à partir des PNG de l'extension
//! (entrées PNG dans un conteneur ICO, format reconnu par Windows depuis Vista).
//!
//! `cargo run -p search-app --example faire_ico`

use std::path::Path;

fn main() -> std::io::Result<()> {
    let dossier = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    let images: Vec<(u32, Vec<u8>)> = [16u32, 48, 128]
        .iter()
        .map(|t| Ok((*t, std::fs::read(dossier.join(format!("on{t}.png")))?)))
        .collect::<std::io::Result<_>>()?;
    let mut ico = Vec::new();
    ico.extend_from_slice(&[0, 0, 1, 0]);
    ico.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut decalage = 6 + 16 * images.len() as u32;
    for (taille, png) in &images {
        let cote = if *taille >= 256 { 0 } else { *taille as u8 };
        ico.extend_from_slice(&[cote, cote, 0, 0]);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&decalage.to_le_bytes());
        decalage += png.len() as u32;
    }
    for (_, png) in &images {
        ico.extend_from_slice(png);
    }
    std::fs::write(dossier.join("search.ico"), ico)
}
