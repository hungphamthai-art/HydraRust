//! pages/remote: the devices that may reach this PC, and what each may do.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, EventEmitter, FontWeight, IntoElement, ParentElement, Render,
    SharedString, Styled, WeakEntity, Window, div, prelude::*, px, relative,
};
use hub_remote::desk::{Desk, RIGHTS};
use hub_remote::{os, screen};

use crate::app::{tr, tr_with};
use crate::components::modal::{self, Confirm};
use crate::components::prompt::{self, Prompt};
use crate::components::switch::switch;
use crate::components::{ButtonTheme, ScrollArea, button, toast};
use crate::nav::NavEvent;
use crate::services::file_dialog::FileDialog;
use crate::services::remote;
use crate::theme::{self, hex};
use crate::ui_thread;

thread_local! {
    static PAGE: RefCell<Option<WeakEntity<RemotePage>>> = const { RefCell::new(None) };
}

pub fn changed(cx: &mut App) {
    if let Some(page) = PAGE.with(|p| p.borrow().clone()) {
        let _ = page.update(cx, |page, cx| page.load(cx));
    }
}

/// How this PC can be woken, which takes a moment to ask.
#[derive(Clone, Default)]
struct Wake {
    cards: Vec<(SharedString, bool, bool)>,
}

pub struct RemotePage {
    scroll: ScrollArea,
    desk: Desk,
    notes: Vec<serde_json::Value>,
    wake: Option<Wake>,
    waiting: Option<String>,
    /// The digits were asked for already.
    asked: bool,
    held: bool,
    watching: bool,
    drawn: Instant,
}

impl EventEmitter<NavEvent> for RemotePage {}

fn t(key: &str) -> SharedString {
    tr(&format!("hub_remote.{key}"))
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
        .gap(px(14.))
}
fn heading(text: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_size(px(16.))
        .font_weight(FontWeight::BOLD)
        .child(text.into())
}
/// A name, what it means, and what can be done about it.
fn line(title: impl Into<SharedString>, text: impl Into<SharedString>) -> gpui::Div {
    let text: SharedString = text.into();
    div().flex().items_center().gap(px(12.)).child(
        div()
            .flex_1()
            .min_w_0()
            .child(div().child(title.into()))
            .when(!text.is_empty(), |d| d.child(small(text))),
    )
}
fn ago(ms: u64) -> SharedString {
    let minutes = hub_remote::desk::now_ms().saturating_sub(ms) / 60_000;
    let (key, count) = match minutes {
        0 => return t("now"),
        1..60 => ("minutes_ago", minutes),
        60..1440 => ("hours_ago", minutes / 60),
        _ => ("days_ago", minutes / 1440),
    };
    tr_with(
        &format!("hub_remote.{key}"),
        &[("count", count.to_string().into())],
    )
}

fn ask_code(name: &str, cx: &mut App) {
    prompt::show(
        Prompt {
            title: tr_with(
                "hub_remote.wants",
                &[("name", name.to_string().into())],
            ),
            description: Some(t("type_digits")),
            body: None,
            label: t("digits"),
            placeholder: "000000".into(),
            text: String::new(),
            confirm_label: t("pair"),
            confirm_icon: None,
            cancel_label: t("cancel"),
            max_len: Some(6),
            needs_text: true,
            submit_on_enter: true,
            on_submit: Rc::new(move |text, _, cx| {
                match remote::get().map(|r| r.typed(&text)) {
                    Some(Ok(true)) => {
                        prompt::close(cx);
                        toast::success(t("paired"), cx);
                    }
                    Some(Ok(false)) => prompt::set_error(t("wrong_digits"), cx),
                    _ => prompt::set_error(t("digits_over"), cx),
                }
            }),
        },
        cx,
    );
}

fn change(how: impl FnOnce(&mut Desk) + Send + 'static) {
    std::thread::spawn(move || {
        if let Some(remote) = remote::get() {
            remote.change(how);
        }
    });
}

fn open_door() {
    std::thread::spawn(|| {
        if let Some(remote) = remote::get() {
            remote.open();
            remote.pairing().open = true;
        }
        ui_thread::invoke(changed);
    });
}

impl RemotePage {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let weak = cx.entity().downgrade();
        PAGE.with(|p| *p.borrow_mut() = Some(weak));
        RemotePage {
            scroll: ScrollArea::new(),
            desk: Desk::default(),
            notes: Vec::new(),
            wake: None,
            waiting: None,
            asked: false,
            held: false,
            watching: false,
            drawn: Instant::now(),
        }
    }

    /// The page is shown: from now on a new device may ask, until it is left.
    pub fn on_enter(&mut self, cx: &mut Context<Self>) {
        self.drawn = Instant::now();
        open_door();
        if self.wake.is_none() {
            let weak = cx.entity().downgrade();
            ui_thread::spawn(
                "remote-wake",
                || {
                    let armed = os::wakes();
                    Wake {
                        cards: os::cards()
                            .into_iter()
                            .map(|c| {
                                let may = armed.iter().any(|a| a.starts_with(&c.name));
                                (c.name.into(), c.wired, may)
                            })
                            .collect(),
                    }
                },
                move |wake, cx| {
                    let _ = weak.update(cx, |page, cx| {
                        page.wake = Some(wake);
                        cx.notify();
                    });
                },
            );
        }
        if !std::mem::replace(&mut self.watching, true) {
            cx.spawn(async move |page, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    let goes_on = page.update(cx, |page, cx| {
                        // not drawn for a while: another page is shown
                        if page.drawn.elapsed() > Duration::from_secs(4) {
                            page.watching = false;
                            if let Some(remote) = remote::get() {
                                remote.pairing().open = false;
                            }
                            return false;
                        }
                        page.look(cx);
                        true
                    });
                    if !goes_on.unwrap_or(false) {
                        break;
                    }
                }
            })
            .detach();
        }
    }

    /// Whether a device waits for its digits.
    fn look(&mut self, cx: &mut Context<Self>) {
        // the page can be there before the rest of the app has started
        if remote::get().is_some_and(|r| !r.pairing().open) {
            open_door();
        }
        let waiting = remote::get()
            .and_then(|r| r.pairing().waiting().map(|(name, ..)| name.to_string()));
        if waiting.is_none() {
            self.asked = false;
        }
        if let Some(name) = waiting.clone().filter(|_| !self.asked) {
            self.asked = true;
            cx.defer(move |cx| ask_code(&name, cx));
        }
        self.waiting = waiting;
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        ui_thread::spawn(
            "remote",
            || {
                remote::get().map(|r| {
                    (
                        r.desk(),
                        hub_remote::desk::notes(&r.folder),
                        screen::held(&r.folder).is_some(),
                    )
                })
            },
            move |data, cx| {
                let _ = weak.update(cx, |page, cx| {
                    if let Some((desk, notes, held)) = data {
                        (page.desk, page.notes, page.held) = (desk, notes, held);
                    }
                    cx.notify();
                });
            },
        );
    }

    fn access(&self) -> AnyElement {
        let on = !self.desk.paused;
        let problem = remote::get().and_then(|r| r.door());
        card()
            .child(
                line(
                    t("allow"),
                    if on { t("allow_text") } else { t("paused_text") },
                )
                .child(switch("remote-allow", on, false).on_click(move |_, _, _| {
                    std::thread::spawn(move || {
                        if let Some(remote) = remote::get() {
                            remote.pause(on);
                        }
                    });
                })),
            )
            .children(problem.map(|_| small(t("no_door")).text_color(hex(theme::ERROR))))
            .when(self.held, |d| {
                d.child(
                    line(t("screen_held"), t("screen_held_text")).child(
                        button("remote-screen", ButtonTheme::Outline)
                            .label(t("screen_back"))
                            .on_click(|_, _, _| {
                                std::thread::spawn(|| {
                                    if let Some(remote) = remote::get() {
                                        let _ = screen::end(&remote.folder);
                                    }
                                    ui_thread::invoke(changed);
                                });
                            }),
                    ),
                )
            })
            .into_any_element()
    }

    fn pairing(&self) -> AnyElement {
        let out = card().child(heading(t("pair_title")));
        match &self.waiting {
            Some(name) => {
                let asked = name.clone();
                out.child(
                    line(
                        tr_with("hub_remote.wants", &[("name", name.clone().into())]),
                        t("type_digits"),
                    )
                    .child(
                        button("remote-type", ButtonTheme::Primary)
                            .label(t("type"))
                            .on_click(move |_, _, cx| ask_code(&asked, cx)),
                    )
                    .child(
                        button("remote-refuse", ButtonTheme::Outline)
                            .label(t("refuse"))
                            .on_click(|_, _, _| {
                                if let Some(remote) = remote::get() {
                                    remote.pairing().refuse();
                                }
                            }),
                    ),
                )
            }
            None => out.child(small(t("pair_text"))),
        }
        .into_any_element()
    }

    fn devices(&self) -> Vec<AnyElement> {
        self.desk
            .devices
            .iter()
            .enumerate()
            .map(|(at, device)| {
                let (id, name) = (device.id.clone(), device.name.clone());
                let mut out = card().child(
                    line(
                        device.name.clone(),
                        tr_with("hub_remote.last", &[("time", ago(device.last_ms).to_string().into())]),
                    )
                    .child(
                        button(("remote-remove", at), ButtonTheme::Danger)
                            .label(t("remove"))
                            .on_click(move |_, _, cx| {
                                let id = id.clone();
                                modal::confirm(
                                    Confirm::new(
                                        tr_with(
                                            "hub_remote.remove_title",
                                            &[("name", name.clone().into())],
                                        ),
                                        t("remove_text"),
                                        t("remove"),
                                        t("cancel"),
                                        true,
                                        move |_, _| {
                                            let id = id.clone();
                                            change(move |d| d.devices.retain(|o| o.id != id));
                                        },
                                    ),
                                    cx,
                                );
                            }),
                    ),
                );
                for (n, (right, _)) in RIGHTS.iter().enumerate() {
                    let on = device.rights.get(*right).copied().unwrap_or(false);
                    let id = device.id.clone();
                    out = out.child(line(t(&format!("right_{right}")), "").child(
                        switch(("remote-right", at * 100 + n), on, false).on_click(
                            move |_, _, _| {
                                let (id, right) = (id.clone(), right.to_string());
                                change(move |d| {
                                    if let Some(one) = d.devices.iter_mut().find(|o| o.id == id) {
                                        one.rights.insert(right, !on);
                                    }
                                });
                            },
                        ),
                    ));
                }
                out.into_any_element()
            })
            .collect()
    }

    fn folders(&self) -> AnyElement {
        let mut out = card().child(heading(t("folders"))).child(small(t("folders_text")));
        for (at, folder) in self.desk.folders.iter().enumerate() {
            let (write, gone) = (folder.id.clone(), folder.id.clone());
            let on = folder.write;
            out = out.child(
                line(folder.path.display().to_string(), t("may_write"))
                    .child(
                        switch(("remote-write", at), on, false).on_click(move |_, _, _| {
                            let id = write.clone();
                            change(move |d| {
                                if let Some(one) = d.folders.iter_mut().find(|o| o.id == id) {
                                    one.write = !on;
                                }
                            });
                        }),
                    )
                    .child(
                        button(("remote-folder", at), ButtonTheme::Outline)
                            .label(t("take_away"))
                            .on_click(move |_, _, _| {
                                let id = gone.clone();
                                change(move |d| d.folders.retain(|o| o.id != id));
                            }),
                    ),
            );
        }
        out.child(
            div().flex().child(
                button("remote-give", ButtonTheme::Outline)
                    .label(t("give"))
                    .on_click(|_, _, _| {
                        let title = t("give").to_string();
                        ui_thread::spawn(
                            "remote-folder",
                            move || {
                                let path = FileDialog::new().set_title(title).pick_folder()?;
                                Some(remote::get()?.give(path))
                            },
                            |done, cx| {
                                if let Some(Err(_)) = done {
                                    toast::error(t("too_wide"), cx);
                                }
                            },
                        );
                    }),
            ),
        )
        .into_any_element()
    }

    fn network(&self) -> AnyElement {
        let port = self.desk.port;
        let mut out = card().child(heading(t("network"))).child(
            line(t("firewall"), t("firewall_text")).child(
                button("remote-firewall", ButtonTheme::Outline)
                    .label(t("firewall_allow"))
                    .on_click(move |_, _, _| {
                        ui_thread::spawn(
                            "remote-firewall",
                            move || os::firewall(port),
                            |done, cx| match done {
                                Ok(()) => toast::success(t("firewall_done"), cx),
                                Err(_) => toast::error(t("firewall_refused"), cx),
                            },
                        );
                    }),
            ),
        );
        for (name, wired, may) in self.wake.iter().flat_map(|w| &w.cards) {
            out = out.child(line(
                format!("{}: {name}", if *wired { t("cable") } else { "Wi-Fi".into() }),
                if *may { t("wakes") } else { t("wakes_not") },
            ));
        }
        out.into_any_element()
    }

    fn log(&self) -> AnyElement {
        let mut out = card().child(heading(t("log")));
        if self.notes.is_empty() {
            out = out.child(small(t("log_empty")));
        }
        for note in self.notes.iter().take(12) {
            let text = |key: &str| note[key].as_str().unwrap_or_default().to_string();
            let (what, how) = (text("what").replace('/', "_"), text("how"));
            out = out.child(
                div()
                    .flex()
                    .gap(px(12.))
                    .text_size(px(theme::SMALL_SIZE))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(format!("{}: {}", text("device"), t(&format!("did_{what}")))),
                    )
                    .child(
                        div()
                            .text_color(hex(if matches!(how.as_str(), "ok" | "asked") {
                                theme::SUBTLE
                            } else {
                                theme::WARNING
                            }))
                            .child(match how.as_str() {
                                "ok" => t("log_done"),
                                "asked" => t("log_asked"),
                                "no-right" => t("log_no_right"),
                                _ => t("log_failed"),
                            }),
                    )
                    .child(small(ago(note["atMs"].as_u64().unwrap_or(0)))),
            );
        }
        out.into_any_element()
    }
}

impl Render for RemotePage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Instant::now();
        self.drawn = now;
        let content = div()
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                div()
                    .child(
                        div()
                            .text_size(px(22.))
                            .font_weight(FontWeight::BOLD)
                            .child(t("title")),
                    )
                    .child(small(t("description"))),
            )
            .child(self.access())
            .child(self.pairing())
            .children(self.devices())
            .child(self.folders())
            .child(self.network())
            .child(self.log());
        let body = self.scroll.render(now, window, content);
        div()
            .id("remote")
            .size_full()
            .relative()
            .bg(hex(theme::BACKGROUND))
            .map(crate::custom_theme::apply::page_root)
            .text_size(px(theme::BODY_SIZE))
            .line_height(relative(1.362))
            .text_color(hex(theme::MUTED))
            .on_scroll_wheel(cx.listener(|page: &mut RemotePage, ev, _, cx| {
                if page.scroll.wheel(ev) {
                    cx.notify();
                }
            }))
            .child(body)
    }
}
