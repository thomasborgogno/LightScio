//! "Brani e analisi" tab: songs, multitrack import and analysis results.

use crate::app::*;
use crate::i18n::{t, ts};
use crate::model::*;
use egui::{Color32, RichText};

pub enum SecAct {
    Play(f64, f64),
    Merge(usize),
    SplitAt(f64),
}

/// The colours of the generated show: automatic (from the character of the song), all cold,
/// all warm... It is used by the next generation.
pub fn mood_combo(ui: &mut egui::Ui, song: &mut Song, id: &str) {
    let shown = if song.mood == ColorMood::Auto {
        t(&format!("Secondo il mood del brano ({})", crate::autoshow::auto_mood(song.analysis.as_ref()).label().to_lowercase()))
    } else {
        song.mood.label().to_string()
    };
    ui.label(ts("Colori"));
    egui::ComboBox::from_id_salt(id).selected_text(shown).show_ui(ui, |ui| {
        for m in ColorMood::ALL {
            ui.selectable_value(&mut song.mood, m, m.label());
        }
    })
    .response
    .on_hover_text(ts("Colori dello show generato: misti (tavolozze diverse per le parti), oppure tutto il brano sui toni freddi, sui toni caldi… «Secondo il mood» sceglie una famiglia in base al carattere del brano. Vale dalla prossima generazione."));
}

impl App {
    pub fn section_action(&mut self, a: SecAct) {
        match a {
            SecAct::Play(from, until) => self.play_range(from, Some(until)),
            other => {
                self.push_undo();
                let Some(s) = self.cur_song_mut() else { return };
                let Some(an) = s.analysis.clone() else { return };
                let bar = an.bar_len().max(0.1);
                let snap_bar = |t: f64| an.snap_bar(t);
                match other {
                    SecAct::Merge(i) => {
                        if i + 1 < s.sections.len() {
                            let end = s.sections[i + 1].end;
                            s.sections[i].end = end;
                            s.sections.remove(i + 1);
                        }
                    }
                    SecAct::SplitAt(t) => {
                        let t = snap_bar(t);
                        if let Some(i) = s.section_at(t) {
                            let sec = s.sections[i].clone();
                            if t - sec.start >= bar * 0.99 && sec.end - t >= bar * 0.99 {
                                s.sections[i].end = t;
                                let mut n = sec.clone();
                                n.start = t;
                                n.label = crate::i18n::t(&format!("{} (b)", sec.label));
                                s.sections.insert(i + 1, n);
                            }
                        }
                    }
                    _ => {}
                }
                self.status = ts("Parti aggiornate (Annulla nella scheda Show per tornare indietro). Rigenera lo show per adattare le luci.").into();
            }
        }
    }

    fn pick_tracks() -> Vec<TrackInfo> {
        let files = rfd::FileDialog::new()
            .set_title(ts("Scegli le tracce separate del brano (MP3, WAV, FLAC, OGG)"))
            .add_filter(ts("Audio"), &["mp3", "wav", "flac", "ogg"])
            .pick_files()
            .unwrap_or_default();
        files
            .into_iter()
            .map(|p| {
                let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                TrackInfo { path: p.display().to_string(), role: TrackRole::guess(&name), name, env: vec![], hidden: false, muted: false }
            })
            .collect()
    }

    pub fn ui_songs(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("songs").default_width(260.0).resizable(true).show(ctx, |ui| {
            ui.heading(ts("Scaletta"));
            ui.label(RichText::new(ts("Il numero è il Program Change MIDI che seleziona il brano dal vivo.")).size(11.0).color(Color32::GRAY));
            let mut pick = None;
            let mut mv: Option<(usize, usize)> = None;
            let n = self.project.songs.len();
            for (i, s) in self.project.songs.iter().enumerate() {
                ui.horizontal(|ui| {
                    let state = if s.analysis.is_some() { "✔" } else { "…" };
                    if ui.selectable_label(i == self.song, format!("{:>3}  {}  {}", s.program, s.name, state)).clicked() {
                        pick = Some(i);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if i + 1 < n && ui.small_button("↓").clicked() {
                            mv = Some((i, i + 1));
                        }
                        if i > 0 && ui.small_button("↑").clicked() {
                            mv = Some((i, i - 1));
                        }
                    });
                });
            }
            if let Some((a, b)) = mv {
                self.project.songs.swap(a, b);
                if self.song == a {
                    self.song = b;
                } else if self.song == b {
                    self.song = a;
                }
                // undo steps and running jobs refer to songs by position
                self.undo.clear();
                self.invalidate_jobs();
                self.reset_audio();
                self.sync_transport_song();
            }
            if let Some(i) = pick {
                self.select_song(i);
            }
            ui.separator();
            if ui.button(RichText::new(ts("➕ Nuovo brano dalle tracce…")).strong()).clicked() {
                let tracks = Self::pick_tracks();
                if !tracks.is_empty() {
                    let prog = (0..128u8).find(|p| !self.project.songs.iter().any(|s| s.program == *p)).unwrap_or(0);
                    let name = std::path::Path::new(&tracks[0].path)
                        .parent()
                        .and_then(|p| p.file_name())
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| crate::i18n::t(&format!("Brano {}", self.project.songs.len() + 1)));
                    let mut s = Song::new(&name, prog);
                    s.tracks = tracks;
                    self.project.songs.push(s);
                    let i = self.project.songs.len() - 1;
                    self.select_song(i);
                    self.start_load(i, true);
                }
            }
            if ui.button(ts("➕ Brano vuoto")).clicked() {
                let prog = (0..128u8).find(|p| !self.project.songs.iter().any(|s| s.program == *p)).unwrap_or(0);
                self.project.songs.push(Song::new(&crate::i18n::t(&format!("Brano {}", self.project.songs.len() + 1)), prog));
                let i = self.project.songs.len() - 1;
                self.select_song(i);
            }
            if !self.project.songs.is_empty() && ui.button(ts("🗑 Elimina il brano selezionato")).clicked() {
                self.confirm_delete_song = Some(self.song);
            }
        });
        self.ui_confirm_delete_song(ctx);

        egui::CentralPanel::default().show(ctx, |ui| {
            let busy = self.job_running("Analisi") || self.job_running("Carico");
            let si = self.song;
            let Some(song) = self.project.songs.get_mut(si) else {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new(ts("Aggiungi un brano: scegli tutte le tracce separate (batteria, basso, chitarre, tastiere, voci, click…) della stessa canzone.")).size(15.0));
                });
                return;
            };
            let mut analyze = false;
            let mut add = false;
            let mut tracks_changed = false;
            let mut relink = false;
            let mut mute_changed = false;
            let mut gen_rules = false;
            let mut gen_claude = false;
            ui.horizontal(|ui| {
                ui.label(ts("Titolo"));
                ui.add(egui::TextEdit::singleline(&mut song.name).desired_width(240.0));
                ui.label(ts("Program Change"));
                ui.add(egui::DragValue::new(&mut song.program).range(0..=127));
                ui.separator();
                if ui.button(ts("➕ Aggiungi tracce…")).clicked() {
                    add = true;
                }
                ui.label(ts("Battiti per battuta"));
                ui.add(egui::DragValue::new(&mut self.bpb_for_analysis).range(2..=12));
                if ui
                    .add_enabled(!busy && !song.tracks.is_empty(), egui::Button::new(RichText::new(ts("🔍 Analizza il brano")).strong()))
                    .on_hover_text(ts("Riconosce tempo, battute, parti (intro, strofa, ritornello…), intensità, colpi di batteria e stacchi"))
                    .clicked()
                {
                    analyze = true;
                }
                if busy {
                    ui.spinner();
                }
                ui.separator();
                let has = song.analysis.is_some();
                mood_combo(ui, song, "mood_songs");
                if ui.add_enabled(has, egui::Button::new(ts("✨ Genera lo show (regole)"))).clicked() {
                    gen_rules = true;
                }
                if ui
                    .add_enabled(has, egui::Button::new(ts("🤖 Genera con Claude Code")))
                    .on_hover_text(ts("Usa Claude Code installato sul computer per progettare lo show"))
                    .clicked()
                {
                    gen_claude = true;
                }
                ui.label(RichText::new(crate::i18n::t(&format!("{} scene · {} colpi", song.cues.len(), song.hits.len()))).color(Color32::GRAY));
            });
            let mut midi_act = MidiAct::None;
            let mut divider_x = 0.0;
            let row = ui.horizontal_top(|ui| {
                let left = (ui.available_width() * 0.62).max(300.0);
                ui.vertical(|ui| {
                    ui.set_width(left);
                    egui::CollapsingHeader::new(t(&format!("Tracce ({})", song.tracks.len()))).id_salt("tracks_box").default_open(song.analysis.is_none()).show(ui, |ui| {
                        ui.label(
                            RichText::new(ts("Indica cosa suona ogni traccia: la batteria guida colpi e stacchi, il click (se c'è) dà il tempo esatto. L'occhio mostra o nasconde la traccia negli editor, l'altoparlante la fa sentire o no nell'anteprima."))
                                .size(11.0)
                                .color(Color32::GRAY),
                        );
                        let mut remove = None;
                        egui::Grid::new("tracks").num_columns(5).striped(true).show(ui, |ui| {
                            for (i, t) in song.tracks.iter_mut().enumerate() {
                                ui.horizontal(|ui| mute_changed |= crate::ui::lanes::track_toggles(ui, t));
                                ui.label(RichText::new(&t.name).color(crate::ui::lanes::role_color(t.role)));
                                egui::ComboBox::from_id_salt(("role", i)).selected_text(t.role.label()).show_ui(ui, |ui| {
                                    for r in TrackRole::ALL {
                                        ui.selectable_value(&mut t.role, r, r.label());
                                    }
                                });
                                let p: String = if t.path.starts_with("demo:") { "(traccia sintetica della demo)".into() } else { t.path.clone() };
                                let ok = crate::relink::track_available(&t.path);
                                let l = ui.label(RichText::new(p).size(10.5).color(if ok { Color32::GRAY } else { Color32::from_rgb(230, 110, 90) }));
                                if !ok {
                                    l.on_hover_text(ts("File non trovato su questo computer: usa «Ricollega tracce»"));
                                }
                                if ui.small_button("×").on_hover_text(ts("Togli la traccia")).clicked() {
                                    remove = Some(i);
                                }
                                ui.end_row();
                            }
                        });
                        if let Some(i) = remove {
                            song.tracks.remove(i);
                            tracks_changed = true;
                        }
                        if ui
                            .button(ts("🔗 Ricollega tracce…"))
                            .on_hover_text(ts("Indica la nuova cartella degli MP3 dopo aver spostato il progetto su un altro computer"))
                            .clicked()
                        {
                            relink = true;
                        }
                        ui.horizontal(|ui| {
                            ui.label(ts("Comando di Claude Code"));
                            ui.add(egui::TextEdit::singleline(&mut self.project.settings.claude_command).desired_width(200.0));
                        });
                    });
                });
                // a line only as tall as the row (a separator would take all the height)
                ui.add_space(6.0);
                divider_x = ui.cursor().left();
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    midi_act = midi_files_box(ui, song, self.project.settings.midi_channel);
                });
            });
            let r = row.response.rect;
            ui.painter().vline(divider_x, r.y_range(), ui.visuals().widgets.noninteractive.bg_stroke);
            ui.separator();
            if self.project.songs[si].analysis.is_some() {
                self.analysis_editor(ui);
            } else {
                ui.label(ts("Il brano non è ancora stato analizzato: premi «Analizza il brano»."));
            }
            if add {
                let t = Self::pick_tracks();
                if let Some(s) = self.project.songs.get_mut(si) {
                    s.tracks.extend(t);
                    tracks_changed = true;
                }
            }
            // the audio in memory and the waveforms follow the tracks of the song
            if tracks_changed {
                self.invalidate_jobs();
                self.reset_audio();
            }
            // keyboard: Space = play/pause, Ctrl+Z = undo
            if ui.ctx().memory(|m| m.focused().is_none()) {
                let (space, undo) = ui.ctx().input(|i| (i.key_pressed(egui::Key::Space), i.modifiers.command && i.key_pressed(egui::Key::Z)));
                if space {
                    if self.is_playing() {
                        self.pause()
                    } else {
                        self.play()
                    }
                }
                if undo {
                    self.do_undo();
                    self.ed.sel = None;
                }
            }
            if relink {
                self.relink_dialog();
            }
            self.apply_midi_act(si, midi_act);
            if mute_changed {
                self.start_remix(si);
            }
            if analyze {
                self.start_load(si, true);
            }
            if gen_rules {
                self.regenerate_rules();
            }
            if gen_claude {
                self.start_claude(si);
            }
        });
    }
}
impl App {
    /// Deleting a song also deletes its analysis, scenes and hits: ask first.
    fn ui_confirm_delete_song(&mut self, ctx: &egui::Context) {
        let Some(i) = self.confirm_delete_song else { return };
        let Some(name) = self.project.songs.get(i).map(|s| s.name.clone()) else {
            self.confirm_delete_song = None;
            return;
        };
        let (mut yes, mut no) = (false, false);
        egui::Window::new(ts("Elimina il brano"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(t(&format!("Eliminare «{}»? Si perdono analisi, scene e colpi del brano.", name)));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    yes = ui.button(RichText::new(ts("🗑 Elimina")).strong()).clicked();
                    no = ui.button(ts("Annulla")).clicked();
                });
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            no = true;
        }
        if yes {
            self.stop();
            self.project.songs.remove(i);
            self.undo.clear();
            self.invalidate_jobs();
            self.reset_audio();
            self.song = 0;
            self.sync_transport_song();
        }
        if yes || no {
            self.confirm_delete_song = None;
        }
    }
}

/// What the user asked for in the list of the song's MIDI files.
enum MidiAct {
    None,
    Add,
    Replace(usize),
    Remove(usize),
}

/// The MIDI files of the musicians added to the song (e.g. the keyboard patch
/// changes): they are saved in the project and merged with the lights on export.
fn midi_files_box(ui: &mut egui::Ui, song: &mut Song, light_ch: u8) -> MidiAct {
    let mut act = MidiAct::None;
    // the channel the lights are exported on ("all" exports on channel 1)
    let light_ch = light_ch.clamp(1, 16);
    egui::CollapsingHeader::new(t(&format!("File MIDI dei musicisti ({})", song.midi_files.len())))
        .id_salt("midi_box")
        .default_open(song.analysis.is_none() || !song.midi_files.is_empty())
        .show(ui, |ui| {
            ui.label(
                RichText::new(t(&format!(
                    "Es. i cambi suono della tastiera: restano nel progetto e vengono uniti alla traccia delle luci (canale {light_ch}) in «Esporta MIDI» della scheda Show."
                )))
                .size(11.0)
                .color(Color32::GRAY),
            );
            for (i, m) in song.midi_files.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut m.instrument).desired_width(90.0).hint_text(ts("Strumento")))
                        .on_hover_text(ts("Lo strumento per cui è il file: va nel nome del MIDI esportato (es. «Brano - Tastiere e Luci»)"));
                    ui.label(RichText::new(&m.name).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("×").on_hover_text(ts("Togli il file MIDI dal brano")).clicked() {
                            act = MidiAct::Remove(i);
                        }
                        if ui.small_button("⟳").on_hover_text(ts("Sostituisci con una versione aggiornata del file")).clicked() {
                            act = MidiAct::Replace(i);
                        }
                    });
                });
                let warn = Color32::from_rgb(255, 140, 80);
                match crate::midi::parse_smf(&m.data) {
                    Err(e) => {
                        ui.label(RichText::new(t(&e)).size(11.0).color(warn));
                    }
                    Ok(f) => {
                        let used = f.used_channels();
                        if used.is_empty() {
                            ui.label(RichText::new(ts("nessun evento sui canali MIDI")).size(11.0).color(warn));
                        }
                        for c in used {
                            let u = f.channels[c as usize - 1];
                            let mut what = vec![];
                            if u.programs > 0 {
                                what.push(format!("{} PC", u.programs));
                            }
                            if u.controls > 0 {
                                what.push(format!("{} CC", u.controls));
                            }
                            if u.notes > 0 {
                                what.push(t(&format!("{} note", u.notes)));
                            }
                            if u.other > 0 {
                                what.push(t(&format!("{} altri", u.other)));
                            }
                            let line = t(&format!("Canale {c}: {}", what.join(" · ")));
                            if c == light_ch {
                                ui.label(RichText::new(t(&format!("{line} ⚠ è il canale delle luci: escluso dall'export"))).size(11.0).color(warn));
                            } else {
                                ui.label(RichText::new(line).size(11.0));
                            }
                        }
                        let mut info = t(&format!("{:.0} BPM · {} PPQ · {} tracce", f.bpm(), f.ppq, f.tracks.len()));
                        if f.tempo_changes() {
                            info = t(&format!("{info} · il tempo cambia: le luci seguono quello iniziale"));
                        }
                        ui.label(RichText::new(info).size(10.5).color(Color32::GRAY));
                    }
                }
                ui.add_space(4.0);
            }
            if ui.button(ts("➕ Aggiungi file MIDI…")).clicked() {
                act = MidiAct::Add;
            }
        });
    act
}

impl App {
    fn apply_midi_act(&mut self, si: usize, act: MidiAct) {
        let pick = || {
            let p = rfd::FileDialog::new().set_title(ts("Scegli il file MIDI del musicista")).add_filter(ts("MIDI"), &["mid", "midi"]).pick_file()?;
            let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            Some(
                std::fs::read(&p)
                    .map_err(|e| t(&format!("Impossibile aprire {}: {e}", p.display())))
                    .and_then(|data| match crate::midi::parse_smf(&data) {
                        Ok(_) => Ok(MidiAttachment { instrument: default_instrument(), name: name.clone(), data }),
                        Err(e) => Err(t(&format!("«{name}» non è utilizzabile: {}", t(&e)))),
                    }),
            )
        };
        let (at, replace) = match act {
            MidiAct::None => return,
            MidiAct::Remove(i) => {
                if let Some(s) = self.project.songs.get_mut(si) {
                    if i < s.midi_files.len() {
                        s.midi_files.remove(i);
                    }
                }
                return;
            }
            MidiAct::Add => (usize::MAX, false),
            MidiAct::Replace(i) => (i, true),
        };
        let Some(res) = pick() else { return };
        match res {
            Err(e) => self.status = e,
            Ok(m) => {
                let Some(s) = self.project.songs.get_mut(si) else { return };
                self.status = t(&format!("File MIDI «{}» aggiunto al brano", m.name));
                match s.midi_files.get_mut(at) {
                    // the new version of the file is for the same instrument
                    Some(old) if replace => *old = MidiAttachment { instrument: old.instrument.clone(), ..m },
                    _ => s.midi_files.push(m),
                }
            }
        }
    }
}
