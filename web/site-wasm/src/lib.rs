//! The interactive parts of the website: the theme switch and the device
//! boxes. Without this module the page is complete, follows the system theme
//! and shows every device.

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{Document, Element, Event, EventTarget, HtmlElement, KeyboardEvent};

/// Runs once when the module is loaded.
#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    let window = web_sys::window().ok_or("no window")?;
    let document = window.document().ok_or("no document")?;
    theme_switch(&document)?;
    device_tabs(&document)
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

fn select(tabs: &[Element], panels: &[Element], index: usize) {
    for (i, (tab, panel)) in tabs.iter().zip(panels).enumerate() {
        let on = i == index;
        let _ = tab.set_attribute("aria-selected", if on { "true" } else { "false" });
        let _ = tab.set_attribute("tabindex", if on { "0" } else { "-1" });
        let _ = panel.toggle_attribute_with_force("hidden", !on);
    }
}

/// The device boxes of the home page are tabs: one panel shows at a time.
/// Until this runs the boxes are hidden and every panel shows.
fn device_tabs(document: &Document) -> Result<(), JsValue> {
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
    Ok(())
}
