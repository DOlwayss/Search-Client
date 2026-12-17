//! Dessin de la Carte (ADR-012) : fond épuré (terrains, eau, bâtiments, routes) tiré des tuiles
//! vectorielles OpenStreetMap, cercle de la zone, position et marqueurs des commerces.
//!
//! Fluidité : chaque tuile du fond est peinte **une seule fois** en image ([`rasteriser`], hors
//! de l'interface) ; à chaque image il ne reste qu'à poser ces images, des marqueurs (icônes
//! gardées en mémoire par GPUI) et quelques ronds. Le commerce sous la souris est retrouvé par
//! calcul ([`marqueur_sous`]), ce qui reste fluide même avec des milliers de commerces.

use std::sync::Arc;

use gpui_kit::*;
use search_core::carte::{Categorie, TUILE};
use search_core::fond_carte::{self, Genre, TuileVecteur, ZOOM_MAX_DONNEES};

use crate::theme::{self, a, c};

/// Fond de la carte (là où rien n'est dessiné).
pub const SOL: u32 = 0x17110c;

/// Forme des marqueurs (épingle pleine, 24 × 32).
const EPINGLE: &str = "icons/carte/epingle.svg";

/// Une image de tuile à poser : `cadre` = où l'image s'étale, `decoupe` = la part à montrer
/// (une tuile d'un zoom voisin sert de remplaçante le temps que la bonne soit prête).
pub struct ImageAPeindre {
    pub image: Arc<RenderImage>,
    pub cadre: Bounds<Pixels>,
    pub decoupe: Bounds<Pixels>,
}

/// Un marqueur : pointe en bas, à la position du commerce.
#[derive(Clone, Copy)]
pub struct Marqueur {
    pub pointe: Point<Pixels>,
    pub categorie: Categorie,
    pub actif: bool,
    pub survole: bool,
    pub favori: bool,
    /// Nombre de commerces regroupés ici (1 = un seul : marqueur ; plus : bulle avec le nombre).
    pub n: u32,
}

/// Taille d'une case de regroupement, en pixels.
const CASE: f64 = 46.0;
/// À partir de ce zoom, chaque commerce a son marqueur.
pub const ZOOM_SANS_GROUPES: u8 = 18;

/// Pictogramme de chaque catégorie, posé dans la tête du marqueur.
pub fn icone(k: Categorie) -> &'static str {
    match k {
        Categorie::Bar => "icons/carte/coffee.svg",
        Categorie::Restaurant => "icons/carte/utensils.svg",
        Categorie::Hebergement => "icons/carte/bed.svg",
        Categorie::Garage => "icons/carte/car.svg",
        Categorie::Beaute => "icons/carte/scissors.svg",
        Categorie::Sport => "icons/carte/dumbbell.svg",
        Categorie::Sante => "icons/carte/heart-pulse.svg",
        Categorie::Boutique => "icons/carte/shopping-bag.svg",
        Categorie::Artisan => "icons/carte/hammer.svg",
        Categorie::Entreprise => "icons/carte/briefcase.svg",
        Categorie::Loisirs => "icons/carte/ticket.svg",
        Categorie::Autre => "icons/carte/store.svg",
    }
}

/// Rayon d'une bulle de regroupement.
pub fn rayon_groupe(n: u32) -> f32 {
    (11.0 + (n as f32).log10() * 5.5).min(23.0)
}

/// Regroupe les commerces proches à l'écran : `points` = (x, y) en pixels « monde », `seul` =
/// à garder à part (choisi, favori). Renvoie pour chaque groupe ses indices dans `points`.
pub fn regrouper(points: &[(f64, f64, bool)], zoom: u8) -> Vec<Vec<usize>> {
    if zoom >= ZOOM_SANS_GROUPES {
        return (0..points.len()).map(|i| vec![i]).collect();
    }
    let mut cases: std::collections::HashMap<(i64, i64), Vec<usize>> = Default::default();
    let mut groupes = Vec::new();
    for (i, &(x, y, seul)) in points.iter().enumerate() {
        if seul {
            groupes.push(vec![i]);
        } else {
            let k = ((x / CASE).floor() as i64, (y / CASE).floor() as i64);
            cases.entry(k).or_default().push(i);
        }
    }
    let mut v: Vec<((i64, i64), Vec<usize>)> = cases.into_iter().collect();
    v.sort_by_key(|(k, _)| (k.1, k.0));
    groupes.splice(0..0, v.into_iter().map(|(_, g)| g));
    groupes
}

/// Tout ce qu'il faut peindre, préparé avant le dessin.
pub struct Scene {
    pub zoom: u8,
    pub images: Vec<ImageAPeindre>,
    /// Centre de la zone et rayon en pixels.
    pub zone: Option<(Point<Pixels>, f32)>,
    pub moi: Option<Point<Pixels>>,
    pub marqueurs: Vec<Marqueur>,
}

/// Largeur d'un marqueur selon le zoom (plus petit de loin) ; la hauteur suit l'épingle (24 × 32).
pub fn largeur_marqueur(zoom: u8) -> f32 {
    match zoom {
        0..=12 => 20.0,
        13 => 22.0,
        14 => 25.0,
        _ => 28.0,
    }
}

/// Largeur d'un marqueur dans son état (choisi ou survolé : plus grand).
fn largeur(m: &Marqueur, zoom: u8) -> f32 {
    largeur_marqueur(zoom)
        + if m.actif {
            6.0
        } else if m.survole {
            3.0
        } else {
            0.0
        }
}

/// Cadre de l'épingle de largeur `l` dont la pointe est en `p`.
fn cadre_epingle(p: Point<Pixels>, l: f32) -> Bounds<Pixels> {
    let h = l * 32.0 / 24.0;
    Bounds::new(point(p.x - px(l / 2.0), p.y - px(h)), size(px(l), px(h)))
}

/// Indice du marqueur sous la souris (le plus haut dessiné s'ils se chevauchent).
pub fn marqueur_sous(souris: Point<Pixels>, marqueurs: &[Marqueur], zoom: u8) -> Option<usize> {
    marqueurs
        .iter()
        .enumerate()
        .rev()
        .find(|(_, m)| {
            if m.n > 1 {
                let r = rayon_groupe(m.n) + 2.0;
                let (dx, dy) = (
                    f32::from(souris.x - m.pointe.x),
                    f32::from(souris.y - m.pointe.y),
                );
                return dx * dx + dy * dy <= r * r;
            }
            cadre_epingle(m.pointe, largeur(m, zoom) + 2.0).contains(&souris)
        })
        .map(|(i, _)| i)
}

fn couleur_forme(g: Genre) -> u32 {
    match g {
        Genre::Terrain => 0x1d2618,
        Genre::Eau | Genre::Riviere => 0x14222b,
        Genre::Batiment => 0x261d16,
        Genre::Route(0) => 0x5b4634,
        Genre::Route(1) => 0x4c3b2c,
        Genre::Route(2) => 0x3f3126,
        Genre::Route(3) => 0x33291f,
        Genre::Route(_) => 0x2b231b,
    }
}

fn epaisseur(g: Genre, zoom: u8) -> f32 {
    let base = match g {
        Genre::Route(0) => 3.2,
        Genre::Route(1) => 2.6,
        Genre::Route(2) => 1.9,
        Genre::Route(3) => 1.3,
        Genre::Route(_) => 0.9,
        Genre::Riviere => 2.0,
        _ => 1.0,
    };
    base * (1.0 + f32::from(zoom.saturating_sub(13)) * 0.45)
}

fn couleur_ts(rgb: u32) -> tiny_skia::Color {
    let [_, r, g, b] = rgb.to_be_bytes();
    tiny_skia::Color::from_rgba8(r, g, b, 255)
}

/// Côté en pixels physiques d'une image de tuile pour cette échelle d'affichage.
pub fn cote_image(echelle: f32) -> u32 {
    ((TUILE as f32) * echelle).round().clamp(64.0, 1024.0) as u32
}

/// Peint en image la tuile affichée `(z, x, y)` (256 pixels logiques de côté) à partir des
/// données de la tuile qui la contient (`donnees`, au zoom `min(z, ZOOM_MAX_DONNEES)`).
/// Calcul pur, à lancer hors de l'interface.
pub fn rasteriser(
    donnees: &TuileVecteur,
    z: u8,
    x: u32,
    y: u32,
    echelle: f32,
) -> Option<RenderImage> {
    let k = z.saturating_sub(ZOOM_MAX_DONNEES);
    let n = 1u32.checked_shl(u32::from(k))?;
    let cote = cote_image(echelle);
    let cf = cote as f32;
    // Coordonnées des données (0..1 sur la tuile de données) → pixels de cette image.
    let f = n as f32 * cf;
    let (ox, oy) = ((x % n) as f32 * cf, (y % n) as f32 * cf);
    let marge = cf * 0.1 + 8.0;

    let mut pix = tiny_skia::Pixmap::new(cote, cote)?;
    pix.fill(couleur_ts(SOL));
    for forme in &donnees.formes {
        if !fond_carte::visible(forme.genre, z) {
            continue;
        }
        let mut pb = tiny_skia::PathBuilder::new();
        for trait_ in &forme.traits {
            // Trait entièrement hors de l'image : ignoré (fréquent quand une tuile est agrandie).
            let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            for q in trait_ {
                let (px_, py_) = (q[0] * f - ox, q[1] * f - oy);
                x0 = x0.min(px_);
                y0 = y0.min(py_);
                x1 = x1.max(px_);
                y1 = y1.max(py_);
            }
            if trait_.len() < 2 || x1 < -marge || y1 < -marge || x0 > cf + marge || y0 > cf + marge
            {
                continue;
            }
            for (i, q) in trait_.iter().enumerate() {
                let (px_, py_) = (q[0] * f - ox, q[1] * f - oy);
                if i == 0 {
                    pb.move_to(px_, py_);
                } else {
                    pb.line_to(px_, py_);
                }
            }
            if forme.remplie {
                pb.close();
            }
        }
        let Some(chemin) = pb.finish() else {
            continue;
        };
        let mut peinture = tiny_skia::Paint::default();
        peinture.set_color(couleur_ts(couleur_forme(forme.genre)));
        peinture.anti_alias = true;
        if forme.remplie {
            // Pair-impair : les trous (cours intérieures, îles) restent vides.
            pix.fill_path(
                &chemin,
                &peinture,
                tiny_skia::FillRule::EvenOdd,
                tiny_skia::Transform::identity(),
                None,
            );
        } else {
            let trait_style = tiny_skia::Stroke {
                width: epaisseur(forme.genre, z) * echelle,
                line_cap: tiny_skia::LineCap::Round,
                line_join: tiny_skia::LineJoin::Round,
                ..Default::default()
            };
            pix.stroke_path(
                &chemin,
                &peinture,
                &trait_style,
                tiny_skia::Transform::identity(),
                None,
            );
        }
    }
    // tiny-skia donne du RGBA ; GPUI attend du BGRA (image opaque : pas de prémultiplication).
    let mut octets = pix.take();
    for p in octets.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    let image = image::RgbaImage::from_raw(cote, cote, octets)?;
    Some(RenderImage::new(vec![image::Frame::new(image)]))
}

/// Rond plein (et bordé) de centre `centre` et de rayon `r`.
fn rond(window: &mut Window, centre: Point<Pixels>, r: f32, fond: Hsla, bord: Option<(f32, Hsla)>) {
    let b = Bounds::new(
        point(centre.x - px(r), centre.y - px(r)),
        size(px(r * 2.0), px(r * 2.0)),
    );
    let (largeur, couleur) = bord.unwrap_or((0.0, fond));
    window.paint_quad(quad(
        b,
        px(r),
        fond,
        px(largeur),
        couleur,
        BorderStyle::Solid,
    ));
}

fn svg_(window: &mut Window, cx: &App, chemin: &'static str, b: Bounds<Pixels>, couleur: Hsla) {
    if let Err(e) = window.paint_svg(
        b,
        chemin.into(),
        None,
        TransformationMatrix::unit(),
        couleur,
        cx,
    ) {
        tracing::debug!("icône de la carte non peinte ({chemin}) : {e}");
    }
}

fn peindre_marqueur(window: &mut Window, cx: &App, m: &Marqueur, zoom: u8) {
    if m.n > 1 {
        let r = rayon_groupe(m.n) + if m.survole { 2.0 } else { 0.0 };
        rond(window, m.pointe, r + 4.0, a(theme::ACCENT, 0.18), None);
        rond(
            window,
            m.pointe,
            r,
            c(0x2a2018),
            Some((1.6, a(theme::ACCENT, 0.9))),
        );
        return;
    }
    let l = largeur(m, zoom);
    // Contour (blanc pour le commerce choisi ou favori), épingle de la couleur de la catégorie,
    // pictogramme sombre dans la tête.
    let contour = if m.actif || m.favori {
        c(theme::BLANC)
    } else {
        a(theme::NOIR, 0.75)
    };
    svg_(
        window,
        cx,
        EPINGLE,
        cadre_epingle(point(m.pointe.x, m.pointe.y + px(1.5)), l + 3.0),
        contour,
    );
    let cadre = cadre_epingle(m.pointe, l);
    svg_(window, cx, EPINGLE, cadre, c(m.categorie.couleur()));
    let t = l * 0.54;
    let centre = point(cadre.origin.x + px(l / 2.0), cadre.origin.y + px(l / 2.0));
    svg_(
        window,
        cx,
        icone(m.categorie),
        Bounds::new(
            point(centre.x - px(t / 2.0), centre.y - px(t / 2.0)),
            size(px(t), px(t)),
        ),
        c(0x1a130d),
    );
}

/// Peint toute la carte dans `bornes`.
pub fn peindre(bornes: Bounds<Pixels>, scene: &Scene, window: &mut Window, cx: &App) {
    window.paint_quad(fill(bornes, c(SOL)));
    window.with_content_mask(Some(ContentMask { bounds: bornes }), |window| {
        for t in &scene.images {
            if let Err(e) = window.paint_image(
                t.decoupe,
                t.cadre,
                Corners::default(),
                t.image.clone(),
                0,
                false,
            ) {
                tracing::debug!("tuile non peinte : {e}");
            }
        }
        if let Some((centre, r)) = scene.zone {
            rond(
                window,
                centre,
                r,
                a(theme::ACCENT, 0.05),
                Some((2.0, a(theme::ACCENT, 0.8))),
            );
        }
        // Les marqueurs choisis ou survolés sont peints en dernier (au-dessus).
        let ordre = scene
            .marqueurs
            .iter()
            .filter(|m| !m.actif && !m.survole)
            .chain(scene.marqueurs.iter().filter(|m| m.actif || m.survole));
        for m in ordre {
            peindre_marqueur(window, cx, m, scene.zoom);
        }
        if let Some(moi) = scene.moi {
            rond(window, moi, 10.0, c(theme::BLANC), None);
            rond(window, moi, 7.0, c(theme::BLEU), None);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{largeur_marqueur, marqueur_sous, Marqueur};
    use gpui_kit::{point, px};
    use search_core::carte::Categorie;
    use search_core::fond_carte::{Forme, Genre, TuileVecteur};

    fn m(x: f32, y: f32) -> Marqueur {
        Marqueur {
            pointe: point(px(x), px(y)),
            categorie: Categorie::Restaurant,
            actif: false,
            survole: false,
            favori: false,
            n: 1,
        }
    }

    #[test]
    fn regroupe_les_commerces_proches() {
        let pts = [
            (10.0, 10.0, false),
            (20.0, 15.0, false),
            (300.0, 300.0, false),
            (12.0, 12.0, true),
        ];
        let g = super::regrouper(&pts, 14);
        assert_eq!(g.len(), 3, "deux proches ensemble, un loin, un à part");
        assert!(g.contains(&vec![0, 1]));
        assert!(g.contains(&vec![3]));
        assert_eq!(
            super::regrouper(&pts, 18).len(),
            4,
            "zoom fort : un marqueur chacun"
        );
    }

    #[test]
    fn retrouve_le_marqueur_clique() {
        let liste = [m(100., 100.), m(104., 100.), m(300., 300.)];
        let h = largeur_marqueur(15) * 32.0 / 24.0;
        // Clic sur la tête des deux premiers (chevauchés) : le plus haut dessiné gagne.
        assert_eq!(
            marqueur_sous(point(px(102.), px(100. - h * 0.7)), &liste, 15),
            Some(1)
        );
        assert_eq!(
            marqueur_sous(point(px(300.), px(300. - h * 0.7)), &liste, 15),
            Some(2)
        );
        // Sous la pointe ou loin : rien.
        assert_eq!(marqueur_sous(point(px(300.), px(310.)), &liste, 15), None);
        assert_eq!(marqueur_sous(point(px(200.), px(200.)), &liste, 15), None);
    }

    #[test]
    fn chaque_categorie_a_son_pictogramme() {
        let mut vus = std::collections::HashSet::new();
        for k in Categorie::TOUTES {
            assert!(vus.insert(super::icone(k)), "{k:?} partage son icône");
        }
    }

    #[test]
    fn une_tuile_devient_une_image_opaque() -> Result<(), &'static str> {
        // Un carré d'eau au centre de la tuile de données, puis la même tuile agrandie (zoom 15).
        let t = TuileVecteur {
            formes: vec![Forme {
                genre: Genre::Eau,
                remplie: true,
                traits: vec![vec![[0.25, 0.25], [0.75, 0.25], [0.75, 0.75], [0.25, 0.75]]],
            }],
        };
        let img = super::rasteriser(&t, 14, 0, 0, 1.0).ok_or("image")?;
        let o = img.as_bytes(0).ok_or("octets")?;
        let pixel = |x: usize, y: usize| {
            let i = (y * 256 + x) * 4;
            [o[i], o[i + 1], o[i + 2], o[i + 3]]
        };
        // BGRA : le sol (0x17110c) dans le coin, l'eau (0x14222b) au centre.
        assert_eq!(pixel(2, 2), [0x0c, 0x11, 0x17, 255]);
        assert_eq!(pixel(128, 128), [0x2b, 0x22, 0x14, 255]);
        // Zoom 15, sous-tuile en bas à droite (x = 1, y = 1) : son coin haut-gauche est le centre de l'eau.
        let img = super::rasteriser(&t, 15, 1, 1, 1.0).ok_or("image agrandie")?;
        let o = img.as_bytes(0).ok_or("octets")?;
        assert_eq!(&o[(10 * 256 + 10) * 4..][..3], &[0x2b, 0x22, 0x14]);
        assert_eq!(&o[(250 * 256 + 250) * 4..][..3], &[0x0c, 0x11, 0x17]);
        // Échelle 1,5 : image de 384 px.
        let img = super::rasteriser(&t, 14, 0, 0, 1.5).ok_or("image")?;
        assert_eq!(img.as_bytes(0).map(<[u8]>::len), Some(384 * 384 * 4));
        Ok(())
    }
}
