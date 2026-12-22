//! The web host: the application with no window, and a local web server in
//! front of it.
//!
//! The browser is a second client of the same application. It uses the
//! controller, the workers and `ProjectSession::apply` that the desktop
//! window uses, so no CAM rule is copied. The MCP tools are the read and
//! write vocabulary: the browser calls the same tools as an agent, and the
//! host adds what a second client needs (`planning/web_ui_build_2026-12-23/API.md`):
//!
//! - `host.rs`: the one thread that owns the application, and its clock.
//! - `views.rs`: the `Snapshot` that each state event carries.
//! - `edits.rs`: the project commands that no MCP tool reaches.
//! - `export.rs`: the prepared program, its checks and its save.
//! - `undo.rs`: one undo step for each changed command, from each author.
//! - `times.rs`: the cycle time of each toolpath, read once for each change.
//! - `bulk.rs`: meshes and paths as binary arrays.
//! - `server.rs`: the routes, the event stream and the origin check.
//!
//! The code sits in this crate because the controller does. The move to a
//! crate with no egui (`ARCHITECTURE_MAP.md` section 2) does not change the
//! wire.

pub(crate) mod bulk;
mod detail;
mod edits;
pub(crate) mod export;
mod host;
pub(crate) mod load;
mod server;
mod setup;
#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code: a panic is how a test reports a failure"
)]
mod tests;
pub(crate) mod times;
pub(crate) mod undo;
mod views;

pub use server::{ServeError, ServeOptions, serve};
pub use views::Snapshot;
