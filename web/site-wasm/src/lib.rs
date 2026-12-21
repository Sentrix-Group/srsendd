//! The interactive parts of the website: theme switch, install tabs, the
//! example card in the hero. Without this module the page is complete, follows the
//! system theme and shows the card in its first state.

use std::cell::Cell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{Document, Element, Event, EventTarget, HtmlElement, KeyboardEvent, Window};

/// Runs once when the module is loaded.
#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    let window = web_sys::window().ok_or("no window")?;
    let document = window.document().ok_or("no document")?;
    theme_switch(&document)?;
    menu(&document)?;
    install_tabs(&document)?;
    card_cycle(&window, &document)
}

fn all(document: &Document, selector: &str) -> Result<Vec<Element>, JsValue> {
    let list = document.query_selector_all(selector)?;
    Ok((0..list.length())
        .filter_map(|i| list.item(i))
        .filter_map(|n| n.dyn_into().ok())
        .collect())
}

fn listen(
    target: &EventTarget,
    event: &str,
    handler: impl FnMut(Event) + 'static,
) -> Result<(), JsValue> {
    let closure = Closure::<dyn FnMut(Event)>::new(handler);
    target.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref())?;
    // The listener lives as long as the page.
    closure.forget();
    Ok(())
}

/// Saves the choice and applies it to `<html>`. "system" removes both.
fn choose_theme(document: &Document, value: &str) {
    // Storage can be blocked; web-sys turns that exception into an `Err` and the
    // choice still applies for this visit.
    if let Some(Ok(Some(storage))) = web_sys::window().map(|w| w.local_storage()) {
        let _ = if value == "system" {
            storage.remove_item("theme")
        } else {
            storage.set_item("theme", value)
        };
    }
    if let Some(root) = document.document_element() {
        let _ = if value == "system" {
            root.remove_attribute("data-theme")
        } else {
            root.set_attribute("data-theme", value)
        };
    }
}

fn press(buttons: &[Element], value: &str) {
    for b in buttons {
        let on = b.get_attribute("data-theme-value").as_deref() == Some(value);
        let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
    }
}

fn theme_switch(document: &Document) -> Result<(), JsValue> {
    let buttons = all(document, "[data-theme-value]")?;
    // theme-init.js has already applied a saved choice to <html>.
    let current = document
        .document_element()
        .and_then(|r| r.get_attribute("data-theme"));
    press(&buttons, current.as_deref().unwrap_or("system"));
    for button in &buttons {
        let Some(value) = button.get_attribute("data-theme-value") else {
            continue;
        };
        let (document, buttons) = (document.clone(), buttons.clone());
        listen(button, "click", move |_| {
            choose_theme(&document, &value);
            press(&buttons, &value);
        })?;
    }
    for group in all(document, "[data-theme-switch]")? {
        group.remove_attribute("hidden")?;
    }
    Ok(())
}

/// A link within the page leaves the popover menu open over its target.
fn menu(document: &Document) -> Result<(), JsValue> {
    let Some(nav) = document.query_selector("#menu")? else {
        return Ok(());
    };
    let nav: HtmlElement = nav.dyn_into()?;
    for link in all(document, "#menu a[href^='#']")? {
        let nav = nav.clone();
        listen(&link, "click", move |_| {
            // An error only means that the menu was not open.
            let _ = nav.hide_popover();
        })?;
    }
    Ok(())
}

fn select(tabs: &[Element], panels: &[Element], index: usize) {
    for (i, (tab, panel)) in tabs.iter().zip(panels).enumerate() {
        let on = i == index;
        let _ = tab.set_attribute("aria-selected", if on { "true" } else { "false" });
        let _ = tab.set_attribute("tabindex", if on { "0" } else { "-1" });
        let _ = panel.toggle_attribute_with_force("hidden", !on);
    }
}

fn install_tabs(document: &Document) -> Result<(), JsValue> {
    let tabs = all(document, "[data-tabs] [role=tab]")?;
    let panels = all(document, "[data-tabs] .panel")?;
    if tabs.is_empty() || tabs.len() != panels.len() {
        return Ok(());
    }
    for (i, (tab, panel)) in tabs.iter().zip(&panels).enumerate() {
        panel.set_attribute("role", "tabpanel")?;
        panel.set_attribute("aria-labelledby", &tab.id())?;

        let (t, p) = (tabs.clone(), panels.clone());
        listen(tab, "click", move |_| select(&t, &p, i))?;

        let (t, p) = (tabs.clone(), panels.clone());
        listen(tab, "keydown", move |event| {
            let Some(key) = event.dyn_ref::<KeyboardEvent>().map(KeyboardEvent::key) else {
                return;
            };
            let len = t.len();
            let next = match key.as_str() {
                "ArrowRight" => (i + 1) % len,
                "ArrowLeft" => (i + len - 1) % len,
                "Home" => 0,
                "End" => len - 1,
                _ => return,
            };
            event.prevent_default();
            select(&t, &p, next);
            if let Some(el) = t[next].dyn_ref::<HtmlElement>() {
                let _ = el.focus();
            }
        })?;
    }
    select(&tabs, &panels, 0);
    for el in all(document, "[data-tabs] [role=tablist]")? {
        el.remove_attribute("hidden")?;
    }
    for el in all(document, "[data-tabs]")? {
        el.set_attribute("class", "enhanced")?;
    }
    Ok(())
}

/// One step of the card cycle.
const TICK_MS: i32 = 100;
/// The cycle: waiting, then receiving, then done. 11 seconds in all.
const INCOMING_TICKS: u32 = 40;
const RECEIVING_TICKS: u32 = 45;
const RECEIVED_TICKS: u32 = 25;

struct Card {
    root: Element,
    segments: Vec<Element>,
    mb: Element,
    percent: Element,
    total_mb: u32,
}

impl Card {
    fn find(document: &Document) -> Result<Option<Card>, JsValue> {
        let Some(root) = document.query_selector("[data-card]")? else {
            return Ok(None);
        };
        let (Some(mb), Some(percent)) = (
            root.query_selector("[data-mb]")?,
            root.query_selector("[data-percent]")?,
        ) else {
            return Ok(None);
        };
        let total_mb = root
            .get_attribute("data-total-mb")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        Ok(Some(Card {
            segments: all(document, "[data-card] .bar i")?,
            root,
            mb,
            percent,
            total_mb,
        }))
    }

    fn show(&self, tick: u32) {
        let tick = tick % (INCOMING_TICKS + RECEIVING_TICKS + RECEIVED_TICKS);
        let (state, done) = if tick < INCOMING_TICKS {
            ("incoming", 0)
        } else if tick < INCOMING_TICKS + RECEIVING_TICKS {
            ("receiving", tick - INCOMING_TICKS)
        } else {
            ("received", RECEIVING_TICKS)
        };
        let _ = self.root.set_attribute("data-state", state);
        self.mb.set_text_content(Some(&format!(
            "{} MB / {} MB",
            self.total_mb * done / RECEIVING_TICKS,
            self.total_mb
        )));
        self.percent
            .set_text_content(Some(&format!("{}%", 100 * done / RECEIVING_TICKS)));
        let full = self.segments.len() * done as usize / RECEIVING_TICKS as usize;
        for (i, segment) in self.segments.iter().enumerate() {
            let _ = segment.set_attribute("class", if i < full { "full" } else { "" });
        }
    }
}

/// Cycles the card, unless the visitor asked for reduced motion. The parcels are
/// CSS and follow the same setting there.
fn card_cycle(window: &Window, document: &Document) -> Result<(), JsValue> {
    let Some(card) = Card::find(document)? else {
        return Ok(());
    };
    let Some(reduce) = window.match_media("(prefers-reduced-motion: reduce)")? else {
        return Ok(());
    };
    let card = Rc::new(card);
    let tick = Rc::new(Cell::new(0));
    let step = {
        let (card, tick) = (card.clone(), tick.clone());
        Closure::<dyn FnMut()>::new(move || {
            tick.set(tick.get() + 1);
            card.show(tick.get());
        })
    };
    let timer = Cell::new(None::<i32>);
    let apply = {
        let (window, reduce) = (window.clone(), reduce.clone());
        move || {
            if let Some(id) = timer.take() {
                window.clear_interval_with_handle(id);
            }
            if reduce.matches() {
                tick.set(0);
                card.show(0);
            } else {
                let id = window.set_interval_with_callback_and_timeout_and_arguments_0(
                    step.as_ref().unchecked_ref(),
                    TICK_MS,
                );
                timer.set(id.ok());
            }
        }
    };
    apply();
    listen(&reduce, "change", move |_| apply())
}
