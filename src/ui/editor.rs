// One module of the tone: its model and its knobs.
use dioxus::prelude::*;

use crate::protocol::catalog::{from_raw, model_of, to_raw, Model, ModuleId, Param};
use crate::protocol::codec::{with_model, ModuleState};

/// The models in runs of the same heading.
fn groups(models: &[Model]) -> Vec<(Option<&'static str>, Vec<&Model>)> {
    let mut groups: Vec<(Option<&'static str>, Vec<&Model>)> = Vec::new();
    for model in models {
        match groups.last_mut() {
            Some((group, list)) if *group == model.group => list.push(model),
            _ => groups.push((model.group, vec![model])),
        }
    }
    groups
}

#[component]
pub fn ModuleEditor(id: ModuleId, state: ModuleState, on_change: EventHandler<ModuleState>) -> Element {
    let spec = id.spec();
    let model = model_of(id, state.code);
    let option = |model: &Model| rsx! {
        option { key: "{model.code}", value: "{model.code}", selected: model.code == state.code, "{model.label}" }
    };
    rsx! {
        section { class: "editor", "aria-label": spec.label,
            header { class: "editor-head",
                label { class: "model",
                    span { "型号" }
                    select {
                        onchange: move |event: FormEvent| {
                            if let Ok(code) = event.value().parse() {
                                on_change.call(with_model(id, &state, code));
                            }
                        },
                        if model.is_none() {
                            option { value: "{state.code}", selected: true, "未知型号 #{state.code}" }
                        }
                        for (group, models) in groups(&spec.models) {
                            if let Some(group) = group {
                                optgroup { key: "{group}", label: group,
                                    for model in models {
                                        {option(model)}
                                    }
                                }
                            } else {
                                for model in models {
                                    {option(model)}
                                }
                            }
                        }
                    }
                }
            }
            div { class: "knobs", "data-off": (!state.on).then_some(""),
                for param in model.map(|model| model.params.as_slice()).unwrap_or_default() {
                    {knob(param, state.values[param.slot - 1], move |raw| {
                        let mut next = state;
                        next.values[param.slot - 1] = raw;
                        on_change.call(next);
                    })}
                }
            }
        }
    }
}

/// What a knob shows: a sign when it can go below zero, a decimal when its steps are smaller than one, its unit.
fn shown(param: &Param, value: f64) -> String {
    let sign = if param.min < 0.0 && value > 0.0 { "+" } else { "" };
    let decimals = if param.step < 1.0 { 1 } else { 0 };
    let unit = param.unit.map(|unit| format!(" {unit}")).unwrap_or_default();
    format!("{sign}{value:.decimals$}{unit}")
}

fn knob(param: &'static Param, raw: u16, mut on_change: impl FnMut(u16) + 'static) -> Element {
    let value = from_raw(param, raw);
    let span = param.max - param.min;
    let fill = (value - param.min) / if span == 0.0 { 1.0 } else { span } * 100.0;
    rsx! {
        label { key: "{param.key}", class: "knob", style: "--fill: {fill}%",
            output { class: "readout", "{shown(param, value)}" }
            span { class: "well",
                input {
                    r#type: "range",
                    min: "{param.min}",
                    max: "{param.max}",
                    step: "{param.step}",
                    value: "{value}",
                    oninput: move |event: FormEvent| {
                        if let Ok(value) = event.value().parse::<f64>() {
                            on_change(to_raw(param, value));
                        }
                    },
                }
            }
            span { class: "knob-label", "{param.label}" }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::catalog::model_of;

    #[test]
    fn shows_knobs_as_before() {
        let pitch = model_of(ModuleId::Mod, 8).unwrap().params.iter().find(|param| param.key == "pitch").unwrap();
        assert_eq!(shown(pitch, 12.0), "+12.0");
        assert_eq!(shown(pitch, -3.5), "-3.5");
        let time = &model_of(ModuleId::Delay, 1).unwrap().params[2];
        assert_eq!(shown(time, 743.0), "743 ms");
    }
}
