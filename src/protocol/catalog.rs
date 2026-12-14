// What the MOOER SD10i offers: its seven modules, their models with the numbers the amp uses for them, and each
// model's knobs with their ranges and where the amp keeps them. Taken from the amp's own app (iAMP 1.6.1) and checked
// against the presets read off the amp (2026-12-10/11). Names of models are shown as they are; labels are Chinese.
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ModuleId {
    Od,
    Amp,
    Cab,
    Gate,
    Mod,
    Delay,
    Reverb,
}

impl ModuleId {
    /// The modules in the order a preset keeps them; their block numbers there are 1–7 in this order.
    pub const ALL: [ModuleId; 7] = [ModuleId::Od, ModuleId::Amp, ModuleId::Cab, ModuleId::Gate, ModuleId::Mod, ModuleId::Delay, ModuleId::Reverb];

    /// The module's name in saved tones.
    pub fn key(self) -> &'static str {
        match self {
            ModuleId::Od => "od",
            ModuleId::Amp => "amp",
            ModuleId::Cab => "cab",
            ModuleId::Gate => "gate",
            ModuleId::Mod => "mod",
            ModuleId::Delay => "delay",
            ModuleId::Reverb => "reverb",
        }
    }

    pub fn from_key(key: &str) -> Option<ModuleId> {
        ModuleId::ALL.into_iter().find(|id| id.key() == key)
    }

    /// Its place among the seven, from 0 (the block number is one more).
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn spec(self) -> &'static ModuleSpec {
        &MODULES[self.index()]
    }
}

#[derive(Debug)]
pub struct Param {
    pub key: &'static str,
    pub label: &'static str,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub default: f64,
    pub unit: Option<&'static str>,
    /// Where the amp keeps it among the module's ten values, from 1.
    pub slot: usize,
    /// Sent as the position in the knob's list of values rather than the value: (value − min) / step. The amp's app
    /// does this for the knobs with a step below 1 and for the acoustic amps' Mid Shift.
    pub index: bool,
}

#[derive(Debug)]
pub struct Model {
    pub code: u16,
    pub label: &'static str,
    /// For a long list, the heading it is shown under.
    pub group: Option<&'static str>,
    pub params: Vec<Param>,
}

#[derive(Debug)]
pub struct ModuleSpec {
    pub label: &'static str,
    /// The command that sets the module.
    pub command: u8,
    pub models: Vec<Model>,
}

/// A knob before it is given its slot.
struct Knob(Param);

/// A 0–100 knob.
fn knob(key: &'static str, label: &'static str, default: f64) -> Knob {
    Knob(Param { key, label, min: 0.0, max: 100.0, step: 1.0, default, unit: None, slot: 0, index: false })
}

fn db(key: &'static str, label: &'static str) -> Knob {
    Knob(Param { key, label, min: -12.0, max: 12.0, step: 0.1, default: 0.0, unit: Some("dB"), slot: 0, index: true })
}

fn ms(key: &'static str, label: &'static str, min: f64, max: f64, default: f64) -> Knob {
    Knob(Param { key, label, min, max, step: 1.0, default, unit: Some("ms"), slot: 0, index: false })
}

/// Knobs in slots 1, 2, 3…
fn knobs(list: Vec<Knob>) -> Vec<Param> {
    list.into_iter().enumerate().map(|(at, Knob(param))| Param { slot: at + 1, ..param }).collect()
}

fn od_knobs() -> Vec<Param> {
    knobs(vec![knob("gain", "增益", 30.0), knob("tone", "音色", 50.0), knob("vol", "音量", 60.0)])
}

fn amp_knobs() -> Vec<Param> {
    knobs(vec![knob("gain", "增益", 50.0), knob("bass", "低音", 50.0), knob("mid", "中音", 50.0), knob("treble", "高音", 50.0), knob("presence", "临场感", 50.0), knob("master", "总音量", 50.0)])
}

fn acoustic_knobs() -> Vec<Param> {
    knobs(vec![
        knob("gain", "增益", 50.0),
        knob("blend", "琴体比例", 50.0),
        db("low", "低频"),
        db("mid", "中频"),
        Knob(Param { key: "midShift", label: "中频频点", min: 200.0, max: 2000.0, step: 1.0, default: 800.0, unit: Some("Hz"), slot: 0, index: true }),
        db("high", "高频"),
    ])
}

const ODS: [&str; 17] = ["Tube DR", "808", "Pure Boost", "Flex Boost", "D-Drive", "Black Rat", "Grey Faze", "Muffy", "MTL Zone", "MTL Master", "Obsessive Dist", "Jimmy OD", "Full DR", "Shred", "Beebee Pre", "Beebee+", "Riet"];
const AMPS: [&str; 52] = [
    "65 US DLX", "65 US TW", "59 US Bass", "US Sonic", "US Blues CL", "US Blues OD", "J800", "J900", "PLX 100", "E650 CL", "E650 DS", "Powerbell CL", "Powerbell DS",
    "Blacknight CL", "Blacknight DS", "Mark III CL", "Mark III DS", "Mark V CL", "Mark V DS", "Tri Rec CL", "Tri Rec DS", "Rockvrb CL", "Rockvrb DS", "Citrus 30", "Citrus 50",
    "Slow 100 CR", "Slow 100 DS", "Dr Zee 18 JR", "Dr Zee Reck", "Jet 100H CL", "Jet 100H OD", "Jazz 120", "UK 30 CL", "UK 30 OD", "HWT 103", "PV5050 CL", "PV 5050 DS",
    "Regal Tone CL", "Regal Tone OD1", "Regal Tone OD2", "Carol CL", "Carol OD", "Cardeff", "EV 5050 CL", "EV 5050 DS", "HT Club CL", "HT Club DS", "Hugen CL", "Hugen OD",
    "Hugen DS", "Koche OD", "Koche DS",
];
const CABS: [&str; 25] = [
    "Regal Tone 110", "US DLX 112", "Sonic 112", "Blues 112", "Mark 112", "Dr Zee 112", "Cardeff 112", "US TW 212", "Citrus 212", "Dr Zee 212", "Jazz 212", "UK 212",
    "Tow Stones 212", "US Bass 410", "1960 412", "Eagle P412", "Eagle S412", "Rec 412", "Citrus 412", "Slow 412", "HWT 412", "PV 5050 412", "EV 5050 412", "HT 412",
    "Diesel 412",
];

/// Models numbered 1, 2, 3… in the order of their names, all with the same knobs.
fn listed(names: &[&'static str], params: fn() -> Vec<Param>, group: Option<&'static str>) -> Vec<Model> {
    names.iter().enumerate().map(|(at, &label)| Model { code: at as u16 + 1, label, group, params: params() }).collect()
}

fn model(code: u16, label: &'static str, params: Vec<Knob>) -> Model {
    Model { code, label, group: None, params: knobs(params) }
}

/// The seven modules, in the order of `ModuleId::ALL`.
pub static MODULES: LazyLock<[ModuleSpec; 7]> = LazyLock::new(|| {
    let mut ods = listed(&ODS, od_knobs, None);
    // 18 is not used; Full DS and Gold Clon are 19 and 20.
    ods.push(Model { code: 19, label: "Full DS", group: None, params: od_knobs() });
    ods.push(Model { code: 20, label: "Gold Clon", group: None, params: od_knobs() });

    let mut amps = listed(&AMPS, amp_knobs, Some("电吉他"));
    for (code, label) in [(55, "GBS 45 c"), (61, "GLD D5 c"), (67, "TLR 614 c")] {
        amps.push(Model { code, label, group: Some("原声吉他"), params: acoustic_knobs() });
    }

    let delay = |at: usize, label| model(at as u16 + 1, label, vec![knob("level", "电平", 40.0), knob("feedback", "反馈", 40.0), ms("time", "时间", 40.0, 2500.0, 400.0)]);
    let reverb = |at: usize, label| model(at as u16 + 1, label, vec![ms("predelay", "预延迟", 0.0, 200.0, 20.0), knob("level", "电平", 30.0), knob("decay", "衰减", 40.0), knob("tone", "音色", 50.0)]);

    [
        ModuleSpec { label: "单块", command: 0x80, models: ods },
        ModuleSpec { label: "箱头", command: 0x82, models: amps },
        // The amp keeps three values for a cabinet but its app shows no knobs for them; they are passed on as they are.
        ModuleSpec { label: "箱体", command: 0x83, models: listed(&CABS, Vec::new, None) },
        ModuleSpec {
            label: "动态",
            command: 0x81,
            models: vec![
                model(1, "噪声门", vec![knob("threshold", "阈值", 30.0)]),
                model(2, "压缩", vec![knob("attack", "启动", 30.0), knob("threshold", "阈值", 50.0), knob("ratio", "压缩比", 40.0), knob("level", "电平", 50.0)]),
                model(3, "触发哇音", vec![knob("attack", "启动", 30.0), knob("sens", "灵敏度", 60.0), knob("peak", "峰值", 60.0), knob("level", "电平", 50.0)]),
                model(4, "自动哇音", vec![knob("rate", "速率", 40.0), knob("range", "范围", 60.0), knob("peak", "峰值", 60.0), knob("level", "电平", 50.0)]),
            ],
        },
        ModuleSpec {
            label: "调制",
            command: 0x84,
            models: vec![
                model(1, "相位", vec![knob("rate", "速率", 40.0), knob("level", "电平", 50.0), knob("depth", "深度", 50.0)]),
                model(2, "阶梯相位", vec![knob("rate", "速率", 40.0), knob("level", "电平", 50.0), knob("depth", "深度", 50.0)]),
                model(3, "镶边", vec![knob("rate", "速率", 30.0), knob("mix", "混合", 50.0), knob("feedback", "反馈", 50.0)]),
                model(4, "喷射镶边", vec![knob("rate", "速率", 30.0), knob("mix", "混合", 50.0), knob("feedback", "反馈", 70.0)]),
                model(5, "震音", vec![knob("rate", "速率", 50.0), knob("mix", "混合", 50.0), knob("tone", "音色", 30.0)]),
                model(6, "断续", vec![knob("rate", "速率", 50.0), knob("mix", "混合", 80.0), knob("tone", "音色", 50.0)]),
                model(7, "颤音", vec![knob("rate", "速率", 40.0), knob("mix", "混合", 100.0), knob("tone", "音色", 50.0)]),
                // The amp skips slots 1 and 4 for it.
                Model {
                    code: 8,
                    label: "变调",
                    group: None,
                    params: vec![
                        Param { slot: 2, ..knob("mix", "混合", 50.0).0 },
                        Param { slot: 3, ..knob("tone", "音色", 50.0).0 },
                        Param { key: "pitch", label: "音高", min: -12.0, max: 12.0, step: 0.1, default: 12.0, unit: None, slot: 5, index: true },
                    ],
                },
                model(9, "旋转音箱", vec![knob("rate", "速率", 40.0), knob("mix", "混合", 70.0), knob("tone", "音色", 50.0)]),
                model(10, "模拟合唱", vec![knob("rate", "速率", 30.0), knob("mix", "混合", 50.0), knob("tone", "音色", 50.0), knob("depth", "深度", 50.0)]),
                model(11, "三重合唱", vec![knob("rate", "速率", 30.0), knob("mix", "混合", 50.0), knob("tone", "音色", 50.0), knob("depth", "深度", 50.0)]),
                model(12, "环形调制", vec![knob("rate", "速率", 50.0), knob("mix", "混合", 50.0), knob("tone", "音色", 50.0)]),
                model(13, "Q 滤波", vec![knob("rate", "速率", 30.0), knob("mix", "混合", 80.0), knob("q", "共振", 60.0)]),
                model(14, "低保真", vec![knob("sample", "采样率", 40.0), knob("mix", "混合", 80.0), knob("bit", "位深", 40.0)]),
                model(15, "慢起音", vec![knob("rise", "起音时间", 40.0), knob("level", "电平", 50.0)]),
            ],
        },
        ModuleSpec { label: "延迟", command: 0x85, models: ["数字", "模拟", "真实回声", "磁带", "调制", "反向"].into_iter().enumerate().map(|(at, label)| delay(at, label)).collect() },
        ModuleSpec { label: "混响", command: 0x86, models: ["房间", "大厅", "板式", "弹簧", "调制"].into_iter().enumerate().map(|(at, label)| reverb(at, label)).collect() },
    ]
});

/// The model with this number, or None for one the catalogue does not know.
pub fn model_of(id: ModuleId, code: u16) -> Option<&'static Model> {
    id.spec().models.iter().find(|model| model.code == code)
}

/// A knob's value from what the amp keeps.
pub fn from_raw(param: &Param, raw: u16) -> f64 {
    if param.index {
        ((param.min + f64::from(raw) * param.step) * 1000.0).round() / 1000.0
    } else {
        f64::from(raw)
    }
}

/// What the amp keeps for a knob's value (held in range, on the knob's steps).
pub fn to_raw(param: &Param, value: f64) -> u16 {
    let held = value.clamp(param.min, param.max);
    if param.index {
        ((held - param.min) / param.step).round() as u16
    } else {
        held.round() as u16
    }
}

/// Whether what the amp keeps is a value the knob can have.
pub fn raw_in_range(param: &Param, raw: u16) -> bool {
    let raw = f64::from(raw);
    if param.index {
        raw <= ((param.max - param.min) / param.step).round()
    } else {
        raw >= param.min && raw <= param.max
    }
}
