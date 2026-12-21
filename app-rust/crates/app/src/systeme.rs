//! Intégration Windows : instance unique, masquage de la fenêtre, icône de la zone de
//! notification, bip, préférences d'animation, ouverture sûre des liens.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::{App, Window};

/// Dossier de l'extension livré avec Search : à côté de `Search.exe` une fois installé ;
/// en développement, dans un dossier parent (`Search\Extension_Navigateur`).
pub fn dossier_extension() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .skip(1)
        .take(8)
        .map(|d| d.join("Extension_Navigateur"))
        .find(|d| d.join("manifest.json").is_file())
}

/// Navigateur compatible avec l'extension (Chromium) installé sur ce PC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Navigateur {
    pub nom: &'static str,
    pub exe: PathBuf,
    /// Page des extensions, telle que le navigateur l'affiche : seule adresse non http(s)
    /// que Search y ouvre.
    pub page: &'static str,
    /// Adresse réellement passée au navigateur pour cette page. Brave affiche « brave:// » mais
    /// ne reconnaît pas ce préfixe au lancement : ses pages internes s'y appellent « chrome:// ».
    pub lancement: &'static str,
}

/// (nom, exécutable, sous-dossier d'installation, page des extensions affichée, adresse lancée),
/// par ordre de préférence.
const CONNUS: [(&str, &str, &str, &str, &str); 3] = [
    (
        "Chrome",
        "chrome.exe",
        r"Google\Chrome\Application",
        "chrome://extensions/",
        "chrome://extensions/",
    ),
    (
        "Brave",
        "brave.exe",
        r"BraveSoftware\Brave-Browser\Application",
        "brave://extensions/",
        "chrome://extensions/",
    ),
    (
        "Edge",
        "msedge.exe",
        r"Microsoft\Edge\Application",
        "edge://extensions/",
        "edge://extensions/",
    ),
];

/// Navigateurs compatibles installés : clé « App Paths » de Windows (utilisateur puis
/// machine), puis emplacements d'installation habituels.
pub fn navigateurs() -> Vec<Navigateur> {
    let bases: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .collect();
    CONNUS
        .into_iter()
        .filter_map(|(nom, exe, dossier, page, lancement)| {
            win::app_paths(exe)
                .into_iter()
                .chain(bases.iter().map(|b| Path::new(b).join(dossier).join(exe)))
                .find(|p| p.is_file())
                .map(|exe| Navigateur {
                    nom,
                    exe,
                    page,
                    lancement,
                })
        })
        .collect()
}

/// Ouvre une adresse dans ce navigateur (sans console). Seules sa page des extensions et
/// les adresses http(s) sont acceptées (sécurité : aucun lancement arbitraire).
pub fn lancer_navigateur(nav: &Navigateur, adresse: &str) -> Result<(), String> {
    let ok =
        adresse == nav.page || adresse.starts_with("https://") || adresse.starts_with("http://");
    if !ok {
        return Err(format!("adresse refusée : {adresse}"));
    }
    let cible = if adresse == nav.page {
        nav.lancement
    } else {
        adresse
    };
    let mut commande = std::process::Command::new(&nav.exe);
    commande.arg(cible);
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        commande.creation_flags(CREATE_NO_WINDOW);
    }
    commande.spawn().map(|_| ()).map_err(|e| {
        tracing::warn!(exe = %nav.exe.display(), "lancement du navigateur impossible : {e}");
        format!("{} n'a pas pu être lancé : {e}", nav.nom)
    })
}

pub const MENU_OUVRIR: &str = "tray-ouvrir";
pub const MENU_QUITTER: &str = "tray-quitter";

const ICONE_48: &[u8] = include_bytes!("../assets/on48.png");

/// Ouvre un lien dans le navigateur par défaut, seulement s'il est en http(s) (sécurité).
pub fn ouvrir_url(url: &str, cx: &App) -> bool {
    let u = url.trim();
    let ok = u.starts_with("https://") || u.starts_with("http://");
    if ok {
        cx.open_url(u);
    } else {
        tracing::warn!(url = u, "lien refusé (ni http ni https)");
    }
    ok
}

/// Bip des nouvelles annonces : 880 Hz, 0,18 s, volume 0,08, sur un fil audio dédié
/// (l'interface ne bloque jamais). Jamais joué au lancement (ADR-004).
pub fn bip() {
    std::thread::spawn(|| {
        use rodio::Source as _;
        match rodio::DeviceSinkBuilder::open_default_sink() {
            Ok(mut sortie) => {
                sortie.log_on_drop(false);
                sortie.mixer().add(
                    rodio::source::SineWave::new(880.0)
                        .take_duration(Duration::from_secs_f32(0.18))
                        .amplify(0.08),
                );
                std::thread::sleep(Duration::from_millis(300));
            }
            Err(e) => tracing::warn!("audio indisponible : {e}"),
        }
    });
}

/// Icône de la zone de notification avec son menu « Ouvrir Search » / « Quitter ».
/// Les choix arrivent sous forme d'identifiants dans `tx`.
pub fn creer_icone(tx: async_channel::Sender<String>) -> anyhow::Result<tray_icon::TrayIcon> {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{MouseButton, TrayIconBuilder, TrayIconEvent};

    let image = image::load_from_memory(ICONE_48)?.into_rgba8();
    let (l, h) = image.dimensions();
    let icone = tray_icon::Icon::from_rgba(image.into_raw(), l, h)?;

    let menu = Menu::new();
    menu.append(&MenuItem::with_id(MENU_OUVRIR, "Ouvrir Search", true, None))?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&MenuItem::with_id(MENU_QUITTER, "Quitter", true, None))?;

    let tx_menu = tx.clone();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        let _ = tx_menu.try_send(e.id.0);
    })));
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if let TrayIconEvent::DoubleClick {
            button: MouseButton::Left,
            ..
        } = e
        {
            let _ = tx.try_send(MENU_OUVRIR.to_string());
        }
    }));

    Ok(TrayIconBuilder::new()
        .with_icon(icone)
        .with_tooltip("Search Clients")
        .with_menu(Box::new(menu))
        .build()?)
}

/// Poignée Win32 de la fenêtre GPUI.
pub fn hwnd(window: &Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, IsWindowVisible, MessageBoxW, SetForegroundWindow, ShowWindow,
        SystemParametersInfoW, MB_ICONERROR, MB_OK, SPI_GETCLIENTAREAANIMATION, SW_HIDE,
        SW_RESTORE, SW_SHOW,
    };

    fn large(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Valeur par défaut de `…\App Paths\<exe>` (HKCU puis HKLM).
    pub fn app_paths(exe: &str) -> Vec<std::path::PathBuf> {
        use std::os::windows::ffi::OsStringExt as _;
        use windows_sys::Win32::System::Registry::{
            RegGetValueW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ,
        };
        let cle = large(&format!(
            r"Software\Microsoft\Windows\CurrentVersion\App Paths\{exe}"
        ));
        let racines: [HKEY; 2] = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE];
        racines
            .into_iter()
            .filter_map(|racine| {
                let mut tampon = vec![0u16; 1024];
                let mut taille = (tampon.len() * 2) as u32;
                // SAFETY : clé et tampon valides ; `taille` est la taille du tampon en octets.
                let r = unsafe {
                    RegGetValueW(
                        racine,
                        cle.as_ptr(),
                        std::ptr::null(),
                        RRF_RT_REG_SZ,
                        std::ptr::null_mut(),
                        tampon.as_mut_ptr().cast(),
                        &mut taille,
                    )
                };
                if r != 0 {
                    return None;
                }
                let n = (taille as usize / 2).min(tampon.len());
                let texte = std::ffi::OsString::from_wide(&tampon[..n]);
                let texte = texte.to_string_lossy();
                let texte = texte.trim_end_matches('\0').trim().trim_matches('"');
                (!texte.is_empty()).then(|| std::path::PathBuf::from(texte))
            })
            .collect()
    }

    pub fn masquer(hwnd: isize) {
        // SAFETY : HWND de notre propre fenêtre GPUI, vivante.
        unsafe { ShowWindow(hwnd as _, SW_HIDE) };
    }

    pub fn montrer(hwnd: isize) {
        // SAFETY : idem.
        unsafe {
            let cmd = if IsIconic(hwnd as _) != 0 {
                SW_RESTORE
            } else {
                SW_SHOW
            };
            ShowWindow(hwnd as _, cmd);
            SetForegroundWindow(hwnd as _);
        }
    }

    pub fn visible(hwnd: isize) -> bool {
        // SAFETY : idem.
        unsafe { IsWindowVisible(hwnd as _) != 0 }
    }

    /// Fenêtre affichée et pas réduite dans la barre des tâches : ce qu'elle montre se voit.
    pub fn a_l_ecran(hwnd: isize) -> bool {
        // SAFETY : idem.
        unsafe { IsWindowVisible(hwnd as _) != 0 && IsIconic(hwnd as _) == 0 }
    }

    pub fn animations_reduites() -> bool {
        let mut actif: i32 = 1;
        // SAFETY : SPI_GETCLIENTAREAANIMATION écrit un BOOL dans `actif`.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut actif as *mut i32).cast(),
                0,
            )
        };
        ok != 0 && actif == 0
    }

    pub fn erreur(titre: &str, texte: &str) {
        let (t, m) = (large(titre), large(texte));
        // SAFETY : chaînes UTF-16 terminées par 0, vivantes pendant l'appel.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                m.as_ptr(),
                t.as_ptr(),
                MB_OK | MB_ICONERROR,
            )
        };
    }

    /// Mutex nommé de session : sa présence signale une instance déjà lancée.
    pub struct Instance(HANDLE);

    impl Instance {
        pub fn prendre() -> Option<Self> {
            // Les versions de test (pilotées) ont leur propre verrou : elles tournent à côté de la vraie.
            let nom = large(if cfg!(feature = "driver") {
                "Local\\SearchClients-essai"
            } else {
                "Local\\SearchClients"
            });
            // SAFETY : nom UTF-16 terminé par 0 ; poignée fermée au Drop.
            unsafe {
                let h = CreateMutexW(std::ptr::null(), 0, nom.as_ptr());
                if h.is_null() {
                    return None;
                }
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    CloseHandle(h);
                    return None;
                }
                Some(Self(h))
            }
        }
    }

    impl Drop for Instance {
        fn drop(&mut self) {
            // SAFETY : poignée obtenue par CreateMutexW.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(windows)]
pub use win::{a_l_ecran, animations_reduites, erreur, masquer, montrer, visible, Instance};

/// Ports du serveur local. La version de test (pilotée) a les siens, pour tourner à côté de la
/// vraie application ; le pont MCP et le réveil d'une instance déjà ouverte y regardent aussi.
pub fn ports() -> std::ops::RangeInclusive<u16> {
    if cfg!(feature = "driver") {
        18900..=18909
    } else {
        search_server::PORTS
    }
}

#[cfg(test)]
mod tests {
    use super::{dossier_extension, lancer_navigateur, Navigateur};

    #[test]
    fn navigateur_refuse_les_adresses_arbitraires() {
        let nav = Navigateur {
            nom: "Chrome",
            exe: "Z:\\nulle part\\chrome.exe".into(),
            page: "chrome://extensions/",
            lancement: "chrome://extensions/",
        };
        for a in [
            "file:///C:/Windows",
            "cmd.exe /c calc",
            "javascript:alert(1)",
            "chrome://settings/",
            "brave://extensions/",
        ] {
            assert_eq!(
                lancer_navigateur(&nav, a),
                Err(format!("adresse refusée : {a}"))
            );
        }
        // Adresse autorisée : refusée seulement parce que l'exécutable n'existe pas.
        assert!(lancer_navigateur(&nav, "chrome://extensions/")
            .is_err_and(|e| e.starts_with("Chrome n'a pas pu")));
    }

    #[test]
    fn dossier_extension_trouve_en_developpement() {
        let d = dossier_extension();
        assert!(d.is_some_and(|d| d.join("manifest.json").is_file()));
    }
}
