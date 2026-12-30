//! pages/patches: the translations the user installed on this PC, and which
//! of them to send to the other device. Nothing is sent without a click.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use ::hub_sync::patches::{self, Found, Moving, Package, Target};
use chrono::{Local, TimeZone};
use gpui::{
    AnyElement, App, Context, EventEmitter, FontWeight, IntoElement, ParentElement, Render,
    RenderImage, SharedString, Styled, WeakEntity, Window, div, img, prelude::*, px, relative, svg,
};

use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::modal::{self, Confirm};
use crate::components::{ButtonTheme, ScrollArea, button, toast};
use crate::nav::NavEvent;
use crate::services::file_dialog::FileDialog;
use crate::services::hub_sync;
use crate::theme::{self, hex, white};
use crate::ui_thread;

const ICON: f32 = 40.0;
/// Files shown one by one, to leave some out.
const LISTED: usize = 80;

thread_local! {
    static PAGE: RefCell<Option<WeakEntity<PatchesPage>>> = const { RefCell::new(None) };
}

fn with_page(cx: &mut App, change: impl FnOnce(&mut PatchesPage, &mut Context<PatchesPage>)) {
    if let Some(page) = PAGE.with(|p| p.borrow().clone()) {
        let _ = page.update(cx, |page, cx| {
            change(page, cx);
            cx.notify();
        });
    }
}

/// The game being worked on.
struct Open {
    target: Target,
    /// The files were remembered before the installer.
    remembered: bool,
    working: bool,
    found: Option<Found>,
    group: usize,
    left_out: HashSet<String>,
}

#[derive(Default)]
struct Drive {
    packages: Vec<Package>,
    free: Option<u64>,
    error: Option<String>,
}

pub struct PatchesPage {
    scroll: ScrollArea,
    targets: Option<Vec<Target>>,
    drive: Option<Drive>,
    open: Option<Open>,
    /// What is being sent, and how far.
    moving: Option<(String, Moving)>,
    icons: HashMap<String, Option<Arc<RenderImage>>>,
}

impl EventEmitter<NavEvent> for PatchesPage {}

fn t(key: &str) -> SharedString {
    tr(&format!("hub_patches.{key}"))
}

fn with(key: &str, values: &[(&str, SharedString)]) -> SharedString {
    let values: Vec<_> = values
        .iter()
        .map(|(k, v)| (*k, v.to_string().into()))
        .collect();
    tr_with(&format!("hub_patches.{key}"), &values)
}

fn bytes(size: u64) -> SharedString {
    crate::data::format_bytes(size as f64).into()
}

fn when(ms: u64) -> SharedString {
    Local
        .timestamp_millis_opt(ms as i64)
        .single()
        .map_or_else(String::new, |t| t.format("%H:%M %d/%m/%Y").to_string())
        .into()
}

fn explain(error: &str) -> SharedString {
    let numbers = |text: &str| {
        let mut parts = text.split_whitespace().filter_map(|w| w.parse().ok());
        (parts.next().unwrap_or(0), parts.next().unwrap_or(0))
    };
    if let Some(rest) = error.strip_prefix("drive-full:") {
        let (need, free) = numbers(rest);
        return with(
            "error_full",
            &[("need", bytes(need)), ("free", bytes(free))],
        );
    }
    if error.contains("changed while") {
        return t("error_changed");
    }
    hub_sync::explain(error)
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
        .flex()
        .flex_col()
        .gap(px(12.))
}

fn heading(text: SharedString) -> gpui::Div {
    div()
        .text_size(px(16.))
        .font_weight(FontWeight::BOLD)
        .child(text)
}

fn row() -> gpui::Div {
    div().flex().items_center().gap(px(12.))
}

/// Reads the games of this PC and what is in Drive.
fn load() {
    ui_thread::spawn("patches-games", hub_sync::patch_targets, |targets, cx| {
        with_page(cx, |page, _| page.targets = Some(targets));
    });
    ui_thread::spawn(
        "patches-drive",
        || {
            let list = hub_sync::with_drive(|folder, store| {
                Ok((patches::offered(folder, store)?, store.free()?))
            });
            match list {
                Ok((packages, free)) => Drive {
                    packages,
                    free,
                    error: None,
                },
                Err(error) => Drive {
                    error: Some(error),
                    ..Drive::default()
                },
            }
        },
        |drive, cx| with_page(cx, |page, _| page.drive = Some(drive)),
    );
}

/// Looks for the changed files of the open game.
fn look(dir: PathBuf) {
    ui_thread::spawn(
        "patches-look",
        move || {
            let folder = hub_sync::folder().ok_or("no folder")?;
            patches::found(&folder, &dir).map(|found| (dir, found))
        },
        |answer: Result<(PathBuf, Found), String>, cx| {
            let mut problem = None;
            with_page(cx, |page, _| {
                let Some(open) = &mut page.open else { return };
                open.working = false;
                match answer {
                    Ok((dir, found)) if dir == open.target.dir => {
                        open.found = Some(found);
                        open.group = 0;
                        open.left_out.clear();
                    }
                    Ok(_) => {}
                    Err(error) => problem = Some(error),
                }
            });
            if let Some(error) = problem {
                toast::error(explain(&error), cx);
            }
        },
    );
}

fn remember(dir: PathBuf) {
    ui_thread::spawn(
        "patches-remember",
        move || {
            let folder = hub_sync::folder().ok_or("no folder")?;
            patches::remember(&folder, &dir)
        },
        |answer: Result<usize, String>, cx| {
            let fine = answer.is_ok();
            with_page(cx, |page, _| {
                if let Some(open) = &mut page.open {
                    open.working = false;
                    open.remembered |= fine;
                }
            });
            if let Err(error) = answer {
                toast::error(explain(&error), cx);
            }
        },
    );
}

fn send(target: Target, paths: Vec<String>, removed: Vec<String>) {
    std::thread::spawn(move || {
        let title = target.title.clone();
        let mut last: Option<Instant> = None;
        let done = hub_sync::with_drive(|folder, store| {
            patches::send(
                folder,
                store,
                &target,
                &paths,
                &removed,
                &::hub_sync::session::computer_name(),
                &mut |moving| {
                    if last.is_some_and(|t| t.elapsed().as_millis() < 250) {
                        return;
                    }
                    last = Some(Instant::now());
                    let title = title.clone();
                    ui_thread::invoke(move |cx| {
                        with_page(cx, |page, _| page.moving = Some((title, moving)));
                    });
                },
            )
        });
        ui_thread::invoke(move |cx| {
            let fine = done.is_ok();
            with_page(cx, |page, _| {
                page.moving = None;
                if fine {
                    page.open = None;
                    page.drive = None;
                }
            });
            match done {
                Ok(_) => toast::success(t("sent"), cx),
                Err(error) => toast::error(explain(&error), cx),
            }
            load();
        });
    });
}

fn ask_delete(package: &Package, cx: &mut App) {
    let id = package.id.clone();
    modal::confirm(
        Confirm::new(
            package.title.clone().into(),
            t("delete_description"),
            t("delete"),
            t("cancel"),
            true,
            move |_, _| {
                let id = id.clone();
                std::thread::spawn(move || {
                    let done = hub_sync::with_drive(|_, store| patches::delete(store, &id));
                    ui_thread::invoke(move |cx| {
                        if let Err(error) = done {
                            toast::error(explain(&error), cx);
                        }
                        load();
                    });
                });
            },
        ),
        cx,
    );
}

fn pick_folder() {
    let title = app::tr_string("hub_patches.pick_folder");
    ui_thread::spawn(
        "patches-folder",
        move || FileDialog::new().set_title(title).pick_folder(),
        |dir, cx| {
            let Some(dir) = dir else { return };
            let title = dir
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().to_string());
            with_page(cx, |page, _| {
                page.start(Target {
                    title,
                    steam: None,
                    dir,
                });
            });
        },
    );
}

impl PatchesPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let weak = cx.entity().downgrade();
        PAGE.with(|p| *p.borrow_mut() = Some(weak));
        PatchesPage {
            scroll: ScrollArea::new(),
            targets: None,
            drive: None,
            open: None,
            moving: None,
            icons: HashMap::new(),
        }
    }

    pub fn on_enter(&mut self) {
        load();
    }

    fn start(&mut self, target: Target) {
        let remembered =
            hub_sync::folder().is_some_and(|folder| patches::is_remembered(&folder, &target.dir));
        self.open = Some(Open {
            target,
            remembered,
            working: false,
            found: None,
            group: 0,
            left_out: HashSet::new(),
        });
    }

    fn icon(&mut self, title: &str, steam: Option<u64>, cx: &mut Context<Self>) -> AnyElement {
        let key = steam.map_or_else(|| title.to_string(), |id| id.to_string());
        if !self.icons.contains_key(&key) {
            self.icons.insert(key.clone(), None);
            if let Some(url) = super::saves::icon_url(title, steam) {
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
                        .path(icon("gamepad-2"))
                        .size(px(20.))
                        .text_color(hex(theme::SUBTLE)),
                )
                .into_any_element(),
        }
    }

    fn header(&self) -> AnyElement {
        row()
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
            .children(
                self.drive
                    .as_ref()
                    .and_then(|d| d.free)
                    .map(|free| small(with("free", &[("size", bytes(free))])).flex_none()),
            )
            .into_any_element()
    }

    fn sending(&self) -> Option<AnyElement> {
        let (title, moving) = self.moving.as_ref()?;
        let part = moving.done as f32 / moving.total.max(1) as f32;
        let key = if moving.step == "reading" {
            "reading"
        } else {
            "sending"
        };
        Some(
            card()
                .child(heading(with(key, &[("title", title.clone().into())])))
                .child(
                    div()
                        .h(px(6.))
                        .w_full()
                        .rounded_full()
                        .bg(white(0.08))
                        .child(
                            div()
                                .h_full()
                                .w(relative(part.clamp(0.01, 1.)))
                                .rounded_full()
                                .bg(hex(theme::BRAND_TEAL)),
                        ),
                )
                .child(small(with(
                    "progress",
                    &[("done", bytes(moving.done)), ("total", bytes(moving.total))],
                )))
                .into_any_element(),
        )
    }

    fn in_drive(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let drive = self.drive.as_ref()?;
        if let Some(error) = &drive.error {
            let text = explain(error);
            return Some(
                card()
                    .child(div().text_color(hex(theme::WARNING)).child(text))
                    .into_any_element(),
            );
        }
        let packages = drive.packages.clone();
        if packages.is_empty() {
            return None;
        }
        let mut out = card().child(heading(t("in_drive")));
        for (i, package) in packages.into_iter().enumerate() {
            let art = self.icon(&package.title, package.steam, cx);
            let detail = with(
                "package",
                &[
                    ("count", package.files.len().to_string().into()),
                    ("size", bytes(package.size)),
                    ("time", when(package.created_ms)),
                ],
            );
            out = out.child(
                row()
                    .child(art)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::BOLD)
                                    .child(package.title.clone()),
                            )
                            .child(small(detail).truncate()),
                    )
                    .child(
                        button(("patch-delete", i), ButtonTheme::Outline)
                            .label(t("delete"))
                            .on_click(move |_, _, cx| ask_delete(&package, cx)),
                    ),
            );
        }
        Some(out.child(small(t("in_drive_hint"))).into_any_element())
    }

    fn work(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let busy = self.moving.is_some();
        let free = self.drive.as_ref().and_then(|d| d.free);
        let connected = self.drive.as_ref().is_none_or(|d| d.error.is_none());
        let (title, steam, dir) = {
            let target = &self.open.as_ref()?.target;
            (target.title.clone(), target.steam, target.dir.clone())
        };
        let art = self.icon(&title, steam, cx);
        let open = self.open.as_ref()?;
        let disabled = open.working || busy;
        let mut out = card().child(
            row()
                .child(art)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(heading(title.into()))
                        .child(small(dir.display().to_string()).truncate()),
                )
                .child(
                    button("patch-close", ButtonTheme::Outline)
                        .label(t("other_game"))
                        .disabled(busy)
                        .on_click(cx.listener(|page: &mut PatchesPage, _, _, cx| {
                            page.open = None;
                            cx.notify();
                        })),
                ),
        );
        let (before, after) = (dir.clone(), dir);
        let look_button = |theme, label| {
            button("patch-look", theme)
                .glyph("search", 16.)
                .label(label)
                .disabled(disabled)
                .on_click(cx.listener(move |page: &mut PatchesPage, _, _, cx| {
                    if let Some(open) = &mut page.open {
                        open.working = true;
                        look(after.clone());
                    }
                    cx.notify();
                }))
        };
        out = if open.remembered {
            out.child(div().text_color(hex(theme::BODY)).child(t("now_install")))
                .child(row().child(look_button(ButtonTheme::Primary, t("installed"))))
        } else {
            out.child(div().text_color(hex(theme::BODY)).child(t("choose_way")))
                .child(
                    row()
                        .child(
                            button("patch-before", ButtonTheme::Primary)
                                .label(t("will_install"))
                                .disabled(disabled)
                                .on_click(cx.listener(move |page: &mut PatchesPage, _, _, cx| {
                                    if let Some(open) = &mut page.open {
                                        open.working = true;
                                        open.found = None;
                                        remember(before.clone());
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(look_button(ButtonTheme::Outline, t("was_installed"))),
                )
        };
        if open.working {
            return Some(out.child(small(t("looking"))).into_any_element());
        }
        let Some(found) = &open.found else {
            return Some(out.into_any_element());
        };
        if found.groups.is_empty() {
            return Some(
                out.child(
                    div()
                        .text_color(hex(theme::WARNING))
                        .child(t(if found.exact {
                            "nothing_exact"
                        } else {
                            "nothing"
                        })),
                )
                .into_any_element(),
            );
        }
        if !found.exact {
            out = out.child(small(t("guessed")));
        }
        for (i, group) in found.groups.iter().enumerate().take(12) {
            let picked = i == open.group;
            let text = with(
                "group",
                &[
                    ("time", when(group.to_ms)),
                    ("count", group.files.len().to_string().into()),
                    ("size", bytes(group.size)),
                ],
            );
            out = out.child(
                div()
                    .id(("patch-group", i))
                    .p(px(10.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(if picked {
                        hex(theme::BRAND_TEAL)
                    } else {
                        theme::border()
                    })
                    .cursor_pointer()
                    .child(text)
                    .on_click(cx.listener(move |page: &mut PatchesPage, _, _, cx| {
                        if let Some(open) = &mut page.open {
                            open.group = i;
                            open.left_out.clear();
                        }
                        cx.notify();
                    })),
            );
        }
        let Some(group) = found.groups.get(open.group) else {
            return Some(out.into_any_element());
        };
        out = out.child(small(t("pick_files")));
        let mut files = div().flex().flex_col();
        for (i, (path, size)) in group.files.iter().take(LISTED).enumerate() {
            let taken = !open.left_out.contains(path);
            let name = path.clone();
            files = files.child(
                div()
                    .id(("patch-file", i))
                    .py(px(3.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .cursor_pointer()
                    .child(div().size(px(14.)).flex_none().when(taken, |d| {
                        d.child(
                            svg()
                                .path(icon("check"))
                                .size(px(14.))
                                .text_color(hex(theme::SUCCESS)),
                        )
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(!taken, |d| d.text_color(hex(theme::SUBTLE)).line_through())
                            .child(path.clone()),
                    )
                    .child(small(bytes(*size)).flex_none())
                    .on_click(cx.listener(move |page: &mut PatchesPage, _, _, cx| {
                        if let Some(open) = &mut page.open
                            && !open.left_out.remove(&name)
                        {
                            open.left_out.insert(name.clone());
                        }
                        cx.notify();
                    })),
            );
        }
        out = out.child(files);
        if group.files.len() > LISTED {
            let more = (group.files.len() - LISTED).to_string();
            out = out.child(small(with("more_files", &[("count", more.into())])));
        }
        let picked: Vec<&(String, u64)> = group
            .files
            .iter()
            .filter(|f| !open.left_out.contains(&f.0))
            .collect();
        let total: u64 = picked.iter().map(|f| f.1).sum();
        let fits = free.is_none_or(|free| free > total);
        let paths: Vec<String> = picked.iter().map(|f| f.0.clone()).collect();
        let (target, removed) = (open.target.clone(), group.removed.clone());
        Some(
            out.child(
                row()
                    .child(
                        button("patch-send", ButtonTheme::Primary)
                            .glyph("cloud-arrow-up", 16.)
                            .label(with("send", &[("size", bytes(total))]))
                            .disabled(busy || paths.is_empty() || !fits || !connected)
                            .on_click(cx.listener(move |page: &mut PatchesPage, _, _, cx| {
                                page.moving = Some((
                                    target.title.clone(),
                                    Moving {
                                        step: "reading",
                                        done: 0,
                                        total,
                                    },
                                ));
                                send(target.clone(), paths.clone(), removed.clone());
                                cx.notify();
                            })),
                    )
                    .child(small(if fits {
                        t("send_hint")
                    } else {
                        with(
                            "error_full",
                            &[
                                ("need", bytes(total)),
                                ("free", bytes(free.unwrap_or_default())),
                            ],
                        )
                    })),
            )
            .into_any_element(),
        )
    }

    fn games(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut out = card().child(
            row().child(heading(t("pick_game")).flex_1()).child(
                button("patch-folder", ButtonTheme::Outline)
                    .glyph("file-directory", 16.)
                    .label(t("pick_folder"))
                    .on_click(|_, _, _| pick_folder()),
            ),
        );
        let Some(targets) = self.targets.clone() else {
            return out.child(small(t("looking"))).into_any_element();
        };
        if targets.is_empty() {
            return out
                .child(div().text_color(hex(theme::BODY)).child(t("no_games")))
                .into_any_element();
        }
        for (i, target) in targets.into_iter().enumerate() {
            let art = self.icon(&target.title, target.steam, cx);
            let waits = hub_sync::folder().is_some_and(|f| patches::is_remembered(&f, &target.dir));
            out = out.child(
                row()
                    .child(art)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::BOLD)
                                    .child(target.title.clone()),
                            )
                            .child(small(short(&target.dir)).truncate()),
                    )
                    .child(
                        button(("patch-game", i), ButtonTheme::Outline)
                            .label(t(if waits { "go_on" } else { "choose" }))
                            .on_click(cx.listener(move |page: &mut PatchesPage, _, _, cx| {
                                page.start(target.clone());
                                cx.notify();
                            })),
                    ),
            );
        }
        out.into_any_element()
    }
}

fn short(dir: &Path) -> String {
    dir.display().to_string()
}

impl Render for PatchesPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let mut content = div()
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(self.header())
            .children(self.sending());
        content = match self.work(cx) {
            Some(work) => content.child(work),
            None => {
                let drive = self.in_drive(cx);
                let games = self.games(cx);
                content.children(drive).child(games)
            }
        };
        let body = self.scroll.render(now, window, content);
        div()
            .id("patches")
            .size_full()
            .relative()
            .bg(hex(theme::BACKGROUND))
            .map(crate::custom_theme::apply::page_root)
            .text_size(px(theme::BODY_SIZE))
            .line_height(relative(1.362))
            .text_color(hex(theme::MUTED))
            .on_scroll_wheel(cx.listener(|page: &mut PatchesPage, ev, _, cx| {
                if page.scroll.wheel(ev) {
                    cx.notify();
                }
            }))
            .child(body)
    }
}
