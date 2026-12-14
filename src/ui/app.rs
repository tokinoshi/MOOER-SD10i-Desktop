// The app: connect to the amp, pick one of its presets, change it with the amp following along, save it back into a
// preset or onto the computer. Without the amp, tones on the computer can still be opened and changed.
use std::future::Future;
use std::time::Duration;

use dioxus::prelude::*;

use super::chain::ChainStrip;
use super::dialogs::{ConfirmDialog, SaveToAmpDialog, SaveToComputerDialog};
use super::editor::ModuleEditor;
use super::tone_name::ToneName;
use crate::amp::{AmpError, AmpEvent, AmpLink};
use crate::library::{self, SavedTone};
use crate::protocol::catalog::ModuleId;
use crate::protocol::codec::{blank_tone, same_tone, with_numbers, ModuleState, Preset, Tone, PRESET_COUNT};

#[derive(Clone, Copy, PartialEq)]
enum Status {
    Idle,
    Connecting,
    Connected,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Amp,
    Computer,
}

/// What a confirmation is for.
#[derive(Clone, PartialEq)]
enum Action {
    PickPreset(usize),
    OpenSaved(SavedTone),
    AddSaved,
    RemoveSaved(SavedTone),
}

#[derive(Clone, PartialEq)]
enum Dialog {
    Amp,
    Computer,
    Confirm { title: &'static str, text: String, confirm: &'static str, action: Action },
}

const LEAVE: &str = "当前有未保存的音色改动，确认放弃修改吗？";

/// The app's state, and what can be done with it.
#[derive(Clone, Copy)]
struct Ui {
    link: Signal<Option<AmpLink>>,
    status: Signal<Status>,
    version: Signal<String>,
    presets: Signal<Vec<Option<Preset>>>,
    // What is being edited; what it was when opened or last saved (to tell whether it changed); its preset on the amp.
    tone: Signal<Option<Tone>>,
    base: Signal<Option<Tone>>,
    slot: Signal<Option<usize>>,
    selected: Signal<ModuleId>,
    library: Signal<Vec<SavedTone>>,
    // The local preset the open tone came from: saving locally changes that one, under its new name if renamed.
    saved_id: Signal<Option<String>>,
    tab: Signal<Tab>,
    dialog: Signal<Option<Dialog>>,
    // An error to show for a moment at the bottom, and how many have been shown (so an old one's timer leaves a new one).
    message: Signal<Option<String>>,
    messages: Signal<u64>,
    busy: Signal<bool>,
}

impl Ui {
    fn use_new() -> Ui {
        Ui {
            link: use_signal(|| None),
            status: use_signal(|| Status::Idle),
            version: use_signal(String::new),
            presets: use_signal(|| vec![None; PRESET_COUNT]),
            tone: use_signal(|| None),
            base: use_signal(|| None),
            slot: use_signal(|| None),
            selected: use_signal(|| ModuleId::Amp),
            library: use_signal(library::load),
            saved_id: use_signal(|| None),
            tab: use_signal(|| Tab::Amp),
            dialog: use_signal(|| None),
            message: use_signal(|| None),
            messages: use_signal(|| 0),
            busy: use_signal(|| false),
        }
    }

    fn changed(&self) -> bool {
        match (&*self.tone.read(), &*self.base.read()) {
            (Some(tone), Some(base)) => !same_tone(tone, base) || tone.name != base.name,
            _ => false,
        }
    }

    fn connected(&self) -> bool {
        *self.status.read() == Status::Connected && self.link.read().is_some()
    }

    fn amp(&self) -> Option<AmpLink> {
        self.link.read().clone()
    }

    fn show(mut self, text: impl Into<String>) {
        self.message.set(Some(text.into()));
        let shown = *self.messages.read() + 1;
        self.messages.set(shown);
        spawn(async move {
            tokio::time::sleep(Duration::from_secs(3)).await;
            if *self.messages.read() == shown {
                self.message.set(None);
            }
        });
    }

    fn fail(self, error: AmpError) {
        if let Some(text) = error.message() {
            self.show(text);
        }
    }

    /// Runs a step with the amp, one at a time, showing what went wrong.
    fn run(mut self, step: impl Future<Output = Result<(), AmpError>> + 'static) {
        self.busy.set(true);
        spawn(async move {
            let result = step.await;
            self.busy.set(false);
            if let Err(error) = result {
                self.fail(error);
            }
        });
    }

    fn put_preset(mut self, preset: &Preset) {
        if let Some(item) = self.presets.write().get_mut(preset.slot) {
            *item = Some(preset.clone());
        }
    }

    fn open(mut self, preset: Preset) {
        self.tone.set(Some(preset.tone.clone()));
        self.base.set(Some(preset.tone.clone()));
        self.slot.set(Some(preset.slot));
        self.saved_id.set(None);
        self.put_preset(&preset);
    }

    fn keep_library(mut self, next: Vec<SavedTone>) {
        if let Err(error) = library::save(&next) {
            self.show(error.to_string());
        }
        self.library.set(next);
    }

    fn connect(mut self) {
        self.run(async move {
            self.status.set(Status::Connecting);
            let (amp, mut events) = match AmpLink::connect().await {
                Ok(connected) => connected,
                Err(error) => {
                    self.status.set(Status::Idle);
                    return Err(error);
                }
            };
            let listened = amp.clone();
            spawn(async move {
                while let Some(event) = events.recv().await {
                    if self.link.read().as_ref() != Some(&listened) {
                        break;
                    }
                    match event {
                        AmpEvent::Disconnected => {
                            self.link.set(None);
                            self.status.set(Status::Idle);
                            self.show("蓝牙连接断开");
                        }
                        AmpEvent::Current(preset) => self.open(preset),
                        AmpEvent::Module(id, numbers) => {
                            if let Some(tone) = self.tone.write().as_mut() {
                                *tone.module_mut(id) = with_numbers(tone.module(id), &numbers);
                            }
                        }
                    }
                }
            });
            self.link.set(Some(amp.clone()));
            self.status.set(Status::Connected);
            self.version.set(amp.version().await.unwrap_or_default());
            let current = amp.read_current().await?;
            let local = self.tone.read().clone();
            if let Some(local) = local {
                // A tone was open before connecting: the amp plays it now (unsaved, like any change).
                amp.send_tone(&local).await?;
                self.slot.set(Some(current.slot));
                self.base.set(Some(current.tone.clone()));
                self.put_preset(&current);
            } else {
                self.open(current);
            }
            let mut missed = 0;
            for index in 0..PRESET_COUNT {
                if self.link.read().as_ref() != Some(&amp) {
                    return Ok(());
                }
                match amp.read_preset(index).await {
                    Ok(preset) => self.put_preset(&preset),
                    Err(_) => missed += 1,
                }
            }
            if missed > 0 {
                self.show("部分预设读取失败，请重新连接");
            }
            Ok(())
        });
    }

    fn disconnect(mut self) {
        if let Some(amp) = self.link.take() {
            amp.disconnect();
        }
        self.status.set(Status::Idle);
    }

    /// Asks first when the open tone has changes that would be lost.
    fn leave(mut self, title: &'static str, action: Action) {
        if self.changed() {
            self.dialog.set(Some(Dialog::Confirm { title, text: LEAVE.into(), confirm: "确认", action }));
        } else {
            self.perform(action);
        }
    }

    fn perform(mut self, action: Action) {
        match action {
            Action::PickPreset(index) => self.run(async move {
                if let Some(amp) = self.amp() {
                    self.open(amp.switch_preset(index).await?);
                }
                Ok(())
            }),
            Action::OpenSaved(saved) => self.run(async move {
                self.tone.set(Some(saved.tone.clone()));
                self.base.set(Some(saved.tone.clone()));
                self.saved_id.set(Some(saved.id.clone()));
                if let Some(amp) = self.amp() {
                    amp.send_tone(&saved.tone).await?;
                }
                Ok(())
            }),
            Action::AddSaved => self.run(async move {
                let library = self.library.read().clone();
                let mut name = "新预设".to_string();
                let mut number = 2;
                while library.iter().any(|item| item.tone.name == name) {
                    name = format!("新预设 {number}");
                    number += 1;
                }
                let tone = blank_tone(&name);
                let id = library::new_id();
                let mut next = library;
                next.push(SavedTone { id: id.clone(), tone: tone.clone() });
                self.saved_id.set(Some(id));
                self.tone.set(Some(tone.clone()));
                self.base.set(Some(tone.clone()));
                self.slot.set(None);
                self.keep_library(next);
                if let Some(amp) = self.amp() {
                    amp.send_tone(&tone).await?;
                }
                Ok(())
            }),
            Action::RemoveSaved(saved) => {
                let next: Vec<SavedTone> = self.library.read().iter().filter(|item| **item != saved).cloned().collect();
                if self.saved_id.read().as_ref() == Some(&saved.id) {
                    self.saved_id.set(None);
                }
                self.keep_library(next);
            }
        }
    }

    /// Back to the tone as it was opened or last saved (the amp too).
    fn revert(mut self) {
        let Some(base) = self.base.read().clone() else { return };
        self.run(async move {
            self.tone.set(Some(base.clone()));
            if let Some(amp) = self.amp() {
                amp.send_tone(&base).await?;
            }
            Ok(())
        });
    }

    fn change_module(mut self, id: ModuleId, state: ModuleState) {
        if let Some(tone) = self.tone.write().as_mut() {
            *tone.module_mut(id) = state;
        }
        if let Some(amp) = self.amp() {
            amp.set_module(id, state);
        }
    }

    fn change_order(mut self, order: Vec<ModuleId>) {
        if let Some(tone) = self.tone.write().as_mut() {
            tone.order = order.clone();
        }
        if let Some(amp) = self.amp() {
            spawn(async move {
                if let Err(error) = amp.set_order(&order).await {
                    self.fail(error);
                }
            });
        }
    }

    fn save_to_amp(mut self, index: usize, name: String) {
        let (Some(amp), Some(tone)) = (self.amp(), self.tone.read().clone()) else { return };
        self.dialog.set(None);
        self.run(async move {
            let preset = amp.save(index, &name).await?;
            self.open(Preset { slot: preset.slot, tone: Tone { name: preset.tone.name, ..tone } });
            Ok(())
        });
    }

    fn save_to_computer(mut self, name: String) {
        let Some(tone) = self.tone.read().clone() else { return };
        let saved = Tone { name: name.clone(), ..tone };
        let library = self.library.read().clone();
        // The open local preset if there is one, else one with the same name; another with the new name is replaced.
        let saved_id = self.saved_id.read().clone();
        let own = library.iter().find(|item| Some(&item.id) == saved_id.as_ref()).or_else(|| library.iter().find(|item| item.tone.name == name));
        let id = own.map_or_else(library::new_id, |item| item.id.clone());
        let mut next: Vec<SavedTone> = library.iter().filter(|item| item.id == id || item.tone.name != name).cloned().collect();
        match next.iter_mut().find(|item| item.id == id) {
            Some(item) => item.tone = saved.clone(),
            None => next.push(SavedTone { id: id.clone(), tone: saved.clone() }),
        }
        self.saved_id.set(Some(id));
        self.dialog.set(None);
        self.tone.set(Some(saved.clone()));
        if self.slot.read().is_none() {
            self.base.set(Some(saved));
        }
        self.keep_library(next);
    }

    fn rename(mut self, name: String) {
        if let Some(tone) = self.tone.write().as_mut() {
            tone.name = name;
        }
    }

    fn import(mut self) {
        spawn(async move {
            let Some(tone) = library::import().await else { return };
            let mut next = self.library.read().clone();
            next.push(SavedTone { id: library::new_id(), tone });
            self.keep_library(next);
            self.tab.set(Tab::Computer);
        });
    }

    fn export(self, tone: Tone) {
        spawn(async move {
            if let Err(error) = library::export(tone).await {
                self.show(error.to_string());
            }
        });
    }
}

#[component]
pub fn App() -> Element {
    let mut ui = Ui::use_new();
    super::window::use_fit();

    let connected = ui.connected();
    let busy = (ui.busy)();
    let status = (ui.status)();
    let tab = (ui.tab)();
    let slot = (ui.slot)();
    let changed = ui.changed();
    let tone = ui.tone.read().clone();
    let selected = (ui.selected)();

    rsx! {
        div { class: "app",
            header { class: "top",
                h1 { "MOOER SD10i" }
                if connected {
                    span { class: "status", "已连接 {ui.version}" }
                }
                button {
                    r#type: "button",
                    class: "power-button",
                    "data-status": match status { Status::Idle => "idle", Status::Connecting => "connecting", Status::Connected => "connected" },
                    disabled: status == Status::Connecting,
                    "aria-label": if connected { "断开箱头" } else { "连接箱头" },
                    onclick: move |_| if connected { ui.disconnect() } else { ui.connect() },
                    svg { view_box: "0 0 24 24", "aria-hidden": "true",
                        path { d: "M12 3v9" }
                        path { d: "M6.3 6.8a8 8 0 1 0 11.4 0" }
                    }
                }
            }

            aside { class: "side",
                div { class: "tabs", role: "tablist",
                    button { r#type: "button", role: "tab", "aria-selected": "{tab == Tab::Amp}", onclick: move |_| ui.tab.set(Tab::Amp), "音箱预设" }
                    button { r#type: "button", role: "tab", "aria-selected": "{tab == Tab::Computer}", onclick: move |_| ui.tab.set(Tab::Computer), "本地预设" }
                    button {
                        r#type: "button",
                        class: "add",
                        disabled: if tab == Tab::Amp { !connected || tone.is_none() || busy } else { busy },
                        "aria-label": if tab == Tab::Amp { "把当前音色存进音箱预设" } else { "新建本地预设" },
                        onclick: move |_| if tab == Tab::Amp { ui.dialog.set(Some(Dialog::Amp)) } else { ui.leave("新建预设", Action::AddSaved) },
                        svg { view_box: "0 0 24 24", "aria-hidden": "true",
                            path { d: "M12 5v14M5 12h14" }
                        }
                    }
                }
                if tab == Tab::Amp {
                    ol { class: "list",
                        if connected {
                            for (index, preset) in ui.presets.read().iter().enumerate() {
                                li { key: "{index}",
                                    button {
                                        r#type: "button",
                                        "data-current": (Some(index) == slot).then_some(""),
                                        disabled: busy || preset.is_none(),
                                        onclick: move |_| ui.leave("切换预设", Action::PickPreset(index)),
                                        span { class: "slot", "{index + 1:02}" }
                                        span { class: "preset-name", {preset.as_ref().map_or("读取中…", |preset| preset.tone.name.as_str())} }
                                    }
                                }
                            }
                        }
                    }
                } else {
                    div { class: "list",
                        ul {
                            for saved in ui.library.read().iter().cloned() {
                                {
                                    let opened = saved.clone();
                                    let exported = saved.tone.clone();
                                    let removed = saved.clone();
                                    rsx! {
                                        li { key: "{saved.id}", class: "saved",
                                            button { r#type: "button", disabled: busy, onclick: move |_| ui.leave("打开音色", Action::OpenSaved(opened.clone())), "{saved.tone.name}" }
                                            span { class: "saved-actions",
                                                button { r#type: "button", "aria-label": "导出", onclick: move |_| ui.export(exported.clone()),
                                                    svg { view_box: "0 0 24 24", "aria-hidden": "true",
                                                        path { d: "M12 4v11M7 10l5 5 5-5M5 20h14" }
                                                    }
                                                }
                                                button {
                                                    r#type: "button",
                                                    "aria-label": "删除",
                                                    onclick: move |_| ui.dialog.set(Some(Dialog::Confirm {
                                                        title: "删除音色",
                                                        text: format!("从电脑里删掉「{}」？", removed.tone.name),
                                                        confirm: "删除",
                                                        action: Action::RemoveSaved(removed.clone()),
                                                    })),
                                                    svg { view_box: "0 0 24 24", "aria-hidden": "true",
                                                        path { d: "M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13" }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    button { r#type: "button", class: "import-button", onclick: move |_| ui.import(), "导入文件" }
                }
            }

            main { class: "main",
                if let Some(tone) = tone.clone() {
                    div { class: "tone-head",
                        h2 {
                            if let (Some(slot), true) = (slot, connected) {
                                span { class: "slot", "{slot + 1:02}" }
                            }
                            ToneName { name: tone.name.clone(), on_rename: move |name| ui.rename(name) }
                        }
                        div { class: "tone-actions",
                            button { r#type: "button", disabled: !changed || busy, onclick: move |_| ui.revert(), "还原预设" }
                            button { r#type: "button", class: "primary", disabled: !connected || busy, onclick: move |_| ui.dialog.set(Some(Dialog::Amp)), "箱头保存" }
                            button { r#type: "button", onclick: move |_| ui.dialog.set(Some(Dialog::Computer)), "本地保存" }
                        }
                    }
                    ChainStrip {
                        tone: tone.clone(),
                        selected,
                        on_select: move |id| ui.selected.set(id),
                        on_toggle: move |id: ModuleId| {
                            let state = ui.tone.read().as_ref().map(|tone| *tone.module(id));
                            if let Some(state) = state {
                                ui.change_module(id, ModuleState { on: !state.on, ..state });
                            }
                        },
                        on_order: move |order| ui.change_order(order),
                    }
                    ModuleEditor { id: selected, state: *tone.module(selected), on_change: move |state| ui.change_module(selected, state) }
                }
            }

            if let Some(message) = ui.message.read().clone() {
                div { class: "message", role: "alert", "{message}" }
            }

            {dialog(ui, tone.as_ref())}
        }
    }
}

fn dialog(mut ui: Ui, tone: Option<&Tone>) -> Element {
    let open = ui.dialog.read().clone();
    match (open, tone) {
        (Some(Dialog::Amp), Some(tone)) => rsx! {
            SaveToAmpDialog {
                presets: ui.presets.read().clone(),
                slot: (ui.slot)().unwrap_or(0),
                name: tone.name.clone(),
                on_save: move |(index, name)| ui.save_to_amp(index, name),
                on_cancel: move |_| ui.dialog.set(None),
            }
        },
        (Some(Dialog::Computer), Some(tone)) => {
            let saved_id = ui.saved_id.read().clone();
            let taken = ui.library.read().iter().filter(|item| Some(&item.id) != saved_id.as_ref()).map(|item| item.tone.name.clone()).collect();
            rsx! {
                SaveToComputerDialog {
                    name: tone.name.clone(),
                    taken,
                    on_save: move |name| ui.save_to_computer(name),
                    on_cancel: move |_| ui.dialog.set(None),
                }
            }
        }
        (Some(Dialog::Confirm { title, text, confirm, action }), _) => rsx! {
            ConfirmDialog {
                title,
                text,
                confirm,
                on_cancel: move |_| ui.dialog.set(None),
                on_confirm: move |_| {
                    ui.dialog.set(None);
                    ui.perform(action.clone());
                },
            }
        },
        _ => rsx! {},
    }
}
