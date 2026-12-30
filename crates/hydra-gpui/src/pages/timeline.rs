//! pages/timeline: what was played on every device, and what happened to the
//! saves meanwhile.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use ::hub_sync::play::{self, End, Entry, GamePlay, Kind, Part, Summary};
use chrono::{Local, NaiveDate, TimeZone};
use gpui::{
    AnyElement, App, Context, EventEmitter, FontWeight, IntoElement, ParentElement, Render,
    RenderImage, SharedString, Styled, WeakEntity, Window, div, img, prelude::*, px, relative, svg,
};

use crate::app::{self, tr, tr_with};
use crate::assets::icon;
use crate::components::modal::{self, Confirm};
use crate::components::prompt::{self, Prompt};
use crate::components::segmented::segmented;
use crate::components::switch::switch;
use crate::components::{ButtonTheme, ScrollArea, button, toast};
use crate::nav::NavEvent;
use crate::services::file_dialog::FileDialog;
use crate::services::hub_sync;
use crate::theme::{self, hex, white};
use crate::ui_thread;

const ICON: f32 = 40.0;
const FIRST: usize = 60;
const MORE: usize = 100;

thread_local! {
    static PAGE: RefCell<Option<WeakEntity<TimelinePage>>> = const { RefCell::new(None) };
}

/// The history has something new.
pub fn changed(cx: &mut App) {
    if let Some(page) = PAGE.with(|p| p.borrow().clone()) {
        let _ = page.update(cx, |page, cx| page.load(cx));
    }
}

#[derive(Default)]
struct Data {
    entries: Vec<Entry>,
    summary: Summary,
    settings: play::Settings,
}

pub struct TimelinePage {
    scroll: ScrollArea,
    data: Option<Arc<Data>>,
    filter: SharedString,
    /// Only this game's entries.
    game: Option<String>,
    shown: usize,
    icons: HashMap<String, Option<Arc<RenderImage>>>,
}

impl EventEmitter<NavEvent> for TimelinePage {}

fn t(key: &str) -> SharedString {
    tr(&format!("hub_timeline.{key}"))
}

fn long(ms: u64) -> SharedString {
    let minutes = (ms + 30_000) / 60_000;
    let (hours, rest) = (minutes / 60, minutes % 60);
    let (hours_text, rest_text) = (hours.to_string().into(), rest.to_string().into());
    if hours == 0 {
        tr_with("hub_timeline.minutes", &[("minutes", rest_text)])
    } else if rest == 0 {
        tr_with("hub_timeline.hours", &[("hours", hours_text)])
    } else {
        tr_with(
            "hub_timeline.hours_minutes",
            &[("hours", hours_text), ("minutes", rest_text)],
        )
    }
}

fn clock(ms: u64) -> String {
    Local
        .timestamp_millis_opt(ms as i64)
        .single()
        .map_or_else(String::new, |t| t.format("%H:%M").to_string())
}

fn date(ms: u64) -> NaiveDate {
    Local
        .timestamp_millis_opt(ms as i64)
        .single()
        .map_or(NaiveDate::MIN, |t| t.date_naive())
}

fn day(ms: u64) -> SharedString {
    let day = date(ms);
    match (Local::now().date_naive() - day).num_days() {
        0 => t("today"),
        1 => t("yesterday"),
        _ => day.format("%d/%m/%Y").to_string().into(),
    }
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

fn heading(text: SharedString) -> gpui::Div {
    div()
        .text_size(px(16.))
        .font_weight(FontWeight::BOLD)
        .child(text)
}

fn look(kind: Kind) -> (&'static str, u32) {
    match kind {
        Kind::Played | Kind::Earlier | Kind::Unknown => ("gamepad-2", theme::SUCCESS),
        Kind::Uploaded => ("cloud-arrow-up", theme::BRAND_TEAL),
        Kind::Restored => ("cloud-arrow-down-fill", theme::BRAND_TEAL),
        Kind::Conflict => ("alert", theme::ERROR),
        Kind::Chosen => ("check", theme::WARNING),
        Kind::Unlocked => ("trophy", theme::WARNING),
    }
}

fn describe(entry: &Entry) -> SharedString {
    let event = &entry.event;
    let key = match event.kind {
        Kind::Played => {
            let time = long(event.played_ms);
            let end = clock(event.ended_ms).into();
            let key = match event.end {
                End::Running => "playing",
                End::Closed => "played",
                End::Interrupted => "interrupted",
            };
            return tr_with(
                &format!("hub_timeline.{key}"),
                &[("time", time.to_string().into()), ("end", end)],
            );
        }
        Kind::Uploaded => "uploaded",
        Kind::Restored => "restored",
        Kind::Conflict => "conflict",
        Kind::Chosen => "chosen",
        Kind::Unlocked => {
            return tr_with(
                "hub_timeline.unlocked",
                &[("name", event.detail.clone().into())],
            );
        }
        Kind::Earlier | Kind::Unknown => return "".into(),
    };
    if event.size == 0 {
        return t(key);
    }
    format!(
        "{}, {}",
        t(key),
        crate::data::format_bytes(event.size as f64)
    )
    .into()
}

/// Changes an entry, then shows and sends it.
fn edit(id: String, change: impl Fn(&mut play::Edit) + Send + 'static) {
    std::thread::spawn(move || {
        let Some(folder) = hub_sync::folder() else {
            return;
        };
        if let Err(error) = play::edit(&folder, &[id], change) {
            return ui_thread::invoke(move |cx| toast::error(error, cx));
        }
        ui_thread::invoke(changed);
        hub_sync::sync_history();
    });
}

fn ask_delete(entry: &Entry, cx: &mut App) {
    let id = entry.event.id.clone();
    modal::confirm(
        Confirm::new(
            entry.event.title.clone().into(),
            t("delete_description"),
            t("delete"),
            t("cancel"),
            true,
            move |_, _| edit(id, |e| e.deleted = true),
        ),
        cx,
    );
}

fn ask_note(entry: &Entry, cx: &mut App) {
    let id = entry.event.id.clone();
    prompt::show(
        Prompt {
            title: entry.event.title.clone().into(),
            description: None,
            body: None,
            label: t("note_label"),
            placeholder: t("note_placeholder"),
            text: entry.event.note.clone(),
            confirm_label: t("save"),
            confirm_icon: None,
            cancel_label: t("cancel"),
            max_len: Some(500),
            needs_text: false,
            submit_on_enter: true,
            on_submit: Rc::new(move |text, _, cx| {
                let text = text.trim().to_string();
                edit(id.clone(), move |e| e.note = Some(text.clone()));
                prompt::close(cx);
            }),
        },
        cx,
    );
}

/// Corrects a time that was counted wrong.
fn ask_time(entry: &Entry, cx: &mut App) {
    let id = entry.event.id.clone();
    prompt::show(
        Prompt {
            title: entry.event.title.clone().into(),
            description: None,
            body: None,
            label: t("time_label"),
            placeholder: "90".into(),
            text: ((entry.event.played_ms + 30_000) / 60_000).to_string(),
            confirm_label: t("save"),
            confirm_icon: None,
            cancel_label: t("cancel"),
            max_len: Some(5),
            needs_text: true,
            submit_on_enter: true,
            on_submit: Rc::new(move |text, _, cx| match text.trim().parse::<u64>() {
                Ok(minutes) => {
                    edit(id.clone(), move |e| e.played_ms = Some(minutes * 60_000));
                    prompt::close(cx);
                }
                Err(_) => prompt::set_error(t("time_error"), cx),
            }),
        },
        cx,
    );
}

fn export() {
    let title = app::tr_string("hub_timeline.export");
    ui_thread::spawn(
        "timeline-export",
        move || {
            let path = FileDialog::new()
                .set_title(title)
                .set_file_name("GameHub-timeline.csv")
                .add_filter("CSV", &["csv"])
                .add_filter("JSON", &["json"])
                .save_file()?;
            let entries = play::history(&hub_sync::folder()?);
            let text = if path.extension().is_some_and(|e| e == "json") {
                serde_json::to_string_pretty(&entries).unwrap_or_default()
            } else {
                play::csv(&entries)
            };
            Some(std::fs::write(&path, text).map_err(|e| e.to_string()))
        },
        |done, cx| match done {
            Some(Ok(())) => toast::success(t("exported"), cx),
            Some(Err(error)) => toast::error(error, cx),
            None => {}
        },
    );
}

impl TimelinePage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let weak = cx.entity().downgrade();
        PAGE.with(|p| *p.borrow_mut() = Some(weak));
        TimelinePage {
            scroll: ScrollArea::new(),
            data: None,
            filter: "all".into(),
            game: None,
            shown: FIRST,
            icons: HashMap::new(),
        }
    }

    /// The page is shown.
    pub fn on_enter(&mut self) {
        self.shown = FIRST;
        std::thread::spawn(|| {
            ui_thread::invoke(changed);
            hub_sync::sync_history();
        });
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "timeline",
            || {
                let folder = hub_sync::folder()?;
                let entries = play::history(&folder);
                Some(Data {
                    summary: play::summary(&entries),
                    entries,
                    settings: play::settings(&folder),
                })
            },
            move |data, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some(data) = data {
                        page.data = Some(Arc::new(data));
                    }
                    cx.notify();
                });
            },
        );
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

    fn numbers(&self, sum: &Summary) -> AnyElement {
        let number = |key: &str, value: SharedString| {
            card()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(small(t(key)))
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::BOLD)
                        .child(value),
                )
        };
        div()
            .flex()
            .gap(px(8.))
            .child(number("today", long(sum.today_ms)))
            .child(number("week", long(sum.week_ms)))
            .child(number("month", long(sum.month_ms)))
            .child(number("total", long(sum.total_ms)))
            .child(number("average", long(sum.average_ms)))
            .into_any_element()
    }

    fn bars(
        &self,
        title: SharedString,
        parts: &[Part],
        label: impl Fn(&str) -> String,
    ) -> AnyElement {
        const HEIGHT: f32 = 90.;
        let most = parts.iter().map(|p| p.played_ms).max().unwrap_or(0).max(1);
        card()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(heading(title))
            .child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(4.))
                    .children(parts.iter().map(|part| {
                        let tall = HEIGHT * part.played_ms as f32 / most as f32;
                        let hours = part.played_ms as f32 / 3_600_000.;
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(4.))
                            .child(small(if part.played_ms == 0 {
                                String::new()
                            } else {
                                format!("{hours:.1}")
                            }))
                            .child(div().w_full().h(px(tall.max(2.))).rounded_t(px(3.)).bg(
                                if part.played_ms == 0 {
                                    white(0.1)
                                } else {
                                    hex(theme::BRAND_TEAL)
                                },
                            ))
                            .child(small(label(&part.name)))
                    })),
            )
            .into_any_element()
    }

    fn game_row(
        &mut self,
        index: usize,
        game: &GamePlay,
        most: u64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let art = self.icon(&game.title, game.steam, cx);
        let title = game.title.clone();
        let selected = self.game.as_ref() == Some(&title);
        let last: SharedString = if game.running {
            t("now")
        } else {
            tr_with(
                "hub_timeline.game_detail",
                &[
                    ("count", game.sessions.to_string().into()),
                    ("last", day(game.last_ms).to_string().into()),
                    (
                        "devices",
                        game.devices
                            .iter()
                            .map(|d| d.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                            .into(),
                    ),
                ],
            )
        };
        div()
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
                    .gap(px(4.))
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .child(game.title.clone()),
                    )
                    .child(
                        div()
                            .h(px(4.))
                            .w_full()
                            .rounded_full()
                            .bg(white(0.08))
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(game.total_ms as f32 / most as f32))
                                    .rounded_full()
                                    .bg(hex(theme::BRAND_TEAL)),
                            ),
                    )
                    .child(small(last).truncate()),
            )
            .child(div().flex_none().child(long(game.total_ms)))
            .child(
                button(
                    ("timeline-game", index),
                    if selected {
                        ButtonTheme::Primary
                    } else {
                        ButtonTheme::Outline
                    },
                )
                .label(t("history"))
                .on_click(cx.listener(move |page: &mut TimelinePage, _, _, cx| {
                    page.game = (!selected).then(|| title.clone());
                    page.shown = FIRST;
                    cx.notify();
                })),
            )
            .into_any_element()
    }

    fn entry_row(&mut self, index: usize, entry: &Entry, cx: &mut Context<Self>) -> AnyElement {
        let event = &entry.event;
        let (glyph, color) = look(event.kind);
        let art = self.icon(&event.title, event.steam, cx);
        let running = event.end == End::Running;
        let played = event.kind == Kind::Played;
        let (noted, timed, deleted) = (entry.clone(), entry.clone(), entry.clone());
        div()
            .py(px(6.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(small(clock(event.started_ms)).w(px(40.)).flex_none())
            .child(
                div()
                    .size(px(28.))
                    .flex_none()
                    .rounded_full()
                    .bg(white(0.06))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(svg().path(icon(glyph)).size(px(14.)).text_color(hex(color))),
            )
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
                            .child(event.title.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(theme::HINT_SIZE))
                            .text_color(hex(theme::BODY))
                            .child(describe(entry)),
                    )
                    .when(!event.note.is_empty(), |d| {
                        d.child(small(event.note.clone()).text_color(hex(theme::WARNING)))
                    }),
            )
            .child(
                small(format!(
                    "{} · {}",
                    entry.device,
                    if entry.system == "windows" {
                        "Windows"
                    } else {
                        "Linux"
                    }
                ))
                .flex_none(),
            )
            .when(!running, |d| {
                d.child(
                    button(("timeline-note", index), ButtonTheme::Outline)
                        .label(t("note"))
                        .on_click(cx.listener(move |_, _, _, cx| ask_note(&noted, cx))),
                )
                .when(played, |d| {
                    d.child(
                        button(("timeline-time", index), ButtonTheme::Outline)
                            .label(t("fix_time"))
                            .on_click(cx.listener(move |_, _, _, cx| ask_time(&timed, cx))),
                    )
                })
                .child(
                    button(("timeline-delete", index), ButtonTheme::Outline)
                        .label(t("delete"))
                        .on_click(cx.listener(move |_, _, _, cx| ask_delete(&deleted, cx))),
                )
            })
            .into_any_element()
    }

    fn list(&mut self, data: &Data, cx: &mut Context<Self>) -> AnyElement {
        let filter = self.filter.clone();
        let game = self.game.clone();
        let entries: Vec<&Entry> = data
            .entries
            .iter()
            .filter(|e| e.event.kind != Kind::Earlier)
            .filter(|e| match filter.as_ref() {
                "played" => e.event.kind == Kind::Played,
                "saves" => e.event.kind != Kind::Played,
                "windows" | "linux" => e.system == filter.as_ref(),
                _ => true,
            })
            .filter(|e| {
                game.as_deref().is_none_or(|g| {
                    let same = |name: &str| hub_discovery::manifest::normalize(name);
                    same(g) == same(&e.event.title)
                })
            })
            .collect();
        let mut out = card().flex().flex_col();
        let mut last = SharedString::default();
        for (i, entry) in entries.iter().take(self.shown).enumerate() {
            let name = day(entry.event.started_ms);
            if name != last {
                out = out.child(
                    div()
                        .when(i > 0, |d| d.pt(px(16.)))
                        .pb(px(4.))
                        .font_weight(FontWeight::BOLD)
                        .child(name.clone()),
                );
                last = name;
            }
            out = out.child(self.entry_row(i, entry, cx));
        }
        if entries.is_empty() {
            out = out.child(div().text_color(hex(theme::BODY)).child(t("empty")));
        }
        out.when(entries.len() > self.shown, |d| {
            d.child(
                div().pt(px(12.)).flex().justify_center().child(
                    button("timeline-more", ButtonTheme::Outline)
                        .label(t("more"))
                        .on_click(cx.listener(|page: &mut TimelinePage, _, _, cx| {
                            page.shown += MORE;
                            cx.notify();
                        })),
                ),
            )
        })
        .into_any_element()
    }

    fn header(&self, settings: play::Settings, cx: &mut Context<Self>) -> AnyElement {
        let toggle = |id: &'static str, on: bool, change: fn(&mut play::Settings)| {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().text_color(hex(theme::BODY)).child(t(id)))
                .child(switch(id, on, false).on_click(move |_, _, cx| {
                    if let Some(folder) = hub_sync::folder() {
                        let mut next = play::settings(&folder);
                        change(&mut next);
                        if let Err(error) = play::set_settings(&folder, next) {
                            toast::error(error, cx);
                        }
                        changed(cx);
                    }
                }))
        };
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
            .child(toggle("count_play", settings.play, |s| s.play = !s.play))
            .child(toggle("count_saves", settings.saves, |s| {
                s.saves = !s.saves
            }))
            .child(
                button("timeline-export", ButtonTheme::Outline)
                    .glyph("download", 16.)
                    .label(t("export"))
                    .on_click(cx.listener(|_, _, _, _| export())),
            )
            .into_any_element()
    }
}

impl Render for TimelinePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let data = self.data.clone().unwrap_or_default();
        let sum = &data.summary;
        let mut content = div()
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(self.header(data.settings, cx))
            .child(self.numbers(sum))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(self.bars(t("by_day"), &sum.days, |d| {
                        d.rsplit('-').next().unwrap_or_default().to_string()
                    }))
                    .child(self.bars(t("by_month"), &sum.months, |m| {
                        m.rsplit('-').next().unwrap_or_default().to_string()
                    })),
            );
        if !sum.games.is_empty() {
            let mut games: Vec<&GamePlay> = sum.games.iter().collect();
            games.sort_by_key(|g| std::cmp::Reverse((g.running, g.total_ms)));
            let most = games.iter().map(|g| g.total_ms).max().unwrap_or(0).max(1);
            let mut list = card()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(heading(t("most_played")));
            for (i, game) in games.into_iter().take(8).enumerate() {
                list = list.child(self.game_row(i, game, most, cx));
            }
            content = content.child(list);
        }
        let option = |key: &'static str| {
            let label = t(&format!("filter_{key}"));
            (SharedString::from(key), label.into_any_element())
        };
        content = content
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(segmented(
                        "timeline-filter",
                        vec![
                            option("all"),
                            option("played"),
                            option("saves"),
                            option("windows"),
                            option("linux"),
                        ],
                        &self.filter,
                        |page: &mut TimelinePage, value, cx| {
                            page.filter = value.to_string().into();
                            page.shown = FIRST;
                            cx.notify();
                        },
                        cx,
                    ))
                    .children(self.game.clone().map(|game| {
                        button("timeline-game-clear", ButtonTheme::Outline)
                            .glyph("x", 14.)
                            .label(game)
                            .on_click(cx.listener(|page: &mut TimelinePage, _, _, cx| {
                                page.game = None;
                                cx.notify();
                            }))
                    })),
            )
            .child(self.list(&data, cx));
        let body = self.scroll.render(now, window, content);
        div()
            .id("timeline")
            .size_full()
            .relative()
            .bg(hex(theme::BACKGROUND))
            .map(crate::custom_theme::apply::page_root)
            .text_size(px(theme::BODY_SIZE))
            .line_height(relative(1.362))
            .text_color(hex(theme::MUTED))
            .on_scroll_wheel(cx.listener(|page: &mut TimelinePage, ev, _, cx| {
                if page.scroll.wheel(ev) {
                    cx.notify();
                }
            }))
            .child(body)
    }
}
