// The app's dialogs: confirming, saving to a preset on the amp, saving to the computer.
use dioxus::prelude::*;

use crate::protocol::codec::{Preset, NAME_BYTES, PRESET_COUNT};

#[component]
fn Dialog(title: String, children: Element, actions: Element, on_cancel: EventHandler<()>) -> Element {
    rsx! {
        div { class: "backdrop", onmousedown: move |_| on_cancel.call(()),
            div {
                class: "dialog",
                role: "dialog",
                "aria-modal": "true",
                "aria-label": "{title}",
                onmousedown: move |event| event.stop_propagation(),
                onkeydown: move |event: KeyboardEvent| {
                    if event.key() == Key::Escape {
                        on_cancel.call(());
                    }
                },
                h2 { "{title}" }
                {children}
                div { class: "actions", {actions} }
            }
        }
    }
}

/// Gives the element the focus once it is on the page.
async fn focus(event: MountedEvent) {
    let _ = event.set_focus(true).await;
}

#[component]
pub fn ConfirmDialog(title: String, text: String, confirm: String, on_confirm: EventHandler<()>, on_cancel: EventHandler<()>) -> Element {
    rsx! {
        Dialog {
            title,
            on_cancel,
            actions: rsx! {
                button { r#type: "button", onclick: move |_| on_cancel.call(()), "取消" }
                button { r#type: "button", class: "primary", onmounted: focus, onclick: move |_| on_confirm.call(()), "{confirm}" }
            },
            p { "{text}" }
        }
    }
}

#[component]
fn NameField(name: String, on_name: EventHandler<String>) -> Element {
    let used = name.len();
    rsx! {
        label { class: "field",
            span { "名字" }
            span { class: "limited",
                input { value: "{name}", maxlength: "40", onmounted: focus, oninput: move |event: FormEvent| on_name.call(event.value()) }
                small { "data-over": (used > NAME_BYTES).then_some(""), "{used} / {NAME_BYTES} bytes" }
            }
        }
    }
}

#[component]
pub fn SaveToAmpDialog(presets: Vec<Option<Preset>>, slot: usize, name: String, on_save: EventHandler<(usize, String)>, on_cancel: EventHandler<()>) -> Element {
    let mut slot = use_signal(|| slot);
    let mut name = use_signal(|| name);
    let trimmed = name.read().trim().to_string();
    rsx! {
        Dialog {
            title: "箱头保存",
            on_cancel,
            actions: rsx! {
                button { r#type: "button", onclick: move |_| on_cancel.call(()), "取消" }
                button {
                    r#type: "button",
                    class: "primary",
                    disabled: trimmed.is_empty(),
                    onclick: move |_| on_save.call((slot(), name.read().trim().to_string())),
                    "保存"
                }
            },
            label { class: "field",
                span { "位置" }
                select {
                    onchange: move |event: FormEvent| {
                        if let Ok(index) = event.value().parse() {
                            slot.set(index);
                        }
                    },
                    for index in 0..PRESET_COUNT {
                        option { key: "{index}", value: "{index}", selected: index == slot(),
                            {format!("{:02}  {}", index + 1, presets.get(index).and_then(Option::as_ref).map_or("…", |preset| preset.tone.name.as_str()))}
                        }
                    }
                }
            }
            NameField { name: name(), on_name: move |text| name.set(text) }
        }
    }
}

#[component]
pub fn SaveToComputerDialog(name: String, taken: Vec<String>, on_save: EventHandler<String>, on_cancel: EventHandler<()>) -> Element {
    let mut name = use_signal(|| name);
    let trimmed = name.read().trim().to_string();
    let replaces = taken.contains(&trimmed);
    rsx! {
        Dialog {
            title: "本地保存",
            on_cancel,
            actions: rsx! {
                button { r#type: "button", onclick: move |_| on_cancel.call(()), "取消" }
                button {
                    r#type: "button",
                    class: "primary",
                    disabled: trimmed.is_empty(),
                    onclick: move |_| on_save.call(name.read().trim().to_string()),
                    "保存"
                }
            },
            label { class: "field",
                span { "名字" }
                input {
                    value: "{name}",
                    maxlength: "60",
                    onmounted: focus,
                    oninput: move |event: FormEvent| name.set(event.value()),
                    onkeydown: move |event: KeyboardEvent| {
                        let text = name.read().trim().to_string();
                        if event.key() == Key::Enter && !text.is_empty() {
                            on_save.call(text);
                        }
                    },
                }
            }
            if replaces {
                p { class: "warning", "电脑里已经有同名的音色，会替换它。" }
            }
        }
    }
}
