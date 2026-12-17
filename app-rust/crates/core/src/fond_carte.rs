//! Fond de carte dessiné par Search (ADR-012) : lecture des tuiles vectorielles OpenStreetMap
//! (format « Mapbox Vector Tile », schéma OpenMapTiles servi par OpenFreeMap) et tri des formes
//! utiles : routes, bâtiments, terrains (parcs, bois, prés…) et eau. Tout le reste (noms,
//! icônes, arrêts, limites…) est ignoré : la carte reste épurée.

/// Zoom maximal des tuiles vectorielles (au-delà, la tuile 14 est agrandie).
pub const ZOOM_MAX_DONNEES: u8 = 14;

/// Ce qu'une forme représente, dans l'ordre où elles sont dessinées.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Genre {
    /// Parcs, bois, prés, terrains de sport.
    Terrain,
    Eau,
    /// Rivières et canaux (lignes).
    Riviere,
    Batiment,
    /// Routes, de la plus importante (0 : autoroute, voie rapide) à la plus petite (4 : desserte).
    Route(u8),
}

/// Une forme : lignes ou polygones, en coordonnées de la tuile ramenées entre 0 et 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Forme {
    pub genre: Genre,
    /// Polygone (rempli) ou ligne (tracée).
    pub remplie: bool,
    pub traits: Vec<Vec<[f32; 2]>>,
}

/// Formes utiles d'une tuile, triées dans l'ordre de dessin.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TuileVecteur {
    pub formes: Vec<Forme>,
}

// ---------- Lecture du protobuf (sans dépendance) ----------

struct Lecteur<'a> {
    o: &'a [u8],
    i: usize,
}

impl<'a> Lecteur<'a> {
    fn new(o: &'a [u8]) -> Self {
        Self { o, i: 0 }
    }

    fn fini(&self) -> bool {
        self.i >= self.o.len()
    }

    fn varint(&mut self) -> Option<u64> {
        let mut v = 0u64;
        for decalage in (0..64).step_by(7) {
            let b = *self.o.get(self.i)?;
            self.i += 1;
            v |= u64::from(b & 0x7f) << decalage;
            if b & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }

    fn octets(&mut self) -> Option<&'a [u8]> {
        let n = usize::try_from(self.varint()?).ok()?;
        let fin = self.i.checked_add(n)?;
        let s = self.o.get(self.i..fin)?;
        self.i = fin;
        Some(s)
    }

    /// (numéro de champ, type) du prochain champ.
    fn entete(&mut self) -> Option<(u64, u8)> {
        let c = self.varint()?;
        Some((c >> 3, (c & 7) as u8))
    }

    fn sauter(&mut self, genre: u8) -> Option<()> {
        match genre {
            0 => {
                self.varint()?;
            }
            1 => self.i = self.i.checked_add(8)?,
            2 => {
                self.octets()?;
            }
            5 => self.i = self.i.checked_add(4)?,
            _ => return None,
        }
        (self.i <= self.o.len()).then_some(())
    }
}

fn varints(o: &[u8]) -> Option<Vec<u32>> {
    let mut l = Lecteur::new(o);
    let mut v = Vec::new();
    while !l.fini() {
        v.push(u32::try_from(l.varint()?).ok()?);
    }
    Some(v)
}

fn zigzag(n: u32) -> i32 {
    ((n >> 1) as i32) ^ -((n & 1) as i32)
}

/// Valeur texte d'un message `Value` (champ 1), sinon vide.
fn valeur_texte(o: &[u8]) -> Option<String> {
    let mut l = Lecteur::new(o);
    while !l.fini() {
        let (champ, genre) = l.entete()?;
        if champ == 1 && genre == 2 {
            return Some(String::from_utf8_lossy(l.octets()?).into_owned());
        }
        l.sauter(genre)?;
    }
    Some(String::new())
}

/// Traits (lignes ou anneaux) d'une géométrie, entre 0 et 1.
fn geometrie(cmds: &[u32], etendue: f32) -> Vec<Vec<[f32; 2]>> {
    let (mut x, mut y) = (0i32, 0i32);
    let mut traits: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut i = 0;
    while i < cmds.len() {
        let (id, n) = (cmds[i] & 7, (cmds[i] >> 3) as usize);
        i += 1;
        match id {
            1 | 2 => {
                for k in 0..n {
                    let (Some(&dx), Some(&dy)) = (cmds.get(i), cmds.get(i + 1)) else {
                        return traits;
                    };
                    i += 2;
                    x = x.wrapping_add(zigzag(dx));
                    y = y.wrapping_add(zigzag(dy));
                    let p = [x as f32 / etendue, y as f32 / etendue];
                    if id == 1 && k == 0 {
                        traits.push(vec![p]);
                    } else if let Some(t) = traits.last_mut() {
                        t.push(p);
                    }
                }
            }
            7 => {
                if let Some(t) = traits.last_mut() {
                    if let Some(&p) = t.first() {
                        t.push(p);
                    }
                }
            }
            _ => return traits,
        }
    }
    traits
}

/// Genre d'une forme d'après sa couche et sa classe OpenMapTiles ; `None` = ignorée.
fn trier(couche: &str, classe: &str, polygone: bool) -> Option<Genre> {
    match couche {
        "water" if polygone => Some(Genre::Eau),
        "waterway" if !polygone && matches!(classe, "river" | "canal") => Some(Genre::Riviere),
        "building" if polygone => Some(Genre::Batiment),
        "park" if polygone => Some(Genre::Terrain),
        "landcover" if polygone && matches!(classe, "grass" | "wood" | "farmland" | "wetland") => {
            Some(Genre::Terrain)
        }
        "landuse"
            if polygone && matches!(classe, "pitch" | "stadium" | "cemetery" | "playground") =>
        {
            Some(Genre::Terrain)
        }
        "transportation" if !polygone => match classe {
            "motorway" | "trunk" => Some(Genre::Route(0)),
            "primary" => Some(Genre::Route(1)),
            "secondary" | "tertiary" => Some(Genre::Route(2)),
            "minor" | "residential" | "unclassified" | "living_street" => Some(Genre::Route(3)),
            "service" => Some(Genre::Route(4)),
            _ => None,
        },
        _ => None,
    }
}

fn couche(o: &[u8], sortie: &mut Vec<Forme>) -> Option<()> {
    let mut l = Lecteur::new(o);
    let mut nom = String::new();
    let mut entites: Vec<&[u8]> = Vec::new();
    let mut cles: Vec<String> = Vec::new();
    let mut valeurs: Vec<&[u8]> = Vec::new();
    let mut etendue = 4096f32;
    while !l.fini() {
        let (champ, genre) = l.entete()?;
        match (champ, genre) {
            (1, 2) => nom = String::from_utf8_lossy(l.octets()?).into_owned(),
            (2, 2) => entites.push(l.octets()?),
            (3, 2) => cles.push(String::from_utf8_lossy(l.octets()?).into_owned()),
            (4, 2) => valeurs.push(l.octets()?),
            (5, 0) => etendue = l.varint()? as f32,
            _ => l.sauter(genre)?,
        }
    }
    if !matches!(
        nom.as_str(),
        "water" | "waterway" | "building" | "park" | "landcover" | "landuse" | "transportation"
    ) {
        return Some(());
    }
    let cle_classe = cles.iter().position(|k| k == "class");
    for e in entites {
        let mut l = Lecteur::new(e);
        let (mut etiquettes, mut type_, mut geo) = (Vec::new(), 0u64, Vec::new());
        while !l.fini() {
            let (champ, genre) = l.entete()?;
            match (champ, genre) {
                (2, 2) => etiquettes = varints(l.octets()?)?,
                (3, 0) => type_ = l.varint()?,
                (4, 2) => geo = varints(l.octets()?)?,
                _ => l.sauter(genre)?,
            }
        }
        if type_ != 2 && type_ != 3 {
            continue;
        }
        let classe = cle_classe
            .and_then(|k| {
                etiquettes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .find(|p| p[0] as usize == k)
                    .and_then(|p| valeurs.get(p[1] as usize))
            })
            .and_then(|v| valeur_texte(v))
            .unwrap_or_default();
        let polygone = type_ == 3;
        if let Some(genre) = trier(&nom, &classe, polygone) {
            let traits = geometrie(&geo, etendue.max(1.0));
            if !traits.is_empty() {
                sortie.push(Forme {
                    genre,
                    remplie: polygone,
                    traits,
                });
            }
        }
    }
    Some(())
}

/// Ordre de dessin (du dessous au dessus).
fn rang(g: Genre) -> u8 {
    match g {
        Genre::Terrain => 0,
        Genre::Eau => 1,
        Genre::Riviere => 2,
        Genre::Batiment => 3,
        Genre::Route(r) => 10 - r.min(4),
    }
}

/// Lit une tuile vectorielle ; `None` si elle est illisible.
pub fn lire_tuile(octets: &[u8]) -> Option<TuileVecteur> {
    let mut l = Lecteur::new(octets);
    let mut formes = Vec::new();
    while !l.fini() {
        let (champ, genre) = l.entete()?;
        if champ == 3 && genre == 2 {
            couche(l.octets()?, &mut formes)?;
        } else {
            l.sauter(genre)?;
        }
    }
    // Ordre de dessin : terrains, eau, bâtiments, puis routes des petites aux grandes.
    formes.sort_by_key(|f| rang(f.genre));
    Some(TuileVecteur { formes })
}

/// Vrai si ce genre est dessiné à ce zoom (carte épurée : moins de détails de loin).
pub fn visible(genre: Genre, zoom: u8) -> bool {
    match genre {
        Genre::Batiment => zoom >= 15,
        Genre::Route(r) => match r {
            0 | 1 => true,
            2 => zoom >= 11,
            3 => zoom >= 13,
            _ => zoom >= 15,
        },
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn varint(mut v: u64, o: &mut Vec<u8>) {
        loop {
            let b = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                o.push(b);
                return;
            }
            o.push(b | 0x80);
        }
    }

    fn champ_octets(n: u64, contenu: &[u8], o: &mut Vec<u8>) {
        varint((n << 3) | 2, o);
        varint(contenu.len() as u64, o);
        o.extend_from_slice(contenu);
    }

    fn packed(v: &[u32]) -> Vec<u8> {
        let mut o = Vec::new();
        for &x in v {
            varint(u64::from(x), &mut o);
        }
        o
    }

    fn zz(n: i32) -> u32 {
        ((n << 1) ^ (n >> 31)) as u32
    }

    /// Couche « transportation » avec une route primaire et un chemin (ignoré),
    /// couche « poi » (ignorée), couche « building » avec un carré.
    fn tuile_exemple() -> Vec<u8> {
        let valeur = |s: &str| {
            let mut v = Vec::new();
            champ_octets(1, s.as_bytes(), &mut v);
            v
        };
        let entite = |tags: &[u32], type_: u64, geo: &[u32]| {
            let mut f = Vec::new();
            champ_octets(2, &packed(tags), &mut f);
            varint(3 << 3, &mut f);
            varint(type_, &mut f);
            champ_octets(4, &packed(geo), &mut f);
            f
        };
        let ligne = [9, zz(0), zz(0), (1 << 3) | 2, zz(4096), zz(2048)];
        let carre = [
            9,
            zz(1024),
            zz(1024),
            (3 << 3) | 2,
            zz(1024),
            zz(0),
            zz(0),
            zz(1024),
            zz(-1024),
            zz(0),
            15,
        ];
        let mut routes = Vec::new();
        champ_octets(1, b"transportation", &mut routes);
        champ_octets(2, &entite(&[0, 0], 2, &ligne), &mut routes);
        champ_octets(2, &entite(&[0, 1], 2, &ligne), &mut routes);
        champ_octets(3, b"class", &mut routes);
        champ_octets(4, &valeur("primary"), &mut routes);
        champ_octets(4, &valeur("path"), &mut routes);
        varint(5 << 3, &mut routes);
        varint(4096, &mut routes);
        let mut poi = Vec::new();
        champ_octets(1, b"poi", &mut poi);
        champ_octets(2, &entite(&[], 1, &[9, 2, 2]), &mut poi);
        let mut bat = Vec::new();
        champ_octets(1, b"building", &mut bat);
        champ_octets(2, &entite(&[], 3, &carre), &mut bat);
        let mut t = Vec::new();
        champ_octets(3, &routes, &mut t);
        champ_octets(3, &poi, &mut t);
        champ_octets(3, &bat, &mut t);
        t
    }

    #[test]
    fn garde_routes_et_batiments_seulement() {
        let t = lire_tuile(&tuile_exemple()).unwrap_or_default();
        let genres: Vec<Genre> = t.formes.iter().map(|f| f.genre).collect();
        assert_eq!(genres, vec![Genre::Batiment, Genre::Route(1)]);
        let route = &t.formes[1];
        assert!(!route.remplie);
        assert_eq!(route.traits, vec![vec![[0.0, 0.0], [1.0, 0.5]]]);
        let bat = &t.formes[0];
        assert!(bat.remplie);
        assert_eq!(bat.traits[0].len(), 5, "anneau refermé");
        assert_eq!(bat.traits[0][2], [0.5, 0.5]);
    }

    #[test]
    fn tuile_illisible() {
        assert_eq!(lire_tuile(&[0x1a, 0xff, 0xff, 0xff]), None);
        assert_eq!(lire_tuile(&[]), Some(TuileVecteur::default()));
    }

    #[test]
    fn moins_de_details_de_loin() {
        assert!(!visible(Genre::Batiment, 14));
        assert!(visible(Genre::Batiment, 16));
        assert!(visible(Genre::Route(0), 8));
        assert!(!visible(Genre::Route(3), 12));
    }
}
