//! Show rendering: (project, song, time) -> per-fixture state -> DMX universe.

use crate::model::*;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FxState {
    /// Color 0..1 (before dimmer).
    pub rgb: [f32; 3],
    /// Intensity 0..1.
    pub dim: f32,
    /// Degrees, 0 = home.
    pub pan: f32,
    /// Degrees from vertical, + = towards the audience.
    pub tilt: f32,
    /// 0 = no strobe, 1 = fastest.
    pub strobe: f32,
    /// Gobo shown by the beam: (wheel, slot) of the fixture model, zero-based.
    pub gobo: Option<(u8, u8)>,
    /// The gobo shakes (the "gobo bounce" ranges of the channel).
    pub gobo_shake: bool,
    /// DMX channel (index in the model) and value a scene gave to the gobo wheel.
    pub gobo_dmx: Option<(u16, u8)>,
    /// Prism in the beam, and how fast it turns (0 = still, 1 = fastest).
    pub prism: bool,
    pub prism_rot: f32,
}

impl FxState {
    fn lerp(a: &FxState, b: &FxState, k: f32) -> FxState {
        let l = |x: f32, y: f32| x + (y - x) * k;
        FxState {
            rgb: [l(a.rgb[0], b.rgb[0]), l(a.rgb[1], b.rgb[1]), l(a.rgb[2], b.rgb[2])],
            dim: l(a.dim, b.dim),
            pan: l(a.pan, b.pan),
            tilt: l(a.tilt, b.tilt),
            strobe: if k < 0.5 { a.strobe } else { b.strobe },
            gobo: if k < 0.5 { a.gobo } else { b.gobo },
            gobo_shake: if k < 0.5 { a.gobo_shake } else { b.gobo_shake },
            gobo_dmx: if k < 0.5 { a.gobo_dmx } else { b.gobo_dmx },
            prism: if k < 0.5 { a.prism } else { b.prism },
            prism_rot: if k < 0.5 { a.prism_rot } else { b.prism_rot },
        }
    }
}

pub fn c8(c: [u8; 3]) -> [f32; 3] {
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]
}

fn hash(a: u64) -> f32 {
    let mut x = a.wrapping_mul(0x9E3779B97F4A7C15);
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58476D1CE4E5B9);
    x ^= x >> 29;
    (x % 10000) as f32 / 10000.0
}

fn last_before(v: &[f64], t: f64) -> Option<f64> {
    let i = v.partition_point(|&x| x <= t);
    if i == 0 {
        None
    } else {
        Some(v[i - 1])
    }
}

/// Order of each fixture inside its group (left to right) and the group size.
pub fn group_positions(p: &Project) -> Vec<(usize, usize)> {
    let mut out = vec![(0usize, 1usize); p.fixtures.len()];
    for g in &p.groups {
        let mut idx: Vec<usize> = (0..p.fixtures.len()).filter(|&i| p.fixtures[i].group == g.id).collect();
        idx.sort_by(|a, b| p.fixtures[*a].x.total_cmp(&p.fixtures[*b].x));
        let n = idx.len();
        for (k, i) in idx.into_iter().enumerate() {
            out[i] = (k, n);
        }
    }
    out
}

fn nearest_wheel(def: &FixtureDef, rgb: [f32; 3]) -> Option<&ColorSlot> {
    nearest_slot(&def.color_wheel, rgb)
}

/// The slot of a colour wheel whose colour is nearest to `rgb` (hue first, not brightness).
fn nearest_slot(wheel: &[ColorSlot], rgb: [f32; 3]) -> Option<&ColorSlot> {
    let m = rgb[0].max(rgb[1]).max(rgb[2]).max(1e-3);
    let n = [rgb[0] / m, rgb[1] / m, rgb[2] / m];
    wheel.iter().min_by(|a, b| {
        let d = |s: &ColorSlot| {
            let c = c8(s.color);
            let cm = c[0].max(c[1]).max(c[2]).max(1e-3);
            (0..3).map(|i| (c[i] / cm - n[i]).powi(2)).sum::<f32>()
        };
        d(a).total_cmp(&d(b))
    })
}

/// The colour of the wheel nearest to `rgb`: the colours a spot can really show.
pub fn snap_to_wheel(wheel: &[ColorSlot], rgb: [u8; 3]) -> [u8; 3] {
    nearest_slot(wheel, c8(rgb)).map(|s| s.color).unwrap_or(rgb)
}

#[allow(clippy::too_many_arguments)]
fn look_state(
    look: &GroupLook,
    def: Option<&FixtureDef>,
    inst: &FixtureInstance,
    k: usize,
    n: usize,
    beat: f64,
    t: f64,
    ana: Option<&Analysis>,
    aim: Option<&Aim>,
) -> FxState {
    let nf = n.max(1) as f64;
    let rate = look.rate.max(0.125) as f64;
    let ncol = look.colors.len().max(1);
    // which colour of the look this light takes: spread over the group, plus the chase
    let chase = if look.effect == Effect::ColorChase { (beat / rate).floor().max(0.0) as usize } else { 0 };
    let col_idx = (look.color_spread.slot(k, n) + chase) % ncol;
    let rgb = look.colors.get(col_idx).map(|c| c8(*c)).unwrap_or([1.0, 1.0, 1.0]);
    let spb = ana.map(|a| a.spb()).unwrap_or(0.5);
    let pulse_env = |dt: f64| (0.2 + 0.8 * (-dt / (0.35 * spb).max(0.05)).exp()) as f32;
    let m: f32 = match look.effect {
        Effect::Static | Effect::ColorChase => 1.0,
        Effect::Off => 0.0,
        Effect::Pulse => {
            let ph = (beat / rate).rem_euclid(1.0);
            pulse_env(ph * rate * spb)
        }
        Effect::Kick | Effect::Snare => {
            let list = ana.map(|a| if look.effect == Effect::Kick { &a.kicks } else { &a.snares });
            match list.and_then(|l| last_before(l, t)) {
                Some(h) if !list.unwrap().is_empty() => pulse_env(t - h),
                _ => {
                    let ph = (beat / rate).rem_euclid(1.0);
                    pulse_env(ph * rate * spb)
                }
            }
        }
        Effect::Chase => {
            let pos = (beat / rate).rem_euclid(nf);
            let d = (k as f64 - pos).rem_euclid(nf);
            let d = d.min(nf - d);
            (1.0 - d / 1.2).clamp(0.08, 1.0) as f32
        }
        Effect::Alternate | Effect::OuterInner => {
            let c = (beat / rate).floor().rem_euclid(2.0) as usize;
            // outer / inner: the same pairs as the "outer / inner" colours (A B B A, A B A A B A…)
            let k = if look.effect == Effect::OuterInner && n >= 4 { ColorSpread::Mirror.slot(k, n) } else { k };
            if k % 2 == c {
                1.0
            } else {
                0.1
            }
        }
        Effect::Breath => {
            let ph = beat / rate + look.spread as f64 * k as f64 / nf;
            (0.3 + 0.7 * (0.5 - 0.5 * (ph * std::f64::consts::TAU).cos())) as f32
        }
        Effect::Sparkle => {
            let slot = (t * 10.0).floor() as u64;
            0.15 + 0.85 * hash(slot * 131 + k as u64 * 7 + inst.id as u64).powf(2.0)
        }
    };
    let mut st = FxState { rgb, dim: look.intensity * m, pan: inst.aim_pan, tilt: inst.aim_tilt, strobe: look.strobe, prism: look.prism, prism_rot: look.prism_rotate, ..Default::default() };
    // the gobo the scene asks for: a still one, or the open beam
    if let (Some(pick), Some(d)) = (look.gobo, def) {
        let choices = d.gobo_choices();
        if let Some(c) = choices.get(pick as usize % choices.len().max(1)) {
            st.gobo = c.slot;
            st.gobo_dmx = Some((c.channel as u16, c.value));
        }
    }
    let moving = def.map(|d| d.kind.is_moving()).unwrap_or(false);
    if moving {
        let s = look.move_size;
        // mirrored: left and right heads share the phase of their symmetric partner
        let kp = if look.mirror { k.min(n.saturating_sub(1).saturating_sub(k)) } else { k };
        let ph = beat / look.move_rate.max(0.25) as f64 + look.spread as f64 * kp as f64 / nf;
        let w = (ph * std::f64::consts::TAU) as f32;
        let side = if nf > 1.0 { k as f32 / (nf as f32 - 1.0) * 2.0 - 1.0 } else { 0.0 };
        let k = kp;
        let left = inst.x < -0.05;
        // the pan of the scene, mirrored on the left heads
        let pan = if look.mirror && left { -look.pan } else { look.pan };
        // a saved position replaces the pan and the tilt of the look
        let (bp, bt) = aim.map(|a| (a.pan, a.tilt)).unwrap_or((pan, look.tilt));
        let (p, tl) = match look.movement {
            Movement::Still => (bp, bt),
            Movement::Circle => (bp + 40.0 * s * w.sin(), bt + 22.0 * s * w.cos()),
            Movement::Figure8 => (bp + 45.0 * s * w.sin(), bt + 18.0 * s * (2.0 * w).sin()),
            Movement::PanSweep => (bp + 65.0 * s * w.sin(), bt),
            Movement::TiltSweep => (bp + side * 15.0, bt + 35.0 * s * w.sin()),
            Movement::Ballyhoo => (
                bp + 75.0 * s * (w + k as f32 * 1.3).sin(),
                bt + 35.0 * s * (1.7 * w + k as f32 * 2.1).sin(),
            ),
            // towards the audience, unless a saved position says where the heads point
            Movement::Crowd => (bp + side * 25.0 + 10.0 * s * w.sin(), if aim.is_some() { bt } else { 72.0 } + 8.0 * s * w.cos()),
            Movement::Fan => (bp + side * 50.0 * s.max(0.2), bt),
        };
        st.pan =if look.mirror && left && !matches!(look.movement, Movement::Fan | Movement::Crowd) { bp - (p - bp) } else { p };
        st.tilt = tl;
    }
    if let Some(d) = def {
        if d.has(ChannelKind::ColorWheel) && !d.has_rgb() {
            if let Some(slot) = nearest_wheel(d, st.rgb) {
                st.rgb = c8(slot.color);
            }
        } else if !d.has_rgb() && !d.has(ChannelKind::ColorWheel) {
            // white-only fixtures (blinders, strobes, dimmers)
            st.rgb = if d.kind == FixtureKind::Blinder { [1.0, 0.82, 0.55] } else { [1.0, 1.0, 1.0] };
        }
    }
    st
}

pub struct RenderInput<'a> {
    pub project: &'a Project,
    pub catalog: &'a [FixtureDef],
    pub song: Option<&'a Song>,
    pub t: f64,
    pub blackout: bool,
    pub identify: Option<Vec<u32>>,
    /// Master intensity 0..1.
    pub master: f32,
}

/// Mix a flash colour over the current light output (additive look, no colour "sticking").
fn overlay(s: &mut FxState, col: [f32; 3], env: f32) {
    let env = env.clamp(0.0, 1.0);
    let mut l = [0f32; 3];
    for i in 0..3 {
        l[i] = s.rgb[i] * s.dim * (1.0 - env) + col[i] * env;
    }
    let m = l[0].max(l[1]).max(l[2]);
    if m > 1e-4 {
        s.dim = m.min(1.0);
        s.rgb = [l[0] / m, l[1] / m, l[2] / m];
    }
}

/// What the show gives at one instant.
pub struct Frame {
    pub states: Vec<FxState>,
    /// Channels set by hand in the current scene, written as they are over the
    /// states (the states already show them, as well as they can).
    pub exact: Manual,
}

#[cfg(test)]
pub fn render(inp: &RenderInput) -> Vec<FxState> {
    render_frame(inp).states
}

/// The scenes around time t (the scene `cur` is the last one started): (from, to, how far).
/// None = dark. The crossfade from a scene A to the next B goes from `fade_out` of A before B
/// starts to `fade` (fade in) of B after it; it never starts before A has finished fading in.
pub fn crossfade(song: &Song, cur: usize, t: f64) -> (Option<&Cue>, Option<&Cue>, f32) {
    let c = &song.cues[cur];
    let window = |a: &Cue, b_time: f64, b_fade: f64| {
        let s = (b_time - a.fade_out).max((a.time + a.fade).min(b_time)).max(a.time);
        (s, b_time + b_fade.max(0.0))
    };
    let k = |(s, e): (f64, f64)| if e > s { ((t - s) / (e - s)).clamp(0.0, 1.0) as f32 } else { 1.0 };
    match song.cues.get(cur + 1) {
        // already fading into the next scene
        Some(n) if c.fade_out > 0.0 => {
            let w = window(c, n.time, n.fade);
            if t >= w.0 {
                return (Some(c), Some(n), k(w));
            }
        }
        // the last scene fades out to dark, ending with the audio (or after its fade in)
        None if c.fade_out > 0.0 => {
            let end = song.duration().max(c.time + c.fade + c.fade_out);
            let w = ((end - c.fade_out).max(c.time + c.fade), end);
            if t >= w.0 {
                return (Some(c), None, k(w));
            }
        }
        _ => {}
    }
    // still fading in from the scene before (or from dark)
    let prev = cur.checked_sub(1).map(|i| &song.cues[i]);
    let w = match prev {
        Some(p) => window(p, c.time, c.fade),
        None => (c.time, c.time + c.fade.max(0.0)),
    };
    let kk = k(w);
    if kk < 1.0 && t >= w.0 {
        return (prev, Some(c), kk);
    }
    (None, Some(c), 1.0)
}

/// Dark until `next` (the next scene with light, if any): every light off, the moving heads
/// already aimed (and with gobo, colour wheel and prism set) as `next` wants them at its start.
fn dark_before(next: Option<&Cue>, lit: &dyn Fn(&Cue, f64) -> Vec<FxState>, rest: &[FxState]) -> Vec<FxState> {
    match next {
        Some(n) => lit(n, n.time).into_iter().map(|s| FxState { dim: 0.0, strobe: 0.0, ..s }).collect(),
        None => rest.iter().map(|s| FxState { dim: 0.0, strobe: 0.0, ..*s }).collect(),
    }
}

/// Kinds of channel `read_dmx` turns into the fixture state, so they fade
/// and mix with the hits; the others exist only as DMX values.
fn in_state(k: ChannelKind) -> bool {
    use ChannelKind as K;
    matches!(k, K::Dimmer | K::Red | K::Green | K::Blue | K::White | K::Amber | K::Pan | K::PanFine | K::Tilt | K::TiltFine | K::Shutter | K::Strobe | K::ColorWheel)
}

/// Kinds that give light or colour: during a hit they follow the hit.
fn is_light(k: ChannelKind) -> bool {
    use ChannelKind as K;
    matches!(k, K::Dimmer | K::Red | K::Green | K::Blue | K::White | K::Amber | K::Uv | K::Shutter | K::Strobe | K::ColorWheel)
}

pub fn cue_manual(cue: &Cue) -> Manual {
    Manual { values: cue.channels.iter().map(|c| ((c.fixture, c.ch as usize), c.value)).collect(), flash: Default::default() }
}

pub fn render_frame(inp: &RenderInput) -> Frame {
    let p = inp.project;
    let pos = group_positions(p);
    let mut out = vec![FxState::default(); p.fixtures.len()];
    let mut exact = Manual::default();
    for (i, f) in p.fixtures.iter().enumerate() {
        out[i].pan = f.aim_pan;
        out[i].tilt = f.aim_tilt;
        out[i].rgb = [1.0, 1.0, 1.0];
    }
    if let Some(ids) = &inp.identify {
        for (i, f) in p.fixtures.iter().enumerate() {
            if ids.contains(&f.id) {
                out[i].dim = 1.0;
                out[i].rgb = [1.0, 1.0, 1.0];
            }
        }
        return Frame { states: out, exact };
    }
    let Some(song) = inp.song else { return Frame { states: out, exact } };
    if inp.blackout {
        return Frame { states: out, exact };
    }
    let t = inp.t;
    let ana = song.analysis.as_ref();
    // (kind of channel, the fixture has a dimmer) of a hand-set channel
    let chan_info = |id: u32, ch: usize| -> Option<(ChannelKind, bool)> {
        let f = p.fixtures.iter().find(|f| f.id == id)?;
        let d = p.def(inp.catalog, &f.def_id)?;
        Some((d.channels.get(ch)?.kind, d.has(ChannelKind::Dimmer)))
    };
    // the states a scene gives at time t
    let off = GroupLook::default();
    let lit = |cue: &Cue, t: f64| -> Vec<FxState> {
        let beat = ana.map(|a| a.beat_at(t)).unwrap_or(t * 2.0);
        // the automatic groups take their look from the programmed ones
        let looks = crate::follow::scene_looks(p, inp.catalog, cue);
        let mut v: Vec<FxState> = p
            .fixtures
            .iter()
            .enumerate()
            .map(|(i, f)| {
                let look = looks.get(f.group as usize).unwrap_or(&off);
                let def = p.def(inp.catalog, &f.def_id);
                let aim = look.position.and_then(|id| p.position(id)).and_then(|x| x.aim(f.id));
                look_state(look, def, f, pos[i].0, pos[i].1, beat, t, ana, aim)
            })
            .collect();
        // the hand-set channels of the scene, as far as the state can show them
        if !cue.channels.is_empty() {
            apply_manual_states(p, inp.catalog, &cue_manual(cue), &mut v);
        }
        v
    };
    let ci = song.cues.partition_point(|c| c.time <= t);
    if ci == 0 {
        // before the first scene: dark, the heads ready for it
        out = dark_before(song.cues.iter().find(|c| !c.dark), &lit, &out);
    }
    if ci > 0 {
        // a scene, or the dark of "no scene": everything off, and the moving heads already where
        // the next scene wants them, with its gobo, colour and prism ready
        let compute = |idx: usize| -> Vec<FxState> {
            let cue = &song.cues[idx];
            if !cue.dark {
                return lit(cue, t);
            }
            dark_before(song.cues[idx + 1..].iter().find(|c| !c.dark), &lit, &out)
        };
        // which two scenes are crossfading, and how far: the fade out of a scene starts before
        // the next one, its fade in goes on after it; the last scene fades out to dark
        let (from, to, k) = crossfade(song, ci - 1, t);
        let index = |c: &Cue| song.cues.iter().position(|x| std::ptr::eq(x, c)).unwrap_or(0);
        let to_states = to.map(|c| compute(index(c))).unwrap_or_else(|| out.clone());
        out = if k < 1.0 {
            // from dark (the start of the song): the heads already ready for the scene
            let from_states = match from {
                Some(c) => compute(index(c)),
                None => dark_before(to.filter(|c| !c.dark), &lit, &out),
            };
            let mut v: Vec<FxState> = from_states.iter().zip(&to_states).map(|(a, b)| FxState::lerp(a, b, k)).collect();
            // fading out into the dark: the heads stay where they are until the light is gone
            if to.map(|c| c.dark).unwrap_or(true) {
                for (s, a) in v.iter_mut().zip(&from_states) {
                    *s = FxState { dim: s.dim, strobe: s.strobe, ..*a };
                }
            }
            v
        } else {
            to_states
        };
        // exact values: once the fade is over (gobos, prisms… switch half way)
        for c in to.map(|c| c.channels.as_slice()).unwrap_or(&[]) {
            if let Some((kind, _)) = chan_info(c.fixture, c.ch as usize) {
                if k >= 1.0 || (!in_state(kind) && k >= 0.5) {
                    exact.values.insert((c.fixture, c.ch as usize), c.value);
                }
            }
        }
        if k < 0.5 {
            for c in from.map(|c| c.channels.as_slice()).unwrap_or(&[]) {
                if chan_info(c.fixture, c.ch as usize).map(|x| !in_state(x.0)).unwrap_or(false) {
                    exact.values.insert((c.fixture, c.ch as usize), c.value);
                }
            }
        }
    }
    // hits: blackouts first, then flashes. `hit` marks the lights a hit is changing.
    let kinds: Vec<GroupKind> = p.fixtures.iter().map(|f| p.group_kind(f.group)).collect();
    // lights whose colour comes from a colour wheel (spots): a flash would run the wheel through
    // its colours, so flashes, blinders and strobe bursts leave them alone (a blackout still dims them)
    let wheel: Vec<bool> = p.fixtures.iter().map(|f| p.def(inp.catalog, &f.def_id).map(|d| d.has(ChannelKind::ColorWheel) && !d.has_rgb()).unwrap_or(false)).collect();
    let mut hit = vec![false; out.len()];
    // hits that may still be on: as far back as the longest one lasts (plus its short tail)
    let span = song.hits.iter().map(|h| h.duration).fold(0.0, f64::max) + 1.0;
    let start = song.hits.partition_point(|h| h.time < t - span);
    for h in &song.hits[start..] {
        if h.time > t {
            break;
        }
        if h.kind == HitKind::Blackout && t < h.time + h.duration {
            // with fades the light goes down and comes back smoothly
            let k = h.envelope(t - h.time);
            for s in &mut out {
                s.dim *= 1.0 - k;
                if k > 0.5 {
                    s.strobe = 0.0;
                }
            }
            hit.iter_mut().for_each(|x| *x = true);
        }
    }
    for h in &song.hits[start..] {
        if h.time > t {
            break;
        }
        let dt = t - h.time;
        let env = h.envelope(dt);
        if env < 0.02 {
            continue;
        }
        match h.kind {
            HitKind::Blinder => {
                let has_blinders = kinds.contains(&GroupKind::Blinders);
                for (i, k) in kinds.iter().enumerate() {
                    if !wheel[i] && (*k == GroupKind::Blinders || (!has_blinders && *k == GroupKind::BackWash)) {
                        overlay(&mut out[i], [1.0, 0.82, 0.55], env);
                        hit[i] = true;
                    }
                }
            }
            HitKind::Flash => {
                for (i, s) in out.iter_mut().enumerate() {
                    if !wheel[i] {
                        overlay(s, [1.0, 1.0, 1.0], env);
                        hit[i] = true;
                    }
                }
            }
            HitKind::Strobe => {
                if dt < h.duration {
                    let has = kinds.contains(&GroupKind::Strobes);
                    for (i, k) in kinds.iter().enumerate() {
                        if !wheel[i] && (*k == GroupKind::Strobes || (!has && matches!(k, GroupKind::BackWash | GroupKind::FrontWash))) {
                            out[i].dim = if h.fade_in > 0.0 || h.fade_out > 0.0 { env.min(1.0) } else { 1.0 };
                            out[i].strobe = 1.0;
                            out[i].rgb = [1.0, 1.0, 1.0];
                            hit[i] = true;
                        }
                    }
                }
            }
            HitKind::Blackout => {}
        }
    }
    // the hits win over the light and colour channels set by hand
    if hit.iter().any(|x| *x) {
        exact.values.retain(|(id, ch), _| {
            let i = p.fixtures.iter().position(|f| f.id == *id);
            let light = chan_info(*id, *ch).map(|x| is_light(x.0)).unwrap_or(false);
            !(light && i.map(|i| hit[i]).unwrap_or(false))
        });
    }
    let master = inp.master.clamp(0.0, 1.0);
    for s in &mut out {
        s.dim = (s.dim * master).clamp(0.0, 1.0);
    }
    if master < 1.0 {
        use ChannelKind as K;
        for ((id, ch), v) in exact.values.iter_mut() {
            if let Some((k, has_dimmer)) = chan_info(*id, *ch) {
                if k == K::Dimmer || (!has_dimmer && matches!(k, K::Red | K::Green | K::Blue | K::White | K::Amber | K::Uv)) {
                    *v = (*v as f32 * master).round() as u8;
                }
            }
        }
    }
    Frame { states: out, exact }
}

/// A standard scene (`autoshow::standard_song`) over the show, `level` 0..1 (while it fades),
/// `t` seconds since it started. Once it is mostly there the channels the show sets by hand
/// give way to it.
pub fn apply_standard(p: &Project, catalog: &[FixtureDef], frame: &mut Frame, standard: &Song, t: f64, level: f32, master: f32) {
    if level <= 0.0 {
        return;
    }
    let st = render_frame(&RenderInput { project: p, catalog, song: Some(standard), t, blackout: false, identify: None, master });
    let k = level.clamp(0.0, 1.0);
    for (a, b) in frame.states.iter_mut().zip(&st.states) {
        *a = FxState::lerp(a, b, k);
    }
    if k >= 0.5 {
        frame.exact = st.exact;
    }
}

/// What the output does with the blackout and the front lights at their levels (0..1, while
/// they fade): (full blackout, master intensity, white of the front lights).
pub fn out_mix(master: f32, blackout: f32, front: f32) -> (bool, f32, f32) {
    let open = (1.0 - blackout).clamp(0.0, 1.0);
    (blackout >= 1.0, master * open, front.clamp(0.0, 1.0) * master.clamp(0.0, 1.0) * open)
}

/// The front lights (group "Wash frontale") in white over the show, `level` 0..1.
pub fn apply_front_states(p: &Project, states: &mut [FxState], level: f32) {
    if level <= 0.0 {
        return;
    }
    for (s, f) in states.iter_mut().zip(&p.fixtures) {
        if p.group_kind(f.group) == GroupKind::FrontWash {
            overlay(s, [1.0, 1.0, 1.0], level);
        }
    }
}

/// `apply_front_states` on the output: the light channels the scene sets by hand on the
/// front lights give way to the white.
pub fn apply_front(p: &Project, catalog: &[FixtureDef], frame: &mut Frame, level: f32) {
    if level <= 0.0 {
        return;
    }
    apply_front_states(p, &mut frame.states, level);
    frame.exact.values.retain(|(id, ch), _| {
        let Some(f) = p.fixtures.iter().find(|f| f.id == *id) else { return true };
        let light = p.def(catalog, &f.def_id).and_then(|d| d.channels.get(*ch)).is_some_and(|c| is_light(c.kind));
        !(light && p.group_kind(f.group) == GroupKind::FrontWash)
    });
}

/// DMX universe of a frame: the states, then the scene's hand-set channels.
pub fn frame_universe(p: &Project, catalog: &[FixtureDef], frame: &Frame) -> [u8; 512] {
    let mut u = universe(p, catalog, &frame.states);
    apply_manual(p, catalog, &frame.exact, &mut u);
    u
}

/// The position being edited wins over the show on the DMX output: the heads
/// point there (and are lit, if asked), the scene's hand-set pan / tilt of
/// those heads is dropped; their other hand-set channels stay.
pub fn apply_aims_frame(p: &Project, catalog: &[FixtureDef], frame: &mut Frame, aims: &[(u32, f32, f32)], light: bool) {
    apply_aims(p, &mut frame.states, aims, light);
    frame.exact.values.retain(|(id, ch), _| {
        if !aims.iter().any(|a| a.0 == *id) {
            return true;
        }
        let kind = p.fixtures.iter().find(|f| f.id == *id).and_then(|f| p.def(catalog, &f.def_id)).and_then(|d| d.channels.get(*ch)).map(|c| c.kind);
        !matches!(kind, Some(ChannelKind::Pan | ChannelKind::PanFine | ChannelKind::Tilt | ChannelKind::TiltFine))
    });
}

/// Moving heads shown at a saved position while it is being edited:
/// (fixture id, pan, tilt). With `light` they are also lit in white.
pub fn apply_aims(p: &Project, states: &mut [FxState], aims: &[(u32, f32, f32)], light: bool) {
    for (f, st) in p.fixtures.iter().zip(states.iter_mut()) {
        if let Some(a) = aims.iter().find(|a| a.0 == f.id) {
            st.pan = a.1;
            st.tilt = a.2;
            if light {
                st.dim = 1.0;
                st.rgb = [1.0, 1.0, 1.0];
                st.strobe = 0.0;
            }
        }
    }
}

/// From a direction on stage (the pan and tilt of the show: pan 0 = towards the audience,
/// tilt + = away from the vertical towards where the pan points) to the pan and tilt of the
/// head itself, 0 = the centre of its channels. Only here (and in `from_head`) the mounting
/// of the head counts: where the centre of its pan points, and inverted pan / tilt.
pub fn to_head(inst: &FixtureInstance, pan_range: f32, pan: f32, tilt: f32) -> (f32, f32) {
    let home = inst.pan_home.degrees();
    // of the equivalent angles (±360°) take the one that keeps the rest pan of the head
    // nearest to the centre, so that its movements stay away from the end stops
    let shift = -360.0 * ((inst.aim_pan - home) / 360.0).round();
    let mut p = pan - home + shift;
    let half = pan_range.max(1.0) * 0.5;
    if p.abs() > half {
        if let Some(q) = [p - 360.0, p + 360.0].into_iter().filter(|q| q.abs() <= half).min_by(|a, b| a.abs().total_cmp(&b.abs())) {
            p = q;
        }
    }
    let p = if inst.pan_invert { -p } else { p };
    let t = if inst.tilt_invert { -tilt } else { tilt };
    (p, t)
}

/// Inverse of `to_head`: the direction on stage of a head at pan / tilt `pan`, `tilt` of its own.
pub fn from_head(inst: &FixtureInstance, pan: f32, tilt: f32) -> (f32, f32) {
    let p = if inst.pan_invert { -pan } else { pan } + inst.pan_home.degrees();
    let t = if inst.tilt_invert { -tilt } else { tilt };
    ((p + 180.0).rem_euclid(360.0) - 180.0, t)
}

/// Write a fixture's state into the DMX universe.
pub fn write_dmx(def: &FixtureDef, inst: &FixtureInstance, st: &FxState, uni: &mut [u8; 512]) {
    let has_dimmer = def.has(ChannelKind::Dimmer);
    let mut rgb = st.rgb;
    let mut white = 0f32;
    if def.has(ChannelKind::White) && def.has_rgb() {
        let w = rgb[0].min(rgb[1]).min(rgb[2]);
        white = w;
        for c in &mut rgb {
            *c -= w;
        }
    }
    let scale = if has_dimmer { 1.0 } else { st.dim };
    let to8 = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    let (pan, tilt) = to_head(inst, def.pan_range, st.pan, st.tilt);
    let pan16 = (((pan + def.pan_range * 0.5) / def.pan_range.max(1.0)).clamp(0.0, 1.0) * 65535.0) as u16;
    let tilt16 = (((tilt + def.tilt_range * 0.5) / def.tilt_range.max(1.0)).clamp(0.0, 1.0) * 65535.0) as u16;
    let prism = def.prism_dmx(st.prism, st.prism_rot);
    // without the fine channel: the nearest step of the coarse one, the fine one at 0
    let coarse = |v: u16, alone: bool| if alone { ((v as u32 + 128) >> 8).min(255) as u8 } else { (v >> 8) as u8 };
    let fine = |v: u16, alone: bool| if alone { 0 } else { (v & 0xff) as u8 };
    for (i, c) in def.channels.iter().enumerate() {
        let a = inst.address as usize + i;
        if a == 0 || a > 512 {
            continue;
        }
        if let Some(&(_, v)) = prism.iter().find(|x| x.0 == i) {
            uni[a - 1] = v;
            continue;
        }
        let v = match c.kind {
            ChannelKind::Dimmer => to8(st.dim),
            ChannelKind::Red => to8(rgb[0] * scale),
            ChannelKind::Green => to8(rgb[1] * scale),
            ChannelKind::Blue => to8(rgb[2] * scale),
            ChannelKind::White => {
                if def.has_rgb() {
                    to8(white * scale)
                } else {
                    to8(st.dim)
                }
            }
            ChannelKind::Amber => {
                let a = (st.rgb[0].min(st.rgb[1] * 1.6) - st.rgb[2]).max(0.0);
                to8(a * scale * 0.8)
            }
            ChannelKind::Uv => 0,
            ChannelKind::Pan => coarse(pan16, def.no_pan_fine),
            ChannelKind::PanFine => fine(pan16, def.no_pan_fine),
            ChannelKind::Tilt => coarse(tilt16, def.no_tilt_fine),
            ChannelKind::TiltFine => fine(tilt16, def.no_tilt_fine),
            ChannelKind::Shutter => {
                if st.strobe > 0.0 {
                    let lo = def.strobe_min as f32;
                    let hi = def.strobe_max as f32;
                    (lo + (hi - lo) * st.strobe.clamp(0.0, 1.0)) as u8
                } else if st.dim <= 0.001 && !has_dimmer {
                    def.shutter_closed
                } else {
                    def.shutter_open
                }
            }
            ChannelKind::Strobe => {
                if st.strobe > 0.0 {
                    (10.0 + 245.0 * st.strobe.clamp(0.0, 1.0)) as u8
                } else {
                    0
                }
            }
            ChannelKind::ColorWheel => nearest_wheel(def, st.rgb).map(|s| s.value).unwrap_or(c.default),
            ChannelKind::Gobo => match st.gobo_dmx {
                Some((ch, v)) if ch as usize == i => v,
                _ => c.default,
            },
            _ => c.default,
        };
        uni[a - 1] = v;
    }
}

pub fn universe(p: &Project, catalog: &[FixtureDef], states: &[FxState]) -> [u8; 512] {
    let mut u = [0u8; 512];
    for (f, s) in p.fixtures.iter().zip(states) {
        if let Some(d) = p.def(catalog, &f.def_id) {
            write_dmx(d, f, s, &mut u);
        }
    }
    u
}

/// Channels set by hand from the "Canali" panel: only touched channels are listed
/// and they override the show (like the programmer of a lighting desk).
#[derive(Clone, Default, PartialEq)]
pub struct Manual {
    /// (fixture id, channel index) -> value.
    pub values: std::collections::BTreeMap<(u32, usize), u8>,
    /// Channels held at full by a flash button.
    pub flash: std::collections::BTreeSet<(u32, usize)>,
}

impl Manual {
    pub fn get(&self, id: u32, ch: usize) -> Option<u8> {
        if self.flash.contains(&(id, ch)) {
            Some(255)
        } else {
            self.values.get(&(id, ch)).copied()
        }
    }
    pub fn is_empty(&self) -> bool {
        self.values.is_empty() && self.flash.is_empty()
    }
    pub fn touches(&self, id: u32) -> bool {
        self.values.range((id, 0)..=(id, usize::MAX)).next().is_some() || self.flash.iter().any(|k| k.0 == id)
    }
    /// Number of channels currently overriding the show.
    pub fn count(&self) -> usize {
        self.values.len() + self.flash.iter().filter(|k| !self.values.contains_key(k)).count()
    }
    pub fn release(&mut self, id: u32) {
        self.values.retain(|k, _| k.0 != id);
    }
}

/// Write the manual channels over the show output.
pub fn apply_manual(p: &Project, catalog: &[FixtureDef], m: &Manual, uni: &mut [u8; 512]) {
    if m.is_empty() {
        return;
    }
    for f in p.fixtures.iter().filter(|f| m.touches(f.id)) {
        // channels beyond the model's footprint (model changed meanwhile) belong to other lights
        let n = p.def(catalog, &f.def_id).map(|d| d.channels.len()).unwrap_or(0);
        for i in 0..n {
            put(uni, f, i, m.get(f.id, i));
        }
    }
}

fn put(uni: &mut [u8; 512], f: &FixtureInstance, i: usize, v: Option<u8>) {
    let a = f.address as usize + i;
    if let (Some(v), true) = (v, (1..=512).contains(&a)) {
        uni[a - 1] = v;
    }
}

/// Show the manual channels in the stage preview: the fixture's DMX values are
/// read back into its state (only for the kinds of channel that were touched).
pub fn apply_manual_states(p: &Project, catalog: &[FixtureDef], m: &Manual, states: &mut [FxState]) {
    if m.is_empty() {
        return;
    }
    for (f, st) in p.fixtures.iter().zip(states.iter_mut()) {
        if !m.touches(f.id) {
            continue;
        }
        let Some(def) = p.def(catalog, &f.def_id) else { continue };
        let mut uni = [0u8; 512];
        write_dmx(def, f, st, &mut uni);
        let mut touched = vec![];
        for i in 0..def.channels.len() {
            if let Some(v) = m.get(f.id, i) {
                put(&mut uni, f, i, Some(v));
                touched.push(def.channels[i].kind);
            }
        }
        read_dmx(def, f, &uni, &touched, st);
    }
}

/// The gobo a channel of the model selects at DMX value `v`: ((wheel, slot), shaking).
/// Only gobo slots count (with or without an image in the library); "Open" and the rest give None.
pub fn gobo_at(def: &FixtureDef, channel: usize, v: u8) -> Option<((u8, u8), bool)> {
    let cap = def.channels.get(channel)?.caps.iter().find(|c| c.start <= v && v <= c.end)?;
    if cap.slot <= 0.0 || !matches!(cap.typ.as_str(), "WheelSlot" | "WheelShake") {
        return None;
    }
    let w = def.wheels.iter().position(|w| w.name == cap.wheel)?;
    let slots = &def.wheels[w].slots;
    // a range that scrolls through the slots selects one by the position of the value in it
    let frac = if cap.end > cap.start { (v - cap.start) as f32 / (cap.end - cap.start) as f32 } else { 0.0 };
    let n = cap.slot + (cap.slot_end - cap.slot) * frac;
    let idx = (n.round() as i64 - 1).rem_euclid(slots.len().max(1) as i64) as usize;
    let slot = slots.get(idx)?;
    (slot.typ == "Gobo").then_some(((w as u8, idx as u8), cap.typ == "WheelShake"))
}

/// Inverse of `write_dmx` for the given kinds of channel.
fn read_dmx(def: &FixtureDef, inst: &FixtureInstance, uni: &[u8; 512], touched: &[ChannelKind], st: &mut FxState) {
    use ChannelKind as K;
    let raw = |k: K| -> Option<u8> {
        let i = def.channels.iter().position(|c| c.kind == k)?;
        let a = inst.address as usize + i;
        (1..=512).contains(&a).then(|| uni[a - 1])
    };
    let val = |k: K| raw(k).map(|v| v as f32 / 255.0).unwrap_or(0.0);
    let has = |k: K| touched.contains(&k);
    let has_dimmer = def.has(K::Dimmer);
    if [K::Red, K::Green, K::Blue, K::White, K::Amber].iter().any(|k| has(*k)) {
        if def.has_rgb() {
            let (w, a) = (val(K::White), val(K::Amber));
            let l = [val(K::Red) + w + a, val(K::Green) + w + a * 0.6, val(K::Blue) + w];
            let mx = l[0].max(l[1]).max(l[2]);
            if mx > 1e-4 {
                st.rgb = [l[0] / mx, l[1] / mx, l[2] / mx];
            }
            if !has_dimmer {
                st.dim = mx.min(1.0);
            }
        } else if def.has(K::White) && !has_dimmer {
            st.dim = val(K::White);
        }
    }
    if has(K::ColorWheel) {
        if let Some(v) = raw(K::ColorWheel) {
            if let Some(s) = def.color_wheel.iter().min_by_key(|s| (s.value as i32 - v as i32).abs()) {
                st.rgb = c8(s.color);
            }
        }
    }
    if has(K::Dimmer) {
        st.dim = val(K::Dimmer);
    }
    let angle = |coarse: K, fine: K, range: f32| {
        let v = (raw(coarse).unwrap_or(0) as f32 * 256.0 + raw(fine).unwrap_or(0) as f32) / 65535.0;
        v * range - range * 0.5
    };
    // the faders move the head itself: back to directions on stage
    if has(K::Pan) || has(K::PanFine) {
        st.pan = from_head(inst, angle(K::Pan, K::PanFine, def.pan_range), 0.0).0;
    }
    if has(K::Tilt) || has(K::TiltFine) {
        st.tilt = from_head(inst, 0.0, angle(K::Tilt, K::TiltFine, def.tilt_range)).1;
    }
    if has(K::Shutter) {
        if let Some(v) = raw(K::Shutter) {
            let (lo, hi) = (def.strobe_min.min(def.strobe_max), def.strobe_min.max(def.strobe_max));
            st.strobe = 0.0;
            if v != def.shutter_open {
                if hi > lo && (lo..=hi).contains(&v) {
                    st.strobe = ((v as f32 - def.strobe_min as f32) / (def.strobe_max as f32 - def.strobe_min as f32)).clamp(0.05, 1.0);
                } else if (v as i32 - def.shutter_closed as i32).abs() < (v as i32 - def.shutter_open as i32).abs() {
                    st.dim = 0.0;
                }
            }
        }
    }
    if has(K::Strobe) {
        let v = raw(K::Strobe).unwrap_or(0);
        st.strobe = if v >= 10 { ((v - 10) as f32 / 245.0).max(0.05) } else { 0.0 };
    }
    if has(K::Prism) {
        if let Some(i) = def.channels.iter().position(|c| c.kind == K::Prism) {
            let a = inst.address as usize + i;
            if (1..=512).contains(&a) {
                (st.prism, st.prism_rot) = def.prism_at(i, uni[a - 1]);
            }
        }
    }
    if has(K::Gobo) {
        // the first gobo channel that selects a gobo wins
        let found = def.channels.iter().enumerate().filter(|(_, c)| c.kind == K::Gobo).find_map(|(i, _)| {
            let a = inst.address as usize + i;
            let v = (1..=512).contains(&a).then(|| uni[a - 1])?;
            gobo_at(def, i, v)
        });
        (st.gobo, st.gobo_shake) = match found {
            Some((g, shake)) => (Some(g), shake),
            None => (None, false),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig() -> (Project, Vec<FixtureDef>) {
        let mut p = Project::default();
        for (id, address) in [(1, 1), (2, 8)] {
            p.fixtures.push(FixtureInstance {
                id,
                def_id: "par-rgb-7".into(),
                name: format!("PAR {id}"),
                address,
                x: 0.0,
                y: 0.0,
                z: 0.0,
                hanging: false,
                group: 0,
                aim_pan: 0.0,
                aim_tilt: 0.0,
                ..Default::default()
            });
        }
        (p, crate::catalog::builtin())
    }

    #[test]
    fn manual_channels_override_only_their_light() {
        let (p, cat) = rig();
        let mut m = Manual::default();
        m.values.insert((1, 0), 128); // dimmer
        m.values.insert((1, 1), 200); // red
        m.flash.insert((1, 3)); // blue held at full
        m.values.insert((1, 9), 77); // beyond the 7 channels: must not reach light 2
        let mut uni = [0u8; 512];
        apply_manual(&p, &cat, &m, &mut uni);
        assert_eq!(&uni[0..4], &[128, 200, 0, 255]);
        assert_eq!(uni[7..14], [0; 7]);
        assert_eq!(m.count(), 4);
    }

    #[test]
    fn preview_follows_manual_channels() {
        let (p, cat) = rig();
        let mut m = Manual::default();
        m.values.insert((1, 0), 255);
        m.values.insert((1, 1), 255);
        // the show has the lights dark and blue: red is added by hand
        let mut states = vec![FxState { rgb: [0.0, 0.0, 1.0], ..Default::default() }; 2];
        apply_manual_states(&p, &cat, &m, &mut states);
        assert_eq!(states[0].dim, 1.0);
        assert_eq!(states[0].rgb, [1.0, 0.0, 1.0]);
        assert_eq!(states[1].dim, 0.0);
        m.values.insert((1, 4), 255); // strobe channel
        apply_manual_states(&p, &cat, &m, &mut states);
        assert_eq!(states[0].strobe, 1.0);
    }

    /// One song with one scene: front wash (group 0) red at full.
    fn song_with_scene() -> Song {
        let mut s = Song::new("t", 0);
        let mut c = Cue::blank(0.0, "a");
        c.fade = 0.0;
        c.looks[0] = GroupLook { intensity: 1.0, colors: vec![[255, 0, 0]], ..GroupLook::default() };
        s.cues.push(c);
        s
    }

    fn frame_at(p: &Project, cat: &[FixtureDef], s: &Song, t: f64) -> [u8; 512] {
        let f = render_frame(&RenderInput { project: p, catalog: cat, song: Some(s), t, blackout: false, identify: None, master: 1.0 });
        frame_universe(p, cat, &f)
    }

    #[test]
    fn scene_channels_win_over_the_look_but_not_over_hits() {
        let (p, cat) = rig();
        let mut s = song_with_scene();
        // light 1: blue set by hand, dimmer at half; light 2 follows the look
        s.cues[0].set_channel(1, 3, Some(200));
        s.cues[0].set_channel(1, 0, Some(128));
        s.cues[0].set_channel(1, 6, Some(77)); // "Altro" channel: only a DMX value
        let u = frame_at(&p, &cat, &s, 1.0);
        assert_eq!(&u[0..4], &[128, 255, 0, 200]);
        assert_eq!(u[6], 77);
        assert_eq!(&u[7..11], &[255, 255, 0, 0]);
        // a blackout hit darkens the hand-set dimmer too, the other channels stay
        s.hits.push(Hit::new(2.0, HitKind::Blackout, 1.0));
        let u = frame_at(&p, &cat, &s, 2.5);
        assert_eq!(u[0], 0);
        assert_eq!(u[6], 77);
        assert_eq!(u[7], 0);
    }

    #[test]
    fn scene_channels_follow_the_address() {
        let (mut p, cat) = rig();
        let mut s = song_with_scene();
        s.cues[0].set_channel(1, 3, Some(200));
        p.fixtures[0].address = 101;
        let u = frame_at(&p, &cat, &s, 1.0);
        assert_eq!(u[103], 200);
        assert_eq!(u[3], 0);
    }

    #[test]
    fn looks_follow_custom_groups_and_positions() {
        let (mut p, cat) = rig();
        // light 2 goes to a new group of the same kind, which stays dark
        let g = p.add_group("Wash 2".into(), GroupKind::FrontWash);
        p.fixtures[1].group = g;
        let s = song_with_scene();
        let st = render(&RenderInput { project: &p, catalog: &cat, song: Some(&s), t: 1.0, blackout: false, identify: None, master: 1.0 });
        assert_eq!(st[0].dim, 1.0);
        assert_eq!(st[1].dim, 0.0);
        // a moving head recalls a saved position
        p.fixtures[1].def_id = "head-spot-11".into();
        p.positions.push(AimPosition { id: 7, name: "Cantante".into(), aims: vec![Aim { fixture: 2, pan: 30.0, tilt: 50.0, target: None }] });
        let mut s = song_with_scene();
        let slots = p.look_slots();
        s.cues[0].fix(slots);
        s.cues[0].looks[g as usize] = GroupLook { intensity: 1.0, position: Some(7), ..GroupLook::default() };
        let st = render(&RenderInput { project: &p, catalog: &cat, song: Some(&s), t: 1.0, blackout: false, identify: None, master: 1.0 });
        assert_eq!((st[1].pan, st[1].tilt), (30.0, 50.0));
    }








    /// A spot with a gobo wheel (open, two gobos) selected by a "Pattern" channel.
    fn gobo_spot() -> FixtureDef {
        let mut d = crate::catalog::builtin().into_iter().find(|d| d.id == "head-spot-11").unwrap();
        d.wheels = vec![WheelInfo {
            name: "Gobo Wheel".into(),
            slots: vec![
                SlotInfo { typ: "Open".into(), ..Default::default() },
                SlotInfo { typ: "Gobo".into(), name: "Spiral".into(), resource: "gobos/5-fold-swirl".into(), ..Default::default() },
                SlotInfo { typ: "Gobo".into(), name: "Ring".into(), resource: "gobos/circle-outline".into(), ..Default::default() },
            ],
        }];
        let cap = |start, end, typ: &str, slot: f32, slot_end: f32| CapInfo { start, end, typ: typ.into(), wheel: "Gobo Wheel".into(), slot, slot_end, ..Default::default() };
        let pattern = d.channels.iter().position(|c| c.kind == ChannelKind::Gobo).unwrap();
        d.channels[pattern].caps = vec![cap(0, 9, "WheelSlot", 1.0, 1.0), cap(10, 19, "WheelSlot", 2.0, 2.0), cap(20, 29, "WheelSlot", 3.0, 3.0), cap(30, 39, "WheelShake", 2.0, 2.0), cap(40, 49, "WheelSlot", 2.0, 3.0)];
        d
    }

    #[test]
    fn the_pattern_channel_selects_the_gobo() {
        let d = gobo_spot();
        let pattern = d.channels.iter().position(|c| c.kind == ChannelKind::Gobo).unwrap();
        assert_eq!(gobo_at(&d, pattern, 5), None, "open");
        assert_eq!(gobo_at(&d, pattern, 12), Some(((0, 1), false)));
        assert_eq!(gobo_at(&d, pattern, 25), Some(((0, 2), false)));
        assert_eq!(gobo_at(&d, pattern, 35), Some(((0, 1), true)), "shaking");
        // a range scrolling from the 2nd to the 3rd slot
        assert_eq!(gobo_at(&d, pattern, 41), Some(((0, 1), false)));
        assert_eq!(gobo_at(&d, pattern, 49), Some(((0, 2), false)));
        assert_eq!(gobo_at(&d, pattern, 200), None, "no capability there");
        // through the faders / scene channels the preview shows it
        let mut p = Project::default();
        p.custom_defs.push(FixtureDef { id: "gobo-spot".into(), ..d.clone() });
        p.fixtures.push(FixtureInstance { id: 1, def_id: "gobo-spot".into(), name: "s".into(), address: 1, x: 0.0, y: 0.0, z: 0.0, hanging: false, group: 0, aim_pan: 0.0, aim_tilt: 0.0, ..Default::default() });
        let mut m = Manual::default();
        m.values.insert((1, pattern), 12);
        let mut states = vec![FxState::default()];
        apply_manual_states(&p, &[], &m, &mut states);
        assert_eq!(states[0].gobo, Some((0, 1)));
        m.values.insert((1, pattern), 3);
        apply_manual_states(&p, &[], &m, &mut states);
        assert_eq!(states[0].gobo, None);
    }

    #[test]
    fn the_mounting_of_a_head_only_changes_the_dmx() {
        let head = |home: PanHome, pan_invert: bool, tilt_invert: bool| FixtureInstance { pan_home: home, pan_invert, tilt_invert, ..Default::default() };
        // there and back, for every mounting
        for home in PanHome::ALL {
            for (pi, ti) in [(false, false), (true, false), (false, true), (true, true)] {
                let f = head(home, pi, ti);
                for (pan, tilt) in [(0.0f32, 30.0f32), (75.0, -20.0), (-120.0, 60.0), (170.0, 10.0)] {
                    let (hp, ht) = to_head(&f, 540.0, pan, tilt);
                    assert!(hp.abs() <= 270.0, "{home:?}: {hp} within the end stops");
                    let (p, t) = from_head(&f, hp, ht);
                    let d = (p - pan + 540.0).rem_euclid(360.0) - 180.0;
                    assert!(d.abs() < 1e-3 && (t - tilt).abs() < 1e-3, "{home:?} {pi} {ti}: {pan},{tilt} -> {hp},{ht} -> {p},{t}");
                }
            }
        }
        // display towards the audience, so the centre of the pan points to the right: the
        // show (towards the audience, swinging ±75°) turns the head by a quarter, away from the ends
        let f = head(PanHome::Right, false, false);
        assert_eq!(to_head(&f, 540.0, 0.0, 30.0), (-90.0, 30.0));
        assert_eq!(to_head(&f, 540.0, 75.0, 30.0).0, -15.0);
        // pointing at the back: the equivalent angle stays the same for the whole movement (no 360° jumps)
        let f = head(PanHome::Back, false, false);
        let pans: Vec<f32> = (-75..=75).step_by(5).map(|p| to_head(&f, 540.0, p as f32, 30.0).0).collect();
        assert!(pans.windows(2).all(|w| (w[1] - w[0] - 5.0).abs() < 1e-3), "{pans:?}");
        // the usual mounting changes nothing
        assert_eq!(to_head(&FixtureInstance::default(), 540.0, 40.0, -10.0), (40.0, -10.0));
        // the DMX of a head mounted sideways: centre of pan + a quarter of 540°
        let mut p = Project::default();
        let cat = crate::catalog::builtin();
        let def = cat.iter().find(|d| d.kind.is_moving() && d.has(ChannelKind::Pan) && !d.has(ChannelKind::PanFine)).expect("a moving head without fine pan");
        p.fixtures.push(FixtureInstance { id: 1, def_id: def.id.clone(), address: 1, pan_home: PanHome::Right, ..Default::default() });
        let mut uni = [0u8; 512];
        write_dmx(def, &p.fixtures[0], &FxState { pan: 0.0, tilt: 0.0, ..Default::default() }, &mut uni);
        let pan_ch = def.channels.iter().position(|c| c.kind == ChannelKind::Pan).unwrap();
        let want = ((def.pan_range * 0.5 - 90.0) / def.pan_range * 255.0) as i32;
        assert!((uni[pan_ch] as i32 - want).abs() <= 1, "{} vs {want}", uni[pan_ch]);
    }

    fn look_with(f: impl FnOnce(&mut GroupLook)) -> GroupLook {
        let mut l = GroupLook { intensity: 1.0, ..GroupLook::default() };
        f(&mut l);
        l
    }

    fn one_light_song(looks: Vec<(usize, GroupLook)>, hits: Vec<Hit>) -> Song {
        let mut s = Song::new("t", 0);
        let mut c = Cue::blank(0.0, "a");
        c.fade = 0.0;
        for (g, l) in looks {
            c.looks[g] = l;
        }
        s.cues.push(c);
        s.hits = hits;
        s
    }

    #[test]
    fn outer_and_inner_lights_go_on_in_turn() {
        let look = GroupLook { intensity: 1.0, effect: Effect::OuterInner, rate: 1.0, ..Default::default() };
        let inst = FixtureInstance::default();
        let on = |n: usize, beat: f64| (0..n).map(|k| look_state(&look, None, &inst, k, n, beat, 0.0, None, None).dim > 0.5).collect::<Vec<_>>();
        assert_eq!(on(4, 0.5), vec![true, false, false, true], "first the outer ones");
        assert_eq!(on(4, 1.5), vec![false, true, true, false], "then the inner ones");
        assert_eq!(on(6, 0.5), vec![true, false, true, true, false, true]);
        assert_eq!(on(3, 0.5), vec![true, false, true], "fewer than 4: odd / even");
    }

    #[test]
    fn colours_go_to_the_lights_all_the_same_alternated_or_outer_inner() {
        let cols = [[255, 0, 0], [255, 255, 255], [0, 0, 255]];
        let pick = |s: ColorSpread, n: usize| (0..n).map(|k| s.slot(k, n) % cols.len()).collect::<Vec<_>>();
        assert_eq!(pick(ColorSpread::Same, 4), vec![0, 0, 0, 0]);
        assert_eq!(pick(ColorSpread::Alternate, 4), vec![0, 1, 2, 0]);
        // symmetric: never one colour on the left half and another on the right half
        assert_eq!(pick(ColorSpread::Mirror, 4), vec![0, 1, 1, 0]);
        assert_eq!(pick(ColorSpread::Mirror, 2), vec![0, 0]);
        assert_eq!(pick(ColorSpread::Mirror, 5), vec![0, 1, 2, 1, 0]);
        // two spots of a group with two colours: same colour with `Same`
        let (mut p, cat) = rig();
        p.fixtures[0].x = -2.0;
        p.fixtures[1].x = 2.0;
        let s = one_light_song(vec![(0, look_with(|l| (l.colors, l.color_spread) = (vec![[255, 0, 0], [255, 255, 255]], ColorSpread::Same)))], vec![]);
        let st = render(&RenderInput { project: &p, catalog: &cat, song: Some(&s), t: 1.0, blackout: false, identify: None, master: 1.0 });
        assert_eq!(st[0].rgb, st[1].rgb);
    }

    #[test]
    fn flashes_leave_colour_wheel_spots_alone() {
        let (mut p, cat) = rig();
        // light 2 becomes a spot whose colour comes from a wheel
        p.custom_defs.push(FixtureDef { id: "wheel-spot".into(), ..gobo_spot() });
        p.fixtures[1].def_id = "wheel-spot".into();
        let look = look_with(|l| l.colors = vec![[255, 0, 0]]);
        for kind in [HitKind::Flash, HitKind::Blinder, HitKind::Strobe] {
            let s = one_light_song(vec![(0, look.clone())], vec![Hit::new(0.5, kind, 1.0)]);
            let quiet = render(&RenderInput { project: &p, catalog: &cat, song: Some(&one_light_song(vec![(0, look.clone())], vec![])), t: 1.0, blackout: false, identify: None, master: 1.0 });
            let hit = render(&RenderInput { project: &p, catalog: &cat, song: Some(&s), t: 1.0, blackout: false, identify: None, master: 1.0 });
            assert_eq!(hit[1], quiet[1], "{kind:?}: the wheel spot is untouched");
        }
        // a flash does change the PAR
        let s = one_light_song(vec![(0, look.clone())], vec![Hit::new(0.5, HitKind::Flash, 1.0)]);
        let hit = render(&RenderInput { project: &p, catalog: &cat, song: Some(&s), t: 1.0, blackout: false, identify: None, master: 1.0 });
        assert!(hit[0].rgb != [1.0, 0.0, 0.0]);
    }

    #[test]
    fn a_scene_picks_a_still_gobo_or_the_open_beam() {
        let d = gobo_spot();
        let choices = d.gobo_choices();
        // open first, then the still gobos: no shake and no scrolling range
        assert_eq!(choices.iter().map(|c| c.slot).collect::<Vec<_>>(), vec![None, Some((0, 1)), Some((0, 2))]);
        let pattern = choices[0].channel;
        let (mut p, cat) = rig();
        p.custom_defs.push(FixtureDef { id: "gobo-spot".into(), ..d.clone() });
        p.fixtures[0].def_id = "gobo-spot".into();
        p.fixtures[1].address = 40; // not on top of the spot
        for (pick, slot) in [(0u32, None), (1, Some((0, 1))), (2, Some((0, 2))), (4, Some((0, 1))), (3, None)] {
            let s = one_light_song(vec![(0, look_with(|l| l.gobo = Some(pick)))], vec![]);
            let f = render_frame(&RenderInput { project: &p, catalog: &cat, song: Some(&s), t: 1.0, blackout: false, identify: None, master: 1.0 });
            assert_eq!(f.states[0].gobo, slot, "pick {pick}");
            let u = frame_universe(&p, &cat, &f);
            let want = choices[pick as usize % choices.len()].value;
            assert_eq!(u[pattern], want, "DMX value of pick {pick}");
        }
        // not asked: the channel stays at rest
        let s = one_light_song(vec![(0, look_with(|_| {}))], vec![]);
        let f = render_frame(&RenderInput { project: &p, catalog: &cat, song: Some(&s), t: 1.0, blackout: false, identify: None, master: 1.0 });
        assert_eq!(f.states[0].gobo, None);
    }

    #[test]
    fn fade_out_and_fade_in_make_one_crossfade() {
        let mut s = Song::new("x", 0);
        s.analysis = Some(Analysis { bpm: 120.0, beats_per_bar: 4, duration: 30.0, ..Default::default() });
        let mut a = Cue::blank(0.0, "A");
        a.fade = 0.0;
        a.fade_out = 2.0;
        let mut b = Cue::blank(10.0, "B");
        b.fade = 2.0;
        s.cues = vec![a, b];
        let name = |x: Option<&Cue>| x.map(|c| c.name.clone()).unwrap_or("buio".into());
        let at = |s: &Song, t: f64| {
            let ci = s.cues.partition_point(|c| c.time <= t);
            let (f, to, k) = crossfade(s, ci - 1, t);
            (name(f), name(to), (k * 100.0).round() / 100.0)
        };
        assert_eq!(at(&s, 5.0).2, 1.0, "A steady");
        assert_eq!(at(&s, 5.0).1, "A");
        assert_eq!(at(&s, 8.0), ("A".into(), "B".into(), 0.0), "the crossfade starts 2 s before B");
        assert_eq!(at(&s, 10.0), ("A".into(), "B".into(), 0.5));
        assert_eq!(at(&s, 11.0), ("A".into(), "B".into(), 0.75));
        assert_eq!(at(&s, 12.5), ("buio".into(), "B".into(), 1.0));
        // the last scene fades out to dark, ending with the audio
        s.cues[1].fade_out = 4.0;
        assert_eq!(at(&s, 25.0).1, "B");
        assert_eq!(at(&s, 28.0), ("B".into(), "buio".into(), 0.5));
        // without fades: a cut on the start of the scene
        s.cues[0].fade_out = 0.0;
        s.cues[1].fade = 0.0;
        assert_eq!(at(&s, 9.99).1, "A");
        assert_eq!(at(&s, 10.0), ("buio".into(), "B".into(), 1.0));
    }

    #[test]
    fn hits_rise_and_die_out_with_their_fades() {
        let mut h = Hit::new(0.0, HitKind::Flash, 2.0);
        assert_eq!(h.envelope(0.0), 1.0, "without fades: at once");
        assert!(h.envelope(2.3) < 0.01, "and gone quickly after the end");
        h.fade_in = 0.5;
        h.fade_out = 1.0;
        assert_eq!(h.envelope(0.25), 0.5);
        assert_eq!(h.envelope(0.8), 1.0);
        assert_eq!(h.envelope(1.5), 0.5);
        assert_eq!(h.envelope(2.0), 0.0, "the fade out ends with the hit");
        // a blackout with fades dims the light down and back
        let (p, cat) = rig();
        let look = GroupLook { intensity: 1.0, ..GroupLook::default() };
        let mut bo = Hit::new(1.0, HitKind::Blackout, 2.0);
        bo.fade_in = 1.0;
        let s = one_light_song(vec![(0, look)], vec![bo]);
        let r = |t| render(&RenderInput { project: &p, catalog: &cat, song: Some(&s), t, blackout: false, identify: None, master: 1.0 });
        assert!((r(1.5)[0].dim - 0.5).abs() < 0.05, "half way down: {}", r(1.5)[0].dim);
        assert_eq!(r(2.5)[0].dim, 0.0);
    }

    #[test]
    fn a_model_can_leave_the_fine_tilt_alone() {
        let cat = crate::catalog::builtin();
        let mut def = cat.iter().find(|d| d.kind.is_moving() && d.has(ChannelKind::TiltFine) && d.has(ChannelKind::PanFine)).unwrap().clone();
        let ch = |k: ChannelKind| def.channels.iter().position(|c| c.kind == k).unwrap();
        let (pan, pan_f, tilt, tilt_f) = (ch(ChannelKind::Pan), ch(ChannelKind::PanFine), ch(ChannelKind::Tilt), ch(ChannelKind::TiltFine));
        let inst = FixtureInstance { address: 1, ..Default::default() };
        let st = FxState { tilt: 10.3, pan: 20.3, ..Default::default() };
        let out = |def: &FixtureDef| {
            let mut u = [0u8; 512];
            write_dmx(def, &inst, &st, &mut u);
            (u[pan], u[pan_f], u[tilt], u[tilt_f])
        };
        let (p, pf, t, tf) = out(&def);
        def.no_tilt_fine = true;
        let (p2, pf2, t2, tf2) = out(&def);
        assert_eq!((p2, pf2), (p, pf), "the pan does not change");
        assert_eq!(tf2, 0, "the fine tilt stays still");
        let exact = t as f32 + tf as f32 / 256.0;
        assert!((t2 as f32 - exact).abs() <= 0.5, "the nearest step: {t2} for {exact}");
    }

    #[test]
    fn the_scene_pan_points_the_heads_mirrored_on_the_left() {
        let mut p = Project::default();
        p.custom_defs.push(FixtureDef { id: "gobo-spot".into(), ..gobo_spot() });
        for (id, x) in [(1, -2.0), (2, 2.0)] {
            p.fixtures.push(FixtureInstance { id, def_id: "gobo-spot".into(), name: "s".into(), address: id as u16 * 20, x, group: 0, aim_pan: 15.0, ..Default::default() });
        }
        let cat = crate::catalog::builtin();
        let mut s = Song::new("x", 0);
        s.analysis = Some(Analysis { bpm: 120.0, beats_per_bar: 4, duration: 60.0, ..Default::default() });
        let mut c = Cue::blank(0.0, "s");
        c.fade = 0.0;
        c.looks[0] = GroupLook { intensity: 1.0, movement: Movement::Still, ..GroupLook::default() };
        s.cues = vec![c];
        let pans = |s: &Song| render(&RenderInput { project: &p, catalog: &cat, song: Some(s), t: 1.0, blackout: false, identify: None, master: 1.0 }).iter().map(|x| x.pan).collect::<Vec<_>>();
        // the rest pan does not count: the pan of the scene, 0 = towards the audience
        assert_eq!(pans(&s), vec![0.0, 0.0]);
        s.cues[0].looks[0].pan = 30.0;
        assert_eq!(pans(&s), vec![30.0, 30.0]);
        s.cues[0].looks[0].mirror = true;
        assert_eq!(pans(&s), vec![-30.0, 30.0]);
    }

    #[test]
    fn without_a_scene_it_is_dark_and_the_heads_get_ready() {
        let mut p = Project::default();
        p.custom_defs.push(FixtureDef { id: "gobo-spot".into(), ..gobo_spot() });
        p.fixtures.push(FixtureInstance { id: 1, def_id: "gobo-spot".into(), name: "s".into(), address: 1, group: 0, ..Default::default() });
        // and a PAR (flashes leave the colour-wheel spots alone)
        let cat = crate::catalog::builtin();
        let par = cat.iter().find(|d| d.kind == FixtureKind::Par).unwrap().id.clone();
        p.fixtures.push(FixtureInstance { id: 2, def_id: par, name: "p".into(), address: 100, group: 0, ..Default::default() });
        let scene = |time: f64, tilt: f32, gobo: u32| {
            let mut c = Cue::blank(time, "s");
            c.fade = 0.0;
            c.looks[0] = GroupLook { intensity: 1.0, tilt, movement: Movement::Still, gobo: Some(gobo), ..GroupLook::default() };
            c
        };
        let mut s = Song::new("x", 0);
        s.analysis = Some(Analysis { bpm: 120.0, beats_per_bar: 4, duration: 60.0, ..Default::default() });
        let mut dark = Cue::blank(20.0, "buio");
        dark.dark = true;
        s.cues = vec![scene(10.0, 10.0, 1), dark, scene(30.0, 70.0, 2)];
        s.hits = vec![Hit::new(25.0, HitKind::Flash, 0.5)];
        let at = |s: &Song, t: f64| render(&RenderInput { project: &p, catalog: &cat, song: Some(s), t, blackout: false, identify: None, master: 1.0 });
        // before the first scene: off, aimed and with the gobo of the first scene
        let st = at(&s, 5.0)[0];
        assert_eq!((st.dim, st.tilt, st.gobo), (0.0, 10.0, Some((0, 1))));
        assert_eq!(at(&s, 15.0)[0].dim, 1.0);
        // the dark zone: off, already as the next scene wants it
        let st = at(&s, 22.0)[0];
        assert_eq!((st.dim, st.tilt, st.gobo), (0.0, 70.0, Some((0, 2))));
        assert_eq!(at(&s, 22.0)[1].dim, 0.0);
        assert!(at(&s, 25.1)[1].dim > 0.5, "a flash in the dark lights up the PAR");
        assert_eq!(at(&s, 35.0)[0].dim, 1.0);
        // fading out into the dark: the head does not move while it is still lit
        s.cues[0].fade_out = 4.0;
        let st = at(&s, 19.0)[0];
        assert!(st.dim > 0.0 && st.dim < 1.0);
        assert_eq!(st.tilt, 10.0);
    }

    #[test]
    fn a_long_hit_lasts_all_its_length() {
        let (p, cat) = rig();
        let look = GroupLook { intensity: 0.2, ..GroupLook::default() };
        let s = one_light_song(vec![(0, look)], vec![Hit::new(1.0, HitKind::Flash, 25.0)]);
        let at = |t| render(&RenderInput { project: &p, catalog: &cat, song: Some(&s), t, blackout: false, identify: None, master: 1.0 });
        assert!(at(20.0)[0].dim > 0.7, "still on after 19 s");
        assert!(at(27.0)[0].dim < 0.3, "and over after its end");
    }

    #[test]
    fn the_front_lights_go_white_over_the_show_and_fade() {
        let (mut p, cat) = rig();
        p.fixtures[0].group = GroupKind::FrontWash.idx() as u32;
        p.fixtures[1].group = GroupKind::BackWash.idx() as u32;
        let dark = |front: f32, master: f32, bo: f32| {
            let (blackout, master, front) = out_mix(master, bo, front);
            let mut f = render_frame(&RenderInput { project: &p, catalog: &cat, song: None, t: 0.0, blackout, identify: None, master });
            apply_front(&p, &cat, &mut f, front);
            f.states
        };
        // only the front lights, in white, also with no song
        let st = dark(1.0, 1.0, 0.0);
        assert_eq!((st[0].dim, st[0].rgb), (1.0, [1.0, 1.0, 1.0]));
        assert_eq!(st[1].dim, 0.0, "the back wash stays as the show wants it");
        // half way through their fade, at half the master, half way through a blackout
        assert!((dark(0.5, 1.0, 0.0)[0].dim - 0.5).abs() < 1e-4);
        assert!((dark(1.0, 0.5, 0.0)[0].dim - 0.5).abs() < 1e-4);
        assert!((dark(1.0, 1.0, 0.5)[0].dim - 0.5).abs() < 1e-4);
        assert_eq!(dark(1.0, 1.0, 1.0)[0].dim, 0.0, "the blackout wins");
        assert_eq!(out_mix(0.8, 0.25, 0.0), (false, 0.6, 0.0));
        assert!(out_mix(0.8, 1.0, 0.0).0);
    }

    #[test]
    fn the_standard_scenes_come_over_the_show_one_at_a_time() {
        use crate::live::Standard;
        let mut p = Project::default();
        crate::demo::demo_rig(&mut p);
        let cat = crate::catalog::builtin();
        let back = |secs: f32| std::time::Instant::now() - std::time::Duration::from_secs_f32(secs);
        // both light the stage, with no song at all, and they differ
        let lit = |fast: bool, level: f32| {
            let song = crate::autoshow::standard_song(&p, &cat, fast);
            let mut f = render_frame(&RenderInput { project: &p, catalog: &cat, song: None, t: 0.0, blackout: false, identify: None, master: 1.0 });
            apply_standard(&p, &cat, &mut f, &song, 3.0, level, 1.0);
            f.states
        };
        let (fast, slow, half) = (lit(true, 1.0), lit(false, 1.0), lit(true, 0.5));
        assert!(fast.iter().filter(|s| s.dim > 0.5).count() >= 4 && slow.iter().any(|s| s.dim > 0.3));
        assert_ne!(fast, slow);
        assert!(fast.iter().zip(&half).all(|(a, b)| (a.dim * 0.5 - b.dim).abs() < 1e-4), "half way through its fade");
        assert!(lit(true, 0.0).iter().all(|s| s.dim == 0.0));
        // edited in the settings: that one, kept in the file; the automatic one otherwise
        let auto = crate::autoshow::standard_song(&p, &cat, false).cues[0].clone();
        assert_eq!(auto, crate::autoshow::standard_cue(&p, &cat, false, 0), "always the same");
        let mut mine = auto.clone();
        mine.looks.iter_mut().for_each(|l| l.intensity = 0.0);
        mine.time = 12.0;
        let mut q = p.clone();
        q.settings.standard_slow = Some(mine);
        let q: Project = serde_json::from_str(&serde_json::to_string(&q).unwrap()).unwrap();
        let song = crate::autoshow::standard_song(&q, &cat, false);
        assert!(song.cues.len() == 1 && song.cues[0].time == 0.0 && song.cues[0].looks.iter().all(|l| l.intensity == 0.0));
        assert_eq!(crate::autoshow::standard_song(&q, &cat, true).cues[0], crate::autoshow::standard_cue(&q, &cat, true, 0));
        // the fade: from one to the other, the first one goes first
        let shared = crate::live::Shared::new(Project::default());
        let mut s = crate::live::lock(&shared);
        s.blackout = true;
        s.set_standard(Some(Standard::Fast));
        assert!(!s.blackout, "it is there to light the stage");
        s.standard_out.2 = back(0.5);
        s.out_levels();
        let (k, level, _) = s.standard_now().unwrap();
        assert!(k == Standard::Fast && (level - 0.5).abs() < 0.05, "{level}");
        s.set_standard(Some(Standard::Slow));
        s.standard_out.2 = back(0.25);
        s.out_levels();
        assert!(matches!(s.standard_now(), Some((Standard::Fast, l, _)) if l < 0.3));
        s.standard_out.2 = back(0.3);
        s.out_levels();
        s.standard_out.2 = back(0.5);
        s.out_levels();
        assert!(matches!(s.standard_now(), Some((Standard::Slow, l, t)) if l > 0.4 && t < 1.0));
        s.set_standard(None);
        s.standard_out.2 = back(2.0);
        s.out_levels();
        assert_eq!(s.standard_now(), None);
    }

    #[test]
    fn blackout_and_front_lights_take_half_a_second() {
        let shared = crate::live::Shared::new(Project::default());
        let mut s = crate::live::lock(&shared);
        let back = |secs: f32| std::time::Instant::now() - std::time::Duration::from_secs_f32(secs);
        s.blackout = true;
        s.front = true;
        s.fade.2 = back(0.25);
        let (bo, fr) = s.out_levels();
        assert!((bo - 0.5).abs() < 0.05 && (fr - 0.5).abs() < 0.05, "{bo} {fr}");
        s.fade.2 = back(0.3);
        assert_eq!(s.out_levels(), (1.0, 1.0));
        s.blackout = false;
        s.fade.2 = back(1.0);
        assert_eq!(s.out_levels(), (0.0, 1.0));
    }

    #[test]
    fn a_song_that_starts_ends_the_blackout() {
        let p = Project { songs: vec![Song::new("A", 1), Song::new("B", 2)], ..Project::default() };
        let shared = crate::live::Shared::new(p);
        let mut s = crate::live::lock(&shared);
        let now = std::time::Instant::now();
        // the song starts
        s.blackout = true;
        s.transport.play_from(0.0, now, true);
        s.out_levels();
        assert!(!s.blackout);
        // blackout while it plays: it stays
        s.blackout = true;
        s.out_levels();
        assert!(s.blackout);
        // paused and going on in the middle: still a blackout
        s.transport.pause();
        s.out_levels();
        s.transport.play_from(30.0, now, true);
        s.out_levels();
        assert!(s.blackout, "the same song goes on");
        // another song
        s.transport.song = 1;
        s.out_levels();
        assert!(!s.blackout, "a new song");
    }
}
