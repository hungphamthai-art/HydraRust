//! pages/saves: every game's save on this computer, what Google Drive has of
//! it, and the choices only the user can make.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use ::hub_sync::engine::{GameStatus, Live, Missing, Outcome, Phase, Status, Unknown, VersionInfo};
use ::hub_sync::finder::{Finding, Step};
use ::hub_sync::session::Session;
use gpui::{
    AnyElement, App, Context, EventEmitter, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, RenderImage, Rgba, SharedString, StatefulInteractiveElement, Styled,
    WeakEntity, Window, div, img, prelude::*, px, relative, svg,
};
use hub_discovery::scan::Confidence;
use serde_json::Value;

use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::modal::{self, Confirm, ModalAnim, ModalSpec, modal_frame};
use crate::components::segmented::segmented;
use crate::components::switch::switch;
use crate::components::{ButtonTheme, ScrollArea, button, toast};
use crate::nav::NavEvent;
use crate::services::file_dialog::FileDialog;
use crate::services::hub_sync::{self, View, Work};
use crate::theme::{self, hex, white};
use crate::ui_thread;

const GUIDE: &str = "https://rclone.org/drive/#making-your-own-client-id";
const CONSOLE: &str = "https://console.cloud.google.com/auth/clients";
const ICON: f32 = 44.0;
const UNKNOWN: &str = "?";
/// Versions listed in a game's window.
const VERSIONS: usize = 30;

thread_local! {
    static PAGE: RefCell<Option<WeakEntity<SavesPage>>> = const { RefCell::new(None) };
}

/// The sync has something new to show.
pub fn changed(cx: &mut App) {
    if let Some(page) = PAGE.with(|p| p.borrow().clone()) {
        let _ = page.update(cx, |_, cx| cx.notify());
    }
}

struct Details {
    game: String,
    /// Empty for a game without a known save; [`UNKNOWN`] for a save without
    /// a known game, whose path `game` is then.
    system: String,
    anim: ModalAnim,
}

pub struct SavesPage {
    scroll: ScrollArea,
    filter: SharedString,
    icons: HashMap<String, Option<Arc<RenderImage>>>,
    details: Option<Details>,
}

impl EventEmitter<NavEvent> for SavesPage {}

fn t(key: &str) -> SharedString {
    tr(&format!("hub_saves.{key}"))
}

fn ago(ms: u64) -> SharedString {
    if ms == 0 {
        return t("never");
    }
    let minutes = (app::now_ms() as u64).saturating_sub(ms) / 60_000;
    let (key, count) = match minutes {
        0 => return t("just_now"),
        1..60 => ("minutes_ago", minutes),
        60..1_440 => ("hours_ago", minutes / 60),
        _ => ("days_ago", minutes / 1_440),
    };
    tr_with(
        &format!("hub_saves.{key}"),
        &[("count", count.to_string().into())],
    )
}

fn status_text(status: Status) -> (SharedString, Rgba) {
    let (key, color) = match status {
        Status::Synced => ("synced", theme::SUCCESS),
        Status::LocalNewer => ("local_newer", theme::BRAND_TEAL),
        Status::CloudNewer => ("cloud_newer", theme::BRAND_TEAL),
        Status::Conflict => ("conflict", theme::ERROR),
        Status::LocalMissing => ("local_missing", theme::WARNING),
        Status::NotInstalled => ("not_installed", theme::SUBTLE),
        Status::NeedsConfirmation => ("needs_confirmation", theme::WARNING),
        Status::Ignored => ("ignored", theme::SUBTLE),
        Status::Busy => ("busy", theme::SUBTLE),
        Status::Blocked => ("blocked", theme::WARNING),
    };
    (t(&format!("status_{key}")), hex(color))
}

fn needs_user(status: Status) -> bool {
    matches!(
        status,
        Status::Conflict | Status::NeedsConfirmation | Status::LocalMissing | Status::Blocked
    )
}

fn order(status: Status) -> u8 {
    match status {
        Status::Conflict => 0,
        Status::NeedsConfirmation => 1,
        Status::Blocked | Status::LocalMissing => 2,
        Status::Busy | Status::CloudNewer | Status::LocalNewer => 3,
        Status::Synced => 4,
        Status::NotInstalled => 5,
        Status::Ignored => 6,
    }
}

/// The library's own icon, else Steam's small capsule.
pub(super) fn icon_url(title: &str, steam: Option<u64>) -> Option<String> {
    let library = app::library();
    let own = library.iter().flat_map(|g| &g.members).find_map(|m| {
        let text = |key: &str| m.0.get(key).and_then(Value::as_str).unwrap_or_default();
        let same = match steam {
            Some(id) => text("shop") == "steam" && text("objectId") == id.to_string(),
            None => text("title") == title,
        };
        (same && !text("iconUrl").is_empty()).then(|| text("iconUrl").to_string())
    });
    own.or_else(|| {
        steam.map(|id| {
            format!("https://shared.steamstatic.com/store_item_assets/steam/apps/{id}/library_600x900.jpg")
        })
    })
}

fn small(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_size(px(theme::SMALL_SIZE))
        .text_color(hex(theme::SUBTLE))
        .child(text.into())
}

fn card() -> gpui::Div {
    div()
        .p(px(16.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme::border())
        .bg(hex(theme::DARK_BACKGROUND))
}

/// Picks folders or files, and adds them to the game's save.
fn pick_places(game: String, known: Vec<PathBuf>, files: bool) {
    // the texts are the UI thread's
    let title = app::tr_string(if files {
        "hub_saves.choose_files"
    } else {
        "hub_saves.choose_folder"
    });
    ui_thread::spawn(
        "save-places",
        move || {
            let dialog = FileDialog::new().set_title(title);
            if files {
                dialog.pick_files()
            } else {
                dialog.pick_folders()
            }
        },
        move |picked, _| {
            let Some(picked) = picked.filter(|p| !p.is_empty()) else {
                return;
            };
            let mut all = known;
            all.extend(picked);
            all.dedup();
            hub_sync::set_folders(game, all);
        },
    );
}

/// The client file from Downloads, or the one the user picks.
fn sign_in() {
    let title = app::tr_string("hub_saves.choose_client");
    ui_thread::spawn(
        "google-client",
        move || {
            Session::find_client().or_else(|| {
                FileDialog::new()
                    .set_title(title)
                    .add_filter("JSON", &["json"])
                    .pick_file()
            })
        },
        |file, _| {
            if let Some(file) = file {
                hub_sync::connect(file);
            }
        },
    );
}

/// The saves of a Ludusavi backup, for the games that have none.
fn ask_import(only: Option<String>, cx: &mut App) {
    let one = only.is_some();
    modal::confirm(
        Confirm::new(
            t("import"),
            t(if one {
                "import_one_text"
            } else {
                "import_text"
            }),
            t("import_choose"),
            t("cancel"),
            false,
            move |_, _| {
                let title = app::tr_string("hub_saves.import_choose");
                let only = only.clone();
                ui_thread::spawn(
                    "import-saves",
                    move || {
                        FileDialog::new()
                            .set_title(title)
                            .add_filter("Zip", &["zip"])
                            .pick_file()
                    },
                    move |file, cx| {
                        let Some(file) = file else { return };
                        toast::success(t("import_working"), cx);
                        ui_thread::spawn(
                            "import-saves",
                            move || hub_sync::import(&file, only.as_deref()),
                            move |done, cx| match done {
                                Ok(done) if one => {
                                    let text = if !done.added.is_empty() {
                                        "import_one_done"
                                    } else if !done.kept.is_empty() {
                                        "import_one_known"
                                    } else {
                                        "import_one_empty"
                                    };
                                    toast::success(t(text), cx);
                                }
                                Ok(done) => toast::success(
                                    tr_with(
                                        "hub_saves.import_done",
                                        &[
                                            ("added", done.added.len().to_string().into()),
                                            ("kept", done.kept.len().to_string().into()),
                                        ],
                                    ),
                                    cx,
                                ),
                                Err(error) => toast::error(hub_sync::explain(&error), cx),
                            },
                        );
                    },
                );
            },
        ),
        cx,
    );
}

/// The sources, the library and the debrid accounts go to the other device.
fn ask_setup(cx: &mut App) {
    modal::confirm(
        Confirm::new(
            t("setup_send"),
            t("setup_description"),
            t("setup_confirm"),
            t("cancel"),
            false,
            |_, _| {
                crate::ui_thread::spawn(
                    "send-setup",
                    hub_sync::send_setup,
                    |done, cx| match done {
                        Ok((sources, games)) => toast::success(
                            tr_with(
                                "hub_saves.setup_sent",
                                &[
                                    ("sources", sources.to_string().into()),
                                    ("games", games.to_string().into()),
                                ],
                            ),
                            cx,
                        ),
                        Err(error) => toast::error(hub_sync::explain(&error), cx),
                    },
                );
            },
        ),
        cx,
    );
}

impl SavesPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let weak = cx.entity().downgrade();
        PAGE.with(|p| *p.borrow_mut() = Some(weak));
        SavesPage {
            scroll: ScrollArea::new(),
            filter: "all".into(),
            icons: HashMap::new(),
            details: None,
        }
    }

    /// The page is shown.
    pub fn on_enter(&mut self) {
        self.filter = "all".into();
        hub_sync::refresh();
    }

    fn icon(&mut self, title: &str, steam: Option<u64>, cx: &mut Context<Self>) -> AnyElement {
        let key = steam.map_or_else(|| title.to_string(), |id| id.to_string());
        if !self.icons.contains_key(&key) {
            self.icons.insert(key.clone(), None);
            if let Some(url) = icon_url(title, steam) {
                let (weak, key) = (cx.entity().downgrade(), key.clone());
                crate::images::load_square(url, ICON as u32, cx, move |image, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        page.icons.insert(key, Some(image));
                        cx.notify();
                    });
                });
            }
        }
        let frame = div()
            .size(px(ICON))
            .flex_none()
            .rounded(px(6.))
            .overflow_hidden()
            .bg(white(0.06))
            .flex()
            .items_center()
            .justify_center();
        match self.icons.get(&key).cloned().flatten() {
            Some(image) => frame.child(img(image).size_full()).into_any_element(),
            None => frame
                .child(
                    svg()
                        .path(icon("device-desktop-20"))
                        .size(px(20.))
                        .text_color(hex(theme::SUBTLE)),
                )
                .into_any_element(),
        }
    }

    fn open_details(&mut self, game: &GameStatus, cx: &mut Context<Self>) {
        self.open(game.game.clone(), game.system.clone(), cx);
    }

    fn open(&mut self, game: String, system: String, cx: &mut Context<Self>) {
        self.details = Some(Details {
            game,
            system,
            anim: ModalAnim::opening(),
        });
        cx.notify();
    }

    fn close_details(&mut self, cx: &mut Context<Self>) {
        if let Some(details) = self.details.as_mut() {
            details.anim.close();
        }
        cx.notify();
    }

    fn header(&self, view: &View, cx: &mut Context<Self>) -> AnyElement {
        let working = view.work.is_some();
        let actions = view.connected.then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(div().text_color(hex(theme::BODY)).child(t("auto")))
                        .child(
                            switch("saves-auto", view.auto, false)
                                .on_click(|_, _, _| hub_sync::set_auto(!hub_sync::view().auto)),
                        ),
                )
                .child(
                    button("saves-import", ButtonTheme::Outline)
                        .label(t("import"))
                        .on_click(|_, _, cx| ask_import(None, cx)),
                )
                .child(
                    button("saves-setup", ButtonTheme::Outline)
                        .label(t("setup_send"))
                        .on_click(|_, _, cx| ask_setup(cx)),
                )
                .child(
                    button("saves-sync", ButtonTheme::Primary)
                        .disabled(working)
                        .glyph("sync", 16.)
                        .label(t(match view.work {
                            Some(Work::Scanning) => "scanning",
                            Some(Work::Syncing) => "syncing",
                            None => "sync_now",
                        }))
                        .on_click(cx.listener(|_, _, _, _| hub_sync::sync_now())),
                )
        });
        div()
            .flex()
            .items_center()
            .gap(px(16.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(21.))
                            .font_weight(FontWeight::BOLD)
                            .child(t("title")),
                    )
                    .child(div().text_color(hex(theme::BODY)).child(t("description"))),
            )
            .children(actions)
            .into_any_element()
    }

    fn sign_in_card(&self, view: &View, cx: &mut Context<Self>) -> AnyElement {
        let step = |number: &'static str, key: &str| {
            div()
                .flex()
                .gap(px(8.))
                .child(
                    div()
                        .w(px(16.))
                        .flex_none()
                        .text_color(hex(theme::SUBTLE))
                        .child(number),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(hex(theme::BODY))
                        .child(t(key)),
                )
        };
        card()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::BOLD)
                    .child(t("sign_in_title")),
            )
            .child(
                div()
                    .text_color(hex(theme::BODY))
                    .child(t("sign_in_description")),
            )
            .child(step("1.", "step_api"))
            .child(step("2.", "step_publish"))
            .child(step("3.", "step_client"))
            .child(step("4.", "step_sign_in"))
            .child(
                div()
                    .pt(px(8.))
                    .flex()
                    .gap(px(8.))
                    .child(
                        button("saves-connect", ButtonTheme::Primary)
                            .disabled(view.signing_in)
                            .glyph("cloud", 16.)
                            .label(t(if view.signing_in {
                                "signing_in"
                            } else {
                                "sign_in"
                            }))
                            .on_click(cx.listener(|_, _, _, _| sign_in())),
                    )
                    .child(
                        button("saves-console", ButtonTheme::Outline)
                            .glyph("link-external", 16.)
                            .label(t("open_console"))
                            .on_click(cx.listener(|_, _, _, _| {
                                crate::services::checkout::open_external(CONSOLE)
                            })),
                    )
                    .child(
                        button("saves-guide", ButtonTheme::Outline)
                            .glyph("question", 16.)
                            .label(t("guide"))
                            .on_click(cx.listener(|_, _, _, _| {
                                crate::services::checkout::open_external(GUIDE)
                            })),
                    ),
            )
            .children(view.error.as_deref().map(|e| {
                div()
                    .text_color(hex(theme::ERROR))
                    .child(hub_sync::explain(e))
            }))
            .into_any_element()
    }

    fn progress(&self, live: &Live) -> AnyElement {
        let text = match live.phase {
            Phase::Checking => t("live_checking"),
            Phase::Scanning | Phase::Done => t("live_scanning"),
            Phase::Uploading | Phase::Downloading => tr_with(
                if live.phase == Phase::Uploading {
                    "hub_saves.live_uploading"
                } else {
                    "hub_saves.live_downloading"
                },
                &[
                    ("done", (live.done + 1).to_string().into()),
                    ("total", live.total.to_string().into()),
                    ("game", live.title.clone().into()),
                    ("files", live.files.to_string().into()),
                    ("size", crate::data::format_bytes(live.size as f64).into()),
                ],
            ),
        };
        let part = live.done as f32 / live.total.max(1) as f32;
        card()
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().truncate().child(text))
            .child(
                div()
                    .h(px(4.))
                    .w_full()
                    .rounded_full()
                    .bg(white(0.1))
                    .child(
                        div()
                            .h_full()
                            .w(relative(part))
                            .rounded_full()
                            .bg(hex(theme::BRAND_TEAL)),
                    ),
            )
            .into_any_element()
    }

    fn summary(&self, view: &View, cx: &mut Context<Self>) -> AnyElement {
        let empty = Outcome::default();
        let outcome = view.outcome.as_deref().unwrap_or(&empty);
        let number = |label: SharedString, value: SharedString, color: Rgba| {
            card()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(small(label))
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(color)
                        .child(value),
                )
        };
        let count =
            |f: &dyn Fn(Status) -> bool| outcome.games.iter().filter(|g| f(g.status)).count();
        let waiting = count(&needs_user)
            + outcome
                .without_saves
                .iter()
                .filter(|g| !g.suggested.is_empty())
                .count();
        let plain = hex(theme::MUTED);
        div()
            .flex()
            .gap(px(8.))
            .child(number(
                t("with_saves"),
                outcome.games.len().to_string().into(),
                plain,
            ))
            .child(number(
                t("up_to_date"),
                count(&|s| s == Status::Synced).to_string().into(),
                plain,
            ))
            .child(number(
                t("need_you"),
                waiting.to_string().into(),
                if waiting > 0 {
                    hex(theme::WARNING)
                } else {
                    plain
                },
            ))
            .child(number(t("last_sync"), ago(outcome.last_sync_ms), plain))
            .child(
                card()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(small("Google Drive"))
                    .child(
                        div()
                            .id("saves-disconnect")
                            .cursor_pointer()
                            .text_color(hex(theme::BODY))
                            .hover(|s| s.text_color(hex(theme::MUTED)))
                            .child(t("sign_out"))
                            .on_click(cx.listener(|_, _, _, cx| {
                                modal::confirm(
                                    Confirm::new(
                                        t("sign_out"),
                                        t("sign_out_description"),
                                        t("sign_out"),
                                        t("cancel"),
                                        true,
                                        |_, _| hub_sync::disconnect(),
                                    ),
                                    cx,
                                );
                            })),
                    ),
            )
            .into_any_element()
    }

    fn row(&mut self, index: usize, game: &GameStatus, cx: &mut Context<Self>) -> AnyElement {
        let (status, color) = status_text(game.status);
        let art = self.icon(&game.title, game.steam_id, cx);
        let message = game.message.as_deref().map(hub_sync::explain);
        let detail: SharedString = if game.local_files > 0 {
            format!(
                "{} · {}",
                ago(game.local_modified_ms),
                crate::data::format_bytes(game.local_size as f64)
            )
            .into()
        } else {
            game.versions
                .first()
                .map(|v| format!("{} · #{:.8} · {}", v.device, v.id, ago(v.created_ms)).into())
                .unwrap_or_default()
        };
        let label = match game.status {
            Status::Conflict => t("resolve"),
            Status::NeedsConfirmation => t("check"),
            Status::LocalMissing => t("bring_back"),
            _ => t("details"),
        };
        let theme_of = if needs_user(game.status) {
            ButtonTheme::Primary
        } else {
            ButtonTheme::Outline
        };
        let path = game
            .places
            .first()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let opened = game.clone();
        card()
            .p(px(12.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(art)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .child(game.title.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(div().size(px(8.)).flex_none().rounded_full().bg(color))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(theme::HINT_SIZE))
                                    .text_color(hex(theme::BODY))
                                    .child(match message {
                                        Some(message) => format!("{status}: {message}").into(),
                                        None => status,
                                    }),
                            ),
                    )
                    .when(!path.is_empty(), |d| d.child(small(path).truncate())),
            )
            .child(small(detail).flex_none())
            .child(
                button(("saves-open", index), theme_of)
                    .label(label)
                    .on_click(cx.listener(move |page: &mut SavesPage, _, _, cx| {
                        page.open_details(&opened, cx)
                    })),
            )
            .into_any_element()
    }

    /// Saves in a place the game list names, of games that aren't installed
    /// or came from elsewhere: right nearly always, and the user says so once.
    fn confirm_all(&self, games: Vec<String>, cx: &mut Context<Self>) -> AnyElement {
        let count = [("count", games.len().to_string().into())];
        card()
            .p(px(12.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(hex(theme::BODY))
                    .child(tr_with("hub_saves.confirm_all_description", &count)),
            )
            .child(
                button("saves-confirm-all", ButtonTheme::Primary)
                    .glyph("check", 16.)
                    .label(tr_with("hub_saves.confirm_all", &count))
                    .on_click(cx.listener(move |_, _, _, _| hub_sync::confirm_all(games.clone()))),
            )
            .into_any_element()
    }

    fn missing_row(&mut self, index: usize, game: &Missing, cx: &mut Context<Self>) -> AnyElement {
        let art = self.icon(&game.title, game.steam_id, cx);
        let id = game.game.clone();
        card()
            .p(px(12.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(art)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .child(game.title.clone()),
                    )
                    .child(small(t(if game.in_registry {
                        "in_registry"
                    } else if !game.suggested.is_empty() {
                        "suggested"
                    } else {
                        "no_save_found"
                    }))),
            )
            .child(
                button(
                    ("saves-pick", index),
                    if game.suggested.is_empty() {
                        ButtonTheme::Outline
                    } else {
                        ButtonTheme::Primary
                    },
                )
                .label(t(if game.suggested.is_empty() {
                    "find_place"
                } else {
                    "check"
                }))
                .on_click(cx.listener(move |page: &mut SavesPage, _, _, cx| {
                    page.open(id.clone(), String::new(), cx)
                })),
            )
            .into_any_element()
    }

    fn version_row(
        &self,
        index: usize,
        game: &GameStatus,
        version: Option<&VersionInfo>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (device, time, files, size, newest) = match version {
            Some(v) => (
                format!("{} · #{:.8}", v.device, v.id).into(),
                v.created_ms,
                v.files,
                v.size,
                v.newest,
            ),
            None => (
                t("this_device"),
                game.local_modified_ms,
                game.local_files,
                game.local_size,
                false,
            ),
        };
        let (id, system, title) = (game.game.clone(), game.system.clone(), game.title.clone());
        let chosen = version.map(|v| v.id.clone());
        // the save here is the newest already: nothing to choose
        let same = game.status == Status::Synced && newest;
        div()
            .py(px(8.))
            .flex()
            .items_center()
            .gap(px(12.))
            .border_b_1()
            .border_color(theme::border())
            .child(
                svg()
                    .path(icon(if version.is_some() {
                        "cloud"
                    } else {
                        "device-desktop"
                    }))
                    .size(px(16.))
                    .flex_none()
                    .text_color(hex(theme::SUBTLE)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(div().truncate().child(device))
                            .when(newest, |d| {
                                d.child(small(t("newest")).text_color(hex(theme::BRAND_TEAL)))
                            }),
                    )
                    .child(small(format!(
                        "{} · {} · {}",
                        ago(time),
                        tr_with(
                            "hub_saves.file_count",
                            &[("count", files.to_string().into())]
                        ),
                        crate::data::format_bytes(size as f64)
                    ))),
            )
            .when_some(version, |d, source| {
                let origin=source.id.clone();
                let who=source.device.clone();
                let game_id=id.clone();
                let os=system.clone();
                d.child(button(("saves-learn",index),ButtonTheme::Outline).label("Học vị trí").on_click(cx.listener(move|_,_,_,cx|{
                    let (game_id,os,origin)=(game_id.clone(),os.clone(),origin.clone());
                    let weak=cx.entity().downgrade();
                    modal::confirm(Confirm::new("Học vị trí save".into(),format!("Nguồn: {who}. Đóng game trước. Tự đồng bộ sẽ tắt cho mọi game đến khi bạn bật lại.").into(),"Bắt đầu dò".into(),t("cancel"),false,move|_,cx|{
                        hub_sync::learn(game_id,os,origin);
                        let _=weak.update(cx,|p,cx|p.close_details(cx));
                    }),cx);
                })))
            })
            .when(!same, |d| {
                d.child(
                    button(("saves-use", index), ButtonTheme::Outline)
                        .label(t("use_this"))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            let (id, system, chosen) = (id.clone(), system.clone(), chosen.clone());
                            let description = t(if chosen.is_some() {
                                "use_version_description"
                            } else {
                                "use_local_description"
                            });
                            let weak = cx.entity().downgrade();
                            modal::confirm(
                                Confirm::new(
                                    title.clone().into(),
                                    description,
                                    t("use_this"),
                                    t("cancel"),
                                    false,
                                    move |_, cx| {
                                        hub_sync::choose(id, system, chosen);
                                        let _ = weak.update(cx, |p, cx| p.close_details(cx));
                                    },
                                ),
                                cx,
                            );
                        })),
                )
            })
            .into_any_element()
    }

    /// Where a game's save is: any number of folders and files.
    fn places_editor(
        &self,
        game: &str,
        paths: &[PathBuf],
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut rows = vec![
            div()
                .pt(px(12.))
                .font_weight(FontWeight::BOLD)
                .child(t("places"))
                .into_any_element(),
        ];
        for (i, path) in paths.iter().enumerate() {
            let rest: Vec<PathBuf> = paths.iter().filter(|p| *p != path).cloned().collect();
            let (opened, id) = (path.clone(), game.to_string());
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        svg()
                            .path(icon(if path.is_file() {
                                "file"
                            } else {
                                "file-directory"
                            }))
                            .size(px(16.))
                            .flex_none()
                            .text_color(hex(theme::SUBTLE)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(small(path.display().to_string()).truncate()),
                    )
                    .child(
                        button(("saves-place-open", i), ButtonTheme::Outline)
                            .label(t("open"))
                            .on_click(cx.listener(move |_, _, _, _| {
                                let folder = if opened.is_file() {
                                    opened.parent().unwrap_or(&opened)
                                } else {
                                    &opened
                                };
                                hydra_launch::open_folder(&folder.to_string_lossy());
                            })),
                    )
                    .child(
                        button(("saves-place-remove", i), ButtonTheme::Outline)
                            .label(t("remove"))
                            .on_click(cx.listener(move |_, _, _, _| {
                                hub_sync::set_folders(id.clone(), rest.clone())
                            })),
                    )
                    .into_any_element(),
            );
        }
        let (folder_id, file_id) = (game.to_string(), game.to_string());
        let (find_id, auto_id) = (game.to_string(), game.to_string());
        let (folder_known, file_known) = (paths.to_vec(), paths.to_vec());
        rows.push(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .child(
                    button("saves-add-folder", ButtonTheme::Outline)
                        .glyph("file-directory", 16.)
                        .label(t("add_folder"))
                        .on_click(cx.listener(move |_, _, _, _| {
                            pick_places(folder_id.clone(), folder_known.clone(), false)
                        })),
                )
                .child(
                    button("saves-add-file", ButtonTheme::Outline)
                        .glyph("file", 16.)
                        .label(t("add_file"))
                        .on_click(cx.listener(move |_, _, _, _| {
                            pick_places(file_id.clone(), file_known.clone(), true)
                        })),
                )
                .child(
                    button("saves-find", ButtonTheme::Outline)
                        .glyph("search", 16.)
                        .label(t("find_playing"))
                        .on_click(cx.listener(move |page: &mut SavesPage, _, _, cx| {
                            hub_sync::find(find_id.clone());
                            page.close_details(cx);
                        })),
                )
                .when(!paths.is_empty(), |d| {
                    d.child(
                        button("saves-reset", ButtonTheme::Outline)
                            .glyph("sync", 16.)
                            .label(t("find_again"))
                            .on_click(cx.listener(move |_, _, _, _| {
                                hub_sync::set_folders(auto_id.clone(), Vec::new())
                            })),
                    )
                })
                .into_any_element(),
        );
        rows
    }

    /// The search while playing: what to do now, and what was found.
    fn finding(&self, now: &Finding, cx: &mut Context<Self>) -> AnyElement {
        let (title, text, color) = match now.step {
            Step::Preparing => ("find_preparing", "find_preparing_text", theme::BRAND_TEAL),
            Step::Waiting => ("find_waiting_title", "find_waiting_text", theme::BRAND_TEAL),
            Step::Playing => ("find_playing_title", "find_playing_text", theme::BRAND_TEAL),
            Step::Found if now.running => ("find_found_title", "find_found_text", theme::SUCCESS),
            Step::Found => ("find_found_title", "find_closed_text", theme::SUCCESS),
            Step::Nothing => ("find_nothing_title", "find_nothing_text", theme::WARNING),
            Step::Stopped => ("find_stopped", "find_nothing_text", theme::SUBTLE),
        };
        let mut rows = Vec::new();
        for (i, place) in now.places.iter().enumerate() {
            let (game, path) = (now.game.clone(), place.path.clone());
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(place.path.display().to_string()))
                            .child(small(place.files.join(", ")).truncate()),
                    )
                    .child(
                        button(
                            ("saves-found", i),
                            if place.likely {
                                ButtonTheme::Primary
                            } else {
                                ButtonTheme::Outline
                            },
                        )
                        .label(t("use_place"))
                        .on_click(cx.listener(move |_, _, _, _| {
                            hub_sync::set_folders(game.clone(), vec![path.clone()]);
                            hub_sync::stop_finding();
                        })),
                    ),
            );
        }
        let ended = matches!(now.step, Step::Nothing | Step::Stopped);
        let id = now.game.clone();
        card()
            .border_color(hex(color))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(color))
                                    .child(if now.title.is_empty() {
                                        t(title)
                                    } else {
                                        format!("{}: {}", now.title, t(title)).into()
                                    }),
                            )
                            .child(div().text_color(hex(theme::BODY)).child(t(text))),
                    )
                    .when(ended && !id.is_empty(), |d| {
                        d.child(
                            button("saves-find-manual", ButtonTheme::Primary)
                                .label(t("choose_self"))
                                .on_click(cx.listener(move |page: &mut SavesPage, _, _, cx| {
                                    page.open(id.clone(), String::new(), cx);
                                })),
                        )
                    })
                    .child(
                        button("saves-find-stop", ButtonTheme::Outline)
                            .label(t(if ended || now.step == Step::Found {
                                "close"
                            } else {
                                "stop"
                            }))
                            .on_click(cx.listener(|_, _, _, _| hub_sync::stop_finding())),
                    ),
            )
            .children(rows)
            .into_any_element()
    }

    fn unknown_row(&self, index: usize, save: &Unknown, cx: &mut Context<Self>) -> AnyElement {
        let id = save.path.display().to_string();
        let title = match &save.maybe {
            Some(game) => tr_with(
                "hub_saves.maybe",
                &[
                    ("name", save.name.clone().into()),
                    ("game", game.clone().into()),
                ],
            ),
            None => save.name.clone().into(),
        };
        card()
            .p(px(12.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_weight(FontWeight::BOLD).child(title))
                    .child(small(id.clone()).truncate()),
            )
            .child(
                small(format!(
                    "{} · {}",
                    ago(save.modified_ms),
                    crate::data::format_bytes(save.size as f64)
                ))
                .flex_none(),
            )
            .child(
                button(("saves-unknown", index), ButtonTheme::Outline)
                    .label(t("which_game"))
                    .on_click(cx.listener(move |page: &mut SavesPage, _, _, cx| {
                        page.open(id.clone(), UNKNOWN.into(), cx)
                    })),
            )
            .into_any_element()
    }

    /// Of which game a save is: the user says.
    fn unknown_body(
        &self,
        save: &Unknown,
        outcome: &Outcome,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut games: Vec<(String, String, Vec<PathBuf>)> = outcome
            .without_saves
            .iter()
            .map(|g| (g.title.clone(), g.game.clone(), Vec::new()))
            .chain(
                outcome
                    .games
                    .iter()
                    .map(|g| (g.title.clone(), g.game.clone(), g.places.clone())),
            )
            .collect();
        games.sort_by_key(|g| (save.maybe.as_ref() != Some(&g.0), g.0.to_lowercase()));
        games.dedup_by(|a, b| a.1 == b.1);
        let mut rows = vec![
            small(save.path.display().to_string()).into_any_element(),
            div()
                .text_color(hex(theme::BODY))
                .child(t("which_game_text"))
                .into_any_element(),
        ];
        for (i, (title, game, mut paths)) in games.into_iter().enumerate() {
            paths.push(save.path.clone());
            rows.push(
                button(("saves-assign", i), ButtonTheme::Outline)
                    .label(title)
                    .on_click(cx.listener(move |page: &mut SavesPage, _, _, cx| {
                        hub_sync::set_folders(game.clone(), paths.clone());
                        page.close_details(cx);
                    }))
                    .into_any_element(),
            );
        }
        rows
    }

    /// A game without a known save: what changed while it ran, and the ways
    /// to say where it is.
    fn missing_body(&self, game: &Missing, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = vec![
            div()
                .text_color(hex(theme::BODY))
                .child(t(if game.in_registry {
                    "in_registry"
                } else if game.suggested.is_empty() {
                    "find_help"
                } else {
                    "suggested_text"
                }))
                .into_any_element(),
        ];
        for (i, path) in game.suggested.iter().enumerate() {
            let (id, chosen) = (game.game.clone(), path.clone());
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(path.display().to_string()),
                    )
                    .child(
                        button(("saves-suggested", i), ButtonTheme::Primary)
                            .label(t("use_place"))
                            .on_click(cx.listener(move |page: &mut SavesPage, _, _, cx| {
                                hub_sync::set_folders(id.clone(), vec![chosen.clone()]);
                                page.close_details(cx);
                            })),
                    )
                    .into_any_element(),
            );
        }
        rows.extend(self.places_editor(&game.game, &[], cx));
        rows
    }

    /// The saves of one game in several Wine prefixes.
    fn copy_rows(&self, game: &GameStatus, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if game.copies.len() < 2 {
            return Vec::new();
        }
        let mut rows = vec![
            div()
                .pt(px(12.))
                .font_weight(FontWeight::BOLD)
                .child(tr_with(
                    "hub_saves.copies",
                    &[("count", game.copies.len().to_string().into())],
                ))
                .into_any_element(),
        ];
        for (i, copy) in game.copies.iter().enumerate() {
            let (id, prefix) = (game.game.clone(), copy.prefix.clone());
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(small(copy.prefix.display().to_string()).truncate())
                            .child(small(format!(
                                "{} · {}",
                                ago(copy.modified_ms),
                                crate::data::format_bytes(copy.size as f64)
                            ))),
                    )
                    .child(
                        button(("saves-copy", i), ButtonTheme::Outline)
                            .disabled(copy.used)
                            .label(t(if copy.used { "in_use" } else { "use_this" }))
                            .on_click(cx.listener(move |_, _, _, _| {
                                hub_sync::use_copy(id.clone(), prefix.clone())
                            })),
                    )
                    .into_any_element(),
            );
        }
        rows
    }

    /// Where the save is, and what became of it on this device.
    /// The other places of the game here: those with the same save, and those
    /// with one of their own.
    fn together_rows(&self, game: &GameStatus) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if !game.together.is_empty() {
            let count = (game.together.len() + 1).to_string();
            out.push(
                small(tr_with("hub_saves.together", &[("count", count.into())])).into_any_element(),
            );
        }
        if !game.parted.is_empty() {
            out.push(small(t("parted")).into_any_element());
            for path in &game.parted {
                out.push(small(path.display().to_string()).into_any_element());
            }
            let own = game.game.clone();
            out.push(
                div()
                    .flex()
                    .child(
                        button("saves-share", ButtonTheme::Outline)
                            .label(t("share"))
                            .on_click(move |_, _, _| hub_sync::share(own.clone())),
                    )
                    .into_any_element(),
            );
        }
        out
    }

    fn trace_rows(&self, game: &GameStatus, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = vec![
            div()
                .pt(px(12.))
                .font_weight(FontWeight::BOLD)
                .child(t("track"))
                .into_any_element(),
        ];
        if let Some(place) = game.places.first() {
            let place = place.display().to_string();
            rows.push(
                small(tr_with("hub_saves.track_place", &[("place", place.into())]))
                    .into_any_element(),
            );
        }
        if let Some(id) = game.account.clone() {
            rows.push(
                small(tr_with("hub_saves.track_id", &[("id", id.into())])).into_any_element(),
            );
        }
        let traces = hub_sync::traces(&game.game);
        if traces.is_empty() {
            rows.push(small(t("track_none")).into_any_element());
        }
        for (i, entry) in traces.into_iter().take(12).enumerate() {
            let text = format!("{}: {}", ago(entry.at_ms), hub_sync::describe(&entry));
            let id = game.game.clone();
            let action = match (entry.backup.clone(), entry.what) {
                (Some(backup), _) => Some(
                    button(("saves-back", i), ButtonTheme::Outline)
                        .label(t("track_back"))
                        .on_click(cx.listener(move |page: &mut SavesPage, _, _, cx| {
                            hub_sync::take_back(id.clone(), backup.clone());
                            page.close_details(cx);
                        })),
                ),
                (None, hub_sync::What::Unsure) => {
                    let place = std::path::PathBuf::from(&entry.to);
                    Some(
                        button(("saves-accept", i), ButtonTheme::Outline)
                            .label(t("track_accept"))
                            .on_click(cx.listener(move |page: &mut SavesPage, _, _, cx| {
                                hub_sync::set_folders(id.clone(), vec![place.clone()]);
                                page.close_details(cx);
                            })),
                    )
                }
                _ => None,
            };
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_1().min_w_0().child(small(text)))
                    .children(action)
                    .into_any_element(),
            );
        }
        rows
    }

    fn details_frame(
        &self,
        title: SharedString,
        body: AnyElement,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let details = self.details.as_ref()?;
        let weak = cx.entity().downgrade();
        Some(crate::overlay::window_layer(
            window,
            crate::overlay::priority::MODAL,
            modal_frame(
                "save-details",
                ModalSpec {
                    title,
                    description: None,
                    large: false,
                    no_padding: false,
                    count: None,
                },
                &details.anim,
                now,
                body,
                move |_, cx| {
                    let _ = weak.update(cx, |page, cx| page.close_details(cx));
                },
            ),
        ))
    }

    fn render_details(
        &mut self,
        view: &View,
        now: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.details.as_ref().is_some_and(|d| d.anim.done(now)) {
            self.details = None;
        }
        let details = self.details.as_ref()?;
        if details.anim.running(now) {
            window.request_animation_frame();
        }
        let outcome = view.outcome.clone()?;
        let column = |rows: Vec<AnyElement>| {
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(8.))
                .children(rows)
                .into_any_element()
        };
        if details.system == UNKNOWN {
            let save = outcome
                .unknown
                .iter()
                .find(|u| u.path.display().to_string() == details.game)?;
            let body = column(self.unknown_body(save, &outcome, cx));
            return self.details_frame(save.name.clone().into(), body, now, window, cx);
        }
        if let Some(game) = outcome
            .without_saves
            .iter()
            .find(|g| g.game == details.game)
        {
            let body = column(self.missing_body(game, cx));
            return self.details_frame(game.title.clone().into(), body, now, window, cx);
        }
        // a game just given its folder is among the others now
        let game = outcome.games.iter().find(|g| {
            g.game == details.game && (details.system.is_empty() || g.system == details.system)
        })?;
        let (status, color) = status_text(game.status);
        let unlinked = matches!(game.status, Status::NeedsConfirmation | Status::Ignored);
        let mut rows = Vec::new();
        if !unlinked {
            if game.local_files > 0 && game.status != Status::Synced {
                rows.push(self.version_row(0, game, None, cx));
            }
            for (i, version) in game.versions.iter().take(VERSIONS).enumerate() {
                rows.push(self.version_row(i + 1, game, Some(version), cx));
            }
        }
        let (confirm_id, ignore_id) = (game.game.clone(), game.game.clone());
        let backup_id = game.game.clone();
        let places = self.places_editor(&game.game, &game.places, cx);
        let copies = self.copy_rows(game, cx);
        let traces = self.trace_rows(game, cx);
        let actions = div()
            .pt(px(16.))
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .when(unlinked, |d| {
                d.child(
                    button("saves-confirm", ButtonTheme::Primary)
                        .glyph("check", 16.)
                        .label(t("confirm_game"))
                        .on_click(cx.listener(move |page: &mut SavesPage, _, _, cx| {
                            hub_sync::link(confirm_id.clone(), true);
                            page.close_details(cx);
                        })),
                )
            })
            .when(!unlinked, |d| {
                d.child(
                    button("saves-from-backup", ButtonTheme::Outline)
                        .glyph("download", 16.)
                        .label(t("import_one"))
                        .on_click(cx.listener(move |page: &mut SavesPage, _, _, cx| {
                            ask_import(Some(backup_id.clone()), cx);
                            page.close_details(cx);
                        })),
                )
            })
            .when(game.status != Status::Ignored, |d| {
                d.child(
                    button("saves-ignore", ButtonTheme::Outline)
                        .glyph("cloud", 16.)
                        .label(t("ignore"))
                        .on_click(cx.listener(move |page: &mut SavesPage, _, _, cx| {
                            hub_sync::link(ignore_id.clone(), false);
                            page.close_details(cx);
                        })),
                )
            });
        let alternatives = (game.status == Status::Conflict).then(|| {
            div()
                .text_color(hex(theme::BODY))
                .child(t("conflict_description"))
        });
        let body = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(div().size(px(8.)).flex_none().rounded_full().bg(color))
                    .child(match game.message.as_deref() {
                        Some(m) => format!("{status}: {}", hub_sync::explain(m)).into(),
                        None => status,
                    }),
            )
            .children(alternatives)
            .children(rows)
            .children(copies)
            .children(self.together_rows(game))
            .children(traces)
            .children(places)
            .child(actions)
            .into_any_element();
        self.details_frame(game.title.clone().into(), body, now, window, cx)
    }
}

impl Render for SavesPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let view = hub_sync::view();
        let mut content = div()
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(self.header(&view, cx));
        if !view.connected {
            content = content.child(self.sign_in_card(&view, cx));
        } else {
            content = content.child(self.summary(&view, cx));
            if let Some(live) = &view.live {
                content = content.child(self.progress(live));
            }
            if let Some(task) = &view.learning {
                let phase = match view.finding.as_ref() {
                    Some(f) if f.running => "Đang theo dõi. Lưu ở slot trống rồi thoát game.",
                    Some(f) if f.step == Step::Waiting => "Đã sẵn sàng. Bây giờ hãy mở game.",
                    Some(f) if f.step == Step::Nothing => "Chưa thấy tiến độ. Kết thúc để dò lại.",
                    Some(f) if f.step == Step::Found => "Game đã đóng.",
                    Some(_) => "Đang chuẩn bị…",
                    None => "Dò bị gián đoạn. Hãy kết thúc và thử lại.",
                };
                let ready = view
                    .finding
                    .as_ref()
                    .is_some_and(|f| !f.running && f.step == Step::Found);
                let mut panel = card()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(format!(
                        "Học vị trí • {} • Tự đồng bộ đang tắt",
                        view.finding.as_ref().map_or("", |f| f.title.as_str())
                    ))
                    .child(phase)
                    .child(task.message.clone());
                if !task.busy {
                    if let Some(preview) = task.preview.as_ref().filter(|p| !p.changes.is_empty()) {
                        let token = preview.token.clone();
                        let details = task.message.clone();
                        panel = panel.child(
                            button("learn-apply", ButtonTheme::Primary)
                                .label("Sao lưu và chép")
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    let token = token.clone();
                                    modal::confirm(
                                        Confirm::new(
                                            "Đúng người chơi và phiên bản tương thích?".into(),
                                            details.clone().into(),
                                            "Sao lưu và chép".into(),
                                            t("cancel"),
                                            true,
                                            move |_, _| hub_sync::learn_check(Some(token)),
                                        ),
                                        cx,
                                    );
                                })),
                        );
                    } else if ready && task.preview.is_none() {
                        panel = panel.child(
                            button("learn-check", ButtonTheme::Outline)
                                .label("Kiểm tra file")
                                .on_click(cx.listener(|_, _, _, _| hub_sync::learn_check(None))),
                        );
                    }
                    panel = panel.child(
                        button("learn-close", ButtonTheme::Outline)
                            .label("Kết thúc học")
                            .on_click(cx.listener(|_, _, _, _| hub_sync::stop_finding())),
                    );
                }
                content = content.child(panel);
            } else if let Some(finding) = &view.finding {
                content = content.child(self.finding(finding, cx));
            }
            if let Some(error) = view.error.as_ref().filter(|_| view.live.is_none()) {
                content = content.child(
                    div()
                        .text_color(hex(theme::WARNING))
                        .child(hub_sync::explain(error)),
                );
            }
            let option = |key: &'static str| {
                let label = t(&format!("filter_{key}"));
                (SharedString::from(key), label.into_any_element())
            };
            content = content.child(div().flex().child(segmented(
                "saves-filter",
                vec![
                    option("all"),
                    option("waiting"),
                    option("missing"),
                    option("unknown"),
                ],
                &self.filter,
                |page: &mut SavesPage, value, cx| {
                    page.filter = value.to_string().into();
                    cx.notify();
                },
                cx,
            )));
            let outcome = view.outcome.clone();
            let sure: Vec<String> = outcome
                .iter()
                .flat_map(|o| &o.games)
                .filter(|g| {
                    g.status == Status::NeedsConfirmation
                        && g.confidence == Some(Confidence::Medium)
                })
                .map(|g| g.game.clone())
                .collect();
            if self.filter.as_ref() == "waiting" && sure.len() > 1 {
                content = content.child(self.confirm_all(sure, cx));
            }
            let mut rows = Vec::new();
            if let Some(outcome) = &outcome {
                let mut games: Vec<&GameStatus> = outcome
                    .games
                    .iter()
                    .filter(|g| match self.filter.as_ref() {
                        "all" => true,
                        "waiting" => needs_user(g.status),
                        _ => false,
                    })
                    .collect();
                games.sort_by(|a, b| {
                    (order(a.status), a.title.to_lowercase())
                        .cmp(&(order(b.status), b.title.to_lowercase()))
                });
                for (i, game) in games.into_iter().enumerate() {
                    rows.push(self.row(i, game, cx));
                }
                if matches!(self.filter.as_ref(), "waiting") {
                    let suggested = outcome.without_saves.iter().enumerate();
                    for (i, game) in suggested.filter(|(_, g)| !g.suggested.is_empty()) {
                        rows.push(self.missing_row(i, game, cx));
                    }
                }
                if self.filter.as_ref() == "unknown" {
                    for (i, save) in outcome.unknown.iter().take(200).enumerate() {
                        rows.push(self.unknown_row(i, save, cx));
                    }
                }
                if self.filter.as_ref() == "missing" {
                    for (i, game) in outcome.without_saves.iter().enumerate() {
                        rows.push(self.missing_row(i, game, cx));
                    }
                }
            }
            if rows.is_empty() {
                let key = match (&outcome, self.filter.as_ref()) {
                    (None, _) => "scanning",
                    (_, "waiting") => "empty_waiting",
                    (_, "missing") => "empty_missing",
                    (_, "unknown") => "empty_unknown",
                    _ => "empty_all",
                };
                rows.push(
                    card()
                        .text_color(hex(theme::BODY))
                        .child(t(key))
                        .into_any_element(),
                );
            }
            content = content.child(div().flex().flex_col().gap(px(8.)).children(rows));
        }
        let modal = self.render_details(&view, now, window, cx);
        let body = self.scroll.render(now, window, content);
        div()
            .id("saves")
            .size_full()
            .relative()
            .bg(hex(theme::BACKGROUND))
            .map(crate::custom_theme::apply::page_root)
            .text_size(px(theme::BODY_SIZE))
            .line_height(relative(1.362))
            .text_color(hex(theme::MUTED))
            .on_scroll_wheel(cx.listener(|page: &mut SavesPage, ev, _, cx| {
                if page.scroll.wheel(ev) {
                    cx.notify();
                }
            }))
            .child(body)
            .children(modal)
    }
}
