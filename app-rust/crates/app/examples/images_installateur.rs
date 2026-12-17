//! Génère les images des installateurs (NSIS et MSI) aux couleurs de Search Clients :
//! `cargo run -p search-app --example images_installateur` (depuis app-rust/).
//!
//! Écrit dans `crates/app/assets/installateur/` des BMP 24 bits (format exigé par NSIS et WiX) :
//! - `nsis_cote.bmp` (164 × 314) : pages d'accueil et de fin de l'installateur .exe ;
//! - `nsis_entete.bmp` (150 × 57) : en-tête des autres pages ;
//! - `msi_banniere.bmp` (493 × 58) et `msi_fond.bmp` (493 × 312) : installateur .msi.
//!
//! Chaque image est produite en double résolution puis réduite : bords nets et lisses.
//! Le texte utilise Segoe UI, présente sur tout Windows 10/11 (`C:\Windows\Fonts`).

use std::path::{Path, PathBuf};

use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::Format;
use swash::FontRef;
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, Paint, PathBuilder, Pixmap, PixmapPaint, Point,
    RadialGradient, Rect, SpreadMode, Stroke, Transform,
};

type Res<T> = Result<T, Box<dyn std::error::Error>>;

/// Palette de l'application (`theme.rs`, direction « verre sombre »).
const FUMEE: u32 = 0x231a12;
const AMBRE: u32 = 0xffb23f;
const BRAISE: u32 = 0xff5a36;
const MUET: u32 = 0x7d6c5c;
const CREME_CLAIR: u32 = 0xfffaf3;
/// Ambre assombri : lisible sur fond clair.
const AMBRE_FONCE: u32 = 0xd9820f;
const BLANC: u32 = 0xffffff;

/// Suréchantillonnage : dessin à ×2 puis réduction.
const K: f32 = 2.0;

fn couleur(rgb: u32, alpha: f32) -> Color {
    let c = |d: u32| ((rgb >> d) & 0xff) as f32 / 255.0;
    Color::from_rgba(c(16), c(8), c(0), alpha).unwrap_or(Color::BLACK)
}

fn peinture(rgb: u32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(couleur(rgb, 1.0));
    p.anti_alias = true;
    p
}

struct Police {
    donnees: Vec<u8>,
}

impl Police {
    fn ouvrir(nom: &str) -> Res<Self> {
        let chemin = Path::new(r"C:\Windows\Fonts").join(nom);
        Ok(Self {
            donnees: std::fs::read(&chemin)
                .map_err(|e| format!("police {} : {e}", chemin.display()))?,
        })
    }

    fn police(&self) -> Res<FontRef<'_>> {
        FontRef::from_index(&self.donnees, 0).ok_or_else(|| "police illisible".into())
    }

    /// Largeur du texte à la taille `px` (pixels, sans le facteur K).
    fn largeur(&self, texte: &str, px: f32) -> Res<f32> {
        let f = self.police()?;
        let m = f.glyph_metrics(&[]).scale(px);
        Ok(texte
            .chars()
            .map(|c| m.advance_width(f.charmap().map(c)))
            .sum())
    }

    /// Écrit `texte` à partir de (x, ligne de base), coordonnées sans le facteur K.
    fn ecrire(
        &self,
        img: &mut Pixmap,
        texte: &str,
        x: f32,
        base: f32,
        px: f32,
        rgb: u32,
    ) -> Res<()> {
        let f = self.police()?;
        let mut ctx = ScaleContext::new();
        let mut s = ctx.builder(f).size(px * K).hint(false).build();
        let m = f.glyph_metrics(&[]).scale(px * K);
        let mut stylo = x * K;
        let (r, v, b) = ((rgb >> 16) & 0xff, (rgb >> 8) & 0xff, rgb & 0xff);
        for c in texte.chars() {
            let id = f.charmap().map(c);
            if let Some(g) = Render::new(&[Source::Outline])
                .format(Format::Alpha)
                .render(&mut s, id)
            {
                let (gw, gh) = (g.placement.width as i32, g.placement.height as i32);
                let ox = stylo.round() as i32 + g.placement.left;
                let oy = (base * K).round() as i32 - g.placement.top;
                for yy in 0..gh {
                    for xx in 0..gw {
                        let a = u32::from(g.data[(yy * gw + xx) as usize]);
                        let (px_, py_) = (ox + xx, oy + yy);
                        if a == 0
                            || px_ < 0
                            || py_ < 0
                            || px_ >= img.width() as i32
                            || py_ >= img.height() as i32
                        {
                            continue;
                        }
                        let i = ((py_ as u32 * img.width() + px_ as u32) * 4) as usize;
                        let d = img.data_mut();
                        let mel = |fond: u8, enc: u32| {
                            ((u32::from(fond) * (255 - a) + enc * a) / 255) as u8
                        };
                        d[i] = mel(d[i], r);
                        d[i + 1] = mel(d[i + 1], v);
                        d[i + 2] = mel(d[i + 2], b);
                    }
                }
            }
            stylo += m.advance_width(id);
        }
        Ok(())
    }
}

/// Fond sombre de l'application avec ses lueurs braise et ambre.
/// Fond clair de la marque : crème, halo ambre en bas à gauche, voile braise en haut à droite.
fn fond_clair(img: &mut Pixmap, zone: Rect) {
    if let Some(r) = Rect::from_xywh(
        zone.x() * K,
        zone.y() * K,
        zone.width() * K,
        zone.height() * K,
    ) {
        img.fill_rect(r, &peinture(CREME_CLAIR), Transform::identity(), None);
        for (cx, cy, rayon, rgb, a) in
            [(0.1, 1.0, 0.95, AMBRE, 0.34), (1.0, 0.0, 0.7, BRAISE, 0.10)]
        {
            let centre = Point::from_xy(
                (zone.x() + zone.width() * cx) * K,
                (zone.y() + zone.height() * cy) * K,
            );
            let rayon = zone.width().max(zone.height()) * rayon * K;
            if let Some(shader) = RadialGradient::new(
                centre,
                0.0,
                centre,
                rayon,
                vec![
                    GradientStop::new(0.0, couleur(rgb, a)),
                    GradientStop::new(1.0, couleur(rgb, 0.0)),
                ],
                SpreadMode::Pad,
                Transform::identity(),
            ) {
                let p = Paint {
                    shader,
                    anti_alias: true,
                    ..Paint::default()
                };
                img.fill_rect(r, &p, Transform::identity(), None);
            }
        }
    }
}

/// Logo de Search (loupe : anneau + manche ambre), centre (x, y) et diamètre `d`.
fn logo(img: &mut Pixmap, x: f32, y: f32, d: f32, anneau: u32) {
    let (x, y, d) = (x * K, y * K, d * K);
    let r = d * 0.30;
    let (cx, cy) = (x - d * 0.11, y - d * 0.11);
    let mut pb = PathBuilder::new();
    pb.push_circle(cx, cy, r);
    if let Some(chemin) = pb.finish() {
        let trait_ = Stroke {
            width: d * 0.10,
            ..Stroke::default()
        };
        img.stroke_path(
            &chemin,
            &peinture(anneau),
            &trait_,
            Transform::identity(),
            None,
        );
    }
    let mut pb = PathBuilder::new();
    let o = r * std::f32::consts::FRAC_1_SQRT_2;
    pb.move_to(cx + o + d * 0.05, cy + o + d * 0.05);
    pb.line_to(x + d * 0.36, y + d * 0.36);
    if let Some(chemin) = pb.finish() {
        let trait_ = Stroke {
            width: d * 0.105,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        img.stroke_path(
            &chemin,
            &peinture(AMBRE),
            &trait_,
            Transform::identity(),
            None,
        );
    }
}

/// Pastille blanche cerclée d'ambre derrière le logo.
fn pastille(img: &mut Pixmap, x: f32, y: f32, d: f32) {
    let mut pb = PathBuilder::new();
    pb.push_circle(x * K, y * K, d * K / 2.0);
    if let Some(c) = pb.finish() {
        let mut p = peinture(BLANC);
        p.set_color(couleur(BLANC, 0.92));
        img.fill_path(&c, &p, FillRule::Winding, Transform::identity(), None);
        let t = Stroke {
            width: K,
            ..Stroke::default()
        };
        let mut b = Paint::default();
        b.set_color(couleur(AMBRE, 0.55));
        b.anti_alias = true;
        img.stroke_path(&c, &b, &t, Transform::identity(), None);
    }
}

/// Réduit de K et écrit en BMP 24 bits (lignes de bas en haut, alignées sur 4 octets).
fn enregistrer(img: &Pixmap, chemin: &Path) -> Res<()> {
    let (w, h) = (img.width() / K as u32, img.height() / K as u32);
    let mut petite = Pixmap::new(w, h).ok_or("taille invalide")?;
    let p = PixmapPaint {
        quality: tiny_skia::FilterQuality::Bicubic,
        ..PixmapPaint::default()
    };
    petite.draw_pixmap(
        0,
        0,
        img.as_ref(),
        &p,
        Transform::from_scale(1.0 / K, 1.0 / K),
        None,
    );
    let ligne = (w * 3).div_ceil(4) * 4;
    let taille = 54 + ligne * h;
    let mut o = Vec::with_capacity(taille as usize);
    o.extend_from_slice(b"BM");
    o.extend_from_slice(&taille.to_le_bytes());
    o.extend_from_slice(&0u32.to_le_bytes());
    o.extend_from_slice(&54u32.to_le_bytes());
    o.extend_from_slice(&40u32.to_le_bytes());
    o.extend_from_slice(&(w as i32).to_le_bytes());
    o.extend_from_slice(&(h as i32).to_le_bytes());
    o.extend_from_slice(&1u16.to_le_bytes());
    o.extend_from_slice(&24u16.to_le_bytes());
    o.extend_from_slice(&0u32.to_le_bytes());
    o.extend_from_slice(&(ligne * h).to_le_bytes());
    o.extend_from_slice(&2835i32.to_le_bytes());
    o.extend_from_slice(&2835i32.to_le_bytes());
    o.extend_from_slice(&0u32.to_le_bytes());
    o.extend_from_slice(&0u32.to_le_bytes());
    let d = petite.data();
    for y in (0..h).rev() {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            o.extend_from_slice(&[d[i + 2], d[i + 1], d[i]]); // BGR
        }
        o.resize(o.len() + (ligne - w * 3) as usize, 0);
    }
    std::fs::write(chemin, o).map_err(|e| format!("{} : {e}", chemin.display()))?;
    println!("✓ {} ({w} × {h})", chemin.display());
    Ok(())
}

fn toile(w: u32, h: u32, fond: u32) -> Res<Pixmap> {
    let mut p = Pixmap::new(w * K as u32, h * K as u32).ok_or("taille invalide")?;
    p.fill(couleur(fond, 1.0));
    Ok(p)
}

/// Panneau de marque : fond clair, logo, « Search Clients », accroche.
fn panneau(img: &mut Pixmap, gras: &Police, normal: &Police, w: f32, h: f32) -> Res<()> {
    fond_clair(img, Rect::from_xywh(0.0, 0.0, w, h).ok_or("zone")?);
    let cx = w / 2.0;
    pastille(img, cx, 96.0, 78.0);
    logo(img, cx, 96.0, 56.0, FUMEE);
    let titre = 24.0;
    for (texte, base, police, taille, rgb) in [
        ("Search", 176.0, gras, titre, FUMEE),
        ("Clients", 202.0, gras, titre, AMBRE_FONCE),
        ("Veille des annonces", 236.0, normal, 11.0, MUET),
        ("pour vidéastes", 251.0, normal, 11.0, MUET),
    ] {
        let l = police.largeur(texte, taille)?;
        police.ecrire(img, texte, cx - l / 2.0, base, taille, rgb)?;
    }
    // Filet ambre sous l'accroche.
    if let Some(r) = Rect::from_xywh((cx - 14.0) * K, 266.0 * K, 28.0 * K, 2.0 * K) {
        img.fill_rect(r, &peinture(BRAISE), Transform::identity(), None);
    }
    Ok(())
}

fn main() -> Res<()> {
    let dossier = std::env::args().nth(1).map_or_else(
        || {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("assets")
                .join("installateur")
        },
        PathBuf::from,
    );
    std::fs::create_dir_all(&dossier)?;
    let gras = Police::ouvrir("segoeuib.ttf")?;
    let normal = Police::ouvrir("segoeui.ttf")?;

    // NSIS : pages d'accueil et de fin.
    let mut img = toile(164, 314, CREME_CLAIR)?;
    panneau(&mut img, &gras, &normal, 164.0, 314.0)?;
    enregistrer(&img, &dossier.join("nsis_cote.bmp"))?;

    // NSIS : en-tête (zone claire du système, en haut à droite).
    let mut img = toile(150, 57, BLANC)?;
    logo(&mut img, 26.0, 28.5, 34.0, FUMEE);
    gras.ecrire(&mut img, "Search", 50.0, 27.0, 15.0, FUMEE)?;
    gras.ecrire(&mut img, "Clients", 50.0, 44.0, 15.0, AMBRE_FONCE)?;
    enregistrer(&img, &dossier.join("nsis_entete.bmp"))?;

    // MSI : bannière (titre écrit par WiX à gauche, sur fond clair) ; marque à droite.
    let mut img = toile(493, 58, BLANC)?;
    fond_clair(
        &mut img,
        Rect::from_xywh(383.0, 0.0, 110.0, 58.0).ok_or("zone")?,
    );
    logo(&mut img, 412.0, 29.0, 30.0, FUMEE);
    gras.ecrire(&mut img, "Search", 432.0, 27.0, 13.0, FUMEE)?;
    gras.ecrire(&mut img, "Clients", 432.0, 42.0, 13.0, AMBRE_FONCE)?;
    enregistrer(&img, &dossier.join("msi_banniere.bmp"))?;

    // MSI : accueil et fin (texte de WiX à droite, sur fond clair) ; panneau de marque à gauche.
    let mut img = toile(493, 312, BLANC)?;
    panneau(&mut img, &gras, &normal, 164.0, 312.0)?;
    enregistrer(&img, &dossier.join("msi_fond.bmp"))?;
    Ok(())
}
