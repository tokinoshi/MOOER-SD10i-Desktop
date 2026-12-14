// The SD10i's tones and the payloads that read and change them.
//
// A module on the amp is twelve numbers: on, model, and ten values (u16; big-endian in the commands that set a
// module, little-endian inside a preset). The values are kept here as the amp has them, so a tone goes back to the
// amp exactly as it came, with models and values this app does not know; catalog.rs turns them into knob values.
use serde_json::{json, Value};

use super::catalog::{model_of, raw_in_range, to_raw, ModuleId};

pub const PRESET_COUNT: usize = 40;
pub const NAME_BYTES: usize = 20;
const VALUES: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ModuleState {
    pub on: bool,
    pub code: u16,
    /// The ten values the amp keeps, as it keeps them.
    pub values: [u16; VALUES],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tone {
    pub name: String,
    /// In the order of `ModuleId::ALL`.
    pub modules: [ModuleState; 7],
    /// The order the signal goes through the modules.
    pub order: Vec<ModuleId>,
}

impl Tone {
    pub fn module(&self, id: ModuleId) -> &ModuleState {
        &self.modules[id.index()]
    }

    pub fn module_mut(&mut self, id: ModuleId) -> &mut ModuleState {
        &mut self.modules[id.index()]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    /// The preset's place on the amp, from 0.
    pub slot: usize,
    pub tone: Tone,
}

pub mod command {
    use super::{encode_name, ModuleId, ModuleState};

    pub fn version() -> Vec<u8> {
        vec![0x00]
    }

    pub fn read_current() -> Vec<u8> {
        vec![0x94]
    }

    pub fn read_preset(slot: usize) -> Vec<u8> {
        vec![0x96, slot as u8]
    }

    pub fn switch_preset(slot: usize) -> Vec<u8> {
        vec![0x98, slot as u8]
    }

    /// Saves what the amp plays now into a preset, with a name.
    pub fn save(slot: usize, name: &str) -> Vec<u8> {
        let mut out = vec![0x99, slot as u8];
        out.extend_from_slice(&encode_name(name));
        out
    }

    pub fn order(order: &[ModuleId]) -> Vec<u8> {
        let mut out = vec![0xa0];
        out.extend(order.iter().map(|id| id.index() as u8 + 1));
        out
    }

    pub fn module(id: ModuleId, state: &ModuleState) -> Vec<u8> {
        let mut out = vec![id.spec().command];
        out.extend_from_slice(&u16::from(state.on).to_be_bytes());
        out.extend_from_slice(&state.code.to_be_bytes());
        for value in state.values {
            out.extend_from_slice(&value.to_be_bytes());
        }
        out
    }
}

/// A name as the amp keeps it: UTF-8 in 20 bytes, cut at a whole character, filled with zeros.
pub fn encode_name(name: &str) -> [u8; NAME_BYTES] {
    let mut out = [0; NAME_BYTES];
    let mut used = 0;
    for char in name.chars() {
        let size = char.len_utf8();
        if used + size > NAME_BYTES {
            break;
        }
        char.encode_utf8(&mut out[used..used + size]);
        used += size;
    }
    out
}

fn decode_name(raw: &[u8]) -> String {
    let end = raw.iter().position(|&byte| byte == 0).unwrap_or(raw.len());
    String::from_utf8_lossy(&raw[..end]).trim().to_string()
}

/// An order made safe: each module once, the missing ones added at the end in their usual order.
pub fn clean_order(raw: impl IntoIterator<Item = Option<ModuleId>>) -> Vec<ModuleId> {
    let mut order: Vec<ModuleId> = Vec::with_capacity(7);
    for id in raw.into_iter().flatten() {
        if !order.contains(&id) {
            order.push(id);
        }
    }
    for id in ModuleId::ALL {
        if !order.contains(&id) {
            order.push(id);
        }
    }
    order
}

fn u16_at(payload: &[u8], at: usize, big_endian: bool) -> u16 {
    let pair = [payload[at], payload[at + 1]];
    if big_endian {
        u16::from_be_bytes(pair)
    } else {
        u16::from_le_bytes(pair)
    }
}

/// A preset as the amp sends it, in answer to reading a preset (97) or what it plays now (A1).
pub fn parse_preset(payload: &[u8]) -> Option<Preset> {
    let base = 2 + NAME_BYTES;
    if !matches!(payload.first(), Some(0x97 | 0xa1)) || payload.len() < base + 7 * 24 + 7 {
        return None;
    }
    let mut modules = [ModuleState::default(); 7];
    for (block, module) in modules.iter_mut().enumerate() {
        let at = base + block * 24;
        let number = |index: usize| u16_at(payload, at + index * 2, false);
        module.on = number(0) != 0;
        module.code = number(1);
        for (index, value) in module.values.iter_mut().enumerate() {
            *value = number(index + 2);
        }
    }
    let order_at = base + 7 * 24;
    let order = clean_order(payload[order_at..order_at + 7].iter().map(|&block| ModuleId::ALL.get(usize::from(block).wrapping_sub(1)).copied()));
    Some(Preset { slot: usize::from(payload[1]), tone: Tone { name: decode_name(&payload[2..base]), modules, order } })
}

/// A module the amp sends (when it is changed there, or in answer to setting it): which one, and its numbers.
pub fn parse_module(payload: &[u8]) -> Option<(ModuleId, Vec<u16>)> {
    let &command = payload.first()?;
    let id = ModuleId::ALL.into_iter().find(|id| id.spec().command == command)?;
    if payload.len() < 3 {
        return None;
    }
    let count = ((payload.len() - 1) / 2).min(12);
    Some((id, (0..count).map(|index| u16_at(payload, 1 + index * 2, true)).collect()))
}

/// A module with what the amp sent for it; numbers it left out stay as they were.
pub fn with_numbers(state: &ModuleState, numbers: &[u16]) -> ModuleState {
    let mut next = *state;
    if let Some(&on) = numbers.first() {
        next.on = on != 0;
    }
    if let Some(&code) = numbers.get(1) {
        next.code = code;
    }
    for (value, &number) in next.values.iter_mut().zip(numbers.iter().skip(2)) {
        *value = number;
    }
    next
}

/// The amp's name and its three version strings, from its answer (01) to asking for them.
pub fn parse_version(payload: &[u8]) -> Option<String> {
    if payload.first() != Some(&0x01) || payload.len() < 33 {
        return None;
    }
    let mut parts = vec![decode_name(&payload[1..33])];
    let rest = String::from_utf8_lossy(&payload[33..]);
    parts.extend(rest.split('\0').filter(|text| text.starts_with('V') && text[1..].starts_with(|c: char| c.is_ascii_digit())).map(str::to_string));
    Some(parts.join(" "))
}

/// The module switched to another model: values the new model's knobs can have are kept, the others are set to the
/// knob's default. Values the new model has no knob for are left as they are.
pub fn with_model(id: ModuleId, state: &ModuleState, code: u16) -> ModuleState {
    let mut next = ModuleState { code, ..*state };
    for param in model_of(id, code).map(|model| model.params.as_slice()).unwrap_or_default() {
        let value = &mut next.values[param.slot - 1];
        if !raw_in_range(param, *value) {
            *value = to_raw(param, param.default);
        }
    }
    next
}

/// A new tone: every module on its first model with its knobs at their defaults; only the amp and cabinet on.
pub fn blank_tone(name: &str) -> Tone {
    let modules = ModuleId::ALL.map(|id| {
        let model = &id.spec().models[0];
        let mut values = [0; VALUES];
        for param in &model.params {
            values[param.slot - 1] = to_raw(param, param.default);
        }
        ModuleState { on: matches!(id, ModuleId::Amp | ModuleId::Cab), code: model.code, values }
    });
    Tone { name: name.to_string(), modules, order: ModuleId::ALL.to_vec() }
}

/// Whether two tones sound the same (their names aside).
pub fn same_tone(a: &Tone, b: &Tone) -> bool {
    a.order == b.order && a.modules == b.modules
}

fn clamp_u16(value: &Value) -> u16 {
    value.as_f64().filter(|number| number.is_finite()).map_or(0, |number| number.round().clamp(0.0, 65535.0) as u16)
}

/// A tone read from a file or the saved list, or None when it is not one.
pub fn read_tone(raw: &Value) -> Option<Tone> {
    let name = raw.get("name")?.as_str()?.to_string();
    let saved = raw.get("modules")?.as_object()?;
    let mut modules = [ModuleState::default(); 7];
    for id in ModuleId::ALL {
        let module = saved.get(id.key())?;
        let code = module.get("code").filter(|code| code.is_number())?;
        let values = module.get("values")?.as_array()?;
        let state = &mut modules[id.index()];
        state.on = module.get("on") == Some(&Value::Bool(true));
        state.code = clamp_u16(code);
        for (value, saved) in state.values.iter_mut().zip(values) {
            *value = clamp_u16(saved);
        }
    }
    let order = raw.get("order").and_then(Value::as_array).map(|list| list.iter().map(|id| id.as_str().and_then(ModuleId::from_key)).collect::<Vec<_>>()).unwrap_or_default();
    Some(Tone { name, modules, order: clean_order(order) })
}

/// A tone as it is saved.
pub fn tone_json(tone: &Tone) -> Value {
    let mut modules = serde_json::Map::new();
    for id in ModuleId::ALL {
        let state = tone.module(id);
        modules.insert(id.key().into(), json!({ "on": state.on, "code": state.code, "values": state.values }));
    }
    json!({ "name": tone.name, "modules": modules, "order": tone.order.iter().map(|id| id.key()).collect::<Vec<_>>() })
}

#[cfg(test)]
mod tests {
    use super::super::catalog::{from_raw, ModuleId::*, MODULES};
    use super::super::frame::{crc16, frame, Deframer};
    use super::*;

    // What the amp sent when it was read (2026-12-10): its version, and three of its presets.
    fn fixture(key: &str) -> Vec<u8> {
        let all: Value = serde_json::from_str(include_str!("fixtures/amp.json")).unwrap();
        let text = all[key].as_str().unwrap();
        (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).unwrap()).collect()
    }

    fn preset(key: &str) -> Preset {
        parse_preset(&fixture(key)).unwrap()
    }

    fn label(id: ModuleId, code: u16) -> &'static str {
        model_of(id, code).unwrap().label
    }

    #[test]
    fn computes_crc_16_gsm() {
        // The standard check value for "123456789".
        assert_eq!(crc16(b"123456789"), 0xce3c);
    }

    #[test]
    fn frames_a_payload_and_reads_it_back_across_notifications_and_with_junk_around_it() {
        let framed = frame(&command::read_preset(5)).unwrap();
        assert_eq!(framed[..4], [0xaa, 0x55, 2, 0]);
        let mut deframer = Deframer::default();
        assert!(deframer.push(&[&[1, 2][..], &framed[..5]].concat()).is_empty());
        let done = deframer.push(&[&framed[5..], &frame(&command::read_current()).unwrap()[..]].concat());
        assert_eq!(done, vec![vec![0x96, 5], vec![0x94]]);
    }

    #[test]
    fn drops_frames_that_fail_the_check_and_finds_the_next_one() {
        let mut bad = frame(&command::read_preset(1)).unwrap();
        *bad.last_mut().unwrap() ^= 1;
        let done = Deframer::default().push(&[bad, frame(&command::switch_preset(2)).unwrap()].concat());
        assert_eq!(done, vec![vec![0x98, 2]]);
    }

    #[test]
    fn never_sends_a_factory_reset_a_rename_or_the_firmware_updater() {
        for command in [0xb2, 0xb3, 0xc4] {
            assert!(frame(&[command, 0]).is_none());
        }
    }

    #[test]
    fn reads_the_heavy_metal_preset_as_the_amp_has_it() {
        let preset = preset("preset1");
        assert_eq!(preset.slot, 1);
        assert_eq!(preset.tone.name, "Heavy Metal");
        assert_eq!(preset.tone.order, ModuleId::ALL);
        let tone = &preset.tone;
        let (od, head, cab, gate, delay, reverb) = (tone.module(Od), tone.module(Amp), tone.module(Cab), tone.module(Gate), tone.module(Delay), tone.module(Reverb));
        assert_eq!((od.on, label(Od, od.code), &od.values[..3]), (true, "808", &[22, 71, 77][..]));
        assert_eq!((head.on, label(Amp, head.code), &head.values[..6]), (true, "EV 5050 DS", &[51, 48, 37, 70, 73, 65][..]));
        assert_eq!(label(Cab, cab.code), "EV 5050 412");
        assert!(!gate.on);
        // The delay time is kept in milliseconds.
        assert_eq!((label(Delay, delay.code), &delay.values[..3]), ("数字", &[100, 60, 743][..]));
        assert_eq!(label(Reverb, reverb.code), "大厅");
    }

    #[test]
    fn reads_a_utf8_name_and_an_order_with_the_dynamics_first() {
        let preset = preset("preset3");
        assert_eq!(preset.tone.name, "主音失真");
        assert_eq!(preset.tone.order, [Gate, Od, Amp, Cab, Mod, Delay, Reverb]);
    }

    #[test]
    fn reads_the_pitch_shifter_of_sparkle_in_dark_up_an_octave_kept_as_the_knob_position() {
        let module = *preset("preset18").tone.module(Mod);
        let model = model_of(Mod, module.code).unwrap();
        assert_eq!(model.label, "变调");
        let pitch = model.params.iter().find(|param| param.key == "pitch").unwrap();
        assert_eq!(module.values[pitch.slot - 1], 240);
        assert_eq!(from_raw(pitch, 240), 12.0);
        assert_eq!(from_raw(pitch, 120), 0.0);
        assert_eq!(to_raw(pitch, -3.5), 85);
    }

    #[test]
    fn reads_the_amp_version() {
        assert_eq!(parse_version(&fixture("version")).as_deref(), Some("MOOER_SD10i V1.0.0 V2.0.3 V1.0.0"));
    }

    #[test]
    fn sets_a_module_with_twelve_big_endian_numbers() {
        let head = *preset("preset1").tone.module(Amp);
        let payload = command::module(Amp, &head);
        assert_eq!(payload.len(), 25);
        assert_eq!(payload[0], 0x82);
        assert_eq!(payload[1..9], [0, 1, 0, 45, 0, 51, 0, 48]);
        // What the amp sends back for it reads as the same module.
        let (id, numbers) = parse_module(&payload).unwrap();
        assert_eq!(id, Amp);
        assert_eq!(with_numbers(&ModuleState::default(), &numbers), head);
    }

    #[test]
    fn keeps_numbers_the_amp_left_out_of_a_module_it_sent() {
        let state = ModuleState { on: true, code: 3, values: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10] };
        assert_eq!(with_numbers(&state, &[0, 4, 50]), ModuleState { on: false, code: 4, values: [50, 2, 3, 4, 5, 6, 7, 8, 9, 10] });
    }

    #[test]
    fn writes_the_order_as_block_numbers_and_a_name_in_20_bytes_cut_at_a_whole_character() {
        assert_eq!(command::order(&[Gate, Od, Amp, Cab, Mod, Delay, Reverb]), [0xa0, 4, 1, 2, 3, 5, 6, 7]);
        assert_eq!(clean_order([Some(Delay), None, Some(Delay), Some(Od)]), [Delay, Od, Amp, Cab, Gate, Mod, Reverb]);
        let name = encode_name("主音失真主音失真");
        // Six characters of three bytes fit; the seventh would not.
        assert_eq!(std::str::from_utf8(&name[..18]).unwrap(), "主音失真主音");
        assert_eq!(name[18..], [0, 0]);
        assert_eq!(command::save(7, "A")[..4], [0x99, 7, 65, 0]);
    }

    #[test]
    fn switches_models_keeping_values_the_new_knobs_can_have() {
        // Phaser (rate 81, level 93, depth 50; 120 left in slot 5) to the pitch shifter: slot 5 is its pitch, 0.
        let phaser = *preset("preset1").tone.module(Mod);
        assert_eq!(with_model(Mod, &phaser, 8).values[..5], [81, 93, 50, 50, 120]);
        // To an acoustic amp: every value is one its knobs can have (37 and 70 are −8.3 and −5 dB, 73 is 273 Hz).
        let acoustic = with_model(Amp, preset("preset1").tone.module(Amp), 61);
        assert_eq!(acoustic.code, 61);
        assert_eq!(acoustic.values[..6], [51, 48, 37, 70, 73, 65]);
        // Values out of a knob's range go to its default.
        let loud = with_model(Delay, &ModuleState { on: true, code: 1, values: [100, 60, 9000, 0, 0, 0, 0, 0, 0, 0] }, 2);
        assert_eq!(loud.values[..3], [100, 60, 400]);
    }

    #[test]
    fn reads_a_saved_tone_back_and_refuses_what_is_not_one() {
        let tone = preset("preset3").tone;
        assert_eq!(read_tone(&tone_json(&tone)), Some(tone));
        assert_eq!(read_tone(&json!({ "name": "x" })), None);
        assert_eq!(read_tone(&Value::Null), None);
    }

    #[test]
    fn has_knob_defaults_the_amp_can_keep() {
        for spec in MODULES.iter() {
            for model in &spec.models {
                for param in &model.params {
                    assert_eq!(from_raw(param, to_raw(param, param.default)), param.default, "{} {} {}", spec.label, model.label, param.key);
                    assert!((1..=10).contains(&param.slot));
                }
            }
        }
    }

    #[test]
    fn makes_a_new_tone_with_every_module_on_a_known_model_with_its_knobs_at_their_defaults() {
        let tone = blank_tone("新预设");
        assert_eq!(read_tone(&tone_json(&tone)).as_ref(), Some(&tone));
        for id in ModuleId::ALL {
            let model = model_of(id, tone.module(id).code).unwrap();
            for param in &model.params {
                assert_eq!(from_raw(param, tone.module(id).values[param.slot - 1]), param.default);
            }
        }
        assert_eq!(ModuleId::ALL.into_iter().filter(|&id| tone.module(id).on).collect::<Vec<_>>(), [Amp, Cab]);
    }
}
