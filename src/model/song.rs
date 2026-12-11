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
    /// Loudness envelope at ENV_FPS, 0..1 (for drawing). Saved with 1 byte per value.
    #[serde(default, with = "super::codec::env8")]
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
pub fn is_default_label(label: &str, kind: SectionKind) -> bool {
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

/// Links left to one scene only are dropped.
pub fn tidy_links(cues: &mut [Cue]) {
    let mut n = std::collections::HashMap::new();
    for l in cues.iter().filter_map(|c| c.link) {
        *n.entry(l).or_insert(0) += 1;
    }
    for c in cues.iter_mut() {
        if c.link.is_some_and(|l| n[&l] < 2) {
            c.link = None;
        }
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
    #[serde(with = "super::codec::base64")]
    pub data: Vec<u8>,
}

pub fn default_instrument() -> String {
    ts("Tastiere").to_string()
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
    /// Where the scenes and the hits of the song end, whatever the audio: the last scene
    /// reached (and its fade to dark, if it has one), the last hit over.
    pub fn show_content_end(&self) -> f64 {
        let mut end = self.cues.iter().map(|c| c.time + c.fade.max(0.0)).chain(self.hits.iter().map(|h| h.time + h.duration)).fold(0.0, f64::max);
        if let Some(c) = self.cues.last().filter(|c| c.fade_out > 0.0) {
            end = end.max(self.duration().max(c.time + c.fade + c.fade_out));
        }
        end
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

    // ------------------------------------------------------------ linked scenes

    /// A link id no scene of the song uses yet.
    pub fn new_link(&self) -> u32 {
        self.cues.iter().filter_map(|c| c.link).max().unwrap_or(0) + 1
    }
    /// The link of scene i, made now when it has none.
    pub fn ensure_link(&mut self, i: usize) -> u32 {
        match self.cues[i].link {
            Some(l) => l,
            None => {
                let l = self.new_link();
                self.cues[i].link = Some(l);
                l
            }
        }
    }
    /// The other scenes linked to scene i.
    pub fn linked_with(&self, i: usize) -> Vec<usize> {
        let Some(l) = self.cues.get(i).and_then(|c| c.link) else { return vec![] };
        (0..self.cues.len()).filter(|&j| j != i && self.cues[j].link == Some(l)).collect()
    }
    /// After scene i changed: the scenes linked to it get its content.
    pub fn sync_link(&mut self, i: usize) {
        let Some(src) = self.cues.get(i).cloned() else { return };
        let Some(l) = src.link else { return };
        for (j, c) in self.cues.iter_mut().enumerate() {
            if j != i && c.link == Some(l) && !c.same_content(&src) {
                c.take_content(&src);
            }
        }
    }
    /// Scene j joins the scenes linked with scene i, taking their content.
    pub fn link_to(&mut self, j: usize, i: usize) {
        if i == j || i >= self.cues.len() || j >= self.cues.len() {
            return;
        }
        let l = self.ensure_link(i);
        let src = self.cues[i].clone();
        self.cues[j].take_content(&src);
        self.cues[j].link = Some(l);
        self.tidy_links();
    }
    /// Scene i goes its own way: it keeps its content, later edits are only its own.
    pub fn unlink(&mut self, i: usize) {
        if let Some(c) = self.cues.get_mut(i) {
            c.link = None;
        }
        self.tidy_links();
    }
    /// Links left to one scene only are dropped.
    pub fn tidy_links(&mut self) {
        tidy_links(&mut self.cues);
    }

    /// The scenes `from` (indices, in order) as a block to put somewhere else: copies with the
    /// times from the start of the first, and how long the block lasts (up to the next scene;
    /// the last scene of the song lasts at most `max_last` seconds).
    pub fn scene_block(&self, from: &[usize], max_last: f64) -> Option<(Vec<Cue>, f64)> {
        let first = self.cues.get(*from.first()?)?.time;
        let mut cues = vec![];
        for &i in from {
            let mut c = self.cues.get(i)?.clone();
            c.time -= first;
            cues.push(c);
        }
        let last = *from.last()?;
        let end = match self.cues.get(last + 1) {
            Some(n) => n.time,
            None => self.cues[last].time + (self.show_end() - self.cues[last].time).clamp(0.5, max_last.max(0.5)),
        };
        Some((cues, (end - first).max(0.05)))
    }

    /// Put the scenes `new` (times from 0) over [t, t + len). The scenes that started in there
    /// are replaced; at t + len the scene that was playing there goes on (a copy linked to it),
    /// so the show before and after the block stays as it was. Returns the index of the first
    /// new scene.
    pub fn place_cues(&mut self, new: Vec<Cue>, t: f64, len: f64) -> Option<usize> {
        const EPS: f64 = 1e-4;
        if new.is_empty() {
            return None;
        }
        let t = t.max(0.0);
        let end = t + len.max(0.05);
        // what played at the end of the block, before it came
        let resume = match self.cues.iter().rposition(|c| c.time <= end + EPS) {
            // a scene starts right there: nothing to resume
            Some(k) if (self.cues[k].time - end).abs() <= EPS => None,
            Some(k) => {
                // it stays before the block: the two parts of it are one scene, linked
                // (a scene covered by the block keeps its own links)
                if self.cues[k].time < t - EPS {
                    self.ensure_link(k);
                }
                let mut r = self.cues[k].clone();
                r.time = end;
                Some(r)
            }
            // dark before the first scene: dark again after the block
            None => {
                let mut d = Cue::blank(end, ts("Buio"));
                d.dark = true;
                d.fade = 0.05;
                Some(d)
            }
        };
        self.cues.retain(|c| c.time < t - EPS || c.time >= end - EPS);
        for mut c in new.into_iter().filter(|c| c.time < end - t - EPS) {
            c.time += t;
            self.cues.push(c);
        }
        self.cues.extend(resume);
        self.cues.sort_by(|a, b| a.time.total_cmp(&b.time));
        self.tidy_links();
        self.cues.iter().position(|c| (c.time - t).abs() <= EPS)
    }
}
