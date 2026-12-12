//! Background work: loading and analysing songs, asking Claude Code for a show,
//! reading / updating the fixture library. The window polls the results.

use crate::analysis::{self, AnalysisOut, LoadOutput, Progress, ProgressHandle};
use crate::app::*;
use crate::autoshow;
use crate::i18n::{t, ts};
use crate::model::*;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Label (start) of the jobs that only mix the audio again.
pub(crate) const REMIX: &str = "Aggiorno l'ascolto di";

pub enum JobResult {
    Loaded {
        song: usize,
        analyze: bool,
        /// Only a new mix after a track was muted: playback goes on.
        remix: bool,
        /// Muted tracks the mix was made with.
        muted: Vec<bool>,
        out: Result<Box<LoadOutput>, String>,
    },
    Claude {
        song: usize,
        out: Result<(Vec<Cue>, Vec<Hit>), String>,
    },
}

pub struct Job {
    pub label: String,
    pub progress: ProgressHandle,
    pub rx: Receiver<JobResult>,
    pub started: Instant,
}

impl App {
    /// Read the fixture library and, depending on `mode`, check / download a newer one.
    pub fn start_ofl(&mut self, mode: crate::ofl::Update, manual: bool) {
        if self.ofl_rx.is_some() {
            return;
        }
        self.ofl_error = None;
        self.ofl_manual = manual;
        self.ofl_rx = Some(crate::ofl::spawn(mode, self.ofl_progress.clone()));
    }

    pub fn poll_ofl(&mut self) {
        use crate::ofl::Msg;
        let Some(rx) = &self.ofl_rx else { return };
        let mut msgs: Vec<Msg> = vec![];
        let mut gone = false;
        loop {
            match rx.try_recv() {
                Ok(m) => msgs.push(m),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    gone = true;
                    break;
                }
            }
        }
        for m in msgs {
            match m {
                Msg::Busy(s) => self.ofl_busy = Some(s),
                Msg::Loaded(list, info) => {
                    self.ofl = list;
                    self.ofl_info = Some(info);
                }
                Msg::Updated(list, info) => {
                    self.gobos.clear();
                    self.ofl = list;
                    self.ofl_cache.clear();
                    self.status = t(&format!(
                        "Libreria fixture aggiornata: {} modelli (versione del {}).",
                        self.ofl.len(),
                        info.day()
                    ));
                    self.ofl_info = Some(info);
                }
                Msg::UpToDate(info) => {
                    if self.ofl_manual {
                        self.status = t(&format!(
                            "La libreria fixture è già aggiornata (versione del {}).",
                            info.day()
                        ));
                    }
                    self.ofl_info = Some(info);
                }
                Msg::Failed(e) => {
                    if self.ofl_manual {
                        self.status = t(&format!("Libreria fixture: {e}"));
                    }
                    self.ofl_error = Some(e);
                }
                Msg::Done => {
                    self.ofl_rx = None;
                    self.ofl_busy = None;
                    break;
                }
            }
        }
        // the worker ended without saying Done (it panicked): do not stay "busy" forever
        if gone && self.ofl_rx.is_some() {
            self.ofl_rx = None;
            self.ofl_busy = None;
            self.ofl_error = Some(ts("il processo si è interrotto in modo imprevisto").into());
        }
    }

    pub fn job_running(&self, label_prefix: &str) -> bool {
        self.jobs.iter().any(|j| j.label.starts_with(label_prefix))
    }

    pub fn start_load(&mut self, song: usize, analyze: bool) {
        self.spawn_load(song, analyze, false);
    }

    /// A track was muted or unmuted: mix the preview audio again in the
    /// background (only if it is in memory; otherwise the next load does it).
    pub fn start_remix(&mut self, song: usize) {
        if self.audio_for != Some(song) {
            return;
        }
        // a mix asked before is out of date
        self.jobs.retain(|j| !j.label.starts_with(REMIX));
        self.spawn_load(song, false, true);
    }

    fn spawn_load(&mut self, song: usize, analyze: bool, remix: bool) {
        if self.project.settings.rack_mode() {
            self.status = ts("Modalità rack: l'audio non si carica né si analizza su questo computer (si toglie nella scheda Live)").into();
            return;
        }
        let Some(s) = self.project.songs.get(song) else {
            return;
        };
        if s.tracks.is_empty() {
            self.status = ts("Aggiungi prima le tracce audio del brano").into();
            return;
        }
        let tracks = s.tracks.clone();
        let muted: Vec<bool> = tracks.iter().map(|t| t.muted).collect();
        let bpb = self.bpb_for_analysis;
        let progress: ProgressHandle = Arc::new(Mutex::new(Progress::default()));
        let p2 = progress.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let out = analysis::load_song(&tracks, analyze, bpb, &p2).map(Box::new);
            let _ = tx.send(JobResult::Loaded { song, analyze, remix, muted, out });
        });
        let label = if remix {
            format!("{REMIX} «{}»", s.name)
        } else if analyze {
            format!("Analisi di «{}»", s.name)
        } else {
            format!("Carico l'audio di «{}»", s.name)
        };
        self.jobs.push(Job {
            label,
            progress,
            rx,
            started: Instant::now(),
        });
    }

    pub fn start_claude(&mut self, song: usize) {
        let Some(s) = self.project.songs.get(song) else {
            return;
        };
        if s.analysis.is_none() {
            self.status = ts("Analizza prima il brano").into();
            return;
        }
        let prompt = autoshow::claude_prompt(s, &self.project, &self.catalog);
        let cmd = self.project.settings.claude_command.clone();
        let song_copy = s.clone();
        let layout = autoshow::Layout::of(&self.project, &self.catalog);
        let progress: ProgressHandle = Arc::new(Mutex::new(Progress {
            frac: 0.0,
            msg: ts("Claude Code sta progettando lo show…").into(),
        }));
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let out = autoshow::run_claude(&cmd, &prompt)
                .and_then(|text| autoshow::parse_claude(&text, &song_copy, &layout));
            let _ = tx.send(JobResult::Claude { song, out });
        });
        self.jobs.push(Job {
            label: format!("Claude per «{}»", s.name),
            progress,
            rx,
            started: Instant::now(),
        });
    }

    pub fn poll_jobs(&mut self) {
        let mut done = vec![];
        for (i, j) in self.jobs.iter().enumerate() {
            match j.rx.try_recv() {
                Ok(r) => done.push((i, Some(r))),
                // the worker thread ended without a result (it panicked)
                Err(mpsc::TryRecvError::Disconnected) => done.push((i, None)),
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        for (i, r) in done.into_iter().rev() {
            let job = self.jobs.remove(i);
            let Some(r) = r else {
                self.pending_play = None;
                self.status = t(&format!("«{}» si è interrotto in modo imprevisto", job.label));
                continue;
            };
            match r {
                JobResult::Loaded { song, .. } if song >= self.project.songs.len() => {}
                JobResult::Loaded { song, analyze, remix, muted, out } => match out {
                    Ok(o) => {
                        if o.audio.data.is_empty() {
                            self.status = crate::i18n::t(&format!(
                                "Nessuna traccia audio leggibile (i file sono stati spostati o rinominati?): {}",
                                o.errors.join("; ")
                            ));
                        } else if !o.errors.is_empty() {
                            self.status =
                                crate::i18n::t(&format!("Alcune tracce non lette: {}", o.errors.join("; ")));
                        }
                        self.waves.insert(song, o.peaks);
                        if remix {
                            if self.audio_for == Some(song) {
                                self.player.replace_buffer(o.audio);
                            }
                        } else if song == self.song {
                            self.player.set_buffer(Some(o.audio));
                            self.audio_for = Some(song);
                            if let Some((from, until)) = self.pending_play.take() {
                                self.play_range(from, until);
                            }
                        }
                        // tracks muted or unmuted while the audio was being read
                        let now: Option<Vec<bool>> = self.project.songs.get(song).map(|s| s.tracks.iter().map(|t| t.muted).collect());
                        if now.is_some_and(|n| n != muted) {
                            self.start_remix(song);
                        }
                        if analyze {
                            if let Some(a) = o.analysis {
                                let auto_show = self
                                    .project
                                    .songs
                                    .get(song)
                                    .map(|s| s.cues.is_empty())
                                    .unwrap_or(false);
                                if let Some(s) = self.project.songs.get_mut(song) {
                                    apply_analysis(s, a);
                                }
                                let layout = autoshow::Layout::of(&self.project, &self.catalog);
                                if auto_show {
                                    if let Some(s) = self.project.songs.get_mut(song) {
                                        let (c, h) = autoshow::generate(s, &layout);
                                        s.cues = c;
                                        s.hits = h;
                                    }
                                }
                                if o.errors.is_empty() {
                                    let s = &self.project.songs[song];
                                    let a = s.analysis.as_ref().unwrap();
                                    self.status = crate::i18n::t(&format!(
                                        "Analisi completata: {:.1} BPM, {} parti, {} stacchi/accenti — {}",
                                        a.bpm,
                                        s.sections.len(),
                                        a.accents.len() + a.stops.len(),
                                        a.character
                                    ));
                                }
                            }
                        } else if remix {
                            if o.errors.is_empty() {
                                self.status = ts("Ascolto aggiornato").into();
                            }
                        } else if o.errors.is_empty() {
                            self.status = ts("Audio pronto per l'anteprima").into();
                        }
                    }
                    Err(e) => {
                        self.pending_play = None;
                        self.status = crate::i18n::t(&format!("Errore: {e}"));
                    }
                },
                JobResult::Claude { song, .. } if song >= self.project.songs.len() => {}
                JobResult::Claude { song, out } => match out {
                    Ok((c, h)) => {
                        // the result belongs to the song it was asked for: show that one
                        self.select_song(song);
                        self.push_undo();
                        if let Some(s) = self.project.songs.get_mut(song) {
                            let n = c.len();
                            s.cues = c;
                            s.hits = h;
                            self.status = crate::i18n::t(&format!("Claude ha creato lo show: {n} scene. Puoi modificarlo nella scheda Show (Annulla per tornare indietro)."));
                        }
                        self.sel = Sel::None;
                    }
                    Err(e) => self.status = crate::i18n::t(&format!("Claude Code: {e}")),
                },
            }
        }
    }

}

pub fn apply_analysis(s: &mut Song, a: AnalysisOut) {
    for (t, env) in s.tracks.iter_mut().zip(a.track_envs) {
        t.env = env;
    }
    // a new analysis keeps the "free tempo" choice of the song
    let free_time = s.analysis.as_ref().map(|x| x.free_time).unwrap_or(false);
    s.analysis = Some(Analysis { free_time, ..a.analysis });
    s.sections = a.sections;
    s.sort();
}

