#![windows_subsystem = "windows"]

//! SPIKE GPUI (jetable) — go/no-go de la migration 100 % Rust.
//!
//! Lancement : `cargo run -p search-app --example spike`
//! Pilotage automatisé (debug) : `GPUI_KIT_DRIVER=stdin cargo run -p search-app --example spike --features driver < script.txt`
//!
//! Démontre : fenêtre/thème sombre, onglets, table virtualisée + Select par ligne
//! mis à jour par un timer, Input/Textarea accentués, Popover vers le haut avec
//! Checkbox, Dialog modal (Échap), DatePicker, open_url, presse-papiers, icône de
//! zone de notification (tray-icon), bip rodio, pont Tokio → UI (async-channel),
//! animation d'un halo flou.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use anyhow::Context as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::date_picker::{DatePicker, DatePickerState};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::label::Label;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::tab::TabBar;
use gpui_kit::component::table::{Column, DataTable, TableDelegate, TableState};
use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, IndexPath, Sizable as _, Theme, ThemeMode, WindowExt as _,
};
use gpui_kit::*;

const MONO: &str = "Cascadia Mono";
const STATUTS: [&str; 6] = [
    "À contacter",
    "Contacté",
    "Relancé",
    "Gagné",
    "Perdu",
    "Ignoré",
];
const RESEAUX: [&str; 4] = ["Facebook", "LinkedIn", "Instagram", "Malt"];
const TYPES: [&str; 3] = ["Mariage", "Corporate", "Anniversaire"];
const LIEUX: [&str; 5] = [
    "Bordeaux",
    "Saint-Émilion",
    "Libourne",
    "Arcachon",
    "Mérignac",
];
const ICON_PATH: &str = r"D:\DODODEV\Search\Search_V2.13\Search\Extension_Navigateur\on48.png";
const MENU_OPEN: &str = "tray-open";
const MENU_QUIT: &str = "tray-quit";

type StatutSelect = SelectState<Vec<&'static str>>;

// ---------------------------------------------------------------- données

struct Ligne {
    heure: String,
    reseau: &'static str,
    kind: &'static str,
    lieu: &'static str,
    description: String,
    tarif: u32,
    reponses: u32,
}

fn lignes_factices() -> Vec<Ligne> {
    (0..300usize)
        .map(|i| Ligne {
            heure: format!("{:02}:{:02}", 8 + (i / 60) % 12, i % 60),
            reseau: RESEAUX[i % RESEAUX.len()],
            kind: TYPES[i % TYPES.len()],
            lieu: LIEUX[i % LIEUX.len()],
            description: format!("Événement n°{i} — recherche DJ / photographe"),
            tarif: 300 + (i as u32 * 37) % 2_000,
            reponses: (i as u32 * 7) % 13,
        })
        .collect()
}

// ---------------------------------------------------------------- table

struct ClientsTable {
    lignes: Vec<Ligne>,
    suivis: Vec<Entity<StatutSelect>>,
}

impl TableDelegate for ClientsTable {
    fn columns_count(&self, _: &App) -> usize {
        9
    }

    fn rows_count(&self, _: &App) -> usize {
        self.lignes.len()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        let (key, name, width) = match col_ix {
            0 => ("heure", "Heure_Pub", 72.),
            1 => ("reseau", "Réseaux", 86.),
            2 => ("type", "Type", 100.),
            3 => ("lieux", "Lieux", 104.),
            4 => ("desc", "Description", 190.),
            5 => ("tarif", "Tarif", 70.),
            6 => ("rep", "Réponses", 74.),
            7 => ("suivi", "Suivi", 126.),
            _ => ("lien", "Lien", 56.),
        };
        Column::new(key, name).width(px(width))
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(ligne) = self.lignes.get(row_ix) else {
            return div().into_any_element();
        };
        let mono = |text: String| div().font_family(MONO).child(text).into_any_element();
        match col_ix {
            0 => mono(ligne.heure.clone()),
            1 => div().child(ligne.reseau).into_any_element(),
            2 => div().child(ligne.kind).into_any_element(),
            3 => div().child(ligne.lieu).into_any_element(),
            4 => div().child(ligne.description.clone()).into_any_element(),
            5 => mono(format!("{} €", ligne.tarif)),
            6 => mono(ligne.reponses.to_string()),
            7 => match self.suivis.get(row_ix) {
                Some(state) => Select::new(state)
                    .id(SharedString::from(format!("suivi-{row_ix}")))
                    .small()
                    .into_any_element(),
                None => div().into_any_element(),
            },
            _ => div()
                .text_color(cx.theme().link)
                .child("Ouvrir")
                .into_any_element(),
        }
    }
}

// ---------------------------------------------------------------- vue principale

struct Spike {
    onglet: usize,
    table: Entity<TableState<ClientsTable>>,
    recherche: Entity<InputState>,
    notes: Entity<TextareaState>,
    date: Entity<DatePickerState>,
    filtres: [bool; 4],
    compteur_serveur: u64,
    ticks: u64,
    journal: SharedString,
    hwnd: Option<isize>,
    _tray: Option<tray_icon::TrayIcon>,
    _subscriptions: Vec<Subscription>,
    _tasks: Vec<Task<()>>,
}

impl Spike {
    fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        server_rx: async_channel::Receiver<u64>,
        tray: Option<tray_icon::TrayIcon>,
        tray_rx: async_channel::Receiver<String>,
        quitting: Rc<Cell<bool>>,
    ) -> Self {
        let lignes = lignes_factices();
        let mut subscriptions = Vec::new();
        let suivis: Vec<Entity<StatutSelect>> = (0..lignes.len())
            .map(|i| {
                let state = cx.new(|cx| {
                    SelectState::new(STATUTS.to_vec(), Some(IndexPath::new(i % 3)), window, cx)
                });
                subscriptions.push(cx.subscribe(
                    &state,
                    move |this: &mut Self, _, event: &SelectEvent<Vec<&'static str>>, cx| {
                        let SelectEvent::Confirm(value) = event;
                        this.journal = format!("Ligne {i} → {value:?}").into();
                        cx.notify();
                    },
                ));
                state
            })
            .collect();
        let table = cx.new(|cx| TableState::new(ClientsTable { lignes, suivis }, window, cx));

        let recherche = cx.new(|cx| InputState::new(window, cx).placeholder("Recherche…"));
        let notes = cx.new(|cx| {
            TextareaState::new(window, cx).rows(4).default_value(
                "Événement à Saint-Émilion, 1 200 €\nŒuvre, garçon, « guillemets », naïve",
            )
        });
        let date = cx.new(|cx| DatePickerState::new(window, cx).date_format("%d/%m/%Y"));

        let mut tasks = Vec::new();
        // Point 3 : toutes les 2 s, une ligne visible change (Réponses + Description).
        // SPIKE_TIMER=off|vue|table (défaut table) : diagnostic de la fermeture du Select.
        let mode_timer = std::env::var("SPIKE_TIMER").unwrap_or_else(|_| "table".into());
        let timer_actif = mode_timer != "off";
        let timer_table = mode_timer == "table";
        tasks.push(cx.spawn(async move |this, cx| loop {
            if !timer_actif {
                break;
            }
            cx.background_executor().timer(Duration::from_secs(2)).await;
            if this
                .update(cx, |this, cx| this.tick(timer_table, cx))
                .is_err()
            {
                break;
            }
        }));
        // Point 11 : thread Tokio → async-channel → tâche GPUI au premier plan.
        tasks.push(cx.spawn(async move |this, cx| {
            while let Ok(n) = server_rx.recv().await {
                let updated = this.update(cx, |this, cx| {
                    this.compteur_serveur = n;
                    cx.notify();
                });
                if updated.is_err() {
                    break;
                }
            }
        }));
        // Point 9 : événements du menu de l'icône de notification.
        tasks.push(cx.spawn(async move |this, cx| {
            while let Ok(id) = tray_rx.recv().await {
                let handled = this.update(cx, |this, cx| match id.as_str() {
                    MENU_OPEN => {
                        this.show_window();
                        this.journal = "Tray : Ouvrir Search".into();
                        cx.notify();
                    }
                    MENU_QUIT => {
                        eprintln!("[spike] tray : Quitter");
                        quitting.set(true);
                        cx.quit();
                    }
                    _ => {}
                });
                if handled.is_err() {
                    break;
                }
            }
        }));

        Self {
            onglet: 0,
            table,
            recherche,
            notes,
            date,
            filtres: [true, true, false, false],
            compteur_serveur: 0,
            ticks: 0,
            journal: "Prêt".into(),
            hwnd: hwnd_of(window),
            _tray: tray,
            _subscriptions: subscriptions,
            _tasks: tasks,
        }
    }

    fn tick(&mut self, table: bool, cx: &mut Context<Self>) {
        self.ticks += 1;
        let ticks = self.ticks;
        if !table {
            cx.notify();
            return;
        }
        self.table.update(cx, |table, cx| {
            let i = (ticks % 5) as usize;
            if let Some(ligne) = table.delegate_mut().lignes.get_mut(i) {
                ligne.reponses += 1;
                ligne.description = format!("Événement n°{i} — MAJ timer #{ticks}");
            }
            cx.notify();
        });
        cx.notify();
    }

    fn show_window(&self) {
        if let Some(hwnd) = self.hwnd {
            win::show(hwnd);
        }
    }

    fn render_droite(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .w(px(300.))
            .gap_3()
            .p_3()
            .rounded_lg()
            .bg(rgba(0xffffff08))
            .border_1()
            .border_color(cx.theme().border)
            .child(Label::new("Recherche (Input)"))
            .child(Input::new(&self.recherche).id("input-recherche"))
            .child(Label::new("Notes (Textarea)"))
            .child(Textarea::new(&self.notes))
            .child(Label::new("Date (DatePicker)"))
            .child(DatePicker::new(&self.date).placeholder("jj/mm/aaaa"))
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(Button::new("btn-dialog").danger().label("Supprimer…").on_click(
                        cx.listener(|_, _, window, cx| {
                            window.open_alert_dialog(cx, |alert, _, _| {
                                alert
                                    .confirm()
                                    .title("Confirmer la suppression")
                                    .description("Supprimer « Événement à Saint-Émilion » ? (Échap pour annuler)")
                            });
                        }),
                    ))
                    .child(Button::new("btn-url").label("example.com").on_click(cx.listener(
                        |this, _, _, cx| {
                            cx.open_url("https://example.com");
                            this.journal = "open_url(https://example.com)".into();
                            cx.notify();
                        },
                    )))
                    .child(Button::new("btn-copy").label("Copier").on_click(cx.listener(
                        |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(
                                "Search_Clients — copie é€ 1 200 €".to_string(),
                            ));
                            this.journal = "Texte copié".into();
                            cx.notify();
                        },
                    )))
                    .child(Button::new("btn-bip").label("Bip").on_click(cx.listener(
                        |this, _, _, cx| {
                            bip();
                            this.journal = "Bip 880 Hz".into();
                            cx.notify();
                        },
                    ))),
            )
    }

    fn render_bas(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let actifs = self.filtres.iter().filter(|f| **f).count();
        h_flex()
            .id("barre-bas")
            .h(px(44.))
            .px_3()
            .gap_4()
            .items_center()
            .border_t_1()
            .border_color(cx.theme().border)
            .bg(rgb(0x0b0d14))
            .child(
                Popover::new("pop-filtres")
                    .anchor(Anchor::BottomLeft)
                    .trigger(Button::new("btn-filtres").label(format!("Réseaux ({actifs}) ▲")))
                    .content(move |_, _, cx| {
                        let filtres = view.read(cx).filtres;
                        let view = view.clone();
                        v_flex().id("pop-contenu").gap_2().p_2().children(
                            RESEAUX.iter().enumerate().map(move |(i, nom)| {
                                let view = view.clone();
                                Checkbox::new(SharedString::from(format!("chk-{i}")))
                                    .label(*nom)
                                    .checked(filtres[i])
                                    .on_click(move |checked, _, cx| {
                                        let checked = *checked;
                                        view.update(cx, |this, cx| {
                                            this.filtres[i] = checked;
                                            cx.notify();
                                        });
                                    })
                            }),
                        )
                    }),
            )
            .child(
                div()
                    .font_family(MONO)
                    .child(format!("Serveur→UI : {}", self.compteur_serveur)),
            )
            .child(
                div()
                    .font_family(MONO)
                    .child(format!("Timer : {}", self.ticks)),
            )
            .child(div().flex_1())
            .child(Label::new(self.journal.clone()).text_color(cx.theme().muted_foreground))
    }
}

impl Render for Spike {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let onglet = self.onglet;
        let contenu = match onglet {
            0 => DataTable::new(&self.table).stripe(true).into_any_element(),
            _ => div()
                .p_4()
                .child(format!(
                    "Contenu de l'onglet {}",
                    ["TABLEAU", "LIENS_RECHERCHE", "ACTIVITE", "BILAN"][onglet.min(3)]
                ))
                .into_any_element(),
        };
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(rgb(0x05060a))
            .text_color(cx.theme().foreground)
            .font_family("Segoe UI")
            // Point 12 : halo flou animé, en arrière-plan.
            .child(
                div()
                    .absolute()
                    .top(px(-120.))
                    .left(px(380.))
                    .size(px(420.))
                    .rounded_full()
                    .bg(rgba(0x3b82f633))
                    .shadow(vec![BoxShadow {
                        color: rgba(0x3b82f655).into(),
                        offset: point(px(0.), px(0.)),
                        blur_radius: px(180.),
                        spread_radius: px(60.),
                        inset: false,
                    }])
                    .with_animation(
                        "halo",
                        Animation::new(Duration::from_secs(3))
                            .repeat()
                            .with_easing(pulsating_between(0.25, 1.0)),
                        |halo, delta| halo.opacity(delta),
                    ),
            )
            .child(
                v_flex()
                    .relative()
                    .size_full()
                    .child(
                        h_flex()
                            .px_3()
                            .pt_2()
                            .gap_4()
                            .items_center()
                            .child(div().text_lg().child("Search_Clients"))
                            .child(
                                TabBar::new("onglets")
                                    .underline()
                                    .selected_index(onglet)
                                    .on_click(cx.listener(|this, ix: &usize, _, cx| {
                                        this.onglet = *ix;
                                        cx.notify();
                                    }))
                                    .children(["TABLEAU", "LIENS_RECHERCHE", "ACTIVITE", "BILAN"]),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_1()
                            .min_h_0()
                            .gap_3()
                            .p_3()
                            .items_start()
                            .child(div().flex_1().h_full().min_w_0().child(contenu))
                            .child(self.render_droite(cx)),
                    )
                    .child(self.render_bas(cx)),
            )
    }
}

// ---------------------------------------------------------------- intégrations système

/// Point 10 : bip non bloquant (thread audio dédié, l'UI ne bloque jamais).
fn bip() {
    std::thread::spawn(|| {
        use rodio::Source as _;
        match rodio::DeviceSinkBuilder::open_default_sink() {
            Ok(mut sink) => {
                sink.log_on_drop(false);
                sink.mixer().add(
                    rodio::source::SineWave::new(880.0)
                        .take_duration(Duration::from_secs_f32(0.18))
                        .amplify(0.08),
                );
                std::thread::sleep(Duration::from_millis(300));
                eprintln!("[spike] bip joué");
            }
            Err(err) => eprintln!("[spike] audio indisponible : {err}"),
        }
    });
}

/// Point 11 : « serveur » Tokio sur son propre thread.
fn demarrer_serveur(tx: async_channel::Sender<u64>) {
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
        {
            Ok(rt) => rt,
            Err(err) => {
                eprintln!("[spike] runtime Tokio : {err}");
                return;
            }
        };
        rt.block_on(async move {
            let mut n = 0u64;
            loop {
                tokio::time::sleep(Duration::from_secs(1)).await;
                n += 1;
                if tx.send(n).await.is_err() {
                    break;
                }
            }
        });
    });
}

/// Point 9 : icône de zone de notification, créée sur le thread principal.
fn creer_tray(tx: async_channel::Sender<String>) -> anyhow::Result<tray_icon::TrayIcon> {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{MouseButton as TrayButton, TrayIconBuilder, TrayIconEvent};

    let image = image::open(ICON_PATH)
        .with_context(|| format!("lecture de {ICON_PATH}"))?
        .into_rgba8();
    let (w, h) = image.dimensions();
    let icon = tray_icon::Icon::from_rgba(image.into_raw(), w, h)?;

    let menu = Menu::new();
    menu.append(&MenuItem::with_id(MENU_OPEN, "Ouvrir Search", true, None))?;
    menu.append(&PredefinedMenuItem::separator())?;
    menu.append(&MenuItem::with_id(MENU_QUIT, "Quitter", true, None))?;

    let menu_tx = tx.clone();
    let _previous =
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
            let _ = menu_tx.try_send(event.id.0);
        })));
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::DoubleClick {
            button: TrayButton::Left,
            ..
        } = event
        {
            let _ = tx.try_send(MENU_OPEN.to_string());
        }
    }));

    Ok(TrayIconBuilder::new()
        .with_icon(icon)
        .with_tooltip("Search_Clients")
        .with_menu(Box::new(menu))
        .build()?)
}

fn hwnd_of(window: &Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

/// GPUI n'expose pas de « hide » de fenêtre sous Windows (`App::hide` est vide) :
/// on passe par Win32 sur le HWND fourni par raw-window-handle.
mod win {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetForegroundWindow, ShowWindow, SW_HIDE, SW_SHOW,
    };

    pub fn hide(hwnd: isize) {
        // SAFETY : HWND valide, appartenant à notre propre fenêtre GPUI vivante.
        unsafe { ShowWindow(hwnd as _, SW_HIDE) };
    }

    pub fn show(hwnd: isize) {
        // SAFETY : idem.
        unsafe {
            ShowWindow(hwnd as _, SW_SHOW);
            SetForegroundWindow(hwnd as _);
        }
    }
}

fn appliquer_theme(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |theme| {
        theme.font_family = "Segoe UI".into();
        theme.mono_font_family = MONO.into();
        theme.background = rgb(0x05060a).into();
    });
}

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            appliquer_theme(cx);

            let (server_tx, server_rx) = async_channel::unbounded();
            demarrer_serveur(server_tx);

            let (tray_tx, tray_rx) = async_channel::unbounded();
            let tray = match creer_tray(tray_tx) {
                Ok(tray) => {
                    eprintln!("[spike] icône de notification créée");
                    Some(tray)
                }
                Err(err) => {
                    eprintln!("[spike] tray indisponible : {err:#}");
                    None
                }
            };
            let quitting = Rc::new(Cell::new(false));

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1240.), px(800.)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Search_Clients".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                let close_flag = quitting.clone();
                window.on_window_should_close(cx, move |window, _| {
                    if close_flag.get() {
                        return true;
                    }
                    // Fermeture ⇒ masquage : l'app reste vivante via l'icône.
                    match hwnd_of(window) {
                        Some(hwnd) => {
                            win::hide(hwnd);
                            eprintln!("[spike] fenêtre masquée (close interceptée)");
                            false
                        }
                        None => true,
                    }
                });
                cx.new(|cx| Spike::new(window, cx, server_rx, tray, tray_rx, quitting))
            })
            .detach_and_log_err(cx);
        });
}
