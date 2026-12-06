//! Songs: tracks, parts, hits.

use super::*;
use crate::i18n::ts;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Hash)]
pub enum TrackRole {
    Drums,
    Kick,
    Snare,
    Bass,
    Guitar,
    Keys,
    Vocals,
    Click,
    Other,
    Ignore,
}

impl TrackRole {
    pub const ALL: [TrackRole; 10] = [
        TrackRole::Drums,
        TrackRole::Kick,
        TrackRole::Snare,
        TrackRole::Bass,
        TrackRole::Guitar,
        TrackRole::Keys,
        TrackRole::Vocals,
        TrackRole::Click,
        TrackRole::Other,
        TrackRole::Ignore,
    ];
    pub fn label(self) -> &'static str {
        match self {
            TrackRole::Drums => ts("Batteria"),
            TrackRole::Kick => ts("Cassa"),
            TrackRole::Snare => ts("Rullante"),
            TrackRole::Bass => ts("Basso"),
            TrackRole::Guitar => ts("Chitarre"),
            TrackRole::Keys => ts("Tastiere / synth"),
            TrackRole::Vocals => ts("Voci / cori"),
            TrackRole::Click => ts("Click / guida"),
            TrackRole::Other => ts("Altro strumento"),
            TrackRole::Ignore => ts("Ignora"),
        }
    }
    pub fn is_drum(self) -> bool {
        matches!(self, TrackRole::Drums | TrackRole::Kick | TrackRole::Snare)
    }
    /// Guess the role from a file name (Italian and English words).
    pub fn guess(name: &str) -> TrackRole {
        let n = name.to_lowercase();
        let has = |w: &[&str]| w.iter().any(|x| n.contains(x));
        if has(&["click", "metro", "guide", "guida", "cue", "count"]) {
            TrackRole::Click
        } else if has(&["kick", "cassa", "bd"]) {
            TrackRole::Kick
        } else if has(&["snare", "rullante", "sn"]) && !has(&["synth"]) {
            TrackRole::Snare
        } else if has(&["drum", "batt", "perc", "loop", "beat", "ovh", "overhead", "tom", "hat"]) {
            TrackRole::Drums
        } else if has(&["bass", "basso", "sub"]) {
            TrackRole::Bass
        } else if has(&["gtr", "guit", "chit"]) {
            TrackRole::Guitar
        } else if has(&["key", "synth", "pad", "piano", "organ", "tast", "string", "archi"]) {
            TrackRole::Keys
        } else if has(&["vox", "voc", "voce", "cori", "choir", "bv", "lead"]) {
            TrackRole::Vocals
        } else {
            TrackRole::Other
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct TrackInfo {
    pub path: String,
    pub name: String,
    pub role: TrackRole,
    /// Loudness envelope at ENV_FPS, 0..1 (for drawing).
    #[serde(default)]
    pub env: Vec<f32>,
    /// Hidden in the timelines.
    #[serde(default)]
    pub hidden: bool,
    /// Left out of the preview audio (it still counts for the analysis).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub muted: bool,
}

pub const ENV_FPS: f64 = 20.0;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Hash)]
pub enum SectionKind {
    Intro,
    Verse,
    PreChorus,
    Chorus,
    Bridge,
    Solo,
    Break,
    Outro,
    Other,
}

impl SectionKind {
    pub const ALL: [SectionKind; 9] = [
        SectionKind::Intro,
        SectionKind::Verse,
        SectionKind::PreChorus,
        SectionKind::Chorus,
        SectionKind::Bridge,
        SectionKind::Solo,
        SectionKind::Break,
        SectionKind::Outro,
        SectionKind::Other,
    ];
    pub fn label(self) -> &'static str {
        match self {
            SectionKind::Intro => ts("Intro"),
            SectionKind::Verse => ts("Strofa"),
            SectionKind::PreChorus => ts("Pre-ritornello"),
            SectionKind::Chorus => ts("Ritornello"),
            SectionKind::Bridge => ts("Bridge / special"),
            SectionKind::Solo => ts("Assolo"),
            SectionKind::Break => ts("Stacco / break"),
            SectionKind::Outro => ts("Finale"),
            SectionKind::Other => ts("Altro"),
        }
    }
    pub fn color(self) -> [u8; 3] {
        match self {
            SectionKind::Intro => [70, 90, 160],
            SectionKind::Verse => [50, 130, 150],
            SectionKind::PreChorus => [150, 130, 50],
            SectionKind::Chorus => [180, 60, 70],
            SectionKind::Bridge => [130, 70, 160],
            SectionKind::Solo => [200, 110, 40],
            SectionKind::Break => [90, 90, 90],
            SectionKind::Outro => [60, 70, 120],
            SectionKind::Other => [80, 100, 80],
        }
    }
}

pub fn intensity_label(i: f32) -> &'static str {
    if i < 0.2 {
        ts("Calmo")
    } else if i < 0.4 {
        ts("Morbido")
    } else if i < 0.6 {
        ts("Medio")
    } else if i < 0.8 {
        ts("Energico")
    } else {
        ts("Esplosivo")
    }
}

/// Whether a part name is still the default one of its kind ("Strofa", "Strofa 2"...).
fn is_default_label(label: &str, kind: SectionKind) -> bool {
    let base = kind.label();
    let l = label.trim();
    l.is_empty() || l == base || l.strip_prefix(base).and_then(|r| r.strip_prefix(' ')).map(|n| n.parse::<u32>().is_ok()).unwrap_or(false)
}

/// After the kind of part `i` changed from `old`: the parts whose name is still the default
/// one get the name of their kind again, numbered ("Ritornello 2"). Names written by hand stay.
pub fn relabel_sections(sections: &mut [Section], i: usize, old: SectionKind) {
    let Some(new) = sections.get(i).map(|s| s.kind) else { return };
    if new == old || !is_default_label(&sections[i].label, old) {
        return;
    }
    sections[i].label.clear();
    for kind in [old, new] {
        let total = sections.iter().filter(|s| s.kind == kind).count();
        let mut n = 0;
        for s in sections.iter_mut().filter(|s| s.kind == kind) {
            n += 1;
            if is_default_label(&s.label, kind) {
                s.label = if total > 1 { format!("{} {}", kind.label(), n) } else { kind.label().to_string() };
            }
        }
    }
}

/// The colours of the generated show of a song.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default, Hash)]
pub enum ColorMood {
    /// Different palettes for the parts (cold verses, warmer choruses…), by the character of
    /// the song: colourful.
    #[default]
    // "RedBlue" was a mode of its own for a while: now red and blue are a rule of the mixed colours
    #[serde(alias = "RedBlue")]
    Mixed,
    /// One family of tones for the whole song, chosen from its character.
    Auto,
    /// Blues, cyans, violets.
    Cold,
    /// Reds, oranges, ambers.
    Warm,
    /// Cold verses, warm choruses.
    Contrast,
    /// Magenta, cyan, violet.
    Neon,
}

impl ColorMood {
    pub const ALL: [ColorMood; 6] = [ColorMood::Mixed, ColorMood::Auto, ColorMood::Cold, ColorMood::Warm, ColorMood::Contrast, ColorMood::Neon];
    pub fn label(self) -> &'static str {
        match self {
            ColorMood::Mixed => ts("Misti"),
            ColorMood::Auto => ts("Secondo il mood del brano"),
            ColorMood::Cold => ts("Toni freddi"),
            ColorMood::Warm => ts("Toni caldi"),
            ColorMood::Contrast => ts("Contrasto (strofe fredde, ritornelli caldi)"),
            ColorMood::Neon => ts("Neon"),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Section {
    pub start: f64,
    pub end: f64,
    pub kind: SectionKind,
    pub label: String,
    /// 0..1
    pub intensity: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Hash)]
pub enum HitKind {
    Blinder,
    Strobe,
    Flash,
    Blackout,
}

impl HitKind {
    pub const ALL: [HitKind; 4] = [HitKind::Blinder, HitKind::Strobe, HitKind::Flash, HitKind::Blackout];
    pub fn label(self) -> &'static str {
        match self {
            HitKind::Blinder => ts("Accecatori"),
            HitKind::Strobe => ts("Strobo"),
            HitKind::Flash => ts("Flash bianco totale"),
            HitKind::Blackout => ts("Blackout (stacco)"),
        }
    }
    pub fn color(self) -> [u8; 3] {
        match self {
            HitKind::Blinder => [255, 200, 120],
            HitKind::Strobe => [230, 230, 255],
            HitKind::Flash => [255, 255, 255],
            HitKind::Blackout => [40, 40, 40],
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Hit {
    pub time: f64,
    pub kind: HitKind,
    pub duration: f64,
    /// Seconds the hit takes to rise at its start, and to die out at its end (both inside
    /// `duration`). 0 = at once.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fade_in: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fade_out: f64,
}

fn is_zero(x: &f64) -> bool {
    *x == 0.0
}

impl Hit {
    pub fn new(time: f64, kind: HitKind, duration: f64) -> Hit {
        Hit { time, kind, duration, fade_in: 0.0, fade_out: 0.0 }
    }
    /// How much of the hit there is at `dt` seconds from its start (0..1), with its fades.
    /// Without a fade out the light dies out quickly after the end (a lamp cooling).
    pub fn envelope(&self, dt: f64) -> f32 {
        if dt < 0.0 {
            return 0.0;
        }
        let d = self.duration.max(0.01);
        let (fi, fo) = (self.fade_in.clamp(0.0, d), self.fade_out.clamp(0.0, d));
        let rise = if fi > 0.0 { (dt / fi).min(1.0) } else { 1.0 };
        if self.fade_out > 0.0 {
            if dt >= d {
                return 0.0;
            }
            let fall = ((d - dt) / fo).min(1.0);
            return (rise * fall) as f32;
        }
        // a blackout is dark for all its length and stops at once
        if self.kind == HitKind::Blackout {
            return if dt < d { rise as f32 } else { 0.0 };
        }
        // short tail: blinders fade like a hot lamp, flashes stop almost at once
        let tail = if self.kind == HitKind::Blinder { 0.2 } else { 0.06 };
        (if dt < d { rise * (1.0 - 0.2 * dt / d) } else { (-(dt - d) / tail).exp() * 0.8 }) as f32
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Song {
    pub name: String,
    pub tracks: Vec<TrackInfo>,
    pub analysis: Option<Analysis>,
    pub sections: Vec<Section>,
    pub cues: Vec<Cue>,
    pub hits: Vec<Hit>,
    /// MIDI Program Change that selects this song in live (0..127).
    pub program: u8,
    /// Colours of the generated show.
    #[serde(default, skip_serializing_if = "is_mixed")]
    pub mood: ColorMood,
    /// MIDI files of the musicians (e.g. the keyboard patch changes), kept inside
    /// the project and merged with the lights when the MIDI is exported.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub midi_files: Vec<MidiAttachment>,
}

/// A MIDI file added to a song, stored whole (base64 in the project file).
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct MidiAttachment {
    /// The instrument the file is for (goes into the name of the exported file).
    #[serde(default = "default_instrument")]
    pub instrument: String,
    /// File name it was loaded from.
    pub name: String,
    #[serde(with = "base64")]
    pub data: Vec<u8>,
}

pub fn default_instrument() -> String {
    ts("Tastiere").to_string()
}

mod base64 {
    use serde::{Deserialize, Deserializer, Serializer};
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    pub fn encode(data: &[u8]) -> String {
        let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
        for c in data.chunks(3) {
            let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
            for i in 0..4 {
                if i <= c.len() {
                    out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
                } else {
                    out.push('=');
                }
            }
        }
        out
    }
    pub fn decode(s: &str) -> Result<Vec<u8>, String> {
        let mut out = Vec::with_capacity(s.len() / 4 * 3);
        let (mut acc, mut bits) = (0u32, 0u32);
        for b in s.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'=') {
            let v = ABC.iter().position(|x| *x == b).ok_or_else(|| format!("carattere base64 non valido: {}", b as char))? as u32;
            acc = acc << 6 | v;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((acc >> bits) as u8);
                acc &= (1 << bits) - 1;
            }
        }
        Ok(out)
    }
    pub fn serialize<S: Serializer>(data: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&encode(data))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        decode(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn round_trip() {
            for n in 0..20 {
                let data: Vec<u8> = (0..n).map(|i| (i * 37 + 200) as u8).collect();
                assert_eq!(super::decode(&super::encode(&data)).unwrap(), data);
            }
            assert_eq!(super::encode(b"Man"), "TWFu");
            assert_eq!(super::encode(b"Ma"), "TWE=");
        }
    }
}

fn is_mixed(m: &ColorMood) -> bool {
    *m == ColorMood::Mixed
}

impl Song {
    pub fn new(name: &str, program: u8) -> Song {
        Song {
            name: name.to_string(),
            tracks: vec![],
            analysis: None,
            sections: vec![],
            cues: vec![],
            hits: vec![],
            program,
            mood: ColorMood::Mixed,
            midi_files: vec![],
        }
    }
    pub fn duration(&self) -> f64 {
        match &self.analysis {
            Some(a) => a.duration.max(1.0),
            // not analysed (e.g. an empty song): room for the scenes and the hits
            None => {
                let last = self.cues.iter().map(|c| c.time).chain(self.hits.iter().map(|h| h.time + h.duration)).fold(0.0, f64::max);
                (last + 60.0).max(600.0)
            }
        }
    }
    /// Where the show ends: the end of the audio, or later when scenes or hits go on after it.
    pub fn show_end(&self) -> f64 {
        let audio = self.duration();
        let last = self.cues.iter().map(|c| c.time + c.fade + c.fade_out).chain(self.hits.iter().map(|h| h.time + h.duration)).fold(0.0, f64::max);
        if last > audio - 0.01 {
            last + 2.0
        } else {
            audio
        }
    }
    pub fn sort(&mut self) {
        self.cues.sort_by(|a, b| a.time.total_cmp(&b.time));
        self.hits.sort_by(|a, b| a.time.total_cmp(&b.time));
        self.sections.sort_by(|a, b| a.start.total_cmp(&b.start));
    }
    pub fn section_at(&self, t: f64) -> Option<usize> {
        self.sections.iter().position(|s| t >= s.start && t < s.end)
    }
}
