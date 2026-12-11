<img src="docs/icon.png" alt="LightSciò icon" width="128" align="right">

# LightSciò

**Build a custom light show from your band's multitrack backing tracks, preview it on your computer, and run it live — synced by MIDI from your backing-track player — through a cheap USB-DMX interface.**

LightSciò is a desktop app for Windows and macOS, written in Rust with [egui](https://github.com/emilk/egui). The interface is available in Italian and English.

![LightSciò — Show editor: 2.5D stage preview, song parts, scenes, hits and multitrack waveforms](docs/screenshot.png)

---

## How it works

1. **Lights and stage** — pick your fixtures from a built-in set of generic profiles, from the Open Fixture Library (downloaded and kept up to date automatically; search, favourites) or from your own **local library**, and define custom fixtures channel by channel. Place them on a top-down stage plan (multi-selection, box selection, align / distribute / mirror), patch DMX addresses (a drag-and-drop view of the 512 channels is included), and see the rig in a 2.5D view from the audience.
   - **Local library:** *Importa…* copies fixtures in Open Fixture Library JSON format (a single fixture file, or an OFL export with several) into a folder of the program, available to every project.
   - **Replace the model of lights already on stage** (e.g. once you have the complete fixture file): the show stays the same, and the channels set by hand in the scenes move to the equivalent channels of the new model.
   - **Custom groups:** the lights are programmed by group. The eight default groups can be renamed and you can create your own (e.g. *Wash dietro* and *Spot dietro*); every group has a *type* that tells the automatic generators and the hits how to use it.
   - **Moving-head positions (🎯):** named positions valid for the whole show ("Singer", "Guitarist", an "X" in the air…). Click on the 2.5D stage to aim the selected heads (floor point at a chosen height, or the backdrop), then fine-tune pan and tilt by hand, or set the point by numbers (right/left, depth, height in meters: the heads follow; heads on different points move together). The 2D plan shows where every saved position points (the one open highlighted, with its heads); the 2.5D stage shows only the open one. Every aim remembers the point on stage it falls on (also after fine-tuning; not when it points in the air), so when a head is moved on stage its positions point again at the same places. Scenes recall a position per group; the automatic generators never use them.
   - **Mounting of the moving heads:** where a head points at the centre of its pan depends on how it is mounted (with the display towards the audience to hide the cables, it usually points to one side). *Centro del pan* (towards the audience / right / back / left, seen from the audience) and *Inverti pan / tilt* tell the program; the show, the preview and the saved positions keep speaking of directions on stage, and only the DMX output turns them into the head's own pan and tilt, away from the end stops of the pan. *🧭 Trova orientamento…* finds them out: the selected heads light up at the centre of their pan, then a quarter turned, and you click where they point.
   - **Heads that jerk on the fine channels:** some moving heads move badly on the fine pan or tilt channel (slow movements jerk). In the model of the light (*✏ Modifica* for a model of the project) *Non usare il canale fine* (Pan / Tilt) leaves that fine channel at 0: only the normal channel gives the position, rounded to the nearest step.
   - **Channels (🎚):** one fader per DMX channel of the selected lights, with flash buttons (live programmer).
   - **Beams in the preview:** the 2.5D view draws each kind of light differently. Moving washes have wide, soft beams with no edges and leave a soft pool of light on the floor. Moving spots have sharp-edged beams that carry further and leave a disc with a sharp edge. PARs, beams and the other lights keep a plain cone with a brighter core.
   - **Gobos in the preview:** when a channel (a fader, a channel set by hand in a scene, or the scene's *Gobo*) selects a gobo slot of the fixture, the 2.5D view projects that gobo's image on the floor, in the colour of the light, and the beam itself shows the gobo's openings as rays in the haze (shaking gobos wobble). The images come from the Open Fixture Library (`resources/gobos`), downloaded together with the fixtures; a library installed by an older version is refreshed once to get them. When the library has no image for a gobo, the preview uses a made-up pattern, different for each slot of the wheel: it only tells the gobos apart and does not look like the real one. Fixtures already in a project keep the model they were saved with: give them the library model again (*Replace model*) to get gobo images.
2. **Songs and analysis** — load the separate stems of each song (MP3, WAV, FLAC, OGG). LightSciò analyses them:
   - tempo and first downbeat (a click track, if present, gives the exact tempo);
   - song parts: intro, verse, pre-chorus, chorus, bridge, solo, breaks, ending;
   - intensity of every part, kick and snare hits, ensemble accents and sudden stops.
   
   The analysis editor shows the real waveforms of every track with a bar grid. Changing the type of a part (e.g. from verse to chorus) also renames it, as long as it still has its default name ("Strofa 2" becomes "Ritornello 2", and the other default names are renumbered); names written by hand are kept. You can drag the first downbeat, add extra downbeats where a bar is shorter, move part boundaries (they snap to bars), split and merge parts, and listen with a metronome click to check the grid. For songs whose **tempo changes** switch on *⌛ Tempo libero*: no click, no bar grid and no snapping (the ruler shows minutes and seconds).
3. **Show** — generate the show automatically with built-in rules, or optionally ask a locally installed [Claude Code](https://claude.com/claude-code) to design it. Everything stays editable on a timeline with scenes (colours, intensity, effects, moving-head movements with left/right mirroring, strobe, saved positions) and hits (blinders, strobe bursts, white flashes, blackouts for stops). Preview it with the stems' audio.
   - **New scenes and quick edits:** *✚ Scena* (above the timeline) adds a scene at the playhead with everything off: light up only the groups you want. Double click on the scene lane adds a copy of the scene playing there. In a scene, *Accendi tutto* / *Spegni tutto*, *✨ Rigenera* (a new suggestion of the generator, a different variation every click) and *Un colore per tutti* change all the groups at once; the ⟲ button of a group, after a confirmation, resets it to its defaults and switches it off.
   - **Alternating effects:** *Alternato pari/dispari* switches odd and even lights in turn; *Alternato esterni/interni* switches the outer and the inner lights in turn (A B B A with 4 lights, the same pairs as the *Esterni / interni* colours with more), at the chosen speed. With fewer than 4 lights it works as odd / even.
   - **Loop:** select a part or a scene and press 🔁 in the playback bar to play it over and over; to loop a sequence, select the first one and Shift+click the last one. The loop shows as a blue line on the ruler. The two zoom sliders of the timeline are in the status bar, bottom right.
   - **Fades:** every scene has a *Fade in* (after its start, from the scene before) and a *Fade out* (before the next scene starts): the fade out of a scene and the fade in of the next make one crossfade, from "fade out" seconds before the next scene to "fade in" seconds after it. The last scene with a fade out fades to dark, ending with the audio. The timeline shows them as slopes on the scene bars.
   - **No scene (dark):** before the first scene everything is off (delete the first scene for a song that starts dark). Inside a song, tick *Buio: nessuna scena* on a scene to make it a dark zone up to the next scene, e.g. for flashes in the dark. In the dark the moving heads already move to where the next scene wants them, with its gobo, colour wheel and prism set, so they do not swing when the light comes on; fading out into the dark they stay still until the light is gone.
   - **Hits:** drag the left or right edge of a hit on the *Colpi* lane to make it longer or shorter (the edges of the selected hit, or of any hit in *Modifica colpi*; the pointer shows the stretch arrows on the edges and the hand on the body, which moves the hit). Every hit also has a *Fade in* and a *Fade out*, inside its length: a flash or a blinder that rises and dies out slowly, a blackout that dims down and back. The timeline draws a hit with fades as a slope.
   - **Advanced scene mode (🎚 Canali DMX della scena):** DMX faders for the selected scene. A channel set by hand always wins over what the scene gives to the light's group; only the hits (blackout, flash, blinders, strobe) stay on top of the light and colour channels.
   - **Colours and gobos of generated scenes:** the generators never put different colours on the left and right half of a group: the lights are all alike, alternated, or outer / inner (*Distribuzione colori* in the scene), and the moving heads of a group always share one colour. Every generated scene also gets a random still gobo for the moving heads that have a gobo wheel (the open beam is one of the choices); you can change it per group in the scene (*Gobo*). Hits (flashes, blinders, strobe bursts) do not touch moving spots whose colour comes from a colour wheel, so the wheel never spins through its colours.
   - **Colours by mood:** choose per song next to the generate buttons (*Colori*), it applies from the next generation. *Misti* (the default) gives the parts different palettes (e.g. cold verses, warmer choruses), picked by the character of the song. The others keep one family of tones for the whole song, with different shades from part to part: *Toni freddi* (blues, cyans, violets), *Toni caldi* (reds, oranges, ambers), *Contrasto* (cold verses, warm choruses) or *Neon* (magenta, cyan, violet). *Secondo il mood del brano* picks the family from the character found by the analysis: energetic rock is warm, ballads and dance songs are cold, the others depend on energy and tempo.
     In the energetic parts of a rock song (with *Misti* or *Contrasto*) some scenes put red and blue beams together. Two groups of moving heads of the same type (e.g. washes and spots at the back) always get clearly different colours, so they are easy to tell apart (e.g. red and blue, blue and white); only some calm scenes keep them alike. For spots with a colour wheel the colour is chosen among those of the wheel.
   - **Prism:** in a scene, the moving heads with a prism get *Prisma* (in or out) and, when the prism can turn, its *Rotazione* speed (0 = still). LightSciò finds the right DMX values in the fixture data: one prism channel with "in" and "turning" ranges, or a separate prism rotation channel. The preview splits the beam in three, turning with the prism.
   - **Flashes of generated shows:** a white flash goes only on drum hits that stand alone in a quiet moment, and on the last hit of the song when it rings on: there every light goes full on the hit and then fades to black for as long as the hit rings. Ordinary accents during the song get no flash; stops still get a blackout and the hit after a stop a blinder.
   - **After the end of the audio:** scenes and hits can go on after the end of the track (e.g. a scene for the applause). The timeline has some room after the end (darker, with a *fine audio* line), the preview plays up to the last scene, and the MIDI stop note at the end of the song goes after the last scene. If the stop note would cut a scene you want to keep, switch it off in the Live tab.
   - **Intensity of generated scenes:** the lights that are on are at full intensity. Only calm parts (a quiet intro or outro, a break, a soft verse) are softer (75% or 50%); a chorus is never at 70%. Dimming effects (breath, pulse…) still move the intensity over that level. Calm scenes also leave some non-essential groups dark (some moving heads, LED bars, extras; with two groups of the same type, sometimes only one is on), changing from scene to scene; the front wash and the backlight always stay on.
4. **Export** — save a MIDI control track (`.mid`) per song and load it in your backing-track player next to the audio.
5. **Live** — the player sends MIDI to the computer; LightSciò listens and drives the lights through the DMX interface. In live use LightSciò does not play audio.

## MIDI mapping (live)

| Message | Action |
|---|---|
| Program Change *N* | select the song with programme number *N* |
| Note 0–119 | sync by time: time marker (see below); one note per scene: jump to scene *N* of the current song and run from there |
| Note 120 | start the current song from the beginning |
| Note 121 | stop |
| Note 122 | blackout on/off |
| MIDI Start / Continue / Stop | start from the top / resume / pause |
| Song Position Pointer | seek |
| CC 7 | master intensity |

The listening channel is configurable (default 16, or "all"). The exported `.mid` contains the Program Change, the sync notes and an optional stop note at the end. The sync is chosen in *Show ▸ 💾 Esporta MIDI*:

- **⏱ A tempo** (default for new projects): a time marker every 2 seconds, from the start to the end of the audio. Marker *k* (at *k* × 2 s) is note *k* mod 120 with velocity 100 + *k* / 120, so the first 4 minutes use velocity 100 and a song can last almost 2 hours. The file depends only on the audio, so the show can change, even with scenes added, removed or moved, **without exporting the files again**. Export again only when the song's audio, its Program Change number, the MIDI channel or the musicians' MIDI files change. A marker close to where the show already is only realigns it; one far from it (the player jumped) moves the show there. There is **no stop note**: when the player's track ends (or the markers stop coming) the lights go on by their own clock through the remaining scenes of the song, e.g. when the band plays an ending longer than the backing track. A stop note or a MIDI Stop from the player is ignored until the last scene and the last hit of the song are reached; the next song's Program Change, or the stop of the computer or of the web app, always stops the show.
- **🎬 Una nota per scena** (projects from older versions, whose files in the player have these notes): one note at the start of every scene; adding, removing or moving scenes needs a new export.

After changing the sync, export all the songs again and load them into the player. The Live tab shows every message received.

### Rack computer / automatic start

In the Live tab, under *Avvio automatico*:

- The project remembers the last MIDI input port and DMX interface **for each computer** (by computer name), and the MIDI channel (saved with the show). The same show prepared at home and opened on the rack computer uses the ports chosen on the rack computer; a computer that has none yet uses those of a file from an older version, if any.
- **Go to Live and connect by itself:** when the show is opened, LightSciò switches to Live. It connects the MIDI input and the DMX interface as soon as they are plugged in, and reconnects them if they are unplugged and plugged back. If the remembered MIDI port is missing it can use the first one available.
- **Start with this show when the computer starts:** on Windows it adds an entry to the user's startup programs; on macOS it adds a login agent (`~/Library/LaunchAgents`).

For an unattended rack computer, also turn on automatic user login and turn off sleep in the system settings.

### Control from a phone or tablet

So that the rack computer can stay where it is, the Live tab can turn on a small **control web app** on the local network (*Controllo da telefono o tablet*; off by default). It is remembered with the show, so it comes back on every time the show is opened, also when the computer starts with it. The Live tab shows the address to open in the browser of a phone or tablet on the same network (e.g. `http://192.168.1.20:8787`; the port can be changed) and how many devices are connected.

The page is made for phones and adapts to tablets. It never edits songs and scenes. A device sees only the **Live**; in the menu (☰, top left) the **Modalità admin** switch asks for the admin code (set next to the port in the Live tab and saved with the project: six random digits in a new project, and in a project from an older version, which then counts as changed until it is saved; empty = no code) and then shows the other pages on that device, until the switch is turned off (no code needed). The code is checked by LightSciò, not by the page; the network itself is trusted, so the commands are not checked further. In admin mode:

- **Live** (every device): on air / stopped, song, scene, part and time, whether MIDI arrives; **💡 Accendi frontali / Spegni frontali** (the lights of the *Wash frontale* group in white over the show, to light whoever talks between songs; turning them on ends the blackout; also in the Live tab of the computer), a big **blackout** button and the **standard scenes** (**⚡ Veloce** / **🌙 Lenta**: one scene for any song, that comes over the show in 1 s and goes back to it with **Torna allo show** or the same button again; for when a song ends differently than planned. Turning one on ends the blackout; the next song that starts switches it off by itself). The master intensity is not on the page (it stays in the computer and on MIDI CC 7). The two scenes are edited on the computer in **Live ▸ Scene standard ▸ ✏ Veloce… / ✏ Lenta…**: one scene each, no timeline, with every setting of the groups as in the scene inspector (colours, effect, gobo, prism, position, movement, mirror, spread, strobe), *Accendi tutto / Spegni tutto*, *✨ Rigenera* and one colour for all. Until edited they are made by the rules of the automatic show for the rig (a warm chorus with wide movements, a cold calm verse); *⟲ Torna all'automatica* goes back to that. *👁 Accendi per provare* lights the scene being edited (also on the DMX output) until it is switched off or the editor is closed. They are saved with the project; effects and movements run at 120 BPM. Blackout and front lights come and go in 0.5 s, whatever turns them on (also the MIDI blackout note). While the show plays with the blackout on, a red band blinks at the top of every page (with a button that ends the blackout). A song that starts playing ends the blackout by itself (by MIDI, from the computer or from the test without player); the same song going on after a pause leaves it on.
- **Connections:** MIDI input port and channel, DMX interface port, with their state (normally already connected by the automatic start).
- **Lights:** the list of the fixtures by DMX start address and name, with an *Identify* button that lights one fixture alone for a few seconds; the caret (or the name) shows the details (start → end, model, mode, number of channels, group, mounting); and **🧭 Trova orientamento…** for the moving heads, answered from the phone in front of the stage.
- **Stage** (only while the show is stopped; editing closes if it starts): what changes from a concert to the next.
  - **Moving-head positions:** pick a saved position and its heads light up where it points; move all of them or some, with a pad (left / right seen from the audience, towards the back / the audience) in steps of 5°, 1° or 0.25° (hold to repeat). *Annulla le modifiche* puts the position back as it was when opened. Positions are created, renamed and deleted on the computer.
  - **Fixtures on stage, seen from above:** drag a fixture, or set right/left, depth and height in meters. With a group chosen next to the fixture, dragging, − / + and the values move the whole group together. The positions of the moved heads point again at the same places on stage; the plan shows where the selected head points in each position.
- **Saving:** after the orientation, after editing a position, or with the **💾 Salva** button in the header when there are unsaved changes, you choose: **Salva** (into the open project, the usual save), **Salva una copia…** (a new file next to it, which then is the open project), or *Non ora* (valid until LightSciò is closed).
- **Menu → 🧪 Prova senza player** (a page of its own): select a song, start from a scene or from the beginning, stop, with the same MIDI messages the player would send.
- **Menu → 📤 Sostituisci il progetto…**: send a `.luci` file from the phone or laptop (e.g. the show updated at home) to take the place of the open project, which is overwritten on disk (a project not yet saved goes to a new file in the home folder). The page shows the name, songs and fixtures of the file, asks for the admin code again and then for a last confirmation; it is refused while the show plays. The MIDI/DMX ports of the rack computer, the web app being on (and its port) and the audio files already found on that computer (same file name) are kept.

There is no password for the Live: anyone on the same network can open the page. On Windows, allow access to private networks the first time the firewall asks.

## DMX output

- **Open DMX / FTDI** style USB interfaces, using serial break + 250 kbaud.
- One universe (512 channels), 10–44 Hz refresh. A universe monitor and a test mode are included.
- The show is rendered in a background thread, so it keeps running when the window is minimised.

On Windows, FTDI-based dongles may need the FTDI VCP driver so they appear as a COM port.

## Other features

- **Adapt an existing show** (File menu): in a project with a different set of lights, import the songs and show of another project and choose, for each group of lights in this project, which group of the old show it takes its effects from. The other file is never modified. Saved positions and channels set by hand belong to the old rig and are not imported.
- **Fixture lab** (*🧪 Laboratorio* next to *ℹ Scheda* of a patched fixture whose model comes from the OFL or local library): map a fixture that is not in the library, starting from a similar one (e.g. a clone). The patched fixture is driven channel by channel over DMX (the other fixtures dark, the other channels at a safe base value: dimmer full, shutter open, pan/tilt centred): say what each channel does, then find the ranges of colour wheels, gobo wheels, shutter… with a slow sweep — **Space** starts it and, when you see the change, Space again (*CAMBIATO!*); the value steps back, find the first value of the new colour/gobo with **← →** and press **Enter** to start a new range there; pick its colour (picker or palette) or gobo (library images). The ranges of the source fixture are the starting point, so often you only correct them. Colours and gobos found apply to every DMX mode of the fixture that uses the same wheel (e.g. 11 and 13 channel modes). **💾 Esporta JSON OFL…** writes a new Open Fixture Library file (new name, today's date, the links of the source removed); it is never saved in the program: import it in the local library if you want.
- **Export / import lighting setup** (File menu, `.lucirig`): reuse stage, lights, groups and saved positions in another project. On import you can replace the current lights or add to them; a `.luci` show can be used as the source too.
- **Languages:** Italian and English (*Preferences → Language*; *Automatic* follows the system language).
- Lanes can be resized and hidden; the layout is saved with the project.
- **Preferences:** text size and button size.
- **Undo:** Ctrl+Z.

## Keyboard

| Key | Action |
|---|---|
| Space | play / pause (Show and analysis editor) |
| Ctrl/Cmd + Z | undo |
| Delete | delete the selected scene (or hit, when *hit editing* is on) |
| Ctrl + mouse wheel | horizontal zoom |
| Alt + mouse wheel | track height |
| Shift + click on parts / scenes | select a sequence (for the loop) |

## Installing

Download the latest version from the [Releases page](https://github.com/thomasborgogno/LightScio/releases/latest):

- **Windows:** `LightScio-Setup-<version>.exe`. It installs per user (no administrator rights needed), adds a Start-menu entry, can create a desktop shortcut, and can open `.luci` show files by double click.
- **macOS:** `LightScio-<version>-macOS.dmg`. Open it and drag **LightScio** into **Applications**. It is a universal build for Apple Silicon and Intel, macOS 11 or later. `.luci` files show the app icon. A double click starts LightSciò, but the show may not open by itself yet: use *File → Apri*.

The installers are not signed with a paid certificate:

- **Windows:** SmartScreen may warn the first time; choose *More info → Run anyway*.
- **macOS:** right-click the app and choose *Open* the first time.

## Updates

At start-up (at most every 12 hours) LightSciò checks the latest GitHub release of the project. If there is a newer version, a banner offers to:

- download and install it — on Windows the installer runs silently and the app restarts by itself; on macOS the disk image opens so you can replace the app;
- show the release notes;
- remind you later, or skip that version.

The check can be turned off, or run by hand, in *File → Preferenze* (also *File → Controlla aggiornamenti*). The repository to check is configurable there; the default is `thomasborgogno/LightScio`. Nothing is sent except a plain request to the public GitHub API.

## Releasing a new version

The version number comes from the git tag:

```sh
git tag v1.0.0
git push origin v1.0.0
```

The GitHub Actions workflow in `.github/workflows/release.yml` builds the Windows installer (Inno Setup) and the macOS disk image, then publishes both in a GitHub release named after the tag. Running apps will offer the update automatically.

The workflow expects this folder (with `Cargo.toml`) to be the root of the repository.

Local builds of the installers:

- **Windows:** `installer\windows\build-installer.ps1` (needs [Inno Setup 6](https://jrsoftware.org/isinfo.php): `winget install JRSoftware.InnoSetup`).
- **macOS:** `bash installer/macos/build-dmg.sh`.

Both use `LIGHTSCIO_VERSION` if set, otherwise the latest git tag, otherwise the version in `Cargo.toml`.

## Building

Requirements: a recent stable [Rust](https://rustup.rs) toolchain.

```sh
cargo build --release
```

The executable is `target/release/lightscio` (`lightscio.exe` on Windows).

To change the app icon, put the new square picture somewhere and run `cargo run --example make_icons -- <picture.png>`. It rebuilds `assets/icon.png`, `assets/icon-256.png` and `assets/icon.ico`. The Windows executable, the installer, the macOS app and the window all use these files.

Command-line options:

- `--screenshot <file.png>` — start, render about 120 frames, save a picture of the window and exit (used for automated checks). It shows the built-in demo show, or the show given as `<file.luci>`; MIDI and DMX are never connected, even when the show starts in Live by itself. With `LUCI_WEB=<seconds>` the control web app of the show is on and the window stays open that long (to check the web app).
- `--dump-demo` — print the analysis of the built-in synthetic demo song.
- `--test-ofl [folder]` — convert every fixture of the downloaded Open Fixture Library (or of the given `fixtures` folder) and print a summary.
- `--version` — print the version.
- `--check-update [owner/repo]` — check GitHub for a newer release and print the result.
- `<file.luci>` — open that show (used by the Windows file association).

## Files

- `.luci` — a show/project: rig, groups, saved moving-head positions, songs (paths to the stems, analysis, parts, scenes with their hand-set channels, hits), settings and view layout. The audio itself is not stored, only the paths to the stems. Files from older versions open as they are; files saved by this version cannot be opened by older ones.
- `.lucirig` — a lighting setup (stage, fixtures, groups, positions, custom fixture profiles).
- `.mid` — the MIDI control track for the backing-track player.

The program keeps its data (preferences, the downloaded Open Fixture Library with its gobo images in `ofl/`, your imported fixtures in `local-fixtures/`) in its application-data folder (`%APPDATA%\LightSciò\data` on Windows, `~/Library/Application Support/LightSciò` on macOS).

## Fixture library: credits

The fixture library comes from the **[Open Fixture Library](https://open-fixture-library.org)** (OFL) and its contributors. The OFL project is released under the MIT License.

LightSciò does **not** bundle the OFL fixtures. On first start it downloads the fixture files (about 4 MB) from the [OFL GitHub repository](https://github.com/OpenLightingProject/open-fixture-library) into the app data folder. It records which repository commit they come from and, once a day, checks whether there is a newer one and installs it (this can be turned off in the "Fixture library" section of the catalog). A fixture you add to a show is copied into the project file, so shows keep working even if the library changes. Many thanks to the OFL team and to everyone who contributed fixture definitions.

The built-in generic profiles are approximations of common channel layouts; always check them against your fixture's manual.

## Other open-source components

[egui / eframe](https://github.com/emilk/egui), [symphonia](https://github.com/pdeljanov/Symphonia), [cpal](https://github.com/RustAudio/cpal), [midir](https://github.com/Boddlnagg/midir), [serialport-rs](https://github.com/serialport/serialport-rs), [RustFFT](https://github.com/ejmahler/RustFFT), [ureq](https://github.com/algesten/ureq), [sys-locale](https://github.com/1Password/sys-locale), [zip](https://github.com/zip-rs/zip2), [rfd](https://github.com/PolyMeilex/rfd), [serde](https://serde.rs), [image](https://github.com/image-rs/image). Each is under its own license (MIT and/or Apache-2.0). The Windows installer is built with [Inno Setup](https://jrsoftware.org/isinfo.php).

## Limitations

- One tempo per song, or none: extra downbeats can shorten bars, but there are no tempo changes. For songs with tempo changes use *Tempo libero* (no grid, no click); effects then run at the average tempo.
- One DMX universe; no network DMX (Art-Net / sACN).
- 2.5D preview, not full 3D.
- Generic fixture profiles and the automatic analysis are estimates: check them before a gig.

## License

MIT — see [LICENSE](LICENSE).
