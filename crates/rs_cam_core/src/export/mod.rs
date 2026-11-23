//! Output that is not G-code: the SVG/HTML preview, the toolpath ribbon and
//! its colour ramps, the fingerprint diff, the G-code invariant validator and
//! the shared JSON artifact writer.
//!
//! The G-code emitter itself is `gcode`. The validator sits here, beside the
//! other output surfaces, rather than inside the emitter folder.

// Shared file naming and writing: the JSON artifacts (`trace` and `stock`
// read it) and the run book files.
pub mod artifact_io;
pub mod fingerprint;
pub mod gcode_validator;
pub mod material_colour;
pub(crate) mod raster;
pub mod ribbon;
pub mod runbook;
pub mod viz;
