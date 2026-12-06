//! MIDI: writing the control track (.mid), merged with the musicians' MIDI files,
//! and listening to MIDI input live.

use crate::live::*;
use crate::model::*;
use std::time::Instant;

const PPQ: u16 = 480;

fn vlq(mut v: u32, out: &mut Vec<u8>) {
    let mut buf = vec![(v & 0x7F) as u8];
    v >>= 7;
    while v > 0 {
        buf.push(((v & 0x7F) as u8) | 0x80);
        v >>= 7;
    }
    buf.reverse();
    out.extend(buf);
}

fn track_chunk(events: &mut [(u32, Vec<u8>)]) -> Vec<u8> {
    events.sort_by_key(|e| e.0);
    let mut data = vec![];
    let mut last = 0u32;
    for (t, ev) in events.iter() {
        vlq(t - last, &mut data);
        data.extend(ev);
        last = *t;
    }
    vlq(0, &mut data);
    data.extend([0xFF, 0x2F, 0x00]);
    let mut out = b"MTrk".to_vec();
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(data);
    out
}

pub struct ExportEvent {
    pub time: f64,
    pub what: String,
}

/// Standard timebase of the exported files: 120 BPM, 480 ticks per quarter
/// (the defaults of the DAWs, so the musicians' files usually have it too).
const STD_US_PER_Q: u32 = 500_000;

/// What a song's export produced.
pub struct Export {
    pub bytes: Vec<u8>,
    pub events: Vec<ExportEvent>,
    /// MIDI files of the musicians merged in.
    pub merged: usize,
    /// Their instruments, in order, without repeats.
    pub instruments: Vec<String>,
    /// Problems for people (files left out, tempo not handled…).
    pub warnings: Vec<String>,
}

// ---------------------------------------------------------------- reading

/// Events of one MIDI channel in a file.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct ChannelUse {
    pub notes: u32,
    pub programs: u32,
    pub controls: u32,
    pub other: u32,
}

/// What we need to know of a musician's MIDI file to merge it.
#[derive(Clone, Debug)]
pub struct SmfInfo {
    pub ppq: u16,
    /// Raw body of every MTrk chunk, copied as they are into the merged file.
    pub tracks: Vec<Vec<u8>>,
    /// Tempo events: (tick, microseconds per quarter).
    pub tempos: Vec<(u32, u32)>,
    /// Index = channel 0..15.
    pub channels: [ChannelUse; 16],
}

impl SmfInfo {
    /// Microseconds per quarter at the start of the file.
    pub fn tempo(&self) -> u32 {
        self.tempos.iter().filter(|t| t.0 == 0).map(|t| t.1).next().unwrap_or(STD_US_PER_Q)
    }
    /// The tempo changes along the file (not handled: the lights use the starting tempo).
    pub fn tempo_changes(&self) -> bool {
        self.tempos.iter().any(|t| t.1 != self.tempo())
    }
    /// Channels with events, 1..=16.
    pub fn used_channels(&self) -> Vec<u8> {
        (0..16).filter(|&c| self.channels[c] != ChannelUse::default()).map(|c| c as u8 + 1).collect()
    }
    pub fn bpm(&self) -> f64 {
        60_000_000.0 / self.tempo().max(1) as f64
    }
}

fn read_vlq(d: &[u8], i: &mut usize) -> Result<u32, String> {
    let mut v = 0u32;
    for _ in 0..4 {
        let b = *d.get(*i).ok_or("file troncato")?;
        *i += 1;
        v = (v << 7) | (b & 0x7F) as u32;
        if b & 0x80 == 0 {
            return Ok(v);
        }
    }
    Err("numero a lunghezza variabile non valido".into())
}

/// Read a standard MIDI file: header, tracks, tempos and channels used.
pub fn parse_smf(d: &[u8]) -> Result<SmfInfo, String> {
    if d.len() < 14 || &d[0..4] != b"MThd" {
        return Err("non è un file MIDI".into());
    }
    let hlen = u32::from_be_bytes([d[4], d[5], d[6], d[7]]) as usize;
    let format = u16::from_be_bytes([d[8], d[9]]);
    let ppq = u16::from_be_bytes([d[12], d[13]]);
    if ppq & 0x8000 != 0 {
        return Err("tempo in SMPTE non supportato".into());
    }
    if ppq == 0 || format > 1 {
        return Err(format!("formato MIDI {format} non supportato"));
    }
    let mut info = SmfInfo { ppq, tracks: vec![], tempos: vec![], channels: [ChannelUse::default(); 16] };
    let mut i = 8 + hlen;
    while i + 8 <= d.len() {
        let id = &d[i..i + 4];
        let len = u32::from_be_bytes([d[i + 4], d[i + 5], d[i + 6], d[i + 7]]) as usize;
        let body = d.get(i + 8..i + 8 + len).ok_or("traccia troncata")?;
        i += 8 + len;
        if id != b"MTrk" {
            continue;
        }
        scan_track(body, &mut info)?;
        info.tracks.push(body.to_vec());
    }
    if info.tracks.is_empty() {
        return Err("nessuna traccia nel file".into());
    }
    Ok(info)
}

fn scan_track(d: &[u8], info: &mut SmfInfo) -> Result<(), String> {
    let (mut i, mut tick, mut running) = (0usize, 0u32, None::<u8>);
    while i < d.len() {
        tick = tick.saturating_add(read_vlq(d, &mut i)?);
        let mut status = *d.get(i).ok_or("file troncato")?;
        if status < 0x80 {
            status = running.ok_or("evento senza stato")?;
        } else {
            i += 1;
        }
        match status {
            0xFF => {
                let kind = *d.get(i).ok_or("file troncato")?;
                i += 1;
                let len = read_vlq(d, &mut i)? as usize;
                let data = d.get(i..i + len).ok_or("file troncato")?;
                if kind == 0x51 && len == 3 {
                    info.tempos.push((tick, (data[0] as u32) << 16 | (data[1] as u32) << 8 | data[2] as u32));
                }
                i += len;
                running = None;
                if kind == 0x2F {
                    break;
                }
            }
            0xF0 | 0xF7 => {
                let len = read_vlq(d, &mut i)? as usize;
                i += len;
                running = None;
            }
            0x80..=0xEF => {
                let n = if matches!(status & 0xF0, 0xC0 | 0xD0) { 1 } else { 2 };
                if i + n > d.len() {
                    return Err("file troncato".into());
                }
                let c = &mut info.channels[(status & 0x0F) as usize];
                match status & 0xF0 {
                    0x90 | 0x80 => c.notes += (status & 0xF0 == 0x90 && d[i + 1] > 0) as u32,
                    0xC0 => c.programs += 1,
                    0xB0 => c.controls += 1,
                    _ => c.other += 1,
                }
                i += n;
                running = Some(status);
            }
            _ => return Err(format!("evento MIDI non valido ({status:#04x})")),
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- writing

/// Build a standard MIDI file (type 1) driving the show of one song. When the
/// song has MIDI files of the musicians, their tracks are copied as they are
/// and the lights track is added to them (timed on their tempo).
pub fn export_song(song: &Song, settings: &Settings) -> Export {
    let ch = settings.midi_channel.clamp(1, 16) - 1;
    let mut warnings = vec![];

    // the musicians' files that can go in: readable, not on the lights channel,
    // on the same timebase as the first one
    let mut parts: Vec<SmfInfo> = vec![];
    let mut instruments: Vec<String> = vec![];
    for m in &song.midi_files {
        match parse_smf(&m.data) {
            Err(e) => warnings.push(crate::i18n::t(&format!("«{}» escluso: {}", m.name, crate::i18n::t(&e)))),
            Ok(f) if f.channels[ch as usize] != ChannelUse::default() => {
                warnings.push(crate::i18n::t(&format!("«{}» escluso: usa il canale {} delle luci", m.name, ch + 1)))
            }
            Ok(f) => {
                if let Some(first) = parts.first() {
                    if f.ppq != first.ppq || f.tempo() != first.tempo() {
                        warnings.push(crate::i18n::t(&format!("«{}» escluso: tempo o risoluzione diversi dagli altri file MIDI del brano", m.name)));
                        continue;
                    }
                }
                if f.tempo_changes() {
                    warnings.push(crate::i18n::t(&format!("«{}»: il tempo cambia nel file, le luci seguono il tempo iniziale", m.name)));
                }
                parts.push(f);
                let ins = m.instrument.trim();
                if !ins.is_empty() && !instruments.iter().any(|x| x == ins) {
                    instruments.push(ins.to_string());
                }
            }
        }
    }
    let (ppq, us_per_q) = parts.first().map(|f| (f.ppq, f.tempo())).unwrap_or((PPQ, STD_US_PER_Q));
    let ticks = |t: f64| (t.max(0.0) * 1_000_000.0 / us_per_q as f64 * ppq as f64).round() as u32;
    let note_len = (ppq / 4) as u32;
    let mut list = vec![];

    // control track
    let mut t1: Vec<(u32, Vec<u8>)> = vec![];
    let tn = b"Luci";
    let mut tname = vec![0xFF, 0x03];
    vlq(tn.len() as u32, &mut tname);
    tname.extend(tn);
    t1.push((0, tname));
    t1.push((0, vec![0xC0 | ch, song.program & 0x7F]));
    list.push(ExportEvent { time: 0.0, what: format!("Program Change {} (seleziona il brano)", song.program) });
    let note = |t1: &mut Vec<(u32, Vec<u8>)>, at: u32, n: u8| {
        // order: note-on slightly after the program change at tick 0
        t1.push((at, vec![0x90 | ch, n, 100]));
        t1.push((at + note_len, vec![0x80 | ch, n, 0]));
    };
    let first_cue_at_zero = song.cues.first().map(|c| c.time < 0.01).unwrap_or(false);
    if !first_cue_at_zero {
        note(&mut t1, 0, NOTE_PLAY_FROM_START);
        list.push(ExportEvent { time: 0.0, what: format!("Nota {NOTE_PLAY_FROM_START} (avvia lo show)") });
    }
    for (i, c) in song.cues.iter().enumerate().take(MAX_CUE_NOTE as usize + 1) {
        note(&mut t1, ticks(c.time), i as u8);
        list.push(ExportEvent { time: c.time, what: format!("Nota {i} → scena «{}»", c.name) });
    }
    if settings.stop_note_at_end {
        // after the audio, or after the last scene when the scenes go on after it
        let end = song.show_end();
        note(&mut t1, ticks(end), NOTE_STOP);
        list.push(ExportEvent { time: end, what: format!("Nota {NOTE_STOP} (fine show)") });
    }

    let mut chunks: Vec<Vec<u8>> = vec![];
    if parts.is_empty() {
        // tempo track of our own: song name, standard tempo, metre
        let bpb = song.analysis.as_ref().map(|a| a.beats_per_bar).unwrap_or(4);
        let mut t0: Vec<(u32, Vec<u8>)> = vec![];
        let mut name = vec![0xFF, 0x03];
        let nb = song.name.as_bytes();
        vlq(nb.len() as u32, &mut name);
        name.extend(nb);
        t0.push((0, name));
        t0.push((0, vec![0xFF, 0x51, 0x03, (us_per_q >> 16) as u8, (us_per_q >> 8) as u8, us_per_q as u8]));
        t0.push((0, vec![0xFF, 0x58, 0x04, bpb as u8, 2, 24, 8]));
        chunks.push(track_chunk(&mut t0));
    } else {
        // the musicians' tracks first (the first one holds their tempo map), untouched
        for body in parts.iter().flat_map(|f| &f.tracks) {
            let mut c = b"MTrk".to_vec();
            c.extend((body.len() as u32).to_be_bytes());
            c.extend(body);
            chunks.push(c);
        }
    }
    chunks.push(track_chunk(&mut t1));

    let mut out = b"MThd".to_vec();
    out.extend(6u32.to_be_bytes());
    out.extend(1u16.to_be_bytes());
    out.extend((chunks.len().min(u16::MAX as usize) as u16).to_be_bytes());
    out.extend(ppq.to_be_bytes());
    for c in chunks {
        out.extend(c);
    }
    Export { bytes: out, events: list, merged: parts.len(), instruments, warnings }
}

/// Name of the exported file (without extension): "Song - Tastiere e Luci",
/// "Song - Luci" without musicians' files.
pub fn export_name(song: &Song, ex: &Export) -> String {
    let lights = crate::i18n::ts("Luci");
    let and = if crate::i18n::is_english() { "and" } else { "e" };
    let what = match ex.instruments.as_slice() {
        [] => lights.to_string(),
        all => format!("{} {and} {lights}", all.join(", ")),
    };
    let name: String = format!("{} - {what}", song.name.trim())
        .chars()
        .map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c })
        .collect();
    name
}

pub fn note_name(n: u8) -> String {
    const NAMES: [&str; 12] = ["Do", "Do#", "Re", "Re#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"];
    const NAMES_EN: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    let names = if crate::i18n::is_english() { NAMES_EN } else { NAMES };
    format!("{}{}", names[(n % 12) as usize], n as i32 / 12 - 1)
}

// ---------------------------------------------------------------- input

pub struct MidiIn {
    pub conn: Option<midir::MidiInputConnection<()>>,
    pub port_name: String,
    pub error: String,
}

impl MidiIn {
    pub fn new() -> Self {
        MidiIn { conn: None, port_name: String::new(), error: String::new() }
    }
    pub fn ports() -> Vec<String> {
        match midir::MidiInput::new("LightScio scan") {
            Ok(m) => m.ports().iter().filter_map(|p| m.port_name(p).ok()).collect(),
            Err(_) => vec![],
        }
    }
    pub fn connect(&mut self, name: &str, shared: SharedHandle) {
        self.disconnect();
        let mut input = match midir::MidiInput::new("LightScio") {
            Ok(m) => m,
            Err(e) => {
                self.error = format!("MIDI non disponibile: {e}");
                return;
            }
        };
        input.ignore(midir::Ignore::None);
        let ports = input.ports();
        let Some(port) = ports.iter().find(|p| input.port_name(p).ok().as_deref() == Some(name)) else {
            self.error = format!("Porta «{name}» non trovata");
            return;
        };
        let sh = shared.clone();
        match input.connect(
            port,
            "lightscio-in",
            move |_stamp, msg, _| {
                let at = Instant::now();
                crate::live::lock(&sh).handle_midi(msg, at);
            },
            (),
        ) {
            Ok(c) => {
                self.conn = Some(c);
                self.port_name = name.to_string();
                self.error.clear();
                if let Ok(mut s) = shared.lock() {
                    s.log(format!("In ascolto su «{name}»"));
                }
            }
            Err(e) => self.error = format!("Impossibile aprire «{name}»: {e}"),
        }
    }
    pub fn disconnect(&mut self) {
        if let Some(c) = self.conn.take() {
            c.close();
        }
        self.port_name.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(body: &[u8]) -> Vec<u8> {
        let mut c = b"MTrk".to_vec();
        c.extend((body.len() as u32).to_be_bytes());
        c.extend(body);
        c
    }

    /// Like the DAW files of the keyboard player: tempo track + one track with
    /// bank select and program change on `ch` (with running status).
    fn keys_file(ch: u8, us_per_q: u32) -> Vec<u8> {
        let mut f = b"MThd".to_vec();
        f.extend(6u32.to_be_bytes());
        f.extend(1u16.to_be_bytes());
        f.extend(2u16.to_be_bytes());
        f.extend(480u16.to_be_bytes());
        let t = us_per_q.to_be_bytes();
        f.extend(chunk(&[0, 0xFF, 0x51, 3, t[1], t[2], t[3], 0, 0xFF, 0x58, 4, 4, 2, 24, 8, 0, 0xFF, 0x2F, 0]));
        let b = 0xB0 | (ch - 1);
        let pc = 0xC0 | (ch - 1);
        // CC0 63, CC32 0 (running status), PC 5; 2 quarters later PC 9
        f.extend(chunk(&[0, b, 0, 63, 0, 32, 0, 0, pc, 5, 0x87, 0x40, pc, 9, 0, 0xFF, 0x2F, 0]));
        f
    }

    fn song(files: Vec<Vec<u8>>) -> Song {
        let mut s = Song::new("t", 3);
        s.cues.push(Cue::blank(0.0, "a"));
        s.cues.push(Cue::blank(2.0, "b"));
        s.midi_files = files.into_iter().enumerate().map(|(i, data)| MidiAttachment { instrument: default_instrument(), name: format!("k{i}.mid"), data }).collect();
        s
    }

    /// Ticks of the note-ons of the last track (the lights).
    fn light_notes(bytes: &[u8]) -> Vec<(u32, u8)> {
        let f = parse_smf(bytes).unwrap();
        let d = f.tracks.last().unwrap();
        let (mut i, mut tick, mut out) = (0, 0, vec![]);
        while i < d.len() {
            tick += read_vlq(d, &mut i).unwrap();
            let st = d[i];
            i += 1;
            match st {
                0xFF => {
                    i += 1;
                    let l = read_vlq(d, &mut i).unwrap() as usize;
                    i += l;
                }
                _ if st & 0xF0 == 0xC0 => i += 1,
                _ => {
                    if st & 0xF0 == 0x90 {
                        out.push((tick, d[i]));
                    }
                    i += 2;
                }
            }
        }
        out
    }

    #[test]
    fn without_files_the_standard_timebase() {
        let ex = export_song(&song(vec![]), &Settings::default());
        let f = parse_smf(&ex.bytes).unwrap();
        assert_eq!((f.ppq, f.tempo(), f.tracks.len(), ex.merged), (480, STD_US_PER_Q, 2, 0));
        // 2 s at 120 BPM = 4 quarters
        assert_eq!(light_notes(&ex.bytes), vec![(0, 0), (1920, 1), (light_notes(&ex.bytes)[2].0, NOTE_STOP)]);
    }

    #[test]
    fn keyboard_tracks_are_copied_and_lights_added() {
        let keys = keys_file(1, STD_US_PER_Q);
        let ex = export_song(&song(vec![keys.clone()]), &Settings::default());
        assert!(ex.warnings.is_empty(), "{:?}", ex.warnings);
        assert_eq!(ex.merged, 1);
        let f = parse_smf(&ex.bytes).unwrap();
        let k = parse_smf(&keys).unwrap();
        assert_eq!(f.tracks.len(), 3);
        assert_eq!(&f.tracks[..2], &k.tracks[..]);
        assert_eq!(f.channels[0], ChannelUse { programs: 2, controls: 2, ..Default::default() });
        assert_eq!(f.channels[15].programs, 1);
        assert_eq!(f.used_channels(), vec![1, 16]);
        assert_eq!(light_notes(&ex.bytes)[1], (1920, 1));
    }

    #[test]
    fn lights_follow_the_tempo_of_the_keyboard_file() {
        // 100 BPM: 2 s = 3.333 quarters = 1600 ticks
        let ex = export_song(&song(vec![keys_file(1, 600_000)]), &Settings::default());
        assert_eq!(ex.merged, 1);
        assert_eq!(parse_smf(&ex.bytes).unwrap().tempo(), 600_000);
        assert_eq!(light_notes(&ex.bytes)[1], (1600, 1));
    }

    #[test]
    fn a_file_on_the_lights_channel_is_left_out() {
        let ex = export_song(&song(vec![keys_file(16, STD_US_PER_Q), keys_file(2, STD_US_PER_Q), b"junk".to_vec()]), &Settings::default());
        assert_eq!(ex.merged, 1);
        assert_eq!(ex.warnings.len(), 2);
        assert_eq!(parse_smf(&ex.bytes).unwrap().used_channels(), vec![2, 16]);
    }

    #[test]
    fn file_name_tells_the_instruments() {
        let mut s = song(vec![keys_file(1, STD_US_PER_Q)]);
        s.name = "Africa".into();
        assert_eq!(export_name(&s, &export_song(&s, &Settings::default())), "Africa - Tastiere e Luci");
        s.midi_files.push(MidiAttachment { instrument: "Chitarra".into(), name: "g.mid".into(), data: keys_file(2, STD_US_PER_Q) });
        assert_eq!(export_name(&s, &export_song(&s, &Settings::default())), "Africa - Tastiere, Chitarra e Luci");
        s.midi_files.clear();
        assert_eq!(export_name(&s, &export_song(&s, &Settings::default())), "Africa - Luci");
    }

    #[test]
    fn attachments_survive_the_project_file() {
        let s = song(vec![keys_file(1, STD_US_PER_Q)]);
        let back: Song = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.midi_files, s.midi_files);
    }
}
