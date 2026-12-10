//! Fixture lab: map a fixture that is not in the library starting from an existing one
//! (in Open Fixture Library format). The patched fixture is driven channel by channel:
//! the user says what each channel does and where the values change (colours and gobos
//! of the wheels, shutter, …); the result is a new OFL file, exported and never saved
//! in the program.
//!
//! The work is done on the JSON of the source fixture, so everything the lab does not touch
//! stays as it was. A channel changed in one mode changes in every mode that uses it: the
//! same channel, the channels identical to it, and the channels that select slots of the
//! same wheel (e.g. "Color Wheel" of the 11 and the 13 channel modes).

use serde_json::{json, Map, Value};
use std::time::{Duration, Instant};

// ------------------------------------------------------------ what a channel does

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Func {
    /// As in the source fixture (not recognised by the lab).
    Keep,
    Dimmer,
    Red,
    Green,
    Blue,
    White,
    Amber,
    Uv,
    Cyan,
    Magenta,
    Yellow,
    Lime,
    Pan,
    Tilt,
    PanTiltSpeed,
    Shutter,
    ColorWheel,
    GoboWheel,
    GoboRotation,
    Prism,
    PrismRotation,
    Focus,
    Zoom,
    Iris,
    Frost,
    Speed,
    Maintenance,
    Nothing,
}

impl Func {
    pub const ALL: [Func; 28] = [
        Func::Keep,
        Func::Dimmer,
        Func::Red,
        Func::Green,
        Func::Blue,
        Func::White,
        Func::Amber,
        Func::Uv,
        Func::Cyan,
        Func::Magenta,
        Func::Yellow,
        Func::Lime,
        Func::Pan,
        Func::Tilt,
        Func::PanTiltSpeed,
        Func::Shutter,
        Func::ColorWheel,
        Func::GoboWheel,
        Func::GoboRotation,
        Func::Prism,
        Func::PrismRotation,
        Func::Focus,
        Func::Zoom,
        Func::Iris,
        Func::Frost,
        Func::Speed,
        Func::Maintenance,
        Func::Nothing,
    ];

    /// Italian label (translated by the UI).
    pub fn label(self) -> &'static str {
        match self {
            Func::Keep => "Come nel faro di partenza",
            Func::Dimmer => "Dimmer (intensità)",
            Func::Red => "Rosso",
            Func::Green => "Verde",
            Func::Blue => "Blu",
            Func::White => "Bianco",
            Func::Amber => "Ambra",
            Func::Uv => "UV",
            Func::Cyan => "Ciano",
            Func::Magenta => "Magenta",
            Func::Yellow => "Giallo",
            Func::Lime => "Lime",
            Func::Pan => "Pan",
            Func::Tilt => "Tilt",
            Func::PanTiltSpeed => "Velocità pan/tilt",
            Func::Shutter => "Shutter / strobo",
            Func::ColorWheel => "Ruota colori",
            Func::GoboWheel => "Ruota gobo",
            Func::GoboRotation => "Rotazione gobo",
            Func::Prism => "Prisma",
            Func::PrismRotation => "Rotazione prisma",
            Func::Focus => "Fuoco",
            Func::Zoom => "Zoom",
            Func::Iris => "Iride",
            Func::Frost => "Frost",
            Func::Speed => "Velocità effetti",
            Func::Maintenance => "Controllo / reset",
            Func::Nothing => "Nessuna funzione",
        }
    }

    fn color(self) -> Option<&'static str> {
        Some(match self {
            Func::Red => "Red",
            Func::Green => "Green",
            Func::Blue => "Blue",
            Func::White => "White",
            Func::Amber => "Amber",
            Func::Uv => "UV",
            Func::Cyan => "Cyan",
            Func::Magenta => "Magenta",
            Func::Yellow => "Yellow",
            Func::Lime => "Lime",
            _ => return None,
        })
    }

    pub fn is_wheel(self) -> bool {
        matches!(self, Func::ColorWheel | Func::GoboWheel)
    }

    /// The OFL capability of the whole function (a "Main" range).
    fn main_cap(self) -> Value {
        if let Some(c) = self.color() {
            return json!({"type": "ColorIntensity", "color": c});
        }
        match self {
            Func::Dimmer => json!({"type": "Intensity"}),
            Func::Pan => json!({"type": "Pan", "angleStart": "0deg", "angleEnd": "540deg"}),
            Func::Tilt => json!({"type": "Tilt", "angleStart": "0deg", "angleEnd": "270deg"}),
            Func::PanTiltSpeed => json!({"type": "PanTiltSpeed", "speedStart": "fast", "speedEnd": "slow"}),
            Func::Shutter => json!({"type": "ShutterStrobe", "shutterEffect": "Open"}),
            Func::GoboRotation => json!({"type": "Rotation", "angleStart": "0deg", "angleEnd": "360deg"}),
            Func::Prism => json!({"type": "Prism"}),
            Func::PrismRotation => json!({"type": "PrismRotation", "speedStart": "slow CW", "speedEnd": "fast CW"}),
            Func::Focus => json!({"type": "Focus", "distanceStart": "near", "distanceEnd": "far"}),
            Func::Zoom => json!({"type": "Zoom", "angleStart": "narrow", "angleEnd": "wide"}),
            Func::Iris => json!({"type": "Iris", "openPercentStart": "closed", "openPercentEnd": "open"}),
            Func::Frost => json!({"type": "Frost", "frostIntensityStart": "off", "frostIntensityEnd": "high"}),
            Func::Speed => json!({"type": "EffectSpeed", "speedStart": "slow", "speedEnd": "fast"}),
            Func::Maintenance => json!({"type": "Maintenance"}),
            Func::Nothing => json!({"type": "NoFunction"}),
            _ => json!({"type": "Generic"}),
        }
    }

    /// The kinds of range that make sense on a channel with this function.
    pub fn kinds(self) -> &'static [SegKind] {
        use SegKind::*;
        match self {
            Func::ColorWheel => &[Slot, Rotation, Nothing, Other],
            Func::GoboWheel => &[Slot, Shake, Rotation, Nothing, Other],
            Func::Shutter => &[Closed, Open, Strobe, Nothing, Reset, Other],
            Func::GoboRotation | Func::PrismRotation => &[Main, Rotation, Nothing, Other],
            Func::Keep => &[Main, Open, Closed, Strobe, Slot, Shake, Rotation, Nothing, Reset, Other],
            _ => &[Main, Nothing, Reset, Other],
        }
    }

    /// What a new channel range starts as.
    fn first_kind(self) -> SegKind {
        match self {
            Func::ColorWheel | Func::GoboWheel => SegKind::Slot,
            Func::Shutter => SegKind::Open,
            Func::Keep => SegKind::Other,
            _ => SegKind::Main,
        }
    }
}

// ------------------------------------------------------------ ranges of a channel

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SegKind {
    /// The function of the channel over the range (dimmer, pan, …).
    Main,
    Open,
    Closed,
    Strobe,
    /// A slot of the wheel: a colour, a gobo, or open.
    Slot,
    /// The gobo shakes.
    Shake,
    /// The wheel (or the gobo, the prism) turns by itself.
    Rotation,
    Nothing,
    Reset,
    /// Anything else: kept as in the source, or a description.
    Other,
}

impl SegKind {
    pub fn label(self) -> &'static str {
        match self {
            SegKind::Main => "Funzione",
            SegKind::Open => "Aperto",
            SegKind::Closed => "Chiuso",
            SegKind::Strobe => "Strobo",
            SegKind::Slot => "Posizione ruota",
            SegKind::Shake => "Gobo che vibra",
            SegKind::Rotation => "Rotazione continua",
            SegKind::Nothing => "Niente",
            SegKind::Reset => "Controllo / reset",
            SegKind::Other => "Altro",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SlotKind {
    #[default]
    Open,
    Color,
    Gobo,
}

/// A slot of a wheel.
#[derive(Clone, PartialEq, Debug)]
pub struct Slot {
    pub kind: SlotKind,
    pub name: String,
    pub color: [u8; 3],
    /// Library resource of a gobo image ("gobos/…"), may be empty.
    pub gobo: String,
}

impl Default for Slot {
    fn default() -> Self {
        Slot { kind: SlotKind::Open, name: String::new(), color: [255, 255, 255], gobo: String::new() }
    }
}

impl Slot {
    fn to_ofl(&self) -> Value {
        let mut m = Map::new();
        match self.kind {
            SlotKind::Open => {
                m.insert("type".into(), json!("Open"));
            }
            SlotKind::Color => {
                m.insert("type".into(), json!("Color"));
                if !self.name.trim().is_empty() {
                    m.insert("name".into(), json!(self.name.trim()));
                }
                let [r, g, b] = self.color;
                m.insert("colors".into(), json!([format!("#{r:02x}{g:02x}{b:02x}")]));
            }
            SlotKind::Gobo => {
                m.insert("type".into(), json!("Gobo"));
                if !self.name.trim().is_empty() {
                    m.insert("name".into(), json!(self.name.trim()));
                }
                if !self.gobo.is_empty() {
                    m.insert("resource".into(), json!(self.gobo));
                }
            }
        }
        Value::Object(m)
    }

    fn from_ofl(v: &Value) -> Option<Slot> {
        let name = s(v, "name").to_string();
        Some(match s(v, "type") {
            "Open" => Slot { kind: SlotKind::Open, ..Slot::default() },
            "Color" => {
                let color = v.get("colors").and_then(|c| c.get(0)).and_then(|c| c.as_str()).and_then(parse_hex).unwrap_or([255, 255, 255]);
                Slot { kind: SlotKind::Color, name, color, gobo: String::new() }
            }
            "Gobo" => Slot { kind: SlotKind::Gobo, name, color: [255, 255, 255], gobo: s(v, "resource").to_string() },
            _ => return None,
        })
    }
}

/// A range of DMX values of a channel, from `start` to the start of the next one.
#[derive(Clone, PartialEq, Debug)]
pub struct Segment {
    pub start: u8,
    pub kind: SegKind,
    pub slot: Slot,
    /// Clockwise (rotations).
    pub cw: bool,
    /// Description (Other, Reset).
    pub name: String,
    /// The capability of the source fixture (without its DMX range), kept when the range is
    /// exported as it was.
    pub orig: Option<Value>,
    /// How the range was read from the source (kind, direction, description): while it stays
    /// so, `orig` is exported as it is.
    pub from: Option<(SegKind, bool, String)>,
}

impl Segment {
    pub fn new(start: u8, kind: SegKind) -> Segment {
        Segment { start, kind, slot: Slot::default(), cw: true, name: String::new(), orig: None, from: None }
    }
}

// ------------------------------------------------------------ JSON helpers

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("")
}

fn parse_hex(t: &str) -> Option<[u8; 3]> {
    let t = t.trim().trim_start_matches('#');
    if t.len() != 6 {
        return None;
    }
    let p = |i: usize| u8::from_str_radix(&t[i..i + 2], 16).ok();
    Some([p(0)?, p(2)?, p(4)?])
}

/// The capabilities of a channel with their 8-bit ranges.
fn raw_caps(ch: &Value) -> Vec<(u8, u8, &Value)> {
    let res = crate::ofl::resolution(ch);
    let scale = 256f64.powi(res as i32 - 1);
    if let Some(c) = ch.get("capability") {
        return vec![(0, 255, c)];
    }
    ch.get("capabilities")
        .and_then(|a| a.as_array())
        .into_iter()
        .flatten()
        .map(|c| {
            let r = c.get("dmxRange").and_then(|r| r.as_array());
            let at = |i: usize, d: f64| r.and_then(|r| r.get(i)).and_then(|x| x.as_f64()).unwrap_or(d);
            let b = |x: f64| (x / scale).floor().clamp(0.0, 255.0) as u8;
            (b(at(0, 0.0)), b(at(1, 255.0 * scale)), c)
        })
        .collect()
}

/// The capability without its range.
fn bare(c: &Value) -> Value {
    let mut c = c.clone();
    if let Some(m) = c.as_object_mut() {
        m.remove("dmxRange");
    }
    c
}

/// The wheel a capability of channel `key` refers to ("wheel", else the channel itself);
/// `Err` when it cannot be told (several wheels, or a template channel).
fn cap_wheel(c: &Value, key: &str) -> Option<Result<String, ()>> {
    if !s(c, "type").starts_with("Wheel") {
        return None;
    }
    Some(match c.get("wheel") {
        Some(Value::String(w)) => Ok(w.clone()),
        Some(_) => Err(()),
        None if key.contains("$pixelKey") => Err(()),
        None => Ok(key.to_string()),
    })
}

/// The capability type covering most values (ignoring "no function").
fn main_type(ch: &Value) -> String {
    let mut span: Vec<(String, u32)> = vec![];
    for (a, b, c) in raw_caps(ch).iter().filter(|c| s(c.2, "type") != "NoFunction") {
        let t = s(c, "type");
        let w = b.saturating_sub(*a) as u32 + 1;
        match span.iter_mut().find(|x| x.0 == t) {
            Some(x) => x.1 += w,
            None => span.push((t.to_string(), w)),
        }
    }
    span.into_iter().fold((String::new(), 0), |best, x| if x.1 > best.1 { x } else { best }).0
}

/// The wheel a channel is for, when choosing its slots is its main job (a shutter that also
/// shakes the gobos is not the gobo wheel).
fn wheel_channel(ch: &Value, key: &str) -> Option<String> {
    (main_type(ch) == "WheelSlot").then(|| slot_wheel(ch, key)).flatten()
}

/// Channel definition `ch` of `key` with the wheels named in every capability (without
/// "wheel" a capability means the wheel named like its channel): two channels with the same
/// ranges on different wheels are not the same channel.
fn explicit(ch: &Value, key: &str) -> Value {
    let mut ch = ch.clone();
    let list: Vec<&mut Value> = match ch.get_mut("capability") {
        Some(c) => vec![c],
        None => ch.get_mut("capabilities").and_then(|a| a.as_array_mut()).map(|a| a.iter_mut().collect()).unwrap_or_default(),
    };
    for c in list {
        if s(c, "type").starts_with("Wheel") && c.get("wheel").is_none() {
            c["wheel"] = json!(key);
        }
    }
    ch
}

/// The wheel whose slots channel `key` selects, if it selects one.
fn slot_wheel(ch: &Value, key: &str) -> Option<String> {
    raw_caps(ch).iter().filter(|c| matches!(s(c.2, "type"), "WheelSlot" | "WheelShake")).find_map(|c| cap_wheel(c.2, key)?.ok())
}

fn pointer_key(k: &str) -> String {
    k.replace('~', "~0").replace('/', "~1")
}

fn wheel_slots<'a>(fx: &'a Value, wheel: &str) -> Option<&'a Vec<Value>> {
    fx.pointer(&format!("/wheels/{}/slots", pointer_key(wheel)))?.as_array()
}

/// Every channel definition (available and template), with its key.
fn all_channels(fx: &Value) -> Vec<(String, &Value)> {
    ["availableChannels", "templateChannels"]
        .iter()
        .filter_map(|k| fx.get(*k).and_then(|m| m.as_object()))
        .flat_map(|m| m.iter().map(|(k, v)| (k.clone(), v)))
        .collect()
}

// ------------------------------------------------------------ the lab

/// One channel of the mode being mapped.
#[derive(Clone, Debug)]
pub struct LabChannel {
    /// Name in the mode.
    pub label: String,
    /// Key in `availableChannels`: None for fine channels, matrix channels, … (not editable).
    pub key: Option<String>,
    /// New name of the channel.
    pub name: String,
    pub func: Func,
    pub segs: Vec<Segment>,
    /// Value while another channel is being tried.
    pub base: u8,
    /// Changed by the user: written in the exported file.
    pub touched: bool,
}

impl LabChannel {
    /// Index of the range holding `v`.
    pub fn seg_at(&self, v: u8) -> usize {
        self.segs.iter().rposition(|s| s.start <= v).unwrap_or(0)
    }
    /// Last value of range `i`.
    pub fn seg_end(&self, i: usize) -> u8 {
        self.segs.get(i + 1).map(|n| n.start - 1).unwrap_or(255)
    }
    /// A new range starting at `v` (the range holding it is cut in two). Returns its index.
    pub fn split_at(&mut self, v: u8) -> usize {
        let i = self.seg_at(v);
        if self.segs[i].start == v {
            return i;
        }
        let mut n = Segment::new(v, self.segs[i].kind);
        if n.kind == SegKind::Other {
            n.kind = self.func.first_kind();
        }
        n.cw = self.segs[i].cw;
        self.segs.insert(i + 1, n);
        self.touched = true;
        i + 1
    }
    /// Range `i` joins the one before it.
    pub fn remove_seg(&mut self, i: usize) {
        if i > 0 && i < self.segs.len() {
            self.segs.remove(i);
            self.touched = true;
        }
    }
    /// Another function: the ranges start again (one range over all the values).
    pub fn set_func(&mut self, f: Func) {
        if f == self.func {
            return;
        }
        self.func = f;
        self.restart();
    }
    /// The ranges start again: one range over all the values.
    pub fn restart(&mut self) {
        self.segs = vec![Segment::new(0, self.func.first_kind())];
        self.touched = true;
    }
    /// A safe value while another channel is tried: dimmer full, shutter open, the rest off.
    pub fn safe_value(&self) -> u8 {
        match self.func {
            Func::Dimmer => 255,
            Func::Shutter => match self.segs.iter().position(|s| s.kind == SegKind::Open) {
                Some(i) => self.segs[i].start / 2 + self.seg_end(i) / 2,
                None => 255,
            },
            _ => match self.segs.iter().position(|s| s.kind == SegKind::Nothing) {
                Some(i) if self.func != Func::Pan && self.func != Func::Tilt => self.segs[i].start,
                _ if matches!(self.func, Func::Pan | Func::Tilt) => 128,
                _ => 0,
            },
        }
    }
}

/// What the lab is doing on the channel being tried.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sweep {
    Still,
    /// Going up by one value every `step` (last step at the instant).
    Up(Instant),
    /// "Changed!" was pressed at this value: looking for the exact first value of the change.
    Refine(u8),
}

pub struct Lab {
    /// The source fixture, as read.
    pub source: Value,
    pub source_name: String,
    pub mode_name: String,
    /// Patched fixture used to try the values, and its DMX address.
    pub fixture_id: u32,
    pub address: u16,
    /// Name of the new fixture.
    pub name: String,
    pub chans: Vec<LabChannel>,
    pub sel: usize,
    /// Value of the selected channel.
    pub value: u8,
    pub sweep: Sweep,
    /// Milliseconds per value going up.
    pub step_ms: u32,
    /// The other fixtures are dark while the lab is open.
    pub solo: bool,
    /// Gobo images of the library: (resource, name).
    pub gobos: Vec<(String, String)>,
    pub msg: String,
    /// Range of the selected channel being edited.
    pub seg: usize,
    /// Changes not exported yet.
    pub dirty: bool,
}

impl Lab {
    /// Start from the fixture `fx` (OFL JSON) in its mode `mode`.
    pub fn new(fx: Value, mode: &str, fixture_id: u32, address: u16) -> Result<Lab, String> {
        let m = fx
            .get("modes")
            .and_then(|a| a.as_array())
            .and_then(|a| a.iter().find(|m| s(m, "name") == mode).or_else(|| a.iter().find(|m| s(m, "shortName") == mode)))
            .ok_or_else(|| format!("Modo «{mode}» non trovato nel file della fixture"))?;
        let names = crate::ofl::mode_channels(&fx, m);
        let available = fx.get("availableChannels").and_then(|a| a.as_object());
        let chans = names
            .iter()
            .map(|n| {
                let label = n.clone().unwrap_or_else(|| "—".into());
                let def = n.as_ref().and_then(|n| available.and_then(|a| a.get(n)).map(|d| (n.clone(), d)));
                let (func, segs) = match &def {
                    Some((k, d)) => read_channel(&fx, k, d),
                    None => (Func::Keep, vec![Segment::new(0, SegKind::Other)]),
                };
                let mut c = LabChannel { label: label.clone(), key: def.map(|d| d.0), name: label, func, segs, base: 0, touched: false };
                c.base = c.safe_value();
                c
            })
            .collect();
        Ok(Lab {
            source_name: s(&fx, "name").to_string(),
            name: format!("{} (nuovo)", s(&fx, "name")),
            mode_name: mode.to_string(),
            source: fx,
            fixture_id,
            address,
            chans,
            sel: 0,
            value: 0,
            sweep: Sweep::Still,
            step_ms: 350,
            solo: true,
            gobos: vec![],
            msg: String::new(),
            seg: 0,
            dirty: false,
        })
    }

    /// Try another channel: it starts from its base value.
    pub fn select(&mut self, i: usize) {
        if let Some(c) = self.chans.get(i) {
            self.sel = i;
            self.value = c.base;
            self.sweep = Sweep::Still;
            self.seg = c.seg_at(c.base);
        }
    }

    /// Space: start / go on going up, or "changed!" while going up.
    pub fn space(&mut self, now: Instant) {
        match self.sweep {
            Sweep::Up(_) => self.changed(),
            _ => {
                if self.value == 255 {
                    self.value = 0;
                }
                self.sweep = Sweep::Up(now);
            }
        }
    }

    /// Arrows: one value up or down (the sweep stops; a change being looked for stays).
    pub fn nudge(&mut self, d: i16) {
        self.value = (self.value as i16 + d).clamp(0, 255) as u8;
        if matches!(self.sweep, Sweep::Up(_)) {
            self.sweep = Sweep::Still;
        }
    }

    /// The DMX values of the fixture now: the base of every channel, the value being tried on
    /// the selected one.
    pub fn values(&self) -> Vec<u8> {
        self.chans.iter().enumerate().map(|(i, c)| if i == self.sel { self.value } else { c.base }).collect()
    }

    /// Advance the sweep. Returns true while it moves (to redraw).
    pub fn tick(&mut self, now: Instant) -> bool {
        let Sweep::Up(at) = self.sweep else { return false };
        let step = Duration::from_millis(self.step_ms.max(20) as u64);
        if now.duration_since(at) >= step {
            if self.value == 255 {
                self.sweep = Sweep::Still;
                return false;
            }
            self.value += 1;
            self.sweep = Sweep::Up(at + step);
            // a long pause (window hidden): no catching up
            if now.duration_since(at + step) > step {
                self.sweep = Sweep::Up(now);
            }
        }
        true
    }

    /// "Changed!": stop and go back about the reaction time, to find the exact value.
    pub fn changed(&mut self) {
        let back = (450 / self.step_ms.max(20)).clamp(1, 12) as u8;
        let at = self.value;
        self.value = at.saturating_sub(back);
        self.sweep = Sweep::Refine(at);
    }

    /// The change starts at the value being tried: a new range of the selected channel.
    /// Returns the index of the range.
    pub fn mark_here(&mut self) -> Option<usize> {
        let v = self.value;
        let c = self.chans.get_mut(self.sel)?;
        c.key.as_ref()?;
        let i = c.split_at(v);
        self.sweep = Sweep::Still;
        self.seg = i;
        self.dirty = true;
        Some(i)
    }

    /// The new fixture in OFL format.
    pub fn export(&self, today: &str) -> Result<Value, String> {
        let mut fx = self.source.clone();
        let name = self.name.trim();
        if name.is_empty() {
            return Err("Scrivi il nome del nuovo faro".into());
        }
        if let Some(m) = fx.as_object_mut() {
            m.insert("name".into(), json!(name));
            // they belong to the source fixture
            for k in ["shortName", "links", "rdm", "redirectTo"] {
                m.remove(k);
            }
            let authors = m.get("meta").and_then(|x| x.get("authors")).cloned().filter(|a| a.as_array().is_some_and(|a| !a.is_empty())).unwrap_or(json!(["LightSciò"]));
            m.insert("meta".into(), json!({"authors": authors, "createDate": today, "lastModifyDate": today}));
        }
        for c in self.chans.iter().filter(|c| c.touched) {
            let Some(key) = &c.key else { continue };
            write_channel(&self.source, &mut fx, key, c)?;
        }
        if crate::ofl::usable_modes(&fx) == 0 {
            return Err("Il file ottenuto non ha modi DMX utilizzabili".into());
        }
        Ok(fx)
    }
}

/// Function and ranges of channel `key` of the source fixture.
fn read_channel(fx: &Value, key: &str, ch: &Value) -> (Func, Vec<Segment>) {
    let caps = raw_caps(ch);
    // the function: the type covering most values
    let main = main_type(ch);
    let main = main.as_str();
    let wheel = slot_wheel(ch, key);
    let func = match main {
        "Intensity" => Func::Dimmer,
        "ColorIntensity" => {
            let col = caps.iter().find(|c| s(c.2, "type") == "ColorIntensity").map(|c| s(c.2, "color")).unwrap_or("");
            Func::ALL.iter().copied().find(|f| f.color() == Some(col)).unwrap_or(Func::Keep)
        }
        "Pan" => Func::Pan,
        "Tilt" => Func::Tilt,
        "PanTiltSpeed" => Func::PanTiltSpeed,
        "ShutterStrobe" => Func::Shutter,
        "WheelSlot" | "WheelShake" | "WheelRotation" => {
            let slots = wheel.as_deref().and_then(|w| wheel_slots(fx, w));
            let has = |t: &str| slots.is_some_and(|sl| sl.iter().any(|x| s(x, "type") == t));
            if has("Gobo") {
                Func::GoboWheel
            } else if has("Color") {
                Func::ColorWheel
            } else {
                Func::Keep
            }
        }
        "Rotation" | "WheelSlotRotation" => Func::GoboRotation,
        "Prism" => Func::Prism,
        "PrismRotation" => Func::PrismRotation,
        "Focus" => Func::Focus,
        "Zoom" => Func::Zoom,
        "Iris" => Func::Iris,
        "Frost" => Func::Frost,
        "EffectSpeed" => Func::Speed,
        "Maintenance" => Func::Maintenance,
        "" => Func::Nothing,
        _ => Func::Keep,
    };
    let main_type = s(&func.main_cap(), "type").to_string();
    let mut segs: Vec<Segment> = vec![];
    for (a, _, c) in &caps {
        // overlapping ranges (a broken file): the first one wins
        if segs.last().is_some_and(|l| l.start >= *a) {
            continue;
        }
        let t = s(c, "type");
        let mut g = Segment::new(*a, SegKind::Other);
        g.orig = Some(bare(c));
        g.name = [t, s(c, "comment"), s(c, "effectName"), s(c, "shutterEffect")].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join(" · ");
        let slot_of = |c: &Value| -> Option<Slot> {
            let n = c.get("slotNumber")?.as_f64().filter(|n| n.fract() == 0.0)? as usize;
            let w = cap_wheel(c, key)?.ok()?;
            Slot::from_ofl(wheel_slots(fx, &w)?.get(n.checked_sub(1)?)?)
        };
        match t {
            "WheelSlot" => {
                if let Some(sl) = slot_of(c) {
                    g.kind = SegKind::Slot;
                    g.slot = sl;
                } else if let Some(n) = c.get("slotNumber").and_then(|x| x.as_f64()) {
                    // half way between two slots (split colours)
                    let name = |k: f64| -> String {
                        let w = cap_wheel(c, key).and_then(|w| w.ok());
                        let sl = w.and_then(|w| wheel_slots(fx, &w).and_then(|a| a.get((k as usize).checked_sub(1)?)).cloned());
                        sl.map(|v| if s(&v, "name").is_empty() { s(&v, "type").to_string() } else { s(&v, "name").to_string() }).unwrap_or_else(|| k.to_string())
                    };
                    g.name = format!("{} | {}", name(n.floor()), name(n.ceil()));
                }
            }
            "WheelShake" => {
                g.kind = SegKind::Shake;
                g.slot = slot_of(c).unwrap_or_default();
            }
            "WheelRotation" | "Rotation" | "PrismRotation" | "WheelSlotRotation" if c.get("speedStart").is_some() || c.get("speed").is_some() => {
                g.kind = SegKind::Rotation;
                g.cw = !format!("{} {}", s(c, "speedStart"), s(c, "speed")).contains("CCW");
            }
            "ShutterStrobe" => match s(c, "shutterEffect") {
                "Open" => g.kind = SegKind::Open,
                "Closed" => g.kind = SegKind::Closed,
                "Strobe" => g.kind = SegKind::Strobe,
                _ => {}
            },
            "NoFunction" => g.kind = SegKind::Nothing,
            "Maintenance" => {
                g.kind = SegKind::Reset;
                g.name = s(c, "comment").to_string();
            }
            _ if t == main_type => g.kind = SegKind::Main,
            _ => {}
        }
        g.from = Some((g.kind, g.cw, g.name.clone()));
        segs.push(g);
    }
    if segs.first().is_none_or(|f| f.start != 0) {
        segs.insert(0, Segment::new(0, SegKind::Nothing));
    }
    (func, segs)
}

/// The capability of a range (`slot` = its number on the wheel, for wheel ranges).
fn seg_cap(c: &LabChannel, g: &Segment, wheel: &str, slot: Option<usize>) -> Value {
    let dir = if g.cw { "CW" } else { "CCW" };
    // as read and not changed: as it was (slots are numbered again)
    if let (Some(o), Some(f)) = (&g.orig, &g.from) {
        if *f == (g.kind, g.cw, g.name.clone()) && !matches!(g.kind, SegKind::Slot | SegKind::Shake) && (g.kind != SegKind::Main || s(o, "type") == s(&c.func.main_cap(), "type") || c.func == Func::Keep) {
            return o.clone();
        }
    }
    match g.kind {
        SegKind::Main => match &g.orig {
            Some(o) if s(o, "type") == s(&c.func.main_cap(), "type") => o.clone(),
            _ => c.func.main_cap(),
        },
        SegKind::Open => json!({"type": "ShutterStrobe", "shutterEffect": "Open"}),
        SegKind::Closed => json!({"type": "ShutterStrobe", "shutterEffect": "Closed"}),
        SegKind::Strobe => match &g.orig {
            Some(o) if s(o, "shutterEffect") == "Strobe" => o.clone(),
            _ => json!({"type": "ShutterStrobe", "shutterEffect": "Strobe", "speedStart": "slow", "speedEnd": "fast"}),
        },
        SegKind::Slot => json!({"type": "WheelSlot", "wheel": wheel, "slotNumber": slot.unwrap_or(1)}),
        SegKind::Shake => json!({"type": "WheelShake", "wheel": wheel, "slotNumber": slot.unwrap_or(1), "shakeSpeedStart": "slow", "shakeSpeedEnd": "fast"}),
        SegKind::Rotation => match c.func {
            Func::ColorWheel | Func::GoboWheel => json!({"type": "WheelRotation", "wheel": wheel, "speedStart": format!("slow {dir}"), "speedEnd": format!("fast {dir}")}),
            Func::PrismRotation => json!({"type": "PrismRotation", "speedStart": format!("slow {dir}"), "speedEnd": format!("fast {dir}")}),
            _ => json!({"type": "Rotation", "speedStart": format!("slow {dir}"), "speedEnd": format!("fast {dir}")}),
        },
        SegKind::Nothing => json!({"type": "NoFunction"}),
        SegKind::Reset => {
            let mut v = json!({"type": "Maintenance"});
            if !g.name.trim().is_empty() {
                v["comment"] = json!(g.name.trim());
            }
            v
        }
        SegKind::Other => match &g.orig {
            Some(o) => o.clone(),
            None if g.name.trim().is_empty() => json!({"type": "Generic"}),
            None => json!({"type": "Generic", "comment": g.name.trim()}),
        },
    }
}

/// Write channel `key` as the lab has it, in every channel of `fx` that is the same
/// (see the module): `src` is the source fixture.
fn write_channel(src: &Value, fx: &mut Value, key: &str, c: &LabChannel) -> Result<(), String> {
    let available = src.get("availableChannels").and_then(|a| a.as_object()).ok_or("availableChannels mancante")?;
    let orig = available.get(key).ok_or_else(|| format!("canale «{key}» non trovato"))?;
    // the wheel: the one the channel already selects, else a wheel named like the channel
    let new_name = c.name.trim().to_string();
    let new_name = if new_name.is_empty() { key.to_string() } else { new_name };
    let old_wheel = slot_wheel(orig, key);
    let wheel_of = wheel_channel(orig, key);
    let uses_slots = c.func.is_wheel() || c.segs.iter().any(|g| matches!(g.kind, SegKind::Slot | SegKind::Shake));
    let wheel = old_wheel.clone().unwrap_or_else(|| new_name.clone());
    // the same channel elsewhere: identical definition, or the slots of the same wheel
    let mut same: Vec<String> = vec![key.to_string()];
    let me = explicit(orig, key);
    for (k, d) in available {
        if k != key && (explicit(d, k) == me || wheel_of.is_some() && wheel_channel(d, k) == wheel_of) {
            same.push(k.clone());
        }
    }
    // the slots: those of the wheel, plus the new ones
    let mut caps: Vec<(u8, u8, Value)> = vec![];
    if uses_slots {
        let mut slots: Vec<Value> = wheel_slots(fx, &wheel).cloned().unwrap_or_default();
        for (i, g) in c.segs.iter().enumerate() {
            let slot = matches!(g.kind, SegKind::Slot | SegKind::Shake).then(|| {
                let j = g.slot.to_ofl();
                match slots.iter().position(|x| *x == j) {
                    Some(p) => p + 1,
                    None => {
                        slots.push(j);
                        slots.len()
                    }
                }
            });
            caps.push((g.start, c.seg_end(i), seg_cap(c, g, &wheel, slot)));
        }
        let wheels = fx.as_object_mut().ok_or("file non valido")?.entry("wheels").or_insert_with(|| json!({}));
        let w = wheels.as_object_mut().ok_or("«wheels» non valido")?.entry(wheel.clone()).or_insert_with(|| json!({}));
        w["slots"] = Value::Array(slots);
    } else {
        for (i, g) in c.segs.iter().enumerate() {
            caps.push((g.start, c.seg_end(i), seg_cap(c, g, &wheel, None)));
        }
    }
    let targets = fx.get_mut("availableChannels").and_then(|a| a.as_object_mut()).ok_or("availableChannels mancante")?;
    for k in &same {
        let Some(ch) = targets.get_mut(k).and_then(|x| x.as_object_mut()) else { continue };
        let res = crate::ofl::resolution(&Value::Object(ch.clone()));
        let scale = 256u64.pow(res - 1);
        ch.remove("capability");
        ch.remove("capabilities");
        if caps.len() == 1 && !uses_slots {
            ch.insert("capability".into(), caps[0].2.clone());
        } else {
            let list: Vec<Value> = caps
                .iter()
                .map(|(a, b, cap)| {
                    let mut m = Map::new();
                    m.insert("dmxRange".into(), json!([*a as u64 * scale, (*b as u64 + 1) * scale - 1]));
                    if let Some(o) = cap.as_object() {
                        m.extend(o.iter().map(|(k, v)| (k.clone(), v.clone())));
                    }
                    Value::Object(m)
                })
                .collect();
            ch.insert("capabilities".into(), Value::Array(list));
        }
    }
    if uses_slots {
        prune_wheel(fx, &wheel);
    }
    if new_name != key {
        rename_channel(fx, key, &new_name)?;
    }
    Ok(())
}

/// Drop the slots of `wheel` no channel selects any more, renumbering the others (only when
/// every reference is a plain slot number).
fn prune_wheel(fx: &mut Value, wheel: &str) {
    let Some(n) = wheel_slots(fx, wheel).map(|s| s.len()) else { return };
    let mut used = vec![false; n];
    for (k, ch) in all_channels(fx) {
        for (_, _, c) in raw_caps(ch) {
            match cap_wheel(c, &k) {
                None => continue,
                Some(Err(())) => return,
                Some(Ok(w)) if w != wheel => continue,
                Some(Ok(_)) => {}
            }
            if c.get("slotNumberStart").is_some() || c.get("slotNumberEnd").is_some() {
                return;
            }
            match c.get("slotNumber").map(|x| x.as_f64()) {
                None => {}
                Some(Some(x)) if x.fract() == 0.0 && x >= 1.0 && (x as usize) <= n => used[x as usize - 1] = true,
                Some(_) => return,
            }
        }
    }
    if used.iter().all(|u| *u) {
        return;
    }
    let mut new_no = vec![0usize; n];
    let mut next = 0;
    for (i, u) in used.iter().enumerate() {
        if *u {
            next += 1;
            new_no[i] = next;
        }
    }
    for section in ["availableChannels", "templateChannels"] {
        let Some(m) = fx.get_mut(section).and_then(|x| x.as_object_mut()) else { continue };
        for (k, ch) in m.iter_mut() {
            let list: Vec<&mut Value> = match ch.get_mut("capability") {
                Some(c) => vec![c],
                None => ch.get_mut("capabilities").and_then(|a| a.as_array_mut()).map(|a| a.iter_mut().collect()).unwrap_or_default(),
            };
            for c in list {
                if cap_wheel(c, k) != Some(Ok(wheel.to_string())) {
                    continue;
                }
                if let Some(x) = c.get("slotNumber").and_then(|x| x.as_f64()) {
                    c["slotNumber"] = json!(new_no[x as usize - 1]);
                }
            }
        }
    }
    if let Some(sl) = fx.pointer_mut(&format!("/wheels/{}/slots", pointer_key(wheel))).and_then(|x| x.as_array_mut()) {
        let mut i = 0;
        sl.retain(|_| {
            i += 1;
            used[i - 1]
        });
    }
}

/// Rename channel `from` everywhere (its place among the channels stays).
fn rename_channel(fx: &mut Value, from: &str, to: &str) -> Result<(), String> {
    let m = fx.get_mut("availableChannels").and_then(|a| a.as_object_mut()).ok_or("availableChannels mancante")?;
    if m.contains_key(to) {
        return Err(format!("C'è già un canale «{to}»: scegli un altro nome"));
    }
    let old = std::mem::take(m);
    for (k, v) in old {
        let mut v = v;
        // a capability without "wheel" means the wheel named like the channel
        if k == from {
            let list: Vec<&mut Value> = match v.get_mut("capability") {
                Some(c) => vec![c],
                None => v.get_mut("capabilities").and_then(|a| a.as_array_mut()).map(|a| a.iter_mut().collect()).unwrap_or_default(),
            };
            for c in list {
                if s(c, "type").starts_with("Wheel") && c.get("wheel").is_none() {
                    c["wheel"] = json!(from);
                }
            }
        }
        m.insert(if k == from { to.to_string() } else { k }, v);
    }
    for mode in fx.get_mut("modes").and_then(|a| a.as_array_mut()).into_iter().flatten() {
        for c in mode.get_mut("channels").and_then(|a| a.as_array_mut()).into_iter().flatten() {
            if c.as_str() == Some(from) {
                *c = json!(to);
            }
        }
    }
    // switching channels pointing to it
    for (_, ch) in fx.get_mut("availableChannels").and_then(|a| a.as_object_mut()).into_iter().flatten() {
        for cap in ch.get_mut("capabilities").and_then(|a| a.as_array_mut()).into_iter().flatten() {
            for (_, t) in cap.get_mut("switchChannels").and_then(|x| x.as_object_mut()).into_iter().flatten() {
                if t.as_str() == Some(from) {
                    *t = json!(to);
                }
            }
        }
    }
    Ok(())
}

/// "Clay Paky Sharpy" -> "clay-paky-sharpy" (file name of the export).
pub fn file_key(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() {
        "fixture".into()
    } else {
        out
    }
}

/// Today as YYYY-MM-DD.
pub fn today() -> String {
    let days = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() / 86400).unwrap_or(0) as i64;
    // civil from days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two modes sharing the colour wheel; the 13 channel mode has its own copy of the gobo
    /// channel (same definition, another name).
    fn spot() -> Value {
        json!({
            "$schema": "https://raw.githubusercontent.com/OpenLightingProject/open-fixture-library/master/schemas/fixture.json",
            "name": "Spot 60",
            "shortName": "S60",
            "categories": ["Moving Head"],
            "meta": {"authors": ["Someone"], "createDate": "2020-01-01", "lastModifyDate": "2020-01-01"},
            "links": {"manual": ["https://example.com"]},
            "wheels": {
                "Color Wheel": {"slots": [{"type": "Open"}, {"type": "Color", "name": "Red", "colors": ["#ff0000"]}, {"type": "Color", "name": "Green", "colors": ["#00ff00"]}]},
                "Gobo Wheel": {"slots": [{"type": "Open"}, {"type": "Gobo", "name": "Dots"}]}
            },
            "availableChannels": {
                "Pan": {"fineChannelAliases": ["Pan fine"], "capability": {"type": "Pan", "angleStart": "0deg", "angleEnd": "540deg"}},
                "Dimmer": {"capability": {"type": "Intensity"}},
                "Color Wheel": {"capabilities": [
                    {"dmxRange": [0, 9], "type": "WheelSlot", "slotNumber": 1},
                    {"dmxRange": [10, 19], "type": "WheelSlot", "slotNumber": 2},
                    {"dmxRange": [20, 127], "type": "WheelSlot", "slotNumber": 3},
                    {"dmxRange": [128, 255], "type": "WheelRotation", "speedStart": "slow CW", "speedEnd": "fast CW"}
                ]},
                "Gobo": {"capabilities": [
                    {"dmxRange": [0, 63], "type": "WheelSlot", "wheel": "Gobo Wheel", "slotNumber": 1},
                    {"dmxRange": [64, 255], "type": "WheelSlot", "wheel": "Gobo Wheel", "slotNumber": 2}
                ]},
                "Gobo 13ch": {"capabilities": [
                    {"dmxRange": [0, 63], "type": "WheelSlot", "wheel": "Gobo Wheel", "slotNumber": 1},
                    {"dmxRange": [64, 255], "type": "WheelSlot", "wheel": "Gobo Wheel", "slotNumber": 2}
                ]},
                "Effect": {"capability": {"type": "Effect", "effectName": "Macro"}}
            },
            "modes": [
                {"name": "11ch", "channels": ["Pan", "Dimmer", "Color Wheel", "Gobo", "Effect"]},
                {"name": "13ch", "channels": ["Pan", "Pan fine", "Dimmer", "Color Wheel", "Gobo 13ch", "Effect"]}
            ]
        })
    }

    #[test]
    fn reads_the_channels_of_the_mode() {
        let lab = Lab::new(spot(), "13ch", 1, 1).unwrap();
        let f: Vec<Func> = lab.chans.iter().map(|c| c.func).collect();
        assert_eq!(f, vec![Func::Pan, Func::Keep, Func::Dimmer, Func::ColorWheel, Func::GoboWheel, Func::Keep]);
        assert!(lab.chans[1].key.is_none(), "the fine channel is not editable");
        let cw = &lab.chans[3];
        assert_eq!(cw.segs.iter().map(|g| (g.start, g.kind)).collect::<Vec<_>>(), vec![(0, SegKind::Slot), (10, SegKind::Slot), (20, SegKind::Slot), (128, SegKind::Rotation)]);
        assert_eq!(cw.segs[1].slot, Slot { kind: SlotKind::Color, name: "Red".into(), color: [255, 0, 0], gobo: String::new() });
        // safe values: dimmer full, pan in the middle
        assert_eq!(lab.chans[2].base, 255);
        assert_eq!(lab.chans[0].base, 128);
        assert!(Lab::new(spot(), "99ch", 1, 1).is_err());
    }

    #[test]
    fn the_sweep_goes_up_and_the_change_is_found() {
        let mut lab = Lab::new(spot(), "11ch", 1, 1).unwrap();
        lab.sel = 2;
        lab.step_ms = 100;
        let t0 = Instant::now();
        lab.sweep = Sweep::Up(t0);
        for i in 1..=30u64 {
            lab.tick(t0 + Duration::from_millis(100 * i));
        }
        assert_eq!(lab.value, 30);
        lab.changed();
        assert_eq!((lab.value, lab.sweep), (26, Sweep::Refine(30)));
        lab.value = 28;
        let i = lab.mark_here().unwrap();
        assert_eq!(lab.chans[2].segs[i].start, 28);
        assert_eq!(lab.chans[2].seg_end(i - 1), 27);
        assert!(lab.chans[2].touched);
        assert_eq!(lab.values()[2], 28);
    }

    #[test]
    fn colours_and_gobos_go_to_every_mode() {
        let mut lab = Lab::new(spot(), "11ch", 1, 1).unwrap();
        lab.name = "Spot 60 clone".into();
        // colour wheel: open, blue, yellow, then rotation
        let c = &mut lab.chans[2];
        c.restart();
        c.split_at(12);
        c.split_at(40);
        c.split_at(200);
        c.segs[1].slot = Slot { kind: SlotKind::Color, name: "Blue".into(), color: [0, 0, 255], gobo: String::new() };
        c.segs[2].slot = Slot { kind: SlotKind::Color, name: "Yellow".into(), color: [255, 255, 0], gobo: String::new() };
        c.segs[3].kind = SegKind::Rotation;
        c.segs[3].cw = false;
        // gobo channel of the 11 channel mode: a new gobo with its image
        let g = &mut lab.chans[3];
        g.segs[1].slot = Slot { kind: SlotKind::Gobo, name: "Star".into(), color: [255, 255, 255], gobo: "gobos/star".into() };
        g.touched = true;
        let fx = lab.export("2026-12-10").unwrap();
        assert_eq!(fx["name"], "Spot 60 clone");
        assert!(fx.get("shortName").is_none() && fx.get("links").is_none());
        assert_eq!(fx["meta"]["createDate"], "2026-12-10");
        // the wheel has only the slots used now, in order
        let slots = fx["wheels"]["Color Wheel"]["slots"].as_array().unwrap();
        assert_eq!(slots.iter().map(|s| s["name"].as_str().unwrap_or("open")).collect::<Vec<_>>(), vec!["open", "Blue", "Yellow"]);
        let caps = fx["availableChannels"]["Color Wheel"]["capabilities"].as_array().unwrap();
        assert_eq!(caps[1], json!({"dmxRange": [12, 39], "type": "WheelSlot", "wheel": "Color Wheel", "slotNumber": 2}));
        assert_eq!(caps[3]["speedStart"], "slow CCW");
        // the gobo channel of the 13 channel mode follows (it selects the same wheel)
        assert_eq!(fx["availableChannels"]["Gobo 13ch"], fx["availableChannels"]["Gobo"]);
        let gobos = fx["wheels"]["Gobo Wheel"]["slots"].as_array().unwrap();
        assert_eq!(gobos[1], json!({"type": "Gobo", "name": "Star", "resource": "gobos/star"}));
        assert_eq!(gobos.len(), 2, "the old gobo is no longer used");
        // what was not touched stays
        assert_eq!(fx["availableChannels"]["Effect"], spot()["availableChannels"]["Effect"]);
        assert_eq!(crate::ofl::usable_modes(&fx), 2);
        // and LightSciò reads it back with the new colours
        let back = Lab::new(fx, "13ch", 1, 1).unwrap();
        assert_eq!(back.chans[3].segs[2].slot.name, "Yellow");
        assert_eq!(back.chans[4].segs[1].slot.gobo, "gobos/star");
    }

    #[test]
    fn a_wheel_with_the_same_ranges_as_another_is_not_the_same_channel() {
        // colour and gobo wheels with identical definitions: each means its own wheel
        let caps = json!({"capabilities": [{"dmxRange": [0, 127], "type": "WheelSlot", "slotNumber": 1}, {"dmxRange": [128, 255], "type": "WheelSlot", "slotNumber": 2}]});
        let fx = json!({
            "name": "Twin", "categories": ["Moving Head"],
            "wheels": {
                "Color Wheel": {"slots": [{"type": "Open"}, {"type": "Color", "name": "Red", "colors": ["#ff0000"]}]},
                "Gobo Wheel": {"slots": [{"type": "Open"}, {"type": "Gobo", "name": "Dots"}]}
            },
            "availableChannels": {"Color Wheel": caps.clone(), "Gobo Wheel": caps, "Shutter": {"capabilities": [
                {"dmxRange": [0, 127], "type": "ShutterStrobe", "shutterEffect": "Open"},
                {"dmxRange": [128, 255], "type": "WheelShake", "wheel": "Gobo Wheel", "slotNumber": 2}
            ]}},
            "modes": [{"name": "3ch", "channels": ["Color Wheel", "Gobo Wheel", "Shutter"]}]
        });
        let mut lab = Lab::new(fx.clone(), "3ch", 1, 1).unwrap();
        lab.chans[0].segs[1].slot = Slot { kind: SlotKind::Color, name: "Blue".into(), color: [0, 0, 255], gobo: String::new() };
        lab.chans[0].touched = true;
        lab.chans[1].split_at(200);
        let out = lab.export("2026-12-10").unwrap();
        assert_eq!(out["availableChannels"]["Gobo Wheel"]["capabilities"][1]["wheel"], "Gobo Wheel");
        assert_eq!(out["wheels"]["Color Wheel"]["slots"][1]["name"], "Blue");
        assert_eq!(out["wheels"]["Gobo Wheel"]["slots"][1]["name"], "Dots");
        // the shutter shakes a gobo but it is not the gobo wheel
        assert_eq!(out["availableChannels"]["Shutter"], fx["availableChannels"]["Shutter"]);
    }

    #[test]
    fn the_values_used_to_try_are_not_exported() {
        // tilt moved to see the beam on the wall, a value tried on the colour wheel
        let mut lab = Lab::new(spot(), "11ch", 1, 1).unwrap();
        lab.chans[0].base = 200;
        lab.select(2);
        lab.value = 77;
        lab.chans[1].base = lab.value;
        assert!(!lab.chans.iter().any(|c| c.touched));
        let mut out = lab.export("2026-12-10").unwrap();
        let mut src = spot();
        for v in [&mut out, &mut src] {
            for k in ["name", "meta", "shortName", "links"] {
                v.as_object_mut().unwrap().remove(k);
            }
        }
        assert_eq!(out, src, "only name and dates change");
    }

    #[test]
    fn a_channel_gets_another_function_and_name() {
        let mut lab = Lab::new(spot(), "11ch", 1, 1).unwrap();
        let e = &mut lab.chans[4];
        e.set_func(Func::Shutter);
        e.name = "Shutter".into();
        e.split_at(8);
        e.split_at(16);
        e.segs[0].kind = SegKind::Closed;
        e.segs[1].kind = SegKind::Open;
        e.segs[2].kind = SegKind::Strobe;
        let fx = lab.export("2026-12-10").unwrap();
        assert!(fx["availableChannels"].get("Effect").is_none());
        let caps = fx["availableChannels"]["Shutter"]["capabilities"].as_array().unwrap();
        assert_eq!(caps.iter().map(|c| c["shutterEffect"].as_str().unwrap()).collect::<Vec<_>>(), vec!["Closed", "Open", "Strobe"]);
        assert_eq!(fx["modes"][0]["channels"][4], "Shutter");
        assert_eq!(fx["modes"][1]["channels"][5], "Shutter");
        // the shutter is open while the other channels are tried
        assert_eq!(lab.chans[4].safe_value(), 11);
        // the channel order is kept
        let keys: Vec<&String> = fx["availableChannels"].as_object().unwrap().keys().collect();
        assert_eq!(keys.last().unwrap().as_str(), "Shutter");
        // a name already used is refused
        lab.chans[4].name = "Dimmer".into();
        assert!(lab.export("2026-12-10").is_err());
    }

    #[test]
    fn sixteen_bit_ranges_and_file_names() {
        let mut fx = spot();
        fx["availableChannels"]["Dimmer"]["fineChannelAliases"] = json!(["Dimmer fine"]);
        let mut lab = Lab::new(fx, "11ch", 1, 1).unwrap();
        let d = &mut lab.chans[1];
        d.split_at(10);
        d.segs[0].kind = SegKind::Nothing;
        let out = lab.export("2026-12-10").unwrap();
        let caps = out["availableChannels"]["Dimmer"]["capabilities"].as_array().unwrap();
        assert_eq!(caps[0]["dmxRange"], json!([0, 2559]));
        assert_eq!(caps[1]["dmxRange"], json!([2560, 65535]));
        assert_eq!(file_key(" Spot 60 (clone)! "), "spot-60-clone");
        assert_eq!(today().len(), 10);
    }

    /// Every fixture of the installed library, every mode: written back as read (every
    /// channel touched), the file stays usable and reads the same. `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn the_whole_library_survives_a_round_trip() {
        let Some(dir) = crate::ofl::lib_dir().map(|l| crate::ofl::fixtures_dir(&l)) else { return };
        let (mut n, mut bad) = (0, vec![]);
        for man in std::fs::read_dir(dir).unwrap().flatten().filter(|e| e.path().is_dir()) {
            for f in std::fs::read_dir(man.path()).unwrap().flatten() {
                let Ok(fx) = serde_json::from_str::<Value>(&std::fs::read_to_string(f.path()).unwrap()) else { continue };
                if crate::ofl::usable_modes(&fx) == 0 {
                    continue;
                }
                for m in fx["modes"].as_array().unwrap() {
                    let Ok(mut lab) = Lab::new(fx.clone(), s(m, "name"), 1, 1) else { continue };
                    for c in lab.chans.iter_mut().filter(|c| c.key.is_some()) {
                        c.touched = true;
                    }
                    n += 1;
                    match lab.export("2026-12-10") {
                        Err(e) => bad.push(format!("{}: {e}", f.path().display())),
                        Ok(out) => {
                            let back = Lab::new(out, s(m, "name"), 1, 1).unwrap();
                            for (a, b) in lab.chans.iter().zip(&back.chans) {
                                let k = |c: &LabChannel| c.segs.iter().map(|g| (g.start, g.kind, g.slot.clone(), g.cw)).collect::<Vec<_>>();
                                if a.key.is_some() && (k(a) != k(b) || a.func != b.func) {
                                    bad.push(format!("{} [{}] {}: {:?} -> {:?}", f.path().display(), s(m, "name"), a.label, k(a), k(b)));
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }
        println!("{n} modes, {} problems", bad.len());
        for b in bad.iter().take(30) {
            println!("{b}");
        }
        assert!(bad.is_empty());
    }
}
