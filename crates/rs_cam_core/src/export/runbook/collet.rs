//! The collet lines of a run book tool card: the nut torque, the lever
//! caution and the collet bore check (`machine::collet`).

use crate::machine::collet::{
    self, ColletNut, ColletSpec, ColletSystem, LEVER_CAUTION_RATIO, MAX_TORQUE_SOURCE,
    NUT_TORQUE_SOURCE, NutTorqueRow, ShankUnit,
};

/// The kind of one collet line: how the page shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolNoteKind {
    /// The nut torque line.
    Collet,
    /// A caution (the lever ratio).
    Caution,
    /// A check the operator does at the tool change (the collet bore).
    Check,
}

/// One collet line of a tool card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolNote {
    pub kind: ToolNoteKind,
    pub text: String,
}

/// A diameter in mm with no trailing zeros: 6 -> "6", 6.35 -> "6.35".
fn mm(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn torque(v: f64) -> String {
    mm(v)
}

fn row_ref(r: &NutTorqueRow) -> String {
    format!(
        "{NUT_TORQUE_SOURCE}, row {} {}-{} mm",
        r.system.label(),
        mm(r.shank_min_mm),
        mm(r.shank_max_mm)
    )
}

fn nut_short(nut: ColletNut) -> &'static str {
    match nut {
        ColletNut::Standard => "standard",
        ColletNut::Mini => "mini",
    }
}

/// The collet lines of one tool card.
///
/// - `collet`: the machine collet, `None` when the profile states none.
/// - `shank_mm`: the planning shank diameter of the tool, `None` when the
///   tool states none.
/// - `cutter_mm`: the cutter diameter.
#[must_use]
pub fn tool_notes(
    collet: Option<ColletSpec>,
    shank_mm: Option<f64>,
    cutter_mm: f64,
) -> Vec<ToolNote> {
    let mut notes = Vec::new();
    let Some(d) = shank_mm.filter(|d| d.is_finite() && *d > 0.0) else {
        let text = match collet {
            Some(spec) => format!(
                "Collet: {}. The tool states no shank diameter, so no nut torque row applies.",
                spec.label()
            ),
            None => "Collet: the machine profile states no collet, and the tool states no \
                     shank diameter. No nut torque row applies."
                .to_owned(),
        };
        notes.push(ToolNote {
            kind: ToolNoteKind::Collet,
            text,
        });
        return notes;
    };
    notes.push(ToolNote {
        kind: ToolNoteKind::Collet,
        text: torque_line(collet, d),
    });
    let ratio = collet::lever_ratio(cutter_mm, d);
    if ratio >= LEVER_CAUTION_RATIO {
        notes.push(ToolNote {
            kind: ToolNoteKind::Caution,
            text: format!(
                "Caution: the cutter ({} mm) is {ratio:.1} x the shank ({} mm). The cut acts \
                 at the cutter radius and the collet grips at the shank radius, so the torque \
                 lever ratio is D/d = {ratio:.1} (math). Torque the nut to the table value and \
                 keep the collet and the shank clean and dry.",
                mm(cutter_mm),
                mm(d)
            ),
        });
    }
    notes.push(ToolNote {
        kind: ToolNoteKind::Check,
        text: bore_check(d),
    });
    notes
}

fn torque_line(collet: Option<ColletSpec>, d: f64) -> String {
    match collet {
        Some(spec) => match collet::nut_torque_row(spec, d) {
            Some(r) => format!(
                "Collet: {}, nut torque {} Nm for a {} mm shank ({}). Maximum {} Nm \
                 (recommended + 25 %, {MAX_TORQUE_SOURCE}).",
                spec.label(),
                torque(r.torque_nm),
                mm(d),
                row_ref(r),
                torque(r.max_torque_nm())
            ),
            None => format!(
                "Collet: {}. The {NUT_TORQUE_SOURCE} prints no row for a {} mm shank in this \
                 collet and nut.",
                spec.label(),
                mm(d)
            ),
        },
        None => {
            let rows: Vec<String> = ColletSystem::ALL
                .iter()
                .flat_map(|s| {
                    collet::rows_for_shank(d)
                        .filter(move |r| r.system == *s)
                        .map(|r| {
                            format!(
                                "{} {} {} Nm",
                                r.system.label(),
                                nut_short(r.nut),
                                torque(r.torque_nm)
                            )
                        })
                })
                .collect();
            if rows.is_empty() {
                format!(
                    "Collet: the machine profile states no collet. The {NUT_TORQUE_SOURCE} \
                     prints no row for a {} mm shank.",
                    mm(d)
                )
            } else {
                format!(
                    "Collet: the machine profile states no collet. Nut torque for a {} mm \
                     shank ({NUT_TORQUE_SOURCE}): {}. Maximum: recommended + 25 % \
                     ({MAX_TORQUE_SOURCE}).",
                    mm(d),
                    rows.join("; ")
                )
            }
        }
    }
}

/// The collet bore check (`collet::shank_unit`). A shank that is neither a
/// metric nor an imperial size gets a check with no size to compare.
fn bore_check(d: f64) -> String {
    match collet::shank_unit(d) {
        ShankUnit::Metric {
            nearest_imperial_sixteenths,
        } => format!(
            "Check the collet bore is {} mm (not {} = {} mm).",
            mm(d),
            collet::inch_fraction(nearest_imperial_sixteenths),
            mm(f64::from(nearest_imperial_sixteenths) * collet::MM_PER_INCH / 16.0)
        ),
        ShankUnit::Imperial {
            sixteenths,
            nearest_metric_mm,
        } => format!(
            "Check the collet bore is {} ({} mm) (not {nearest_metric_mm} mm).",
            collet::inch_fraction(sixteenths),
            mm(d)
        ),
        ShankUnit::Neither => format!(
            "Check the collet bore matches the shank ({} mm). The shank is not a 0.5 mm or a \
             1/16\" size.",
            mm(d)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(notes: &[ToolNote]) -> Vec<&str> {
        notes.iter().map(|n| n.text.as_str()).collect()
    }

    #[test]
    fn an_er11_machine_prints_24_nm_for_a_6_mm_shank_runbook() {
        let spec = ColletSpec {
            system: ColletSystem::Er11,
            nut: ColletNut::Standard,
        };
        let notes = tool_notes(Some(spec), Some(6.0), 6.0);
        let first = notes.first().map(|n| n.text.as_str()).unwrap_or_default();
        assert!(
            first.starts_with(
                "Collet: ER11 standard nut (hex, std, UM), nut torque 24 Nm for a 6 mm shank ("
            ),
            "{first}"
        );
        assert!(first.contains("Maximum 30 Nm"), "{first}");
        assert!(
            texts(&notes).contains(&"Check the collet bore is 6 mm (not 1/4\" = 6.35 mm)."),
            "{notes:?}"
        );
        // D6 on a 6 mm shank: ratio 1, no caution.
        assert!(notes.iter().all(|n| n.kind != ToolNoteKind::Caution));
    }

    #[test]
    fn no_collet_prints_the_rows_for_the_shank_runbook() {
        let notes = tool_notes(None, Some(6.0), 18.0);
        let first = notes.first().map(|n| n.text.as_str()).unwrap_or_default();
        assert!(
            first.contains("the machine profile states no collet"),
            "{first}"
        );
        for needle in [
            "ER11 standard 24 Nm",
            "ER11 mini 16 Nm",
            "ER20 standard 32 Nm",
        ] {
            assert!(first.contains(needle), "{needle}: {first}");
        }
        assert!(!first.contains("ER20 standard 80 Nm"), "{first}");
        // D18 on a 6 mm shank: ratio 3, a caution.
        let caution = notes.iter().find(|n| n.kind == ToolNoteKind::Caution);
        assert!(
            caution.is_some_and(|c| c.text.contains("D/d = 3.0")),
            "{notes:?}"
        );
    }

    #[test]
    fn an_imperial_shank_checks_the_metric_bore_runbook() {
        let notes = tool_notes(None, Some(6.35), 6.35);
        assert!(
            texts(&notes).contains(&"Check the collet bore is 1/4\" (6.35 mm) (not 6 mm)."),
            "{notes:?}"
        );
        let none = tool_notes(None, None, 6.0);
        assert_eq!(none.len(), 1);
        let odd = tool_notes(None, Some(6.3), 6.3);
        assert!(
            odd.iter().any(|n| n
                .text
                .starts_with("Check the collet bore matches the shank (6.3 mm).")),
            "{odd:?}"
        );
    }
}
