//! Fixture models: channels, kinds, wheels and the data sheet (from the fixture library or made by hand).

use crate::i18n::ts;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Hash)]
pub enum ChannelKind {
    Dimmer,
    Red,
    Green,
    Blue,
    White,
    Amber,
    Uv,
    Pan,
    PanFine,
    Tilt,
    TiltFine,
    PanTiltSpeed,
    Shutter,
    Strobe,
    ColorWheel,
    Gobo,
    Prism,
    Focus,
    Zoom,
    Fixed,
    Other,
}

impl ChannelKind {
    pub const ALL: [ChannelKind; 21] = [
        ChannelKind::Dimmer,
        ChannelKind::Red,
        ChannelKind::Green,
        ChannelKind::Blue,
        ChannelKind::White,
        ChannelKind::Amber,
        ChannelKind::Uv,
        ChannelKind::Pan,
        ChannelKind::PanFine,
        ChannelKind::Tilt,
        ChannelKind::TiltFine,
        ChannelKind::PanTiltSpeed,
        ChannelKind::Shutter,
        ChannelKind::Strobe,
        ChannelKind::ColorWheel,
        ChannelKind::Gobo,
        ChannelKind::Prism,
        ChannelKind::Focus,
        ChannelKind::Zoom,
        ChannelKind::Fixed,
        ChannelKind::Other,
    ];
    pub fn label(self) -> &'static str {
        match self {
            ChannelKind::Dimmer => ts("Dimmer (intensità)"),
            ChannelKind::Red => ts("Rosso"),
            ChannelKind::Green => ts("Verde"),
            ChannelKind::Blue => ts("Blu"),
            ChannelKind::White => ts("Bianco"),
            ChannelKind::Amber => ts("Ambra"),
            ChannelKind::Uv => ts("UV"),
            ChannelKind::Pan => ts("Pan"),
            ChannelKind::PanFine => ts("Pan fine"),
            ChannelKind::Tilt => ts("Tilt"),
            ChannelKind::TiltFine => ts("Tilt fine"),
            ChannelKind::PanTiltSpeed => ts("Velocità pan/tilt"),
            ChannelKind::Shutter => ts("Shutter / strobo"),
            ChannelKind::Strobe => ts("Strobo (0 = spento)"),
            ChannelKind::ColorWheel => ts("Ruota colori"),
            ChannelKind::Gobo => ts("Gobo"),
            ChannelKind::Prism => ts("Prisma"),
            ChannelKind::Focus => ts("Fuoco"),
            ChannelKind::Zoom => ts("Zoom"),
            ChannelKind::Fixed => ts("Valore fisso"),
            ChannelKind::Other => ts("Altro"),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct ChannelDef {
    pub name: String,
    pub kind: ChannelKind,
    #[serde(default)]
    pub default: u8,
    /// What the channel does over its DMX range (from the fixture library).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub caps: Vec<CapInfo>,
}

pub fn ch(name: &str, kind: ChannelKind, default: u8) -> ChannelDef {
    ChannelDef { name: crate::i18n::t(name), kind, default, caps: vec![] }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Hash)]
pub enum FixtureKind {
    Par,
    Blinder,
    Strobe,
    MovingSpot,
    MovingBeam,
    MovingWash,
    LedBar,
    Other,
}

impl FixtureKind {
    pub const ALL: [FixtureKind; 8] = [
        FixtureKind::Par,
        FixtureKind::Blinder,
        FixtureKind::Strobe,
        FixtureKind::MovingSpot,
        FixtureKind::MovingBeam,
        FixtureKind::MovingWash,
        FixtureKind::LedBar,
        FixtureKind::Other,
    ];
    pub fn label(self) -> &'static str {
        match self {
            FixtureKind::Par => ts("PAR LED"),
            FixtureKind::Blinder => ts("Accecatore (blinder)"),
            FixtureKind::Strobe => ts("Strobo"),
            FixtureKind::MovingSpot => ts("Testa mobile Spot"),
            FixtureKind::MovingBeam => ts("Testa mobile Beam"),
            FixtureKind::MovingWash => ts("Testa mobile Wash"),
            FixtureKind::LedBar => ts("Barra LED"),
            FixtureKind::Other => ts("Altro"),
        }
    }
    pub fn is_moving(self) -> bool {
        matches!(self, FixtureKind::MovingSpot | FixtureKind::MovingBeam | FixtureKind::MovingWash)
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct ColorSlot {
    pub value: u8,
    pub color: [u8; 3],
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct FixtureDef {
    pub id: String,
    pub name: String,
    pub kind: FixtureKind,
    pub channels: Vec<ChannelDef>,
    #[serde(default = "d540")]
    pub pan_range: f32,
    #[serde(default = "d270")]
    pub tilt_range: f32,
    #[serde(default)]
    pub color_wheel: Vec<ColorSlot>,
    #[serde(default = "d25")]
    pub beam_angle: f32,
    /// DMX value of the Shutter channel for "open beam".
    #[serde(default = "d255")]
    pub shutter_open: u8,
    #[serde(default)]
    pub shutter_closed: u8,
    /// Strobe range (slow..fast) on the Shutter / Strobe channel.
    #[serde(default = "d10")]
    pub strobe_min: u8,
    #[serde(default = "d250")]
    pub strobe_max: u8,
    #[serde(default)]
    pub custom: bool,
    /// Do not use the fine pan channel (some heads jerk on it): it stays at 0 and the pan
    /// channel alone gives the position, rounded to the nearest step.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_pan_fine: bool,
    /// The same for the fine tilt channel.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_tilt_fine: bool,
    /// Wheels (colours, gobos, …) with their slots (from the fixture library).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wheels: Vec<WheelInfo>,
    /// Data sheet: manufacturer, physical data, links, source (from the fixture library).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub info: Option<Box<FixtureInfo>>,
}

/// One function of a channel over a DMX range.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Default)]
pub struct CapInfo {
    pub start: u8,
    pub end: u8,
    /// Function type as named by the Open Fixture Library ("ShutterStrobe", "WheelSlot", …).
    pub typ: String,
    /// What exactly: shutter effect, colour, wheel slot, effect name, …
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub what: String,
    /// Values over the range, e.g. "1Hz → 12Hz", "0° → 540°".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub values: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,
    /// Colours shown by this range (colour presets, colour wheel slots).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<[u8; 3]>,
    /// Wheel this range works on (wheel slot, shake, rotation capabilities).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub wheel: String,
    /// Slot of that wheel the range selects, one-based (a fraction = between two slots);
    /// 0 = none. `slot_end` differs from `slot` when the range scrolls through slots.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub slot: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub slot_end: f32,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Default)]
pub struct WheelInfo {
    pub name: String,
    pub slots: Vec<SlotInfo>,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Default)]
pub struct SlotInfo {
    /// "Open", "Color", "Gobo", "Prism", …
    pub typ: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<[u8; 3]>,
    /// Extra data (colour temperature, prism facets, gobo resource, …).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
    /// Library resource of a gobo image, e.g. "gobos/circular-drops".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub resource: String,
}

/// Data sheet of a library fixture, for the given DMX mode.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Default)]
#[serde(default)]
pub struct FixtureInfo {
    /// e.g. "Open Fixture Library"
    pub library: String,
    /// Library key, e.g. "clay-paky/sharpy".
    pub key: String,
    /// Library version (commit) the data comes from.
    pub version: String,
    pub manufacturer: String,
    pub model: String,
    pub short_name: String,
    pub categories: Vec<String>,
    pub mode: String,
    pub mode_short: String,
    pub comment: String,
    /// Width, height, depth in mm.
    pub dimensions: Option<[f32; 3]>,
    /// kg
    pub weight: Option<f32>,
    /// W
    pub power: Option<f32>,
    pub dmx_connector: String,
    pub bulb: String,
    /// K
    pub color_temperature: Option<f32>,
    pub lumens: Option<f32>,
    pub lens: String,
    /// Beam angle range in degrees.
    pub lens_degrees: Option<[f32; 2]>,
    pub focus_type: String,
    /// Pan / tilt range as written by the library ("540°", "infinito").
    pub pan_max: String,
    pub tilt_max: String,
    /// Pixel matrix (x, y, z) for LED bars / matrices.
    pub matrix: Option<[u32; 3]>,
    /// (kind, url): manual, product page, video, …
    pub links: Vec<(String, String)>,
    pub authors: Vec<String>,
    pub created: String,
    pub modified: String,
}

fn d540() -> f32 {
    540.0
}
fn d270() -> f32 {
    270.0
}
fn d25() -> f32 {
    25.0
}
fn d255() -> u8 {
    255
}
fn d10() -> u8 {
    10
}
fn d250() -> u8 {
    250
}

impl FixtureDef {
    pub fn has(&self, k: ChannelKind) -> bool {
        self.channels.iter().any(|c| c.kind == k)
    }
    pub fn footprint(&self) -> u16 {
        self.channels.len().max(1) as u16
    }
    pub fn has_rgb(&self) -> bool {
        self.has(ChannelKind::Red) || self.has(ChannelKind::Green) || self.has(ChannelKind::Blue)
    }
    pub fn capabilities(&self) -> String {
        let mut v = vec![];
        if self.has(ChannelKind::Dimmer) {
            v.push(ts("dimmer"));
        }
        if self.has_rgb() {
            v.push(ts("colori RGB"));
        }
        if self.has(ChannelKind::White) {
            v.push(ts("bianco"));
        }
        if self.has(ChannelKind::ColorWheel) {
            v.push(ts("ruota colori"));
        }
        if self.has(ChannelKind::Pan) || self.has(ChannelKind::Tilt) {
            v.push(ts("movimento pan/tilt"));
        }
        if self.has(ChannelKind::Shutter) || self.has(ChannelKind::Strobe) {
            v.push(ts("strobo"));
        }
        if self.has(ChannelKind::Gobo) {
            v.push(ts("gobo"));
        }
        if self.has(ChannelKind::Prism) {
            v.push(ts("prisma"));
        }
        v.join(", ")
    }
}

/// For each channel of `old`, the channel of `new` that does the same thing:
/// same kind and name, else the same kind in the same order. Unknown channels
/// ("Altro", "Valore fisso") are matched only by name.
pub fn channel_map(old: &FixtureDef, new: &FixtureDef) -> Vec<Option<usize>> {
    let mut used = vec![false; new.channels.len()];
    let mut out = vec![None; old.channels.len()];
    let same_name = |a: &str, b: &str| a.trim().eq_ignore_ascii_case(b.trim());
    for (i, c) in old.channels.iter().enumerate() {
        if let Some(j) = (0..new.channels.len()).find(|&j| !used[j] && new.channels[j].kind == c.kind && same_name(&new.channels[j].name, &c.name)) {
            used[j] = true;
            out[i] = Some(j);
        }
    }
    for (i, c) in old.channels.iter().enumerate() {
        if out[i].is_some() || matches!(c.kind, ChannelKind::Other | ChannelKind::Fixed) {
            continue;
        }
        // k-th channel of this kind in the old model -> k-th in the new one
        let k = old.channels[..i].iter().filter(|x| x.kind == c.kind).count();
        if let Some(j) = (0..new.channels.len()).filter(|&j| new.channels[j].kind == c.kind).nth(k) {
            if !used[j] {
                used[j] = true;
                out[i] = Some(j);
            }
        }
    }
    out
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

/// One still thing a gobo channel can show: the open beam or one gobo.
#[derive(Clone, Debug, PartialEq)]
pub struct GoboChoice {
    /// Channel of the model and the DMX value that selects it.
    pub channel: usize,
    pub value: u8,
    /// (wheel, slot) of a gobo, zero-based; None = open beam.
    pub slot: Option<(u8, u8)>,
    pub name: String,
}

impl FixtureDef {
    /// The gobos a scene can pick for this model, taken from the capabilities of its
    /// gobo channels: first the open beam (when the wheel has an open slot), then each
    /// gobo. Only still slots count: no shake, rotation or scrolling ranges.
    pub fn gobo_choices(&self) -> Vec<GoboChoice> {
        let mut open: Option<GoboChoice> = None;
        let mut gobos: Vec<GoboChoice> = vec![];
        for (ch, c) in self.channels.iter().enumerate().filter(|(_, c)| c.kind == ChannelKind::Gobo) {
            for cap in c.caps.iter().filter(|k| k.typ == "WheelSlot" && k.slot >= 1.0 && k.slot.fract() == 0.0 && (k.slot_end == 0.0 || k.slot_end == k.slot)) {
                let Some(w) = self.wheels.iter().position(|w| w.name == cap.wheel) else { continue };
                let idx = cap.slot as usize - 1;
                let Some(slot) = self.wheels[w].slots.get(idx) else { continue };
                let value = ((cap.start as u16 + cap.end as u16) / 2) as u8;
                match slot.typ.as_str() {
                    "Open" if open.is_none() => open = Some(GoboChoice { channel: ch, value, slot: None, name: ts("Aperto").to_string() }),
                    "Gobo" if !gobos.iter().any(|g| g.slot == Some((w as u8, idx as u8))) => {
                        let name = if !slot.name.is_empty() { slot.name.clone() } else { slot.resource.rsplit('/').next().unwrap_or("gobo").to_string() };
                        gobos.push(GoboChoice { channel: ch, value, slot: Some((w as u8, idx as u8)), name });
                    }
                    _ => {}
                }
            }
        }
        open.into_iter().chain(gobos).collect()
    }
}

/// A range of a prism channel that turns the prism (and how: slow → fast or fast → slow).
fn prism_rotation_cap(c: &CapInfo) -> bool {
    let txt = format!("{} {} {}", c.what, c.values, c.comment).to_lowercase();
    c.typ == "PrismRotation" || (c.typ == "Prism" && (txt.contains("rot") || txt.contains("cw") || txt.contains("speed")))
}
fn speed_value(c: &CapInfo, rot: f32) -> u8 {
    let v = c.values.to_lowercase();
    let k = rot.clamp(0.0, 1.0);
    // "fast → slow": the fast end comes first
    let k = match (v.find("fast"), v.find("slow")) {
        (Some(f), Some(s)) if f < s => 1.0 - k,
        _ => k,
    };
    (c.start as f32 + (c.end as f32 - c.start as f32) * k).round() as u8
}

impl FixtureDef {
    pub fn has_prism(&self) -> bool {
        self.has(ChannelKind::Prism)
    }
    /// The channel that turns the prism when it is not the prism channel itself.
    fn prism_rotation_channel(&self) -> Option<usize> {
        self.channels.iter().position(|c| {
            let n = c.name.to_lowercase();
            c.kind != ChannelKind::Prism && (c.caps.iter().any(|k| k.typ == "PrismRotation") || (n.contains("prism") && n.contains("rot")))
        })
    }
    /// The prism of this model can turn (from a scene: `GroupLook::prism_rotate`).
    pub fn prism_rotates(&self) -> bool {
        self.prism_rotation_channel().is_some() || self.channels.iter().any(|c| c.kind == ChannelKind::Prism && c.caps.iter().any(prism_rotation_cap))
    }
    /// What a scene's prism (in or out, and how fast it turns: 0 = still, 1 = fastest) gives
    /// to the channels of this model: (channel index, value). Empty without a prism.
    pub fn prism_dmx(&self, on: bool, rot: f32) -> Vec<(usize, u8)> {
        let mut out = vec![];
        if !self.has_prism() {
            return out;
        }
        let turn = on && rot > 0.0;
        let rot_ch = self.prism_rotation_channel();
        let mut turned = false;
        for (i, c) in self.channels.iter().enumerate().filter(|(_, c)| c.kind == ChannelKind::Prism) {
            let v = if c.caps.is_empty() {
                // no data sheet: the usual "low = out, from the middle = in"
                if on {
                    128
                } else {
                    c.default
                }
            } else {
                let off = c.caps.iter().find(|k| k.typ == "NoFunction").map(|k| k.start).unwrap_or(c.default);
                let still = c.caps.iter().find(|k| k.typ == "Prism" && !prism_rotation_cap(k));
                let rot_cap = c.caps.iter().find(|k| prism_rotation_cap(k));
                match (on, turn, rot_cap, still) {
                    (false, ..) => off,
                    (true, true, Some(r), _) => {
                        turned = true;
                        speed_value(r, rot)
                    }
                    (true, _, _, Some(st)) => ((st.start as u16 + st.end as u16) / 2) as u8,
                    (true, _, Some(r), None) => speed_value(r, 0.0),
                    (true, ..) => 128,
                }
            };
            out.push((i, v));
        }
        if let Some(i) = rot_ch {
            let c = &self.channels[i];
            let rot_caps: Vec<&CapInfo> = c.caps.iter().filter(|k| k.typ == "PrismRotation" && !k.values.is_empty()).collect();
            let stop = c.caps.iter().find(|k| k.typ == "NoFunction" || format!("{} {}", k.what, k.values).to_lowercase().contains("stop")).map(|k| k.start).unwrap_or(c.default);
            let v = match (turn && !turned, rot_caps.first()) {
                (true, Some(r)) => speed_value(r, rot),
                (true, None) if c.caps.is_empty() => (10.0 + 245.0 * rot.clamp(0.0, 1.0)) as u8,
                _ => stop,
            };
            out.push((i, v));
        }
        out
    }
    /// The prism a DMX value of a prism channel gives: (in the beam, rotation speed 0..1).
    pub fn prism_at(&self, ch: usize, v: u8) -> (bool, f32) {
        let Some(c) = self.channels.get(ch) else { return (false, 0.0) };
        let Some(cap) = c.caps.iter().find(|k| k.start <= v && v <= k.end) else { return (v >= 128, 0.0) };
        if cap.typ == "NoFunction" {
            return (false, 0.0);
        }
        if !prism_rotation_cap(cap) {
            return (true, 0.0);
        }
        let k = if cap.end > cap.start { (v - cap.start) as f32 / (cap.end - cap.start) as f32 } else { 0.0 };
        let fast_first = matches!((cap.values.to_lowercase().find("fast"), cap.values.to_lowercase().find("slow")), (Some(f), Some(s)) if f < s);
        (true, if fast_first { 1.0 - k } else { k }.max(0.01))
    }
    /// A model saved by an older version: its wheel capabilities do not say which wheel and
    /// slot they select, so gobos cannot be recognised. Reading the model again fixes it.
    pub fn needs_slot_data(&self) -> bool {
        self.channels.iter().any(|c| c.caps.iter().any(|k| k.typ.starts_with("Wheel") && k.wheel.is_empty()))
    }
}
