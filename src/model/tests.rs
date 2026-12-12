//! Tests of the data model: old files, ids, groups, channel mapping.

use super::*;

/// Two PAR lights on the default groups.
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
fn old_files_keep_their_groups() {
    let json = r#"{"id":3,"def_id":"par-rgb-7","name":"x","address":1,"x":0,"y":0,"z":0,"hanging":false,"group":"HeadsBack"}"#;
    let f: FixtureInstance = serde_json::from_str(json).unwrap();
    assert_eq!(f.group, GroupKind::HeadsBack.idx() as u32);
    let back: FixtureInstance = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
    assert_eq!(back.group, f.group);
    let p: Project = serde_json::from_str(r#"{"name":"x","stage":{"width":10,"depth":6,"truss_front":4,"truss_back":5},"custom_defs":[],"fixtures":[],"songs":[]}"#).unwrap();
    assert_eq!(p.groups.len(), GroupKind::ALL.len());
    assert!(p.positions.is_empty());
}

#[test]
fn channels_move_to_the_new_model() {
    let cat = crate::catalog::builtin();
    let def = |id: &str| cat.iter().find(|d| d.id == id).unwrap().clone();
    // 7-channel PAR -> 8-channel RGBW PAR: dimmer and colours keep their meaning
    let (a, b) = (def("par-rgb-7"), def("par-rgbw-8"));
    let map = channel_map(&a, &b);
    for (i, m) in map.iter().enumerate() {
        if let Some(j) = m {
            assert_eq!(a.channels[i].kind, b.channels[*j].kind);
        }
    }
    let idx = |d: &FixtureDef, k: ChannelKind| d.channels.iter().position(|c| c.kind == k);
    assert_eq!(map[idx(&a, ChannelKind::Blue).unwrap()], idx(&b, ChannelKind::Blue));
    let mut p = Project::default();
    let mut s = Song::new("t", 0);
    let mut c = Cue::blank(0.0, "a");
    c.set_channel(1, idx(&a, ChannelKind::Blue).unwrap(), Some(9));
    c.set_channel(1, 6, Some(5)); // "Velocità programmi": same name in the new model
    c.set_channel(1, 5, Some(4)); // "Modalità" (fixed value): moves by name too
    s.cues.push(c);
    p.songs.push(s);
    p.remap_fixture_channels(&[(1, a.clone())], &b);
    let ch = &p.songs[0].cues[0].channels;
    assert_eq!(ch.len(), 3);
    assert_eq!((ch[1].ch, ch[2].ch), (7, 6));
    assert_eq!(ch[0].ch as usize, idx(&b, ChannelKind::Blue).unwrap());
}

#[test]
fn ids_of_groups_and_positions_are_not_reused() {
    let mut p = Project::default();
    let a = p.add_group("A".into(), GroupKind::Extra);
    p.remove_group(a);
    let b = p.add_group("B".into(), GroupKind::Extra);
    assert_ne!(a, b);
    let x = p.new_position_id();
    p.positions.push(AimPosition { id: x, name: "x".into(), aims: vec![] });
    p.positions.clear();
    assert_ne!(p.new_position_id(), x);
}

#[test]
fn a_damaged_group_id_cannot_blow_up_the_looks() {
    let json = r#"{"id":3,"def_id":"par-rgb-7","name":"x","address":1,"x":0,"y":0,"z":0,"hanging":false,"group":4000000000}"#;
    let f: FixtureInstance = serde_json::from_str(json).unwrap();
    let mut p = Project::default();
    p.fixtures.push(f);
    p.songs.push(Song::new("s", 0));
    p.songs[0].cues.push(Cue::blank(0.0, "c"));
    p.fix();
    assert!(p.look_slots() <= MAX_GROUPS as usize);
    assert!(p.songs[0].cues[0].looks.len() <= MAX_GROUPS as usize);
    assert!(p.group(p.fixtures[0].group).is_some());
}

#[test]
fn deleting_lights_forgets_their_positions_and_channels() {
    let (mut p, _) = rig();
    let mut s = Song::new("s", 0);
    let mut c = Cue::blank(0.0, "c");
    c.set_channel(1, 0, Some(5));
    c.set_channel(2, 0, Some(6));
    s.cues.push(c);
    p.songs.push(s);
    p.positions.push(AimPosition { id: 1, name: "p".into(), aims: vec![Aim { fixture: 1, pan: 0.0, tilt: 0.0, target: None }, Aim { fixture: 2, pan: 0.0, tilt: 0.0, target: None }] });
    p.remove_fixtures(&[1].into_iter().collect());
    assert_eq!(p.songs[0].cues[0].channels.len(), 1);
    assert_eq!(p.songs[0].cues[0].channels[0].fixture, 2);
    assert_eq!(p.positions[0].aims.len(), 1);
}

#[test]
fn unanalysed_songs_have_room_for_scenes() {
    let mut s = Song::new("s", 0);
    assert!(s.duration() >= 600.0);
    s.cues.push(Cue::blank(900.0, "late"));
    assert!(s.duration() > 900.0);
}

#[test]
fn free_tempo_songs_do_not_snap() {
    let mut a = Analysis { bpm: 120.0, beats_per_bar: 4, duration: 60.0, ..Default::default() };
    assert_eq!(a.snap(10.23, 1.0), 10.0);
    a.free_time = true;
    assert_eq!(a.snap(10.23, 1.0), 10.23);
    assert_eq!(a.snap_bar(10.23), 10.23);
    // older files: steady tempo
    let old: Analysis = serde_json::from_str(r#"{"bpm":120,"offset":0,"beats_per_bar":4,"duration":60,"env":[],"kicks":[],"snares":[],"accents":[],"stops":[],"character":"","mean_intensity":0}"#).unwrap();
    assert!(!old.free_time);
}


#[test]
fn a_part_takes_the_name_of_its_new_kind() {
    let sec = |kind: SectionKind, label: &str| Section { start: 0.0, end: 1.0, kind, label: label.into(), intensity: 0.5 };
    let mut v = vec![
        sec(SectionKind::Verse, "Strofa 1"),
        sec(SectionKind::Chorus, "Ritornello"),
        sec(SectionKind::Verse, "Strofa 2"),
        sec(SectionKind::Verse, "Strofa 3"),
    ];
    v[2].kind = SectionKind::Chorus;
    relabel_sections(&mut v, 2, SectionKind::Verse);
    let names: Vec<&str> = v.iter().map(|s| s.label.as_str()).collect();
    assert_eq!(names, ["Strofa 1", "Ritornello 1", "Ritornello 2", "Strofa 2"]);
    // a name written by hand stays
    v[3].label = "Strofa lenta".into();
    v[3].kind = SectionKind::Bridge;
    relabel_sections(&mut v, 3, SectionKind::Verse);
    assert_eq!(v[3].label, "Strofa lenta");
    assert_eq!(v[0].label, "Strofa 1", "the others keep their names when the changed one is custom");
}

#[test]
fn the_show_can_go_on_after_the_audio() {
    let mut s = Song::new("t", 0);
    s.analysis = Some(Analysis { bpm: 120.0, beats_per_bar: 4, duration: 100.0, ..Default::default() });
    s.cues.push(Cue::blank(10.0, "a"));
    assert_eq!(s.show_end(), 100.0);
    let mut c = Cue::blank(104.0, "applausi");
    c.fade = 1.0;
    s.cues.push(c);
    assert_eq!(s.duration(), 100.0, "the audio is still 100 s");
    assert_eq!(s.show_end(), 107.0);
}

#[test]
fn the_prism_of_a_scene_goes_to_the_right_dmx_values() {
    let base = crate::catalog::builtin().into_iter().find(|d| d.id == "head-spot-11").unwrap();
    let cap = |start: u8, end: u8, typ: &str, values: &str, comment: &str| CapInfo { start, end, typ: typ.into(), values: values.into(), comment: comment.into(), ..Default::default() };
    // one channel: out, in, in and turning (like the U`King spot)
    let one = FixtureDef {
        channels: vec![
            ch("Dimmer", ChannelKind::Dimmer, 0),
            ChannelDef { caps: vec![cap(0, 9, "NoFunction", "", ""), cap(10, 128, "Prism", "", ""), cap(129, 255, "Prism", "slow CW → fast CW", "Prism rotation")], ..ch("Prism", ChannelKind::Prism, 0) },
        ],
        ..base.clone()
    };
    assert!(one.has_prism() && one.prism_rotates());
    assert_eq!(one.prism_dmx(false, 0.0), vec![(1, 0)]);
    assert_eq!(one.prism_dmx(true, 0.0), vec![(1, 69)]);
    assert_eq!(one.prism_dmx(true, 1.0), vec![(1, 255)]);
    assert_eq!(one.prism_dmx(true, 0.5), vec![(1, 192)]);
    assert_eq!(one.prism_at(1, 192), (true, 0.5));
    assert_eq!(one.prism_at(1, 50), (true, 0.0));
    assert_eq!(one.prism_at(1, 3), (false, 0.0));
    // a separate rotation channel described by the library ("fast → slow")
    let two = FixtureDef {
        channels: vec![
            ChannelDef { caps: vec![cap(0, 127, "NoFunction", "", ""), cap(128, 255, "Prism", "", "")], ..ch("Prism", ChannelKind::Prism, 0) },
            ChannelDef { caps: vec![cap(0, 4, "NoFunction", "", ""), cap(5, 255, "PrismRotation", "fast CW → slow CW", "")], ..ch("Prism Rotation", ChannelKind::Other, 0) },
        ],
        ..base.clone()
    };
    assert!(two.prism_rotates());
    assert_eq!(two.prism_dmx(true, 0.0), vec![(0, 191), (1, 0)]);
    assert_eq!(two.prism_dmx(true, 1.0), vec![(0, 191), (1, 5)], "fastest = first value");
    assert_eq!(two.prism_dmx(false, 1.0), vec![(0, 0), (1, 0)], "out: it does not turn");
    // no data sheet (built-in beam): in from the middle, rotation channel found by its name
    let beam = crate::catalog::builtin().into_iter().find(|d| d.id == "head-beam-16").unwrap();
    let (p, r) = (beam.channels.iter().position(|c| c.kind == ChannelKind::Prism).unwrap(), beam.channels.iter().position(|c| c.name.contains("prisma") || c.name.contains("prism") && c.kind == ChannelKind::Other).unwrap());
    assert_eq!(beam.prism_dmx(true, 0.0), vec![(p, 128), (r, 0)]);
    assert_eq!(beam.prism_dmx(true, 1.0), vec![(p, 128), (r, 255)]);
    // a PAR has nothing to do
    assert!(crate::catalog::builtin().iter().find(|d| !d.has_prism()).unwrap().prism_dmx(true, 1.0).is_empty());
}

#[test]
fn an_old_red_and_blue_song_opens_with_mixed_colours() {
    let mut v = serde_json::to_value(Song::new("x", 0)).unwrap();
    v["mood"] = "RedBlue".into();
    let s: Song = serde_json::from_value(v).unwrap();
    assert_eq!(s.mood, ColorMood::Mixed);
}

/// A moving head on the truss aimed at the singer, and the point its beam falls on.
fn head_on_the_singer() -> (Project, [f32; 3]) {
    let mut p = Project::default();
    p.fixtures.push(FixtureInstance { id: 7, name: "Testa".into(), address: 1, x: -2.0, y: 4.0, z: 4.5, hanging: true, ..Default::default() });
    let singer = [0.5, 1.5, 1.2];
    let (pan, tilt) = aim_at(&p.fixtures[0], singer);
    p.positions.push(AimPosition { id: 1, name: "Cantante".into(), aims: vec![Aim { fixture: 7, pan, tilt, target: Some(singer) }] });
    (p, singer)
}

fn falls_on(p: &Project) -> [f32; 3] {
    let (f, a) = (&p.fixtures[0], &p.positions[0].aims[0]);
    beam_hit(f, a.pan, a.tilt, a.target.unwrap()[2]).unwrap()
}

fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-3)
}

#[test]
fn a_moved_head_points_again_at_the_same_place() {
    let (mut p, singer) = head_on_the_singer();
    assert!(near(falls_on(&p), singer));
    p.fixtures[0].x = 1.5;
    p.fixtures[0].y = 5.0;
    p.fixtures[0].z = 5.5;
    p.reaim_positions(&[7]);
    assert!(near(falls_on(&p), singer), "{:?}", falls_on(&p));
    // heads that did not move are left alone
    let before = p.positions[0].aims[0].clone();
    p.reaim_positions(&[8]);
    assert_eq!(p.positions[0].aims[0], before);
}

#[test]
fn a_head_set_by_hand_follows_too() {
    let (mut p, _) = head_on_the_singer();
    p.positions[0].aims[0].pan += 4.0;
    p.positions[0].aims[0].tilt -= 3.0;
    p.retarget_aims(0, &[7]);
    let spot = p.positions[0].aims[0].target.expect("still on stage");
    assert!((spot[2] - 1.2).abs() < 1e-4, "same height as before");
    assert!(near(falls_on(&p), spot));
    p.fixtures[0].x = 2.0;
    p.reaim_positions(&[7]);
    assert!(near(falls_on(&p), spot));
    // pointing in the air: no point, the direction stays when the head moves
    let a = &mut p.positions[0].aims[0];
    (a.pan, a.tilt) = (0.0, 170.0);
    p.retarget_aims(0, &[7]);
    assert_eq!(p.positions[0].aims[0].target, None);
    p.fixtures[0].x = -3.0;
    p.reaim_positions(&[7]);
    assert_eq!((p.positions[0].aims[0].pan, p.positions[0].aims[0].tilt), (0.0, 170.0));
}

/// A song with scenes at the given times, each with its own colour.
fn song_with_scenes(times: &[f64]) -> Song {
    let mut s = Song::new("t", 0);
    for (k, &t) in times.iter().enumerate() {
        let mut c = Cue::blank(t, &format!("S{k}"));
        c.looks[0].intensity = 1.0;
        c.looks[0].colors = vec![[k as u8 * 40, 0, 0]];
        s.cues.push(c);
    }
    s
}

#[test]
fn linked_scenes_share_everything_but_the_time() {
    let mut s = song_with_scenes(&[0.0, 10.0, 20.0]);
    s.link_to(2, 0);
    assert_eq!(s.cues[0].link, s.cues[2].link);
    assert!(s.cues[2].same_content(&s.cues[0]), "the linked scene takes the content");
    assert_eq!(s.linked_with(0), vec![2]);
    s.cues[0].looks[0].colors = vec![[0, 0, 255]];
    s.cues[0].fade = 3.0;
    s.cues[0].name = "Chorus".into();
    s.sync_link(0);
    assert_eq!(s.cues[2].looks[0].colors, vec![[0, 0, 255]]);
    assert_eq!((s.cues[2].fade, s.cues[2].name.as_str(), s.cues[2].time), (3.0, "Chorus", 20.0));
    assert!(s.cues[1].link.is_none() && s.cues[1].looks[0].colors != vec![[0, 0, 255]]);
    // unlinking keeps the content; a link left to one scene goes away
    s.unlink(2);
    assert!(s.cues.iter().all(|c| c.link.is_none()));
    assert_eq!(s.cues[2].looks[0].colors, vec![[0, 0, 255]]);
    // old files have no links
    let c: Cue = serde_json::from_str(r#"{"time":1.0,"name":"x","fade":0.3,"looks":[]}"#).unwrap();
    assert_eq!(c.link, None);
}

#[test]
fn a_placed_copy_leaves_the_show_around_it_as_it_was() {
    // S0 0-10, S1 10-30, S2 30-
    let mut s = song_with_scenes(&[0.0, 10.0, 30.0]);
    let (block, len) = s.scene_block(&[0], 8.0).unwrap();
    assert_eq!(len, 10.0);
    // a copy of S0 in the middle of S1, 4 s long
    let j = s.place_cues(block, 15.0, 4.0).unwrap();
    let times: Vec<f64> = s.cues.iter().map(|c| c.time).collect();
    assert_eq!(times, vec![0.0, 10.0, 15.0, 19.0, 30.0]);
    assert_eq!(j, 2);
    assert!(s.cues[2].same_content(&s.cues[0]));
    // S1 goes on after the copy: the same scene, linked
    assert!(s.cues[3].same_content(&s.cues[1]));
    assert!(s.cues[3].link.is_some() && s.cues[3].link == s.cues[1].link);
    assert_eq!(s.cues[4].name, "S2");
    // a block over scenes replaces them and the one playing at its end goes on
    let mut s = song_with_scenes(&[0.0, 10.0, 12.0, 30.0]);
    let (block, _) = s.scene_block(&[0], 8.0).unwrap();
    s.place_cues(block, 8.0, 6.0).unwrap();
    let times: Vec<f64> = s.cues.iter().map(|c| c.time).collect();
    assert_eq!(times, vec![0.0, 8.0, 14.0, 30.0]);
    assert_eq!(s.cues[2].name, "S2", "S2 was playing at 14 s");
    assert!(s.cues[2].link.is_none(), "S2 is covered by the block: nothing to link it to");
    // a block ending where a scene starts: nothing to resume
    let mut s = song_with_scenes(&[0.0, 10.0]);
    let (block, _) = s.scene_block(&[1], 8.0).unwrap();
    s.place_cues(block, 4.0, 6.0).unwrap();
    assert_eq!(s.cues.len(), 3);
    // before the first scene it was dark: dark again after the block
    let mut s = song_with_scenes(&[20.0]);
    let (block, _) = s.scene_block(&[0], 8.0).unwrap();
    s.place_cues(block, 2.0, 4.0).unwrap();
    assert!(s.cues[1].dark && s.cues[1].time == 6.0);
    // a block of two scenes cut short: only what fits
    let mut s = song_with_scenes(&[0.0, 4.0, 10.0, 40.0]);
    let (block, len) = s.scene_block(&[0, 1], 8.0).unwrap();
    assert_eq!(len, 10.0);
    s.place_cues(block, 20.0, 3.0).unwrap();
    let times: Vec<f64> = s.cues.iter().map(|c| c.time).collect();
    assert_eq!(times, vec![0.0, 4.0, 10.0, 20.0, 23.0, 40.0]);
}

#[test]
fn the_ports_are_remembered_for_each_computer() {
    // a file of an older version: one MIDI / DMX port, used by every computer without its own
    let old = r#"{"midi_port":"Player MIDI","dmx_port":"COM3","dmx_protocol":"EnttecPro"}"#;
    let mut s: Settings = serde_json::from_str(old).unwrap();
    assert_eq!(s.ports_on("CASA"), DevicePorts { midi: "Player MIDI".into(), dmx: "COM3".into(), ..Default::default() });
    // the rack chooses its own: home keeps the old ones
    s.set_ports_on("RACK", |p| p.dmx = "COM7".into());
    assert_eq!(s.ports_on("RACK"), DevicePorts { midi: "Player MIDI".into(), dmx: "COM7".into(), ..Default::default() });
    s.set_ports_on("CASA", |p| p.midi = "IAC".into());
    // saved and opened again: each computer finds its own, the old single ports are gone
    let text = serde_json::to_string(&s).unwrap();
    assert!(!text.contains("\"midi_port\"") && !text.contains("dmx_protocol"), "{text}");
    let back: Settings = serde_json::from_str(&text).unwrap();
    assert_eq!(back.ports_on("RACK").dmx, "COM7");
    assert_eq!(back.ports_on("CASA"), DevicePorts { midi: "IAC".into(), dmx: "COM3".into(), ..Default::default() });
    assert_eq!(back.ports_on("ALTRO"), DevicePorts::default());
}

#[test]
fn the_rack_mode_is_chosen_for_one_computer_only() {
    let mut s = Settings::default();
    s.set_ports_on("RACK", |p| p.rack_mode = true);
    s.set_ports_on("CASA", |p| p.midi = "IAC".into());
    let text = serde_json::to_string(&s).unwrap();
    // only the computer that turned it on writes it
    assert_eq!(text.matches("rack_mode").count(), 1, "{text}");
    let back: Settings = serde_json::from_str(&text).unwrap();
    assert!(back.ports_on("RACK").rack_mode);
    assert!(!back.ports_on("CASA").rack_mode && !back.ports_on("ALTRO").rack_mode);
}
