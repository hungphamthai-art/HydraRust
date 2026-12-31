//! pages/trophies: the achievements of the games Steam doesn't count, read
//! from the games' own files on every device.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use ::hub_sync::play;
use ::hub_sync::report::{Scan, Step};
use ::hub_sync::trophies::{self, GameTrophies, How, Trophy, Way};
use ::hub_sync::why::{self, Check, Sign};
use chrono::{Local, TimeZone};
use gpui::{
    AnyElement, App, Context, EventEmitter, FontWeight, IntoElement, ParentElement, Render,
    RenderImage, SharedString, Styled, WeakEntity, Window, div, img, prelude::*, px, relative, svg,
};

use crate::app::{tr, tr_with};
use crate::assets::icon;
use crate::components::modal::{self, Confirm};
use crate::components::segmented::segmented;
use crate::components::{ButtonTheme, ScrollArea, button, toast};
use crate::nav::NavEvent;
use crate::services::hub_sync;
use crate::theme::{self, hex, white};
use crate::ui_thread;

const ICON: f32 = 44.0;
const LISTED: usize = 60;

thread_local! {
    static PAGE: RefCell<Option<WeakEntity<TrophiesPage>>> = const { RefCell::new(None) };
}

/// Something new was reached.
pub fn changed(cx: &mut App) {
    if let Some(page) = PAGE.with(|p| p.borrow().clone()) {
        let _ = page.update(cx, |page, cx| page.load(cx));
    }
}

#[derive(Default)]
struct Data {
    games: Vec<GameTrophies>,
    level: trophies::Level,
    last: Option<Scan>,
}

pub struct TrophiesPage {
    scroll: ScrollArea,
    data: Option<Arc<Data>>,
    /// The game whose list is open, by key.
    game: Option<String>,
    filter: SharedString,
    shown: usize,
    scanning: bool,
    /// What the scan is at.
    at: Option<Scan>,
    /// What was looked at for one game, by its key.
    checks: Option<(String, Vec<Check>)>,
    checking: bool,
    icons: HashMap<String, Option<Arc<RenderImage>>>,
}

impl EventEmitter<NavEvent> for TrophiesPage {}

fn t(key: &str) -> SharedString {
    tr(&format!("hub_trophies.{key}"))
}

fn with(key: &str, values: &[(&str, SharedString)]) -> SharedString {
    let values: Vec<_> = values
        .iter()
        .map(|(k, v)| (*k, v.to_string().into()))
        .collect();
    tr_with(&format!("hub_trophies.{key}"), &values)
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

fn row() -> gpui::Div {
    div().flex().items_center().gap(px(12.))
}

fn heading(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_size(px(16.))
        .font_weight(FontWeight::BOLD)
        .child(text.into())
}

fn meter(part: f32) -> gpui::Div {
    div()
        .h(px(6.))
        .w_full()
        .rounded_full()
        .bg(white(0.08))
        .child(
            div()
                .h_full()
                .w(relative(part.clamp(0., 1.)))
                .rounded_full()
                .bg(hex(if part >= 1. {
                    theme::WARNING
                } else {
                    theme::BRAND_TEAL
                })),
        )
}

fn part(game: &GameTrophies) -> f32 {
    if game.complete {
        game.unlocked as f32 / game.total.max(1) as f32
    } else {
        0.
    }
}

fn rank(percent: f64) -> (&'static str, u32) {
    match percent {
        p if p < 5. => ("rank_ultra", theme::WARNING),
        p if p < 15. => ("rank_very", theme::WARNING),
        p if p < 40. => ("rank_rare", theme::BRAND_TEAL),
        _ => ("rank_common", theme::SUBTLE),
    }
}

/// Few players have it, or its maker said so.
fn is_rare(trophy: &Trophy) -> bool {
    match trophy.definition.percent {
        Some(percent) => percent < 15.,
        None => matches!(trophy.definition.rarity.as_str(), "gold" | "platinum"),
    }
}

fn mark(game: &GameTrophies, trophy: &Trophy, cx: &mut App) {
    let done = trophy.unlock.is_none();
    let (title, steam, name) = (
        game.title.clone(),
        game.steam,
        trophy.definition.name.clone(),
    );
    modal::confirm(
        Confirm::new(
            trophy.definition.title.clone().into(),
            t("mark_description"),
            t(if done { "mark" } else { "unmark" }),
            t("cancel"),
            false,
            move |_, _| {
                let (title, name) = (title.clone(), name.clone());
                std::thread::spawn(move || {
                    let Some(folder) = hub_sync::folder() else {
                        return;
                    };
                    let answer = trophies::mark(&folder, &title, steam, &name, done);
                    ui_thread::invoke(move |cx| {
                        if let Err(error) = answer {
                            toast::error(error, cx);
                        }
                        changed(cx);
                    });
                    hub_sync::sync_history();
                });
            },
        ),
        cx,
    );
}

impl TrophiesPage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let weak = cx.entity().downgrade();
        PAGE.with(|p| *p.borrow_mut() = Some(weak));
        TrophiesPage {
            scroll: ScrollArea::new(),
            data: None,
            game: None,
            filter: "all".into(),
            shown: LISTED,
            scanning: false,
            at: None,
            checks: None,
            checking: false,
            icons: HashMap::new(),
        }
    }

    pub fn on_enter(&mut self) {
        std::thread::spawn(|| {
            ui_thread::invoke(changed);
            hub_sync::sync_history();
            ui_thread::invoke(changed);
        });
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "trophies",
            || {
                let folder = hub_sync::folder()?;
                let games = trophies::all(&folder);
                let played = play::summary(&play::history(&folder)).total_ms;
                let level = trophies::level(&games, played);
                Some(Data {
                    games,
                    level,
                    last: hub_sync::last_scan(),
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

    fn scan(&mut self, cx: &mut Context<Self>) {
        if self.scanning {
            return;
        }
        self.scanning = true;
        cx.notify();
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "trophies-scan",
            || {
                hub_sync::scan_everything(true, &|now| {
                    let now = now.clone();
                    ui_thread::invoke(move |cx| {
                        if let Some(page) = PAGE.with(|p| p.borrow().clone()) {
                            let _ = page.update(cx, |page, cx| {
                                page.at = Some(now);
                                cx.notify();
                            });
                        }
                    });
                })
            },
            move |found, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.scanning = false;
                    page.at = None;
                    page.load(cx);
                });
                match found {
                    Ok(scan) if scan.fresh == 0 => toast::success(t("nothing_new"), cx),
                    Ok(scan) => {
                        let count = scan.fresh.to_string().into();
                        toast::success(with("found", &[("count", count)]), cx);
                    }
                    Err(error) => toast::error(hub_sync::explain(&error), cx),
                }
            },
        );
    }

    fn look_why(&mut self, game: &GameTrophies, cx: &mut Context<Self>) {
        if self.checking {
            return;
        }
        if self.checks.take().is_some_and(|(key, _)| key == game.key) {
            cx.notify();
            return;
        }
        self.checking = true;
        cx.notify();
        let (weak, key) = (cx.entity().downgrade(), game.key.clone());
        let (title, steam) = (game.title.clone(), game.steam);
        ui_thread::spawn(
            "trophies-why",
            move || {
                let folder = hub_sync::folder()?;
                let machine = hub_discovery::machine::Machine::current();
                Some(why::of(&folder, machine.as_ref(), &title, steam))
            },
            move |checks, cx| {
                let _ = weak.update(cx, |page, cx| {
                    page.checking = false;
                    page.checks = checks.map(|c| (key, c));
                    cx.notify();
                });
            },
        );
    }

    fn why(&self, game: &GameTrophies, cx: &mut Context<Self>) -> AnyElement {
        let shown = self.checks.as_ref().filter(|(key, _)| *key == game.key);
        let own = game.clone();
        let mut out = div().flex().flex_col().gap(px(8.)).child(
            div().flex().child(
                button("trophies-why", ButtonTheme::Outline)
                    .label(t(if self.checking {
                        "checking"
                    } else if shown.is_some() {
                        "why_hide"
                    } else {
                        "why"
                    }))
                    .disabled(self.checking)
                    .on_click(cx.listener(move |page: &mut TrophiesPage, _, _, cx| {
                        page.look_why(&own, cx);
                    })),
            ),
        );
        for check in shown.map(|(_, c)| c.as_slice()).unwrap_or_default() {
            let color = match check.sign {
                Sign::Good => theme::SUCCESS,
                Sign::Bad => theme::WARNING,
                Sign::Plain => theme::BODY,
            };
            out = out.child(
                div()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(color))
                            .child(check.title),
                    )
                    .child(small(check.text.clone())),
            );
        }
        out.into_any_element()
    }

    fn picture(
        &mut self,
        key: String,
        url: Option<String>,
        glyph: &str,
        gray: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !self.icons.contains_key(&key) {
            self.icons.insert(key.clone(), None);
            if let Some(url) = url.filter(|u| !u.is_empty()) {
                let (weak, key) = (cx.entity().downgrade(), key.clone());
                let done = move |image, cx: &mut App| {
                    let _ = weak.update(cx, |page: &mut TrophiesPage, cx| {
                        page.icons.insert(key, Some(image));
                        cx.notify();
                    });
                };
                if gray {
                    crate::images::load_square_grayscale(url, ICON as u32, done);
                } else {
                    crate::images::load_square(url, ICON as u32, cx, done);
                }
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
                        .path(icon(glyph))
                        .size(px(20.))
                        .text_color(hex(theme::SUBTLE)),
                )
                .into_any_element(),
        }
    }

    fn cover(&mut self, game: &GameTrophies, cx: &mut Context<Self>) -> AnyElement {
        let url = super::saves::icon_url(&game.title, game.steam);
        self.picture(format!("game/{}", game.key), url, "gamepad-2", false, cx)
    }

    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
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
            .child(
                button("trophies-scan", ButtonTheme::Outline)
                    .glyph("search", 16.)
                    .label(t(if self.scanning { "scanning" } else { "scan" }))
                    .disabled(self.scanning)
                    .on_click(cx.listener(|page: &mut TrophiesPage, _, _, cx| page.scan(cx))),
            )
            .into_any_element()
    }

    /// How the scan goes on, or what the last one found.
    fn scanned(&self, data: &Data) -> Option<AnyElement> {
        if let Some(now) = &self.at {
            let step = match now.step {
                Step::Games => "step_games",
                Step::Packs => "step_packs",
                Step::Lists => "step_lists",
                Step::Reading => "step_reading",
                Step::Saves => "step_saves",
                Step::Sending | Step::Done => "step_sending",
            };
            let part = if now.total > 0 {
                now.done as f32 / now.total as f32
            } else {
                0.
            };
            return Some(
                card()
                    .gap(px(8.))
                    .child(div().font_weight(FontWeight::BOLD).child(t(step)))
                    .when(now.total > 0, |d| {
                        d.child(meter(part)).child(small(format!(
                            "{} / {}, {}",
                            now.done + 1,
                            now.total,
                            now.title
                        )))
                    })
                    .into_any_element(),
            );
        }
        let last = data.last.as_ref()?;
        let day = Local.timestamp_millis_opt(last.at_ms as i64).single()?;
        let count = |n: usize| SharedString::from(n.to_string());
        Some(
            card()
                .gap(px(4.))
                .child(div().font_weight(FontWeight::BOLD).child(with(
                    "last_scan",
                    &[
                        ("games", count(last.games)),
                        ("count", count(last.reached)),
                        ("day", day.format("%d/%m %H:%M").to_string().into()),
                    ],
                )))
                .when(last.unread > 0, |d| {
                    d.child(
                        small(with("unread", &[("count", count(last.unread))]))
                            .text_color(hex(theme::WARNING)),
                    )
                })
                .child(small(t("tell_claude")))
                .into_any_element(),
        )
    }

    fn numbers(data: &Data) -> AnyElement {
        let number = |key: &str, value: usize| {
            card()
                .gap(px(4.))
                .flex_1()
                .min_w_0()
                .child(small(t(key)))
                .child(
                    div()
                        .text_size(px(18.))
                        .font_weight(FontWeight::BOLD)
                        .child(value.to_string()),
                )
        };
        let level = data.level;
        let rare = data
            .games
            .iter()
            .flat_map(|g| &g.trophies)
            .filter(|t| t.unlock.is_some() && is_rare(t))
            .count();
        div()
            .flex()
            .gap(px(8.))
            .child(
                card()
                    .gap(px(8.))
                    .flex_grow(2.)
                    .flex_basis(px(0.))
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(18.))
                            .font_weight(FontWeight::BOLD)
                            .child(with("level", &[("level", level.at.to_string().into())])),
                    )
                    .child(meter(level.have as f32 / level.need.max(1) as f32))
                    .child(small(with(
                        "xp",
                        &[
                            ("have", level.have.to_string().into()),
                            ("need", level.need.to_string().into()),
                        ],
                    ))),
            )
            .child(number(
                "reached",
                data.games.iter().map(|g| g.unlocked).sum(),
            ))
            .child(number(
                "whole",
                data.games.iter().filter(|g| part(g) >= 1.).count(),
            ))
            .child(number("rare", rare))
            .into_any_element()
    }

    fn list(&mut self, data: &Data, cx: &mut Context<Self>) -> AnyElement {
        let mut games: Vec<&GameTrophies> = data.games.iter().collect();
        games.sort_by(|a, b| {
            part(b)
                .total_cmp(&part(a))
                .then(b.unlocked.cmp(&a.unlocked))
        });
        let mut out = card().child(heading(t("games")));
        if games.is_empty() {
            return out
                .child(div().text_color(hex(theme::BODY)).child(t("empty")))
                .into_any_element();
        }
        for (i, game) in games.into_iter().enumerate() {
            let art = self.cover(game, cx);
            let key = game.key.clone();
            let detail = if game.complete {
                with(
                    "of",
                    &[
                        ("done", game.unlocked.to_string().into()),
                        ("total", game.total.to_string().into()),
                    ],
                )
            } else {
                with("only", &[("done", game.unlocked.to_string().into())])
            };
            out = out.child(
                row()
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
                            .when(game.complete, |d| d.child(meter(part(game))))
                            .child(small(detail)),
                    )
                    .when(game.complete, |d| {
                        d.child(
                            div()
                                .flex_none()
                                .font_weight(FontWeight::BOLD)
                                .child(format!("{}%", (part(game) * 100.).round())),
                        )
                    })
                    .child(
                        button(("trophies-game", i), ButtonTheme::Outline)
                            .label(t("open"))
                            .on_click(cx.listener(move |page: &mut TrophiesPage, _, _, cx| {
                                page.game = Some(key.clone());
                                page.filter = "all".into();
                                page.shown = LISTED;
                                cx.notify();
                            })),
                    ),
            );
        }
        out.into_any_element()
    }

    fn one(&mut self, game: &GameTrophies, cx: &mut Context<Self>) -> AnyElement {
        let art = self.cover(game, cx);
        let option = |key: &'static str| {
            let label = t(&format!("filter_{key}"));
            (SharedString::from(key), label.into_any_element())
        };
        let mut out = card()
            .child(
                row()
                    .child(art)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(heading(game.title.clone()))
                            .when(game.complete, |d| d.child(meter(part(game)))),
                    )
                    .child(
                        button("trophies-back", ButtonTheme::Outline)
                            .label(t("back"))
                            .on_click(cx.listener(|page: &mut TrophiesPage, _, _, cx| {
                                page.game = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(self.why(game, cx))
            .child(div().flex().child(segmented(
                "trophies-filter",
                vec![
                    option("all"),
                    option("done"),
                    option("going"),
                    option("left"),
                    option("rare"),
                ],
                &self.filter,
                |page: &mut TrophiesPage, value, cx| {
                    page.filter = value.to_string().into();
                    page.shown = LISTED;
                    cx.notify();
                },
                cx,
            )));
        let filter = self.filter.clone();
        let mut list: Vec<&Trophy> = game
            .trophies
            .iter()
            .filter(|t| match filter.as_ref() {
                "done" => t.unlock.is_some(),
                "left" => t.unlock.is_none(),
                "rare" => is_rare(t),
                "going" => t.unlock.is_none() && t.have.is_some_and(|h| h > 0.),
                _ => true,
            })
            .collect();
        // Game Hub's own come after the game's
        list.sort_by_key(|t| (t.hub, std::cmp::Reverse(t.unlock.as_ref().map(|u| u.at_ms))));
        if list.is_empty() {
            out = out.child(div().text_color(hex(theme::BODY)).child(t("none_here")));
        }
        let count = list.len();
        for (i, trophy) in list.into_iter().take(self.shown).enumerate() {
            out = out.child(self.trophy(i, game, trophy, cx));
        }
        if !game.ways.is_empty() {
            out = out.child(heading(t("ways")));
        }
        for (i, way) in game.ways.iter().enumerate() {
            let url = way.url.clone();
            out = out.child(
                row()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().font_weight(FontWeight::BOLD).child(way.title.clone()))
                            .child(small(way.text.clone())),
                    )
                    .when(!url.is_empty(), |d| {
                        d.child(
                            button(("trophies-way", i), ButtonTheme::Outline)
                                .label(t("open_mod"))
                                .on_click(move |_, _, cx| cx.open_url(&url)),
                        )
                    }),
            );
        }
        out.when(count > self.shown, |d| {
            d.child(
                div().flex().justify_center().child(
                    button("trophies-more", ButtonTheme::Outline)
                        .label(t("more"))
                        .on_click(cx.listener(|page: &mut TrophiesPage, _, _, cx| {
                            page.shown += LISTED;
                            cx.notify();
                        })),
                ),
            )
        })
        .into_any_element()
    }

    fn trophy(
        &mut self,
        index: usize,
        game: &GameTrophies,
        trophy: &Trophy,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let about = &trophy.definition;
        let reached = trophy.unlock.is_some();
        let secret = about.hidden && !reached;
        let art = self.picture(
            format!("{}/{}/{reached}", game.key, about.name),
            (!secret).then(|| about.icon.clone()),
            if reached { "trophy" } else { "lock" },
            !reached,
            cx,
        );
        let title = if secret {
            t("secret")
        } else {
            about.title.clone().into()
        };
        let text = if secret {
            t("secret_description")
        } else {
            about.description.clone().into()
        };
        let when = trophy.unlock.as_ref().map(|unlock| {
            let day = Local
                .timestamp_millis_opt(unlock.at_ms as i64)
                .single()
                .filter(|_| unlock.at_ms > 0)
                .map_or_else(
                    || t("no_date").to_string(),
                    |d| d.format("%d/%m/%Y").to_string(),
                );
            let how = match unlock.how {
                How::Manual => t("by_hand").to_string(),
                How::Detected => {
                    with("from_file", &[("file", unlock.proof.clone().into())]).to_string()
                }
            };
            format!("{day}, {how}, {}", trophy.device)
        });
        let own = !matches!(&trophy.unlock, Some(u) if u.how == How::Detected);
        let far = trophy
            .have
            .zip(trophy.need)
            .filter(|(_, need)| !reached && !secret && *need > 1.);
        let (marked_game, marked) = (game.clone(), trophy.clone());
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
                            .when(!reached, |d| d.text_color(hex(theme::BODY)))
                            .child(title),
                    )
                    .child(small(text).truncate())
                    .when(trophy.hub, |d| {
                        d.child(small(t("of_hub")).text_color(hex(theme::BRAND_TEAL)))
                    })
                    .children(far.map(|(have, need)| {
                        row()
                            .child(div().w(px(180.)).child(meter((have / need) as f32)))
                            .child(small(format!("{} / {need}", have.floor())))
                    }))
                    .when(!reached && trophy.way == Way::Hand, |d| {
                        d.child(small(t("by_hand_only")))
                    })
                    .children(when.map(|w| small(w).text_color(hex(theme::SUCCESS)).truncate())),
            )
            .children(about.percent.map(|percent| {
                let (key, color) = rank(percent);
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_end()
                    .child(small(t(key)).text_color(hex(color)))
                    .child(small(format!("{percent:.1}%")))
            }))
            .when(own, |d| {
                d.child(
                    button(("trophies-mark", index), ButtonTheme::Outline)
                        .label(t(if reached { "unmark" } else { "mark" }))
                        .on_click(move |_, _, cx| mark(&marked_game, &marked, cx)),
                )
            })
            .into_any_element()
    }
}

impl Render for TrophiesPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        let data = self.data.clone().unwrap_or_default();
        let open = self
            .game
            .as_ref()
            .and_then(|key| data.games.iter().find(|g| g.key == *key));
        let main = match open {
            Some(game) => self.one(game, cx),
            None => self.list(&data, cx),
        };
        let content = div()
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(self.header(cx))
            .children(self.scanned(&data))
            .child(Self::numbers(&data))
            .child(main);
        let body = self.scroll.render(now, window, content);
        div()
            .id("trophies")
            .size_full()
            .relative()
            .bg(hex(theme::BACKGROUND))
            .map(crate::custom_theme::apply::page_root)
            .text_size(px(theme::BODY_SIZE))
            .line_height(relative(1.362))
            .text_color(hex(theme::MUTED))
            .on_scroll_wheel(cx.listener(|page: &mut TrophiesPage, ev, _, cx| {
                if page.scroll.wheel(ev) {
                    cx.notify();
                }
            }))
            .child(body)
    }
}
