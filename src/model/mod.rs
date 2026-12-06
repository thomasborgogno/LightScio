//! Data model: fixtures, rig, songs, analysis results and the editable show.
//! Everything is re-exported here, so the rest of the program uses `crate::model::*`.

mod analysis;
mod codec;
mod fixture;
mod project;
mod rig;
mod show;
mod song;

pub use analysis::*;
pub use fixture::*;
pub use project::*;
pub use rig::*;
pub use show::*;
pub use song::*;

#[cfg(test)]
mod tests;
