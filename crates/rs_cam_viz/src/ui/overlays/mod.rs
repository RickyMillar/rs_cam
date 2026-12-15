//! The viewport overlay registry, the shared row renderer, the live row
//! state and the viewport legend.
//!
//! `registry` is one declarative list of every viewport overlay. `panel`
//! holds the row renderer that the viewport dock
//! (`crate::ui::viewport_overlay`) and the legend popovers share. `live`
//! derives the computing, stale and failed answers of each row from live
//! state. `legend_rail` draws one chip per active colour encoding in the
//! bottom-right corner of the viewport; a click on a chip opens its key and
//! its switches.
//! The MCP `set_ui_view` `overlays` map and the completeness sentries read
//! the same list, so the surfaces cannot disagree about what exists, what it
//! is called, or why it cannot draw.

pub mod legend_rail;
pub mod live;
pub mod panel;
pub mod registry;
