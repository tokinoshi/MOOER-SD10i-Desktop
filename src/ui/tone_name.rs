// The open tone's name: double-click it to rename it. Enter or leaving the box keeps the new name, Esc drops it.
use dioxus::prelude::*;

#[component]
pub fn ToneName(name: String, on_rename: EventHandler<String>) -> Element {
    let mut draft = use_signal(|| None::<String>);
    // Set by Esc, so the blur that may follow when the box goes away does not keep the name.
    let mut dropped = use_signal(|| false);

    let Some(text) = draft() else {
        let edit = name.clone();
        return rsx! {
            span {
                class: "tone-name",
                ondoubleclick: move |_| {
                    dropped.set(false);
                    draft.set(Some(edit.clone()));
                },
                if name.is_empty() { "未命名" } else { "{name}" }
            }
        };
    };

    let mut done = move || {
        let next = draft.read().as_deref().map(str::trim).unwrap_or_default().to_string();
        if !next.is_empty() && !dropped() {
            on_rename.call(next);
        }
        draft.set(None);
    };
    rsx! {
        input {
            class: "tone-name-input",
            value: "{text}",
            maxlength: "60",
            onmounted: move |event: MountedEvent| async move {
                let _ = event.set_focus(true).await;
                document::eval("document.activeElement?.select?.()");
            },
            oninput: move |event: FormEvent| draft.set(Some(event.value())),
            onblur: move |_| {
                if draft.read().is_some() {
                    done();
                }
            },
            onkeydown: move |event: KeyboardEvent| {
                if event.key() == Key::Enter {
                    done();
                } else if event.key() == Key::Escape {
                    dropped.set(true);
                    draft.set(None);
                }
            },
        }
    }
}
