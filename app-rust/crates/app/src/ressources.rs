//! Ressources embarquées : les icônes Lucide propres à Search (`assets/icons`, licence ISC
//! dans `LICENSE-LUCIDE`), puis celles de la bibliothèque de composants.

use std::borrow::Cow;

use gpui_kit::{AssetSource, SharedString};

/// Icônes et logo ajoutés par Search (chemin servi → contenu).
const ICONES: &[(&str, &[u8])] = &[
    (
        "icons/s-activity.svg",
        include_bytes!("../assets/icons/activity.svg"),
    ),
    (
        "icons/s-alarm-clock.svg",
        include_bytes!("../assets/icons/alarm-clock.svg"),
    ),
    (
        "icons/s-bell.svg",
        include_bytes!("../assets/icons/bell.svg"),
    ),
    (
        "icons/s-bell-off.svg",
        include_bytes!("../assets/icons/bell-off.svg"),
    ),
    (
        "icons/s-chart-column.svg",
        include_bytes!("../assets/icons/chart-column.svg"),
    ),
    (
        "icons/s-chevron-down.svg",
        include_bytes!("../assets/icons/chevron-down.svg"),
    ),
    (
        "icons/s-dollar-sign.svg",
        include_bytes!("../assets/icons/dollar-sign.svg"),
    ),
    (
        "icons/s-euro.svg",
        include_bytes!("../assets/icons/euro.svg"),
    ),
    (
        "icons/s-layout-dashboard.svg",
        include_bytes!("../assets/icons/layout-dashboard.svg"),
    ),
    (
        "icons/s-link.svg",
        include_bytes!("../assets/icons/link.svg"),
    ),
    (
        "icons/s-mail.svg",
        include_bytes!("../assets/icons/mail.svg"),
    ),
    (
        "icons/s-plus.svg",
        include_bytes!("../assets/icons/plus.svg"),
    ),
    (
        "icons/s-puzzle.svg",
        include_bytes!("../assets/icons/puzzle.svg"),
    ),
    (
        "icons/s-download.svg",
        include_bytes!("../assets/icons/download.svg"),
    ),
    (
        "icons/s-save.svg",
        include_bytes!("../assets/icons/save.svg"),
    ),
    (
        "icons/s-sparkles.svg",
        include_bytes!("../assets/icons/sparkles.svg"),
    ),
    ("icons/s-x.svg", include_bytes!("../assets/icons/x.svg")),
    ("icons/s-zap.svg", include_bytes!("../assets/icons/zap.svg")),
    ("icons/s-map.svg", include_bytes!("../assets/icons/map.svg")),
    (
        "icons/s-panel-left-open.svg",
        include_bytes!("../assets/icons/panel-left-open.svg"),
    ),
    (
        "icons/s-panel-left-close.svg",
        include_bytes!("../assets/icons/panel-left-close.svg"),
    ),
    // Carte : forme des marqueurs et pictogramme de chaque catégorie de commerce.
    (
        "icons/carte/epingle.svg",
        include_bytes!("../assets/icons/carte/epingle.svg"),
    ),
    (
        "icons/carte/utensils.svg",
        include_bytes!("../assets/icons/carte/utensils.svg"),
    ),
    (
        "icons/carte/coffee.svg",
        include_bytes!("../assets/icons/carte/coffee.svg"),
    ),
    (
        "icons/carte/bed.svg",
        include_bytes!("../assets/icons/carte/bed.svg"),
    ),
    (
        "icons/carte/car.svg",
        include_bytes!("../assets/icons/carte/car.svg"),
    ),
    (
        "icons/carte/scissors.svg",
        include_bytes!("../assets/icons/carte/scissors.svg"),
    ),
    (
        "icons/carte/dumbbell.svg",
        include_bytes!("../assets/icons/carte/dumbbell.svg"),
    ),
    (
        "icons/carte/heart-pulse.svg",
        include_bytes!("../assets/icons/carte/heart-pulse.svg"),
    ),
    (
        "icons/carte/shopping-bag.svg",
        include_bytes!("../assets/icons/carte/shopping-bag.svg"),
    ),
    (
        "icons/carte/hammer.svg",
        include_bytes!("../assets/icons/carte/hammer.svg"),
    ),
    (
        "icons/carte/briefcase.svg",
        include_bytes!("../assets/icons/carte/briefcase.svg"),
    ),
    (
        "icons/carte/ticket.svg",
        include_bytes!("../assets/icons/carte/ticket.svg"),
    ),
    (
        "icons/carte/store.svg",
        include_bytes!("../assets/icons/carte/store.svg"),
    ),
    // Carte : fiche d'un commerce.
    (
        "icons/carte/map-pin.svg",
        include_bytes!("../assets/icons/carte/map-pin.svg"),
    ),
    (
        "icons/carte/phone.svg",
        include_bytes!("../assets/icons/carte/phone.svg"),
    ),
    (
        "icons/carte/mail.svg",
        include_bytes!("../assets/icons/carte/mail.svg"),
    ),
    (
        "icons/carte/globe.svg",
        include_bytes!("../assets/icons/carte/globe.svg"),
    ),
    (
        "icons/carte/clock.svg",
        include_bytes!("../assets/icons/carte/clock.svg"),
    ),
    (
        "icons/carte/copy.svg",
        include_bytes!("../assets/icons/carte/copy.svg"),
    ),
    (
        "icons/carte/external-link.svg",
        include_bytes!("../assets/icons/carte/external-link.svg"),
    ),
    (
        "icons/carte/star.svg",
        include_bytes!("../assets/icons/carte/star.svg"),
    ),
    (
        "icons/carte/info.svg",
        include_bytes!("../assets/icons/carte/info.svg"),
    ),
    (
        "icons/s-spell-check.svg",
        include_bytes!("../assets/icons/spell-check.svg"),
    ),
    (
        "icons/s-wand-sparkles.svg",
        include_bytes!("../assets/icons/wand-sparkles.svg"),
    ),
    (
        "icons/s-camera.svg",
        include_bytes!("../assets/icons/camera.svg"),
    ),
    (
        "icons/s-user-round.svg",
        include_bytes!("../assets/icons/user-round.svg"),
    ),
    (
        "icons/s-trash.svg",
        include_bytes!("../assets/icons/trash.svg"),
    ),
    (
        "icons/s-plug.svg",
        include_bytes!("../assets/icons/plug.svg"),
    ),
    (
        "icons/s-redim.svg",
        include_bytes!("../assets/icons/redim.svg"),
    ),
    ("images/logo.png", include_bytes!("../assets/on128.png")),
];

pub struct Ressources;

impl AssetSource for Ressources {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        match ICONES.iter().find(|(p, _)| *p == path) {
            Some((_, svg)) => Ok(Some(Cow::Borrowed(svg))),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        let mut v = gpui_kit::assets::Assets.list(path)?;
        v.extend(
            ICONES
                .iter()
                .filter(|(p, _)| p.starts_with(path))
                .map(|(p, _)| SharedString::from(*p)),
        );
        Ok(v)
    }
}
