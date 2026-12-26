//! Feeds contract P21c: Step 5c of the calculator, the constant-chip RPM.
//!
//! [`step5c_constant_chip`] is the one RPM-choice door (P21a). Under
//! [`SpindleStrategy::ConstantChip`] the chip per tooth holds and the RPM
//! rises to the first named limit ([`RpmLimit`]). The feed scales with the
//! RPM. No multiplier enters (`P21_DESIGN.md` section 2).
//!
//! The step runs after Step 5, because each limit reads the chip per rev
//! `c = fz x Z x lift`, and before Step 6, because the power check reads
//! the RPM.

use super::feed::{feed_cap_basis, power_curve};
use super::{CalcState, StepLog};
use crate::feeds::sourced::{self, Basis};
use crate::feeds::{
    ChiploadSource, FeedsInput, RpmChoice, RpmLimit, RpmLimitValue, SpindleScaleReason,
    SpindleStrategy, cap_arm_demand_kw, constant_chip_gap, vendor_lookup, vendor_normalize,
};
use crate::machine::{CuttingCeilingMmMin, PowerModel};

/// THE cutting ceiling of the op (ruling Q11): Step 5c, Step 7 and the
/// drill envelope clamp of Step 9c read this one value.
pub(super) fn op_ceiling(input: &FeedsInput) -> CuttingCeilingMmMin {
    input.machine.op_cutting_ceiling(input.feed_max_rate)
}

/// Step 5c: the RPM that [`SpindleStrategy::ConstantChip`] chooses, with
/// its named limits. `None` under [`SpindleStrategy::MatchChart`], and
/// `None` when the policy has a gap ([`constant_chip_gap`]): the Suggest
/// door refuses that input, and a raw `calculate` keeps the chart values.
///
/// Lead ruling 2026-11-10: three limits always bind (the operator ceiling,
/// the spindle maximum and the printed vendor maximum): a chart RPM above
/// one of them comes down to it, and the feed follows to hold the chip. The
/// other limits (the cutting ceiling, the Z axis rate, the power, the chart
/// RPM of an empty ceiling) only stop the rise: the power ladder (Step 6),
/// Step 7 and Step 9c own a move below the chart RPM.
///
/// With no chart RPM (the row prints none and the operator states a
/// ceiling), the RPM is the lowest of all the limits; the surface-speed
/// RPM of Step 1 is not read (ruling Q6).
pub(super) fn step5c_constant_chip(s: &mut CalcState, log: &mut StepLog) -> Option<RpmChoice> {
    let input = s.input;
    let rpm_ceiling = match input.spindle_strategy {
        SpindleStrategy::MatchChart | SpindleStrategy::MatchChartUnder { .. } => {
            let ceiling = input.spindle_strategy.rpm_ceiling();
            raise_row_without_rpm(s, ceiling);
            if let Some(ceiling_rpm) = ceiling {
                hold_operator_ceiling(s, ceiling_rpm);
            }
            log.state("step5c_constant_chip", s);
            return None;
        }
        SpindleStrategy::ConstantChip { rpm_ceiling } => rpm_ceiling,
    };
    if constant_chip_gap(input).is_some() {
        return None;
    }
    let before = s.speed.rpm;
    if before <= 0.0 || s.feed.raw_feed <= 0.0 {
        return None;
    }
    // The chip per rev, mm: `fz x Z x lift`. It holds over the step.
    let chip_per_rev = s.feed.raw_feed / before;
    // The RPM that the row prints, after the machine range (Step 2).
    let chart_rpm = s.chip.vendor_rpm.map(|_| before);
    let limits = named_limits(
        s,
        rpm_ceiling,
        chip_per_rev,
        chart_rpm,
        chart_rpm.unwrap_or(input.machine.rpm_range().0),
    );
    let lowest_of = |always_binds: Option<bool>| {
        limits
            .iter()
            .filter(|l| always_binds.is_none_or(|want| always_binds_limit(l.limit) == want))
            .min_by(|a, b| a.rpm.total_cmp(&b.rpm))
            .copied()
    };
    let lowest = lowest_of(None)?;
    // The limit that sets the RPM, or that stops the rise at the chart RPM.
    let (binding, limit_rpm) = match (chart_rpm, lowest_of(Some(true))) {
        // A limit that always binds is below the chart RPM, and the lowest
        // limit is one that only stops the rise: the RPM comes down to the
        // first, not to the second.
        (Some(chart), Some(hard)) if lowest.rpm < chart && hard.rpm < chart => {
            (hard.limit, hard.rpm)
        }
        (Some(chart), _) if lowest.rpm < chart => (lowest.limit, chart),
        (Some(_) | None, _) => (lowest.limit, lowest.rpm),
    };
    let machine = input.machine;
    // A whole RPM that the spindle can run, at or below the limit (as
    // Step 7 does): a rounded-up RPM would pass the limit. The chart RPM
    // is such an RPM already.
    let target = if chart_rpm.is_some_and(|chart| limit_rpm.to_bits() == chart.to_bits()) {
        limit_rpm
    } else {
        machine.next_rpm_at_or_below(limit_rpm.floor())
    };
    if target.to_bits() != before.to_bits() && target > 0.0 {
        s.speed.rpm = target;
        if chart_rpm.is_some() {
            s.speed.spindle_scale *= target / before;
        }
        s.speed.spindle_scale_reason = SpindleScaleReason::ConstantChip;
        s.speed.basis = Basis::derived(
            "constant chip to the first limit",
            vec![s.chip.basis.clone(), limit_basis(s, binding)],
        );
        s.feed.raw_feed = chip_per_rev * target;
        s.feed.feed = s.feed.raw_feed;
        s.feed.basis = super::feed::feed_basis_now(s);
    }
    log.state("step5c_constant_chip", s);
    Some(RpmChoice {
        rpm: s.speed.rpm,
        chart_rpm,
        binding,
        limits,
    })
}

/// Row 15c (2026-12-26): the operator's RPM ceiling under
/// [`SpindleStrategy::MatchChartUnder`]. It holds every RPM: of a row that
/// prints one, of a row that prints none, of the formula, and of every tool
/// shape and material.
///
/// An RPM above the ceiling comes down to the highest RPM at or below the
/// ceiling that the spindle runs. The chip per turn holds, so the feed
/// follows. When the lowest RPM of the machine is above the ceiling, the
/// machine RPM ships, and the finding `feeds.rpm_above_stated_ceiling` of the
/// op names it.
fn hold_operator_ceiling(s: &mut CalcState, ceiling_rpm: u32) {
    let before = s.speed.rpm;
    let ceiling_rpm = f64::from(ceiling_rpm);
    if before <= ceiling_rpm {
        return;
    }
    let target = s.input.machine.next_rpm_at_or_below(ceiling_rpm);
    if target <= 0.0 || target >= before {
        return;
    }
    s.speed.rpm = target;
    s.speed.spindle_scale *= target / before;
    s.speed.spindle_scale_reason = SpindleScaleReason::OperatorCeiling;
    s.speed.basis = Basis::derived(
        OPERATOR_CEILING_LAW,
        vec![Basis::stated(), s.speed.basis.clone()],
    );
    s.feed.raw_feed = s.feed.raw_feed / before * target;
    s.feed.feed = s.feed.raw_feed;
    s.feed.basis = super::feed::feed_basis_now(s);
}

/// The law of an RPM that comes down to the operator's ceiling.
const OPERATOR_CEILING_LAW: &str =
    "the operator's rpm ceiling, with the chip per turn of the rpm before it";

/// Row 15b (lead rule 2026-12-24): the RPM of a row that prints a chip and
/// no RPM, under `MatchChart`, for a flat end mill in a wood material
/// (`vendor_lookup::is_flat_end_in_wood`). Every other query keeps the
/// surface-speed RPM of Step 1.
///
/// The surface-speed RPM of Step 1 is the start value. The chip holds, and
/// the RPM rises to the first of: the feed ceiling, the Z axis rate of a
/// drill cycle, the spindle maximum, the spindle power, the operator's
/// ceiling, and the highest RPM that a stored row prints for the same
/// material and tool shape at the size of the tool or a larger one
/// (`vendor_lookup::highest_printed_rpm`). When no stored row prints one, the
/// RPM does not rise, and the speed basis says so. Each limit only stops the
/// rise; [`hold_operator_ceiling`] lowers an RPM above the operator's ceiling.
/// A row that prints any RPM keeps its Step 2 RPM.
///
/// When the power of the cut has no figure before the simulation
/// ([`power_limit_rpm`] is `None`), the RPM rises only on a constant-torque
/// spindle, and at most to its rated RPM ([`UnmeasuredPower`]).
fn raise_row_without_rpm(s: &mut CalcState, rpm_ceiling: Option<u32>) {
    let input = s.input;
    let before = s.speed.rpm;
    if s.chip.vendor_rpm.is_some()
        || s.chip.vendor_rpm_max.is_some()
        || before <= 0.0
        || s.feed.raw_feed <= 0.0
    {
        return;
    }
    let ChiploadSource::VendorLut { observation_id } = &s.chip.chipload_source else {
        return;
    };
    let Some(query) =
        vendor_normalize::to_lookup_query(input).filter(vendor_lookup::is_flat_end_in_wood)
    else {
        return;
    };
    let printed = input
        .vendor_lut
        .and_then(|lut| vendor_lookup::highest_printed_rpm(lut, observation_id, &query));
    let chip_per_rev = s.feed.raw_feed / before;
    let limits = named_limits(s, rpm_ceiling, chip_per_rev, None, before);
    let unmeasured = (!limits.iter().any(|l| l.limit == RpmLimit::PowerAtRpm))
        .then(|| UnmeasuredPower::of(input.machine.power));
    let (limit_rpm, law, limit) = match &printed {
        Some(printed) => {
            let printed_basis = Basis::Printed(sourced::RowRef(printed.observation_id.clone()));
            limits
                .iter()
                .map(|l| (l.rpm, ROW_WITHOUT_RPM_LAW, limit_basis(s, l.limit)))
                .chain([(printed.rpm, ROW_WITHOUT_RPM_PRINTED_LAW, printed_basis)])
                .chain(unmeasured.map(|u| (u.limit_rpm(before), ROW_WITHOUT_RPM_LAW, u.basis())))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap_or((before, ROW_WITHOUT_RPM_LAW, s.speed.basis.clone()))
        }
        None => (before, NO_PRINTED_RPM_LAW, s.speed.basis.clone()),
    };
    let target = input
        .machine
        .next_rpm_at_or_below(limit_rpm.max(before).floor());
    // The input that decides comes first. A printed RPM that does not decide
    // comes last, so the text always names its row.
    let mut from = vec![limit];
    if let Some(printed) = printed {
        from.push(s.speed.basis.clone());
        let row = Basis::Printed(sourced::RowRef(printed.observation_id));
        if from.first() != Some(&row) {
            from.push(row);
        }
        // A power with no figure is always in the text.
        if let Some(power) = unmeasured.map(UnmeasuredPower::basis)
            && from.first() != Some(&power)
        {
            from.push(power);
        }
    }
    s.speed.basis = Basis::derived(law, from);
    if target <= 0.0 || (target > before - 1.0 && target <= before) {
        return;
    }
    s.speed.rpm = target;
    s.speed.spindle_scale *= target / before;
    s.speed.spindle_scale_reason = SpindleScaleReason::RowPrintsNoRpm;
    s.feed.raw_feed = chip_per_rev * target;
    s.feed.feed = s.feed.raw_feed;
    s.feed.basis = super::feed::feed_basis_now(s);
}

/// The spindle of a cut whose power has no figure before the simulation
/// (lead ruling 2026-12-24, row 15b).
///
/// At a held chip the torque of the cut does not change with the RPM. A
/// constant-torque drive also gives the same torque up to its rated RPM, so
/// a rise to that RPM does not make the load worse. On a constant-power
/// drive the torque falls as the RPM rises, so the RPM does not rise.
#[derive(Debug, Clone, Copy, PartialEq)]
enum UnmeasuredPower {
    ConstantTorque { rated_rpm: f64 },
    ConstantPower,
}

impl UnmeasuredPower {
    const fn of(power: PowerModel) -> Self {
        match power {
            PowerModel::VfdConstantTorque { rated_rpm, .. } => Self::ConstantTorque { rated_rpm },
            PowerModel::ConstantPower { .. } => Self::ConstantPower,
        }
    }

    /// The highest RPM that the rise may reach from `before`.
    const fn limit_rpm(self, before: f64) -> f64 {
        match self {
            Self::ConstantTorque { rated_rpm } => rated_rpm,
            Self::ConstantPower => before,
        }
    }

    fn basis(self) -> Basis {
        let law = match self {
            Self::ConstantTorque { .. } => {
                "the power of this cut is not measured: the spindle torque is constant up to \
                 the rated rpm"
            }
            Self::ConstantPower => {
                "the power of this cut is not measured, and the spindle torque falls with the \
                 rpm: the rpm does not rise"
            }
        };
        Basis::derived(law, vec![power_curve()])
    }
}

/// The law of a row without an RPM whose rise stops at a limit of the
/// machine or of the operator.
const ROW_WITHOUT_RPM_LAW: &str = "the row prints no rpm: constant chip to the first limit";
/// The law of a row without an RPM whose rise stops at the RPM that another
/// stored row prints.
const ROW_WITHOUT_RPM_PRINTED_LAW: &str =
    "the row prints no rpm: constant chip to the highest rpm a stored row prints";
/// The law of a row without an RPM that finds no printed RPM.
const NO_PRINTED_RPM_LAW: &str = "the row prints no rpm, and no stored row prints one for its \
                                  material, tool shape and size: the rpm does not rise";

/// `true` for a limit that lowers a chart RPM above it (lead ruling
/// 2026-11-10); `false` for a limit that only stops the rise.
const fn always_binds_limit(limit: RpmLimit) -> bool {
    match limit {
        RpmLimit::OperatorCeiling | RpmLimit::SpindleMax | RpmLimit::VendorRpmMax => true,
        RpmLimit::CuttingCeiling(_)
        | RpmLimit::ZAxisRate
        | RpmLimit::PowerAtRpm
        | RpmLimit::ChartRpm => false,
    }
}

/// The basis of the limit that binds.
fn limit_basis(s: &CalcState, limit: RpmLimit) -> Basis {
    match limit {
        RpmLimit::SpindleMax => Basis::Machine(sourced::MachineField::SpindleRpm),
        RpmLimit::CuttingCeiling(_) => feed_cap_basis(),
        RpmLimit::ZAxisRate => Basis::Machine(sourced::MachineField::ZAxisRate),
        RpmLimit::PowerAtRpm => power_curve(),
        RpmLimit::OperatorCeiling => Basis::stated(),
        RpmLimit::ChartRpm | RpmLimit::VendorRpmMax => Basis::Printed(sourced::RowRef(
            s.chip.vendor_source.clone().unwrap_or_default(),
        )),
    }
}

/// Every limit that applies, with the highest RPM it admits
/// (`P21_DESIGN.md` sections 2.1 to 2.6). `power_from_rpm`: the RPM from
/// which the power check admits a rise ([`power_limit_rpm`]).
fn named_limits(
    s: &CalcState,
    rpm_ceiling: Option<u32>,
    chip_per_rev: f64,
    chart_rpm: Option<f64>,
    power_from_rpm: f64,
) -> Vec<RpmLimitValue> {
    let input = s.input;
    let machine = input.machine;
    let (_, machine_max_rpm) = machine.rpm_range();
    // 2.1: the spindle maximum.
    let mut limits = vec![RpmLimitValue {
        limit: RpmLimit::SpindleMax,
        rpm: machine_max_rpm,
    }];
    // 2.2: the op cutting ceiling over the chip per rev.
    let ceiling = op_ceiling(input);
    limits.push(RpmLimitValue {
        limit: RpmLimit::CuttingCeiling(ceiling.source()),
        rpm: ceiling.mm_min() / chip_per_rev,
    });
    // 2.3: the Z axis rate. A drill cycle only: its one feed is vertical.
    // A side op does not take it; its plunge and ramp go through
    // `VerticalRateLimit::bound` at any RPM (P20b).
    // EXEMPT(M9)
    if input.is_axial_plunge()
        && let Some(z_rate) = machine.z_axis_rate_mm_min()
    {
        limits.push(RpmLimitValue {
            limit: RpmLimit::ZAxisRate,
            rpm: z_rate / chip_per_rev,
        });
    }
    // 2.5: the power at the RPM.
    if let Some(rpm) = power_limit_rpm(s, chip_per_rev, power_from_rpm, machine_max_rpm) {
        limits.push(RpmLimitValue {
            limit: RpmLimit::PowerAtRpm,
            rpm,
        });
    }
    // 2.6: the operator ceiling; with none, the chart RPM.
    match (rpm_ceiling, chart_rpm) {
        (Some(ceiling_rpm), _) => limits.push(RpmLimitValue {
            limit: RpmLimit::OperatorCeiling,
            rpm: f64::from(ceiling_rpm),
        }),
        (None, Some(chart)) => limits.push(RpmLimitValue {
            limit: RpmLimit::ChartRpm,
            rpm: chart,
        }),
        // `constant_chip_gap` refuses this input (`RowPrintsNoRpm`).
        (None, None) => {}
    }
    // Ruling Q9: the RPM maximum that the row prints.
    if let Some(vendor_max) = s.chip.vendor_rpm_max
        && vendor_max.is_finite()
        && vendor_max > 0.0
    {
        limits.push(RpmLimitValue {
            limit: RpmLimit::VendorRpmMax,
            rpm: vendor_max,
        });
    }
    limits
}

/// The highest RPM that the spindle power admits at the held chip, in
/// `[from_rpm, max_rpm]`. Infinite when the power admits `max_rpm`. `None`
/// when the power of the cut is not judged before the simulation: no force
/// line, a depth known after the simulation, or a drill cycle (Step 6
/// does not act on those either).
///
/// At a held chip the required power is linear in the RPM:
/// `P_req(n) = k x n` (`P21_DESIGN.md` section 2.5; both the shear term
/// and the edge term carry one factor n). The available power is
/// `MachineProfile::power_at_rpm(n)`. An RPM is admitted when the ratio
/// `P_req / P_avail` is at or below 1, or at or below its value at
/// `from_rpm`: a rise that does not raise the ratio does not make an
/// over-power cut worse, and the Step 6 ladder then lowers the depth or
/// the width as it does at the chart RPM. On a constant-torque drive below
/// its rated RPM the ratio is constant, so the power sets no RPM there.
fn power_limit_rpm(s: &CalcState, chip_per_rev: f64, from_rpm: f64, max_rpm: f64) -> Option<f64> {
    let input = s.input;
    // EXEMPT(P28-10)
    if input.is_axial_plunge() {
        return None;
    }
    let machine = input.machine;
    let reference_rpm = s.speed.rpm;
    let (_, required_kw) = cap_arm_demand_kw(
        input,
        s.cut.ap,
        s.cut.ae,
        s.feed.effective_d,
        reference_rpm,
        chip_per_rev * reference_rpm,
    )?;
    let k = required_kw / reference_rpm;
    if !(k.is_finite() && k > 0.0) {
        return None;
    }
    let ratio = |rpm: f64| {
        let available = machine.power_at_rpm(rpm);
        if available > 0.0 {
            k * rpm / available
        } else {
            f64::INFINITY
        }
    };
    let admitted_ratio = ratio(from_rpm).max(1.0);
    let admits = |rpm: f64| ratio(rpm) <= admitted_ratio;
    if max_rpm <= from_rpm || admits(max_rpm) {
        return Some(f64::INFINITY);
    }
    // The ratio does not fall as the RPM rises (the required power is
    // linear; the available power is flat or linear), so the highest
    // admitted RPM is a bisection.
    let (mut lo, mut hi) = (from_rpm, max_rpm);
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if admits(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(lo)
}
