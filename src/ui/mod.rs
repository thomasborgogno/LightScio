//! Everything that is drawn: the tabs (lights and stage, songs and analysis,
//! show, live), their panels and the stage / patch / timeline drawing code.
//! The tabs are `impl App` blocks; the state lives in `crate::app::App`.

pub mod analysis;
pub mod catalog;
pub mod clipboard;
pub mod adapt;
pub mod autolive;
pub mod faders;
pub mod fixture_info;
pub mod lanes;
pub mod live;
pub mod patch;
pub mod positions;
pub mod prefs;
pub mod rig;
pub mod rig_io;
pub mod show;
pub mod inspector;
pub mod lab;
pub mod songs;
pub mod standard;
pub mod stage;
pub mod timeline;
pub mod topbar;
pub mod update;
pub mod web;

/// A colour of the show (RGB bytes) as an egui colour.
pub fn c32(c: [u8; 3]) -> egui::Color32 {
    egui::Color32::from_rgb(c[0], c[1], c[2])
}
