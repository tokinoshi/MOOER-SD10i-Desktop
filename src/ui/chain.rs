// The modules in the order the signal goes through them. Click one to edit it; drag one, or press Alt+←/→ on it,
// to move it.
use dioxus::prelude::*;

use crate::protocol::catalog::{model_of, ModuleId};
use crate::protocol::codec::Tone;

fn moved(order: &[ModuleId], id: ModuleId, to: usize) -> Vec<ModuleId> {
    let mut rest: Vec<ModuleId> = order.iter().copied().filter(|&item| item != id).collect();
    rest.insert(to.min(rest.len()), id);
    rest
}

#[component]
pub fn ChainStrip(tone: Tone, selected: ModuleId, on_select: EventHandler<ModuleId>, on_toggle: EventHandler<ModuleId>, on_order: EventHandler<Vec<ModuleId>>) -> Element {
    let mut dragging = use_signal(|| None::<ModuleId>);
    let mut over = use_signal(|| None::<ModuleId>);
    let order = tone.order.clone();
    let place = |id: ModuleId| order.iter().position(|&item| item == id).unwrap_or(0);

    rsx! {
        ol { class: "chain", "aria-label": "信号链",
            for (index, id) in order.iter().copied().enumerate() {
                {
                    let module = *tone.module(id);
                    let spec = id.spec();
                    let model = model_of(id, module.code).map_or_else(|| format!("#{}", module.code), |model| model.label.to_string());
                    // Dropped on a module, the one dragged takes its place: after it when coming from the left.
                    let drop = match (dragging(), over()) {
                        (Some(from), Some(target)) if target == id && from != id => Some(if place(from) < index { "after" } else { "before" }),
                        _ => None,
                    };
                    let order = order.clone();
                    let keyed = order.clone();
                    rsx! {
                        li {
                            key: "{id.key()}",
                            class: "block",
                            "data-module": id.key(),
                            "data-selected": (id == selected).then_some(""),
                            "data-on": module.on.then_some(""),
                            "data-dragging": (dragging() == Some(id)).then_some(""),
                            "data-drop": drop,
                            draggable: "true",
                            tabindex: "0",
                            onclick: move |_| on_select.call(id),
                            onkeydown: move |event: KeyboardEvent| {
                                let key = event.key();
                                if event.modifiers().alt() && (key == Key::ArrowLeft || key == Key::ArrowRight) {
                                    event.prevent_default();
                                    let to = if key == Key::ArrowLeft { index.saturating_sub(1) } else { index + 1 };
                                    on_order.call(moved(&keyed, id, to));
                                    // Moved, the block loses the focus; it is given back once it is in its new place.
                                    document::eval(&format!(r#"setTimeout(() => document.querySelector('[data-module="{}"]')?.focus(), 50)"#, id.key()));
                                } else if key == Key::Enter || key == Key::Character(" ".into()) {
                                    event.prevent_default();
                                    on_select.call(id);
                                }
                            },
                            ondragstart: move |_| dragging.set(Some(id)),
                            ondragover: move |event: DragEvent| {
                                if dragging().is_some() {
                                    event.prevent_default();
                                    if over() != Some(id) {
                                        over.set(Some(id));
                                    }
                                }
                            },
                            ondrop: move |event: DragEvent| {
                                event.prevent_default();
                                if let Some(from) = dragging() {
                                    if from != id {
                                        on_order.call(moved(&order, from, index));
                                    }
                                }
                                dragging.set(None);
                                over.set(None);
                            },
                            ondragend: move |_| {
                                dragging.set(None);
                                over.set(None);
                            },
                            span { class: "block-text",
                                span { class: "block-name", "{spec.label}" }
                                span { class: "block-model", "{model}" }
                            }
                            button {
                                r#type: "button",
                                role: "switch",
                                class: "toggle",
                                "aria-label": spec.label,
                                "aria-checked": if module.on { "true" } else { "false" },
                                draggable: "false",
                                onclick: move |event| {
                                    event.stop_propagation();
                                    on_toggle.call(id);
                                },
                                onkeydown: move |event| event.stop_propagation(),
                            }
                        }
                    }
                }
            }
        }
    }
}
