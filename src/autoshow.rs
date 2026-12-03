//! Automatic light-show programming from the analysis, with built-in rules
//! or by asking the locally installed Claude Code (`claude -p`).

use crate::model::*;
use serde_json::{json, Value};

const PALETTES: &[(&str, [[u8; 3]; 3])] = &[
    ("Ghiaccio", [[30, 80, 255], [0, 200, 255], [160, 220, 255]]),
    ("Fuoco", [[255, 40, 0], [255, 140, 0], [255, 210, 80]]),
    ("Magenta", [[255, 0, 140], [140, 0, 255], [255, 90, 200]]),
    ("Oceano", [[0, 110, 255], [0, 255, 170], [0, 60, 160]]),
    ("Tramonto", [[255, 80, 30], [255, 0, 110], [255, 170, 60]]),
    ("Bosco", [[40, 255, 80], [0, 170, 120], [190, 255, 60]]),
    ("Viola", [[120, 0, 255], [210, 0, 255], [60, 40, 255]]),
    ("Rosso", [[255, 0, 0], [200, 0, 40], [255, 70, 40]]),
];

const WARM_WHITE: [u8; 3] = [255, 214, 170];

/// A reproducible pseudo random number: the same song gives the same show.
fn rnd(a: u64, b: u64) -> u64 {
    let mut x = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_add(0x7F4A_7C15).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 31;
    x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 29)
}

fn seed(s: &str) -> usize {
    s.bytes().fold(7usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize))
}

fn lighten(c: [u8; 3], k: f32) -> [u8; 3] {
    [
        (c[0] as f32 + (255.0 - c[0] as f32) * k) as u8,
        (c[1] as f32 + (255.0 - c[1] as f32) * k) as u8,
        (c[2] as f32 + (255.0 - c[2] as f32) * k) as u8,
    ]
}

pub struct Pals {
    cool: [[u8; 3]; 3],
    verse: [[u8; 3]; 3],
    chorus: [[u8; 3]; 3],
    other: [[u8; 3]; 3],
}

fn palettes(song: &Song) -> Pals {
    let ch = song.analysis.as_ref().map(|a| a.character.clone()).unwrap_or_default();
    let s = seed(&song.name);
    let pick = |opts: &[usize], k: usize| PALETTES[opts[(s + k) % opts.len()]].1;
    let (verse, chorus, other) = if ch.starts_with("Rock") {
        (pick(&[0, 3, 6], 0), pick(&[1, 7, 4], 1), pick(&[2, 6], 2))
    } else if ch.starts_with("Ballad") {
        (pick(&[0, 3], 0), pick(&[6, 2, 4], 1), pick(&[5, 3], 2))
    } else if ch.starts_with("Dance") {
        (pick(&[3, 6], 0), pick(&[2, 4, 5], 1), pick(&[0, 1], 2))
    } else {
        (pick(&[0, 3, 5, 6], 0), pick(&[1, 2, 4, 7], 1), pick(&[6, 5, 2], 2))
    };
    Pals { cool: pick(&[0, 6, 3], 3), verse, chorus, other }
}

fn look(intensity: f32, colors: Vec<[u8; 3]>, effect: Effect, rate: f32) -> GroupLook {
    GroupLook { intensity, colors, effect, rate, ..GroupLook::default() }
}

fn moving(intensity: f32, colors: Vec<[u8; 3]>, mv: Movement, size: f32, rate: f32, tilt: f32) -> GroupLook {
    GroupLook { intensity, colors, movement: mv, move_size: size, move_rate: rate, tilt, ..GroupLook::default() }
}

/// How bright the lights that are on are in a section: full, except in the calm parts (a
/// quiet intro, a break, a soft verse), where they are softer. Never "a chorus at 70%".
pub fn section_level(kind: SectionKind, i: f32) -> f32 {
    let quiet_kind = matches!(kind, SectionKind::Intro | SectionKind::Outro | SectionKind::Break);
    if i < 0.2 {
        0.5
    } else if i < 0.35 || (quiet_kind && i < 0.6) {
        0.75
    } else {
        1.0
    }
}

/// The look of every group for a section kind / intensity. `var` gives variations.
pub fn section_looks(kind: SectionKind, i: f32, pals: &Pals, var: usize, dance: bool) -> Vec<GroupLook> {
    let pal = match kind {
        SectionKind::Intro | SectionKind::Outro => pals.cool,
        SectionKind::Verse => pals.verse,
        SectionKind::PreChorus => [pals.verse[0], pals.chorus[0], pals.verse[1]],
        SectionKind::Chorus => pals.chorus,
        SectionKind::Bridge | SectionKind::Solo | SectionKind::Other => pals.other,
        SectionKind::Break => [pals.verse[0], pals.verse[0], pals.verse[0]],
    };
    let rot = |k: usize| -> Vec<[u8; 3]> {
        let mut v = pal.to_vec();
        v.rotate_left((k + var) % 3);
        v
    };
    let mut looks = vec![GroupLook::default(); GroupKind::ALL.len()];
    let lv = section_level(kind, i);

    // front wash: lights the band, mostly warm white
    let front_col = if matches!(kind, SectionKind::Chorus | SectionKind::Solo) && i > 0.6 {
        vec![lighten(pal[0], 0.55)]
    } else {
        vec![WARM_WHITE]
    };
    // front wash lights the band: always steady
    let fw = look(lv, front_col, Effect::Static, 1.0);
    looks[GroupKind::FrontWash.idx()] = fw;

    // backlight PARs: the main color. Steady by default (a rock show must not
    // look like a disco); only dance songs follow the kick drum.
    let (eff, rate) = if kind == SectionKind::Break || i < 0.25 {
        (Effect::Breath, 8.0)
    } else if dance && i >= 0.65 {
        if var.is_multiple_of(2) {
            (Effect::Kick, 1.0)
        } else {
            (Effect::Chase, 0.5)
        }
    } else if dance && i >= 0.45 {
        (Effect::Pulse, 2.0)
    } else {
        (Effect::Static, 1.0)
    };
    let mut bw = look(lv, rot(0), eff, rate);
    bw.spread = 0.6;
    looks[GroupKind::BackWash.idx()] = bw;

    // moving heads
    let (mv, size, mrate, tilt) = if kind == SectionKind::Break {
        (Movement::Still, 0.0, 8.0, 8.0)
    } else if i < 0.25 {
        (Movement::Circle, 0.25, 16.0, 30.0)
    } else if i < 0.45 {
        (Movement::Figure8, 0.35, 8.0, 32.0)
    } else if i < 0.65 {
        (if var.is_multiple_of(2) { Movement::PanSweep } else { Movement::Fan }, 0.5, 4.0, 35.0)
    } else if i < 0.8 {
        (Movement::Circle, 0.7, 2.0, 38.0)
    } else if var.is_multiple_of(2) {
        (Movement::Ballyhoo, 0.8, 2.0, 40.0)
    } else {
        (Movement::Crowd, 0.6, 2.0, 70.0)
    };
    let head_int = lv;
    let mut hf = moving(head_int, rot(1), mv, size, mrate, tilt);
    hf.spread = 0.5;
    let mut hb = moving(head_int, rot(2), mv, size, mrate, tilt + 5.0);
    hb.spread = 0.25;
    // symmetric look (left side mirrors the right) on most moving looks
    let mirror = matches!(mv, Movement::Circle | Movement::Figure8 | Movement::PanSweep | Movement::Ballyhoo) && var % 3 != 2;
    for h in [&mut hf, &mut hb] {
        h.mirror = mirror;
        if mirror {
            h.spread = 0.0;
        }
    }
    if kind == SectionKind::Chorus && i > 0.7 {
        hb.colors = vec![[255, 255, 255], pal[0]];
    }
    looks[GroupKind::HeadsFront.idx()] = hf;
    looks[GroupKind::HeadsBack.idx()] = hb;

    // blinders & strobes are used through hits
    looks[GroupKind::Blinders.idx()] = look(0.0, vec![[255, 210, 140]], Effect::Static, 1.0);
    looks[GroupKind::Strobes.idx()] = look(0.0, vec![[255, 255, 255]], Effect::Static, 1.0);

    // LED bars
    let bars = if dance && i > 0.5 {
        look(lv, rot(1), Effect::Chase, 0.5)
    } else if i > 0.5 {
        look(lv, rot(1), Effect::Static, 1.0)
    } else {
        look(lv, rot(1), Effect::Breath, 8.0)
    };
    looks[GroupKind::Bars.idx()] = bars;
    looks[GroupKind::Extra.idx()] = look(lv, rot(0), Effect::Static, 1.0);

    // calm parts: a lighter picture. The front wash (the band must be seen) and the
    // backlight (the colour of the scene) stay; some of the other groups are off, which
    // ones changing from one variation to the next.
    if lv < 1.0 {
        let mut off = |g: GroupKind| looks[g.idx()].intensity = 0.0;
        if kind == SectionKind::Break || lv <= 0.5 {
            // almost still: at most one group of moving heads
            off(GroupKind::HeadsFront);
            if kind == SectionKind::Break || var.is_multiple_of(2) {
                off(GroupKind::HeadsBack);
            }
            off(GroupKind::Bars);
            off(GroupKind::Extra);
        } else {
            match var % 3 {
                0 => off(GroupKind::HeadsFront),
                1 => off(GroupKind::HeadsBack),
                _ => {}
            }
            if var.is_multiple_of(2) {
                off(GroupKind::Bars);
            }
        }
    }
    looks
}

/// Groups that a calm scene may leave dark (never the front wash or the backlight).
fn optional_in_calm(kind: GroupKind) -> bool {
    matches!(kind, GroupKind::HeadsFront | GroupKind::HeadsBack | GroupKind::Bars | GroupKind::Extra)
}

/// The groups of the rig as the generators see them: the kind of every group
/// id and a variation number for the 2nd, 3rd… used group of the same kind.
pub struct Layout {
    pub slots: usize,
    groups: Vec<(u32, GroupKind, usize)>,
    /// Colour wheel of the lights of a group whose colour comes from a wheel (spots): the
    /// only colours they can show.
    wheels: std::collections::HashMap<u32, Vec<ColorSlot>>,
}

impl Layout {
    pub fn of(p: &Project, catalog: &[FixtureDef]) -> Layout {
        let mut wheels = std::collections::HashMap::new();
        let mut seen: std::collections::HashMap<GroupKind, usize> = Default::default();
        let mut groups = vec![];
        for g in &p.groups {
            let var = if p.fixtures.iter().any(|f| f.group == g.id) {
                let n = seen.entry(g.kind).or_insert(0);
                *n += 1;
                *n - 1
            } else {
                0
            };
            groups.push((g.id, g.kind, var));
            let wheel = p.fixtures.iter().filter(|f| f.group == g.id).filter_map(|f| p.def(catalog, &f.def_id)).find(|d| !d.color_wheel.is_empty() && !d.has_rgb());
            if let Some(d) = wheel {
                wheels.insert(g.id, d.color_wheel.clone());
            }
        }
        Layout { slots: p.look_slots(), groups, wheels }
    }
    /// From one look per kind (`section_looks`) to one look per group. `salt` makes the
    /// random choices (gobos, how the colours go to the lights) differ from scene to scene.
    pub fn looks(&self, by_kind: &[GroupLook], salt: u64) -> Vec<GroupLook> {
        let mut out = vec![GroupLook::default(); self.slots];
        for (id, kind, var) in &self.groups {
            if let (Some(slot), Some(l)) = (out.get_mut(*id as usize), by_kind.get(kind.idx())) {
                *slot = vary(l, *var);
                // a calm scene with two groups of the same kind (e.g. wash and spot heads at
                // the back): sometimes only the first one is on
                let calm = l.intensity > 0.0 && l.intensity < 1.0;
                if calm && *var > 0 && optional_in_calm(*kind) && rnd(salt, *id as u64 + 1000) % 2 == 1 {
                    slot.intensity = 0.0;
                }
            }
        }
        self.finish(&mut out, salt, true);
        out
    }

    /// What every generated scene gets, by the rules or by Claude:
    /// - moving heads: all the lights of a group have the same colour (a gobo or a colour wheel
    ///   must not differ between two spots), and a random still gobo, or none (open beam);
    /// - with `spread` (rules): the colours of the other groups go to the lights all the same,
    ///   alternated or outer / inner, never one half of the stage against the other.
    pub fn finish(&self, looks: &mut [GroupLook], salt: u64, spread: bool) {
        for (id, kind, _) in &self.groups {
            let Some(l) = looks.get_mut(*id as usize) else { continue };
            let r = rnd(salt, *id as u64);
            // spots only have the colours of their wheel (a free colour would snap to the nearest anyway)
            if let Some(w) = self.wheels.get(id) {
                for c in l.colors.iter_mut() {
                    *c = crate::engine::snap_to_wheel(w, *c);
                }
                l.colors.dedup();
            }
            match kind {
                GroupKind::HeadsFront | GroupKind::HeadsBack => {
                    l.color_spread = ColorSpread::Same;
                    l.colors.truncate(1);
                    if l.gobo.is_none() {
                        l.gobo = Some((r >> 8) as u32);
                    }
                }
                GroupKind::Blinders | GroupKind::Strobes => {}
                _ if spread && l.colors.len() > 1 => {
                    // half of the scenes: all the same
                    (l.color_spread, l.colors) = match r % 4 {
                        0 | 1 => (ColorSpread::Same, l.colors[..1].to_vec()),
                        2 => (ColorSpread::Mirror, l.colors[..2].to_vec()),
                        _ => (ColorSpread::Alternate, l.colors[..2].to_vec()),
                    };
                }
                _ => {}
            }
        }
    }
    fn kind_of(&self, id: u32) -> Option<GroupKind> {
        self.groups.iter().find(|g| g.0 == id).map(|g| g.1)
    }
}

/// Another group of the same kind: the colours of the palette in another
/// order and, every other group, a matching but different movement.
fn vary(l: &GroupLook, var: usize) -> GroupLook {
    let mut l = l.clone();
    if var == 0 {
        return l;
    }
    if l.colors.len() > 1 {
        let n = l.colors.len();
        l.colors.rotate_left(var % n);
    }
    if var % 2 == 1 {
        l.movement = match l.movement {
            Movement::Circle => Movement::Figure8,
            Movement::Figure8 => Movement::Circle,
            Movement::PanSweep => Movement::Fan,
            Movement::Fan => Movement::PanSweep,
            Movement::Ballyhoo => Movement::Circle,
            m => m,
        };
        if l.movement != Movement::Crowd {
            l.tilt += 6.0;
        }
        l.spread = (l.spread + 0.25).min(1.0);
    }
    l
}

/// Build the whole show (cues + hits) from the analysis with built-in rules.
/// Saved positions are never used: recalling them is up to the user.
pub fn generate(song: &Song, layout: &Layout) -> (Vec<Cue>, Vec<Hit>) {
    let Some(a) = song.analysis.as_ref() else { return (vec![], vec![]) };
    let pals = palettes(song);
    // random choices (gobos, colour spread) differ at every generation and at every scene
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    let base = seed(&song.name) as u64 ^ nonce;
    let salt = |n: usize| rnd(base, n as u64 + 1);
    let dance = a.character.starts_with("Dance");
    let bar = a.bar_len();
    let mut cues = vec![];
    let mut hits = vec![];
    for (si, s) in song.sections.iter().enumerate() {
        let prev_i = if si > 0 { song.sections[si - 1].intensity } else { 0.0 };
        let calm = s.intensity < 0.35 || matches!(s.kind, SectionKind::Intro | SectionKind::Outro);
        let fade = if si == 0 {
            1.5
        } else if calm && s.intensity <= prev_i {
            1.2
        } else {
            0.05
        };
        let mut c = Cue { time: s.start, name: s.label.clone(), fade, looks: layout.looks(&section_looks(s.kind, s.intensity, &pals, 0, dance), salt(cues.len())), channels: vec![] };
        c.fix(layout.slots);
        cues.push(c);
        // variation every 8 bars inside long sections
        let bars = ((s.end - s.start) / bar).round() as usize;
        if bars >= 16 {
            let mut k = 8;
            let mut var = 1;
            while k + 4 <= bars {
                let t = s.start + k as f64 * bar;
                let mut c = Cue {
                    time: t,
                    name: format!("{} · var {}", s.label, var),
                    fade: 0.05,
                    looks: layout.looks(&section_looks(s.kind, s.intensity, &pals, var, dance), salt(cues.len())),
                    channels: vec![],
                };
                c.fix(layout.slots);
                cues.push(c);
                k += 8;
                var += 1;
            }
        }
        // passage into the next part: build-up before a strong chorus, or a
        // drum roll (dense snare hits in the last bar). Only here the PARs
        // follow the drums.
        let next = song.sections.get(si + 1);
        if let Some(n) = next {
            let bpb = a.beats_per_bar.max(1) as usize;
            let in_range = |t0: f64, t1: f64| a.snares.iter().filter(|&&x| x >= t0 && x < t1).count();
            let roll = s.kind != SectionKind::Break
                && (s.end - s.start) >= bar * 2.0
                && (in_range(s.end - bar, s.end) >= bpb + 3 || in_range(s.end - bar / 2.0, s.end) >= 4);
            let build = n.kind == SectionKind::Chorus && n.intensity > 0.6 && s.kind != SectionKind::Break && (s.end - s.start) >= bar * 2.0;
            if build || roll {
                let t = s.end - bar;
                let mut looks = section_looks(s.kind, (s.intensity + 0.2).min(1.0), &pals, 1, dance);
                if roll {
                    for g in [GroupKind::BackWash, GroupKind::Bars] {
                        let l = &mut looks[g.idx()];
                        l.effect = Effect::Snare;
                        l.colors = vec![[255, 255, 255], pals.chorus[0]];
                    }
                }
                if build {
                    looks[GroupKind::HeadsFront.idx()].movement = Movement::TiltSweep;
                    looks[GroupKind::HeadsFront.idx()].move_rate = 2.0;
                    looks[GroupKind::HeadsBack.idx()].movement = Movement::TiltSweep;
                    looks[GroupKind::HeadsBack.idx()].move_rate = 2.0;
                }
                let name = if roll { crate::i18n::t(&format!("Rullata verso {}", n.label)) } else { crate::i18n::t(&format!("Salita verso {}", n.label)) };
                let mut c = Cue { time: t, name, fade: 0.05, looks: layout.looks(&looks, salt(cues.len())), channels: vec![] };
                c.fix(layout.slots);
                cues.push(c);
                if build && n.intensity > 0.85 {
                    hits.push(Hit { time: n.start - a.spb() * 2.0, kind: HitKind::Strobe, duration: a.spb() * 2.0 - 0.02 });
                }
            }
            // blinder punch on strong section starts
            if n.intensity > 0.6 && n.intensity > s.intensity + 0.1 {
                hits.push(Hit { time: n.start, kind: HitKind::Blinder, duration: 0.15 });
            }
        }
    }
    // stops and accents
    for &(t, d) in &a.stops {
        hits.push(Hit { time: t, kind: HitKind::Blackout, duration: (d - 0.02).max(0.05) });
    }
    for &(t, strength) in &a.accents {
        if hits.iter().any(|h| h.kind == HitKind::Blinder && (h.time - t).abs() < 0.3) {
            continue;
        }
        let kind = if strength > 0.75 { HitKind::Blinder } else { HitKind::Flash };
        hits.push(Hit { time: t, kind, duration: if kind == HitKind::Blinder { 0.2 } else { 0.08 } });
    }
    // fade to black at the end
    let mut end = Cue::blank((a.duration - 0.2).max(0.0), crate::i18n::ts("Buio finale"));
    end.fix(layout.slots);
    end.fade = 2.5;
    if cues.last().map(|c| c.time < end.time - 1.0).unwrap_or(true) {
        cues.push(end);
    }
    cues.sort_by(|x, y| x.time.total_cmp(&y.time));
    hits.sort_by(|x, y| x.time.total_cmp(&y.time));
    (cues, hits)
}

// ---------------------------------------------------------------- Claude Code

fn effect_names() -> Vec<String> {
    Effect::ALL.iter().map(|e| format!("{e:?}")).collect()
}
fn movement_names() -> Vec<String> {
    Movement::ALL.iter().map(|e| format!("{e:?}")).collect()
}

pub fn claude_prompt(song: &Song, project: &Project, catalog: &[FixtureDef]) -> String {
    let a = song.analysis.clone().unwrap_or_default();
    let sections: Vec<Value> = song
        .sections
        .iter()
        .map(|s| {
            json!({
                "label": s.label, "kind": format!("{:?}", s.kind),
                "start_s": (s.start * 1000.0).round() / 1000.0, "end_s": (s.end * 1000.0).round() / 1000.0,
                "start_bar": a.bar_beat(s.start), "intensity_0_1": (s.intensity * 100.0).round() / 100.0
            })
        })
        .collect();
    let mut groups = vec![];
    for g in &project.groups {
        let members: Vec<&FixtureInstance> = project.fixtures.iter().filter(|f| f.group == g.id).collect();
        if members.is_empty() {
            continue;
        }
        let types: Vec<String> = members
            .iter()
            .filter_map(|f| project.def(catalog, &f.def_id))
            .map(|d| format!("{} ({})", d.kind.label(), d.capabilities()))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        groups.push(json!({"key": format!("g{}", g.id), "name": g.label(), "type": format!("{:?}", g.kind), "description": g.kind.label(), "count": members.len(), "fixture_types": types}));
    }
    let keys: Vec<String> = groups.iter().filter_map(|g| g.get("key").and_then(|k| k.as_str()).map(|k| k.to_string())).collect();
    let info = json!({
        "song": song.name, "bpm": a.bpm, "beats_per_bar": a.beats_per_bar, "first_downbeat_s": a.offset, "tempo_changes": a.free_time,
        "duration_s": a.duration, "character": a.character, "sections": sections,
        "accents_s": a.accents.iter().map(|(t, s)| json!([((t*1000.0).round()/1000.0), ((s*100.0).round()/100.0)])).collect::<Vec<_>>(),
        "stops_s": a.stops.iter().map(|(t, d)| json!({"start": (t*1000.0).round()/1000.0, "duration": (d*1000.0).round()/1000.0})).collect::<Vec<_>>(),
        "rig_groups": groups,
    });
    format!(
        r#"You are an expert concert lighting designer programming a live rock/pop band show.
Design the light show for this song, using the audio analysis and the lighting rig below.

ANALYSIS AND RIG (JSON):
{info}

Reply with ONLY one JSON object (no prose, no code fences) with this exact shape:
{{"cues":[{{"time":0.0,"name":"Intro","fade":1.0,"looks":{{"GROUP":LOOK}}}}],"hits":[{{"time":12.34,"kind":"Blinder","duration":0.2}}]}}

- "time" in seconds from the song start; place cues on beats (beat length = 60/bpm s, first downbeat at first_downbeat_s). If "tempo_changes" is true the tempo is not steady: bpm is only an average and there is no beat grid, so place cues at the section starts, accents and stops instead (and change looks inside long sections at musically sensible times).
- Use at least one cue per section and change looks every 8 bars inside long sections; between 10 and 60 cues.
- "name": short {lang} name (e.g. {ex}).
- "fade": seconds of crossfade into the cue (0.05 for punchy changes, 1-3 for calm ones).
- GROUP keys: only the "key" of the groups listed in rig_groups ({gk}). "type" tells what a group is for; when several groups have the same type (e.g. wash and spot moving heads both at the back), give them different but matching looks (other colours of the palette, complementary movements).
- LOOK = {{"intensity":0..1,"colors":[[r,g,b],...1-3 colors 0-255],"effect":E,"rate":beats per effect cycle (0.25-16),"movement":M,"move_size":0..1,"move_rate":beats per movement cycle (1-32),"tilt":degrees from vertical towards the audience (-30..80),"spread":0..1 phase spread between fixtures,"strobe":0..1 (0 = off),"mirror":true/false (moving heads on the left side do the movement mirrored, for symmetric looks),"color_spread":"Same"|"Alternate"|"Mirror" (how the colours go to the lights of the group from left to right: all the first colour; one after the other; symmetric with the first colour on the outer lights)}}
- E is one of {eff}; M is one of {mov} (movement only matters for moving heads).
- Blinders and Strobes should normally stay at intensity 0 in looks and fire through "hits".
- Colours must look intentional: never a different colour on the left and on the right half of a group. Use "Same" (all lights alike), or "Alternate" / "Mirror" with at most 2 colours. All the moving heads of a group must always have the same colour ("Same"). Gobos of the moving heads are chosen automatically: do not mention them.
- "hits" kinds: "Blinder" (audience blinders punch), "Strobe" (strobe burst for "duration" seconds), "Flash" (all fixtures white flash), "Blackout" (everything dark for "duration" — use for stops).
- Put a Blackout on every stop, a Blinder on the hit right after a stop and on the strongest accents and chorus downbeats. Do not overuse strobe.
- Intensity: lights that are on are at full intensity (1.0). Only calm parts (a quiet intro or outro, a break, a soft verse) may be softer (0.5-0.75); never a chorus or an energetic part below 1.0. Use round values (two decimals at most). Groups that should be dark get 0: in calm parts some non-essential groups (some moving heads, LED bars, extras) can be off for a lighter picture, but keep the front wash and the backlight on.
- Match energy: calm sections = slow breath/circles, saturated deep colors, softer intensity; big choruses = brighter colors, bigger and faster moving-head movements, white beams.
- IMPORTANT: PARs, front wash and LED bars must normally stay steady ("Static", or "Breath" in calm parts). Do NOT make them follow the kick/snare or pulse on the beat: for a rock/pop band that looks like a disco. Use "Snare", "Pulse" or "Chase" only rarely: on a real drum roll or a short transition (last bar before a new part), or for clearly dance/electronic songs.
- End with a cue that fades everything to black at the end of the song.
"#,
        info = serde_json::to_string_pretty(&info).unwrap_or_default(),
        gk = keys.join(", "),
        eff = effect_names().join(", "),
        mov = movement_names().join(", "),
        lang = if crate::i18n::is_english() { "English" } else { "Italian" },
        ex = if crate::i18n::is_english() { "\"Verse 1\", \"Chorus 2 - variation\"" } else { "\"Strofa 1\", \"Ritornello 2 - variazione\"" },
    )
}

/// Run `claude -p` with the prompt on stdin. Blocking: call from a thread.
pub fn run_claude(cmd: &str, prompt: &str) -> Result<String, String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let cmd = if cmd.trim().is_empty() { "claude" } else { cmd.trim() };
    let mut candidates = vec![cmd.to_string()];
    if cfg!(windows) && !cmd.contains('.') {
        candidates.push(format!("{cmd}.cmd"));
        candidates.push(format!("{cmd}.exe"));
    }
    let mut last_err = String::new();
    for c in candidates {
        let mut command = Command::new(&c);
        command
            .arg("-p")
            .arg("--output-format")
            .arg("text")
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        match command.spawn() {
            Ok(mut child) => {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(prompt.as_bytes());
                }
                let out = child.wait_with_output().map_err(|e| e.to_string())?;
                let text = String::from_utf8_lossy(&out.stdout).to_string();
                if !out.status.success() && text.trim().is_empty() {
                    return Err(format!("Claude Code ha restituito un errore: {}", String::from_utf8_lossy(&out.stderr)));
                }
                return Ok(text);
            }
            Err(e) => last_err = format!("{c}: {e}"),
        }
    }
    Err(format!("Non trovo Claude Code sul computer ({last_err}). Controlla il comando nelle Impostazioni."))
}

fn parse_effect(v: &Value) -> Option<Effect> {
    let s = v.as_str()?.to_lowercase();
    Effect::ALL.iter().copied().find(|e| format!("{e:?}").to_lowercase() == s)
}
fn parse_movement(v: &Value) -> Option<Movement> {
    let s = v.as_str()?.to_lowercase();
    Movement::ALL.iter().copied().find(|e| format!("{e:?}").to_lowercase() == s)
}

/// Two decimals: what a person would type (no 0.8944).
fn round2(x: f32) -> f32 {
    (x * 100.0).round() / 100.0
}

fn parse_look(v: &Value) -> GroupLook {
    let mut l = GroupLook::default();
    let f = |k: &str| v.get(k).and_then(|x| x.as_f64()).map(|x| x as f32);
    if let Some(x) = f("intensity") {
        l.intensity = round2(x.clamp(0.0, 1.0));
    }
    if let Some(arr) = v.get("colors").and_then(|c| c.as_array()) {
        let cols: Vec<[u8; 3]> = arr
            .iter()
            .filter_map(|c| {
                let a = c.as_array()?;
                let g = |i: usize| a.get(i).and_then(|x| x.as_f64()).unwrap_or(0.0).clamp(0.0, 255.0) as u8;
                Some([g(0), g(1), g(2)])
            })
            .collect();
        if !cols.is_empty() {
            l.colors = cols;
        }
    }
    if let Some(e) = v.get("effect").and_then(parse_effect) {
        l.effect = e;
    }
    if let Some(m) = v.get("movement").and_then(parse_movement) {
        l.movement = m;
    }
    if let Some(x) = f("rate") {
        l.rate = x.clamp(0.125, 32.0);
    }
    if let Some(x) = f("move_size") {
        l.move_size = x.clamp(0.0, 1.0);
    }
    if let Some(x) = f("move_rate") {
        l.move_rate = x.clamp(0.25, 64.0);
    }
    if let Some(x) = f("tilt") {
        l.tilt = x.clamp(-90.0, 90.0);
    }
    if let Some(x) = f("spread") {
        l.spread = x.clamp(0.0, 1.0);
    }
    if let Some(x) = f("strobe") {
        l.strobe = x.clamp(0.0, 1.0);
    }
    if let Some(s) = v.get("color_spread").and_then(|x| x.as_str()) {
        l.color_spread = match s.to_lowercase().as_str() {
            "same" => ColorSpread::Same,
            "mirror" => ColorSpread::Mirror,
            _ => ColorSpread::Alternate,
        };
    }
    if let Some(m) = v.get("mirror").and_then(|x| x.as_bool()) {
        l.mirror = m;
    }
    l
}

pub fn parse_claude(text: &str, song: &Song, layout: &Layout) -> Result<(Vec<Cue>, Vec<Hit>), String> {
    let a = text.find('{').ok_or("La risposta di Claude non contiene uno show")?;
    let z = text.rfind('}').ok_or("La risposta di Claude non contiene uno show")?;
    if z < a {
        return Err("La risposta di Claude non contiene uno show".into());
    }
    let v: Value = serde_json::from_str(&text[a..=z]).map_err(|e| format!("Risposta di Claude non valida: {e}"))?;
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
    let ana = song.analysis.as_ref();
    let dur = song.duration();
    let mut cues = vec![];
    for c in v.get("cues").and_then(|c| c.as_array()).cloned().unwrap_or_default() {
        let mut t = c.get("time").and_then(|x| x.as_f64()).unwrap_or(0.0).clamp(0.0, dur);
        if let Some(a) = ana {
            if t > 0.05 {
                t = a.snap(t, 1.0);
            }
        }
        let mut cue = Cue::blank(t, c.get("name").and_then(|x| x.as_str()).unwrap_or("Cue"));
        cue.fix(layout.slots);
        cue.fade = c.get("fade").and_then(|x| x.as_f64()).unwrap_or(0.3).clamp(0.0, 10.0);
        if let Some(obj) = c.get("looks").and_then(|l| l.as_object()) {
            for (k, lv) in obj {
                // "g4" = group 4; a kind name ("HeadsBack") = every group of that kind
                let id = k.strip_prefix(['g', 'G']).and_then(|n| n.parse::<u32>().ok()).filter(|id| layout.kind_of(*id).is_some());
                let kind = GroupKind::ALL.iter().copied().find(|g| format!("{g:?}").eq_ignore_ascii_case(k));
                for (gid, gk, _) in &layout.groups {
                    if Some(*gid) == id || (id.is_none() && Some(*gk) == kind) {
                        if let Some(slot) = cue.looks.get_mut(*gid as usize) {
                            *slot = parse_look(lv);
                        }
                    }
                }
            }
        }
        layout.finish(&mut cue.looks, rnd(nonce, cues.len() as u64 + 1), false);
        cues.push(cue);
    }
    if cues.is_empty() {
        return Err("Claude non ha prodotto nessuna scena".into());
    }
    let mut hits = vec![];
    for h in v.get("hits").and_then(|c| c.as_array()).cloned().unwrap_or_default() {
        let t = h.get("time").and_then(|x| x.as_f64()).unwrap_or(-1.0);
        if !(0.0..=dur).contains(&t) {
            continue;
        }
        let k = h.get("kind").and_then(|x| x.as_str()).unwrap_or("").to_lowercase();
        let kind = if k.contains("blind") {
            HitKind::Blinder
        } else if k.contains("strob") {
            HitKind::Strobe
        } else if k.contains("black") {
            HitKind::Blackout
        } else {
            HitKind::Flash
        };
        let d = h.get("duration").and_then(|x| x.as_f64()).unwrap_or(0.2).clamp(0.02, 8.0);
        hits.push(Hit { time: t, kind, duration: d });
    }
    cues.sort_by(|x, y| x.time.total_cmp(&y.time));
    hits.sort_by(|x, y| x.time.total_cmp(&y.time));
    Ok((cues, hits))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lights_are_full_except_in_calm_parts() {
        let pals = palettes(&Song::new("t", 0));
        for kind in [SectionKind::Chorus, SectionKind::Verse, SectionKind::Solo, SectionKind::PreChorus] {
            for i in [0.4f32, 0.55, 0.7, 0.8944, 1.0] {
                let looks = section_looks(kind, i, &pals, 0, false);
                for g in [GroupKind::FrontWash, GroupKind::BackWash, GroupKind::HeadsFront, GroupKind::HeadsBack, GroupKind::Bars] {
                    assert_eq!(looks[g.idx()].intensity, 1.0, "{kind:?} at {i}: {g:?}");
                }
            }
        }
        // a quiet intro and a break are softer, with round values
        assert_eq!(section_level(SectionKind::Intro, 0.3), 0.75);
        assert_eq!(section_level(SectionKind::Break, 0.15), 0.5);
        assert_eq!(section_level(SectionKind::Intro, 0.8), 1.0, "a loud intro is full");
        // calm parts leave some optional groups dark, never the front wash or the backlight,
        // and the picture changes between variations
        let mut dark = std::collections::HashSet::new();
        for (kind, i) in [(SectionKind::Intro, 0.3f32), (SectionKind::Verse, 0.25), (SectionKind::Break, 0.15), (SectionKind::Intro, 0.1)] {
            for var in 0..3 {
                let looks = section_looks(kind, i, &pals, var, false);
                assert!(looks[GroupKind::FrontWash.idx()].intensity > 0.0 && looks[GroupKind::BackWash.idx()].intensity > 0.0);
                let off: Vec<GroupKind> = GroupKind::ALL.iter().copied().filter(|g| optional_in_calm(*g) && looks[g.idx()].intensity == 0.0).collect();
                assert!(!off.is_empty(), "{kind:?} {i} var {var}: something is off");
                dark.insert(off);
            }
        }
        assert!(dark.len() > 2, "not always the same groups off: {dark:?}");
        // energetic parts: every group that has a light is on
        let looks = section_looks(SectionKind::Chorus, 0.9, &pals, 1, false);
        assert!(GroupKind::ALL.iter().filter(|g| optional_in_calm(**g)).all(|g| looks[g.idx()].intensity == 1.0));
        // what Claude sends is rounded to two decimals
        assert_eq!(parse_look(&serde_json::json!({"intensity": 0.8944})).intensity, 0.89);
    }

    #[test]
    fn groups_of_the_same_kind_get_different_looks() {
        let mut p = Project::default();
        crate::demo::demo_rig(&mut p);
        // the two back moving heads split into "wash" and "spot" groups of the same kind
        let back: Vec<u32> = p.fixtures.iter().filter(|f| f.group == GroupKind::HeadsBack.idx() as u32).map(|f| f.id).collect();
        let g = p.add_group("Spot dietro".into(), GroupKind::HeadsBack);
        p.fixtures.iter_mut().find(|f| f.id == back[1]).unwrap().group = g;
        let layout = Layout::of(&p, &crate::catalog::builtin());
        let pals = Pals { cool: PALETTES[0].1, verse: PALETTES[1].1, chorus: PALETTES[2].1, other: PALETTES[3].1 };
        let looks = layout.looks(&section_looks(SectionKind::Chorus, 0.7, &pals, 0, false), 1);
        assert_eq!(looks.len(), p.look_slots());
        let (a, b) = (&looks[GroupKind::HeadsBack.idx()], &looks[g as usize]);
        assert!(a.intensity > 0.0 && a.intensity == b.intensity);
        // (spots keep one colour of their wheel, so only the movement is sure to differ)
        assert_ne!(a.movement, b.movement);
        assert_eq!(b.position, None);
    }

    #[test]
    fn generated_scenes_have_coherent_colours_and_random_gobos() {
        let mut p = Project::default();
        crate::demo::demo_rig(&mut p);
        let layout = Layout::of(&p, &crate::catalog::builtin());
        let wheel = crate::catalog::builtin().into_iter().find(|d| d.id == "head-spot-11").unwrap().color_wheel;
        assert!(!wheel.is_empty());
        let pals = Pals { cool: PALETTES[0].1, verse: PALETTES[1].1, chorus: PALETTES[2].1, other: PALETTES[3].1 };
        let mut gobos = std::collections::BTreeSet::new();
        let mut spreads = std::collections::HashSet::new();
        for salt in 0..40u64 {
            for (kind, i, dance) in [(SectionKind::Chorus, 0.9, false), (SectionKind::Verse, 0.3, true), (SectionKind::Break, 0.2, false)] {
                let looks = layout.looks(&section_looks(kind, i, &pals, salt as usize, dance), rnd(1, salt));
                for g in &p.groups {
                    let l = &looks[g.id as usize];
                    match g.kind {
                        // moving heads: all alike, and a gobo is always chosen
                        GroupKind::HeadsFront | GroupKind::HeadsBack => {
                            assert_eq!((l.color_spread, l.colors.len()), (ColorSpread::Same, 1));
                            // the spots only have the colours of their wheel
                            assert!(wheel.iter().any(|s| s.color == l.colors[0]), "{:?} is not on the wheel", l.colors[0]);
                            gobos.insert(l.gobo.expect("a gobo for the scene") % 7);
                        }
                        GroupKind::Blinders | GroupKind::Strobes => {}
                        // the others: never more than 2 colours unless all the lights are alike
                        _ => {
                            assert!(l.color_spread == ColorSpread::Same || l.colors.len() <= 2, "{:?}", l.colors);
                            spreads.insert(l.color_spread);
                        }
                    }
                }
            }
        }
        assert!(gobos.len() >= 5, "the gobos vary: {gobos:?}");
        assert_eq!(spreads.len(), 3, "all the colour layouts are used: {spreads:?}");
    }
}
