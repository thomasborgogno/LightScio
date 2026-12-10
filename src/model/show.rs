//! The editable show: effects, movements, the look of a group, scenes (cues).

use super::*;
use crate::i18n::ts;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Hash)]
pub enum Effect {
    Static,
    Pulse,
    Kick,
    Snare,
    Chase,
    Alternate,
    /// The outer and the inner lights in turn (A B B A); with fewer than 4 lights, odd / even.
    OuterInner,
    Breath,
    Sparkle,
    ColorChase,
    Off,
}

impl Effect {
    pub const ALL: [Effect; 11] = [
        Effect::Static,
        Effect::Pulse,
        Effect::Kick,
        Effect::Snare,
        Effect::Chase,
        Effect::Alternate,
        Effect::OuterInner,
        Effect::Breath,
        Effect::Sparkle,
        Effect::ColorChase,
        Effect::Off,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Effect::Static => ts("Fisso"),
            Effect::Pulse => ts("Pulsa a tempo"),
            Effect::Kick => ts("Segue la cassa"),
            Effect::Snare => ts("Segue il rullante"),
            Effect::Chase => ts("Rincorsa (chase)"),
            Effect::Alternate => ts("Alternato pari/dispari"),
            Effect::OuterInner => ts("Alternato esterni/interni"),
            Effect::Breath => ts("Respiro lento"),
            Effect::Sparkle => ts("Scintillio casuale"),
            Effect::ColorChase => ts("Giro di colori"),
            Effect::Off => ts("Spento"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Hash)]
pub enum Movement {
    Still,
    Circle,
    Figure8,
    PanSweep,
    TiltSweep,
    Ballyhoo,
    Crowd,
    Fan,
}

impl Movement {
    pub const ALL: [Movement; 8] = [
        Movement::Still,
        Movement::Circle,
        Movement::Figure8,
        Movement::PanSweep,
        Movement::TiltSweep,
        Movement::Ballyhoo,
        Movement::Crowd,
        Movement::Fan,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Movement::Still => ts("Fermo"),
            Movement::Circle => ts("Cerchio"),
            Movement::Figure8 => ts("Otto"),
            Movement::PanSweep => ts("Spazzata orizzontale"),
            Movement::TiltSweep => ts("Spazzata verticale"),
            Movement::Ballyhoo => ts("Ballyhoo (caotico)"),
            Movement::Crowd => ts("Sul pubblico"),
            Movement::Fan => ts("Ventaglio"),
        }
    }
}

/// How the colours of a group's look are spread over its lights (left to right).
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Hash, Default)]
pub enum ColorSpread {
    /// One after the other: 1st, 2nd, 3rd, 1st…
    #[default]
    Alternate,
    /// Every light has the first colour.
    Same,
    /// Symmetric: the outer lights have the first colour, the next ones the second…
    Mirror,
}

impl ColorSpread {
    pub const ALL: [ColorSpread; 3] = [ColorSpread::Same, ColorSpread::Alternate, ColorSpread::Mirror];
    pub fn label(self) -> &'static str {
        match self {
            ColorSpread::Same => ts("Tutti uguali"),
            ColorSpread::Alternate => ts("Alternati"),
            ColorSpread::Mirror => ts("Esterni / interni"),
        }
    }
    /// Which colour the light `k` of `n` takes (before the colour chase offset).
    pub fn slot(self, k: usize, n: usize) -> usize {
        match self {
            ColorSpread::Same => 0,
            ColorSpread::Alternate => k,
            ColorSpread::Mirror => k.min(n.saturating_sub(1 + k)),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct GroupLook {
    pub intensity: f32,
    pub colors: Vec<[u8; 3]>,
    /// How the colours go to the lights of the group.
    pub color_spread: ColorSpread,
    pub effect: Effect,
    /// Beats per effect cycle.
    pub rate: f32,
    pub movement: Movement,
    pub move_size: f32,
    /// Beats per movement cycle.
    pub move_rate: f32,
    /// Center tilt (degrees from vertical, + = towards audience). The scene editor shows
    /// it as `90 - tilt` (0 = level towards the audience, 90 = vertical, more = backwards).
    pub tilt: f32,
    /// Pan of the moving heads, a direction on stage (0 = towards the audience, see
    /// `beam_vector`); mirrored on the left heads with `mirror`.
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub pan: f32,
    /// Phase spread across fixtures 0..1.
    pub spread: f32,
    /// 0 = off, 1 = fastest strobe.
    pub strobe: f32,
    /// Moving heads on the left of the stage do the movement mirrored.
    pub mirror: bool,
    /// Saved position (`Project::positions`) the moving heads point to; the
    /// movement happens around it. Chosen by the user, never by the generators.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<u32>,
    /// Gobo of the moving heads' wheel: the n-th choice of the model (0 = open when the
    /// model has an open slot, see `FixtureDef::gobo_options`), counted modulo the number
    /// of choices so any number works for any model. None = the channel stays at rest.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gobo: Option<u32>,
    /// Prism of the moving heads in the beam.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub prism: bool,
    /// How fast the prism turns: 0 = still, 1 = fastest.
    #[serde(skip_serializing_if = "is_zero_f32")]
    pub prism_rotate: f32,
}

fn is_zero_f64(x: &f64) -> bool {
    *x == 0.0
}

fn is_zero_f32(x: &f32) -> bool {
    *x == 0.0
}

impl Default for GroupLook {
    fn default() -> Self {
        GroupLook {
            intensity: 0.0,
            colors: vec![[255, 255, 255]],
            color_spread: ColorSpread::Alternate,
            effect: Effect::Static,
            rate: 1.0,
            movement: Movement::Still,
            move_size: 0.4,
            move_rate: 8.0,
            tilt: 35.0,
            pan: 0.0,
            spread: 0.5,
            strobe: 0.0,
            mirror: false,
            position: None,
            gobo: None,
            prism: false,
            prism_rotate: 0.0,
        }
    }
}

/// A DMX channel set by hand in a scene: it wins over what the scene's look
/// gives that channel (but not over the hits).
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
pub struct CueChannel {
    pub fixture: u32,
    /// Channel index inside the fixture (not the DMX address: re-patching keeps it).
    pub ch: u16,
    pub value: u8,
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Cue {
    pub time: f64,
    pub name: String,
    /// Fade in: seconds after its start to reach the scene from the one before.
    pub fade: f64,
    /// Fade out: seconds before the next scene starts in which this one already starts to
    /// fade into it (with its fade in: one crossfade). The last scene fades to dark.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub fade_out: f64,
    /// No scene here: everything dark until the next scene, the moving heads already moving
    /// to where the next scene wants them (with its gobo, colour wheel, prism ready).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dark: bool,
    /// One look per group id.
    pub looks: Vec<GroupLook>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channels: Vec<CueChannel>,
    /// Linked scenes (same id in the song) are one scene repeated: they share everything but
    /// the time (see `same_content`), so editing one edits them all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<u32>,
}

impl Cue {
    pub fn blank(time: f64, name: &str) -> Cue {
        Cue { time, name: name.to_string(), fade: 0.3, fade_out: 0.0, dark: false, looks: vec![GroupLook::default(); GroupKind::ALL.len()], channels: vec![], link: None }
    }
    /// What linked scenes share: everything but the time (and the link itself).
    pub fn same_content(&self, o: &Cue) -> bool {
        Cue { time: o.time, link: o.link, ..self.clone() } == *o
    }
    /// Take the content of another scene (everything but the time and the link).
    pub fn take_content(&mut self, o: &Cue) {
        *self = Cue { time: self.time, link: self.link, ..o.clone() };
    }
    /// One look per group slot (`Project::look_slots`), no empty colour lists.
    pub fn fix(&mut self, slots: usize) {
        if self.looks.len() < slots {
            self.looks.resize(slots, GroupLook::default());
        }
        for l in &mut self.looks {
            if l.colors.is_empty() {
                l.colors.push([255, 255, 255]);
            }
        }
    }
    /// Set (Some) or release (None) a channel of the scene.
    pub fn set_channel(&mut self, fixture: u32, ch: usize, value: Option<u8>) {
        let pos = self.channels.iter().position(|c| c.fixture == fixture && c.ch as usize == ch);
        match (pos, value) {
            (Some(i), Some(v)) => self.channels[i].value = v,
            (Some(i), None) => {
                self.channels.remove(i);
            }
            (None, Some(v)) => self.channels.push(CueChannel { fixture, ch: ch as u16, value: v }),
            (None, None) => {}
        }
    }
}
