//! The program frame of one setup: the frame of its G-code. Every run book
//! image of a setup is drawn in it, so the work zero is the origin.
//!
//! The chain is the one the export uses (G-EXPORT-DATUM):
//!
//! - a stock-relative point goes to the emission frame of the setup: the
//!   world for an identity setup, the setup-local frame for any other;
//! - the emission frame goes to the program frame by
//!   [`SetupEvalContext::export_datum_shift`].

use crate::compute::transform::{Pt, SetupTransformInfo};
use crate::geo::{BoundingBox3, P3};
use crate::session::{ProjectSession, SetupData, SetupEvalContext};

/// The map from the stored frames to the program frame of one setup.
#[derive(Clone)]
pub(crate) struct ProgramFrame {
    info: SetupTransformInfo,
    /// The setup is an identity setup: its toolpaths emit in the world.
    identity: bool,
    /// The export datum shift of the setup.
    shift: P3,
    /// The stock box in the emission frame of the setup.
    emission_stock: BoundingBox3,
}

impl ProgramFrame {
    /// The program frame of `setup` (identity defaults for `None`).
    pub(crate) fn of_setup(session: &ProjectSession, setup: Option<&SetupData>) -> Self {
        let ctx = SetupEvalContext::build_for_setup(session, setup);
        let info = session.setup_transform_info(ctx.face_up, ctx.z_rotation);
        Self {
            info,
            identity: ctx.local_to_global.is_none(),
            shift: ctx.export_datum_shift(),
            emission_stock: ctx.heights_stock_bbox,
        }
    }

    /// A point in the emission frame of the setup (an obstacle, a
    /// toolpath), in the program frame.
    pub(crate) fn emission_to_program(&self, p: P3) -> P3 {
        P3::new(p.x + self.shift.x, p.y + self.shift.y, p.z + self.shift.z)
    }

    /// A stock-relative point (a simulation mesh, a pin), in the program
    /// frame.
    pub(crate) fn stock_rel_to_program(&self, p: P3) -> P3 {
        let emission = if self.identity {
            self.info.stock_rel_to_world(Pt::new(p)).into_inner()
        } else {
            self.info.stock_rel_to_local(Pt::new(p)).into_inner()
        };
        self.emission_to_program(emission)
    }

    /// A world point (a model vertex), in the program frame.
    pub(crate) fn world_to_program(&self, p: P3) -> P3 {
        let rel = self.info.world_to_stock_rel(Pt::new(p)).into_inner();
        self.stock_rel_to_program(rel)
    }

    /// The stock box in the program frame.
    pub(crate) fn stock_box(&self) -> BoundingBox3 {
        BoundingBox3 {
            min: self.emission_to_program(self.emission_stock.min),
            max: self.emission_to_program(self.emission_stock.max),
        }
    }
}

/// Where program Z0 sits against the stock of the setup. The page text
/// comes from this geometry, not from the datum label.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ZeroHeight {
    /// Z0 is the stock top.
    StockTop,
    /// Z0 is the stock bottom: the table (spoilboard) surface.
    StockBottom,
    /// Z0 is this distance (mm) above the stock bottom (negative: below).
    AboveBottom(f64),
}

/// The tolerance (mm) for "Z0 is at the stock top or bottom". The export
/// writes coordinates at three decimals, so a smaller gap does not show in
/// the G-code.
const ZERO_MATCH_MM: f64 = 1e-3;

impl ZeroHeight {
    /// The zero of a stock box in the program frame.
    pub(crate) fn of(stock: &BoundingBox3) -> Self {
        if stock.max.z.abs() <= ZERO_MATCH_MM {
            Self::StockTop
        } else if stock.min.z.abs() <= ZERO_MATCH_MM {
            Self::StockBottom
        } else {
            Self::AboveBottom(-stock.min.z)
        }
    }

    /// The sentence the page prints.
    #[must_use]
    pub fn text(self) -> String {
        match self {
            Self::StockTop => "Z0 is the stock top.".to_owned(),
            Self::StockBottom => {
                "Z0 is the stock bottom: the spoilboard surface under the stock.".to_owned()
            }
            Self::AboveBottom(z) => {
                format!("Z0 is {z:.2} mm above the stock bottom (the spoilboard surface).")
            }
        }
    }

    /// The short label on the image.
    #[must_use]
    pub fn short(self) -> String {
        match self {
            Self::StockTop => "Z0 = stock top".to_owned(),
            Self::StockBottom => "Z0 = spoilboard".to_owned(),
            Self::AboveBottom(z) => format!("Z0 = spoilboard + {z:.2}"),
        }
    }
}
