//! The compile-time cost of the dialects.
//!
//! This is exit criterion 3 of `docs/notes/hlcf-dialect.md` and of
//! `docs/notes/dialect-lowering.md`: the per-compile shadow with each
//! phase timed on its own, and the summary that applies their one pair of
//! budgets to paired samples, the shadow's against a compile without it
//! ([`SHADOW`]) or the lowering through the dialects' against the
//! MIR-to-LLVM lowering's ([`LOWERING`]).
//!
//! The shadow is what a compile would add: import into a fresh context,
//! verify, one `operation_hash` of the live module, and export. The export
//! hands back one item at a time ([`export_items`]) and holds none, so the
//! shadow keeps the module beside MIR and never a second program. It makes
//! no text; the text comparison is the round trip's ([`crate::round_trip`]).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Instant;

use pliron::op::Op;

use mojito_mir::mir::MirProgram;
use mojito_types::param_expr::ParamContext;

use crate::export::{ExportedItem, export_items};
use crate::location::Locate;
use crate::round_trip::{RoundTripError, context, hash, import, own_package, refused, verify};
use crate::types::ExportContext;

/// Two modes measured as pairs: what the budgets bound, against what.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Comparison {
    /// The mode of the samples the ratios divide by.
    pub baseline: &'static str,
    /// The mode of the samples the budgets bound.
    pub measured: &'static str,
}

/// A compile with the shadow against one without it.
pub const SHADOW: Comparison = Comparison {
    baseline: "baseline",
    measured: "shadow",
};

/// The lowering through the dialects against the MIR-to-LLVM lowering.
pub const LOWERING: Comparison = Comparison {
    baseline: "mir",
    measured: "dialects",
};

/// The compile-time budget: the measured mode's paired ratio stays strictly below.
pub const TIME_LIMIT: f64 = 1.20;
/// The peak-memory budget, likewise strict.
pub const MEMORY_LIMIT: f64 = 1.30;
/// The name of the aggregate row.
pub const AGGREGATE: &str = "(all inputs)";

/// What one shadow run built, and what each phase cost.
pub struct ShadowRun {
    /// The bodies the module exported.
    pub bodies: usize,
    /// The module's hash.
    pub hash: u64,
    /// Each phase and its exclusive duration in nanoseconds, in order.
    pub phases: Vec<(&'static str, u128)>,
}

/// Run the shadow over `program`: import, verify, hash, export, each
/// timed exclusively.
pub fn shadow(program: &MirProgram, locate: Locate<'_>) -> Result<ShadowRun, RoundTripError> {
    let mut phases = Vec::new();
    let mut timed = |phase: &'static str, started: Instant| {
        phases.push((phase, started.elapsed().as_nanos()));
    };

    let started = Instant::now();
    let mut ctx = context()?;
    let module = import(&mut ctx, program, locate)?;
    timed("import", started);

    let started = Instant::now();
    verify(&ctx, module, &own_package(program))?;
    timed("verify", started);

    let started = Instant::now();
    let hash = hash(&ctx, module.get_operation());
    timed("hash", started);

    let started = Instant::now();
    let mut bodies = 0;
    export_items(
        &ctx,
        &ExportContext::from(ParamContext::new()),
        module,
        |item| {
            bodies += usize::from(matches!(item, ExportedItem::Body { .. }));
        },
    )
    .map_err(|error| refused(&error))?;
    timed("export", started);

    Ok(ShadowRun {
        bodies,
        hash,
        phases,
    })
}

/// One measured child process.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub input: String,
    /// A mode of the samples' [`Comparison`].
    pub mode: String,
    pub run: usize,
    pub wall_ns: f64,
    pub peak_kib: f64,
    /// Whether the process succeeded with full coverage of its input.
    pub ok: bool,
}

/// How one budget fared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The conservative upper bound is strictly below the limit.
    Pass,
    /// The lower bound is above the limit.
    Fail,
    /// The bounds straddle the limit: repeat a quiet batch once.
    Inconclusive,
    /// A sample failed or is missing: never a pass, never a rejection.
    Incomplete,
}

/// Median, spread, and extremes of one series.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spread {
    pub median: f64,
    pub p90: f64,
    pub min: f64,
    pub max: f64,
    /// The median absolute deviation.
    pub mad: f64,
}

impl Spread {
    pub fn of(values: &[f64]) -> Option<Self> {
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        let median = middle(&sorted)?;
        let mut deviations: Vec<f64> = sorted.iter().map(|value| (value - median).abs()).collect();
        deviations.sort_by(f64::total_cmp);
        let rank = (sorted.len() * 9).div_ceil(10).max(1) - 1;
        Some(Self {
            median,
            p90: sorted[rank],
            min: sorted[0],
            max: sorted[sorted.len() - 1],
            mad: middle(&deviations)?,
        })
    }

    /// The median plus three median absolute deviations.
    pub const fn upper(&self) -> f64 {
        3.0f64.mul_add(self.mad, self.median)
    }

    /// The median less three median absolute deviations.
    pub const fn lower(&self) -> f64 {
        (-3.0f64).mul_add(self.mad, self.median)
    }

    pub fn verdict(&self, limit: f64) -> Verdict {
        if self.upper() < limit {
            Verdict::Pass
        } else if self.lower() > limit {
            Verdict::Fail
        } else {
            Verdict::Inconclusive
        }
    }
}

/// One row of the summary: an input, or the aggregate of all of them.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub input: String,
    pub baseline: Spread,
    pub measured: Spread,
    /// The paired measured-to-baseline time ratio, run by run.
    pub time_ratio: Spread,
    pub baseline_peak_kib: f64,
    pub measured_peak_kib: f64,
    /// The paired measured-to-baseline peak-memory ratio, run by run.
    pub memory_ratio: Spread,
    pub time: Verdict,
    pub memory: Verdict,
}

/// Apply the budgets to `comparison`'s paired samples.
/// Every input has a row; the last row sums each run's compile times over
/// all inputs and compares the largest peaks.
pub fn summarize(samples: &[Sample], comparison: Comparison) -> Vec<Row> {
    let mut inputs: BTreeMap<&str, (Vec<&Sample>, Vec<&Sample>)> = BTreeMap::new();
    for sample in samples {
        let entry = inputs.entry(sample.input.as_str()).or_default();
        if sample.mode == comparison.baseline {
            entry.0.push(sample);
        } else if sample.mode == comparison.measured {
            entry.1.push(sample);
        }
    }
    let mut rows = Vec::new();
    let mut totals: BTreeMap<usize, (f64, f64, f64, f64)> = BTreeMap::new();
    let mut complete = true;
    for (input, (baseline, measured)) in &inputs {
        let paired = pairs(baseline, measured);
        let covered = paired.is_some();
        complete &= covered;
        let pairs = paired.unwrap_or_default();
        for (base, shade) in &pairs {
            let total = totals.entry(base.run).or_insert((0.0, 0.0, 0.0, 0.0));
            total.0 += base.wall_ns;
            total.1 += shade.wall_ns;
            total.2 = total.2.max(base.peak_kib);
            total.3 = total.3.max(shade.peak_kib);
        }
        let series: Vec<(f64, f64, f64, f64)> = pairs
            .iter()
            .map(|(base, shade)| (base.wall_ns, shade.wall_ns, base.peak_kib, shade.peak_kib))
            .collect();
        rows.push(row(input, &series, covered));
    }
    let series: Vec<(f64, f64, f64, f64)> = totals.into_values().collect();
    rows.push(row(AGGREGATE, &series, complete && !inputs.is_empty()));
    rows
}

/// The summary of `comparison` as tab-separated text, times in
/// milliseconds.
pub fn summary_tsv(rows: &[Row], comparison: Comparison) -> String {
    let Comparison { baseline, measured } = comparison;
    let mut out = format!(
        "input\t{baseline}_median_ms\t{baseline}_p90_ms\t{measured}_median_ms\t{measured}_p90_ms\ttime_ratio\ttime_ratio_upper\ttime_ratio_lower\ttime\t{baseline}_peak_kib\t{measured}_peak_kib\tmemory_ratio\tmemory_ratio_upper\tmemory\n",
    );
    for row in rows {
        let ms = |ns: f64| ns / 1_000_000.0;
        let _ = writeln!(
            out,
            "{}\t{:.3}\t{:.3}\t{:.3}\t{:.3}\t{:.4}\t{:.4}\t{:.4}\t{:?}\t{:.0}\t{:.0}\t{:.4}\t{:.4}\t{:?}",
            row.input,
            ms(row.baseline.median),
            ms(row.baseline.p90),
            ms(row.measured.median),
            ms(row.measured.p90),
            row.time_ratio.median,
            row.time_ratio.upper(),
            row.time_ratio.lower(),
            row.time,
            row.baseline_peak_kib,
            row.measured_peak_kib,
            row.memory_ratio.median,
            row.memory_ratio.upper(),
            row.memory,
        );
    }
    out
}

/// The samples of one input paired run by run, or `None` when a run
/// failed, is missing, or has no partner.
fn pairs<'a>(
    baseline: &[&'a Sample],
    measured: &[&'a Sample],
) -> Option<Vec<(&'a Sample, &'a Sample)>> {
    if baseline.is_empty() || baseline.len() != measured.len() {
        return None;
    }
    baseline
        .iter()
        .map(|base| {
            let shade = measured.iter().find(|shade| shade.run == base.run)?;
            (base.ok && shade.ok).then_some((*base, *shade))
        })
        .collect()
}

fn row(input: &str, series: &[(f64, f64, f64, f64)], complete: bool) -> Row {
    let column = |select: fn(&(f64, f64, f64, f64)) -> f64| -> Vec<f64> {
        series.iter().map(select).collect()
    };
    let empty = Spread {
        median: 0.0,
        p90: 0.0,
        min: 0.0,
        max: 0.0,
        mad: 0.0,
    };
    let spread = |values: Vec<f64>| Spread::of(&values).unwrap_or(empty);
    let time_ratio = spread(column(|sample| sample.1 / sample.0));
    let memory_ratio = spread(column(|sample| sample.3 / sample.2));
    let peak = |values: Vec<f64>| values.into_iter().fold(0.0, f64::max);
    let verdict = |spread: &Spread, limit: f64| {
        if complete {
            spread.verdict(limit)
        } else {
            Verdict::Incomplete
        }
    };
    Row {
        input: input.to_string(),
        baseline: spread(column(|sample| sample.0)),
        measured: spread(column(|sample| sample.1)),
        time: verdict(&time_ratio, TIME_LIMIT),
        memory: verdict(&memory_ratio, MEMORY_LIMIT),
        time_ratio,
        baseline_peak_kib: peak(column(|sample| sample.2)),
        measured_peak_kib: peak(column(|sample| sample.3)),
        memory_ratio,
    }
}

const fn middle(sorted: &[f64]) -> Option<f64> {
    let count = sorted.len();
    match count {
        0 => None,
        _ if count % 2 == 1 => Some(sorted[count / 2]),
        _ => Some(f64::midpoint(sorted[count / 2 - 1], sorted[count / 2])),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(input: &str, mode: &str, run: usize, wall_ns: f64, peak_kib: f64) -> Sample {
        Sample {
            input: input.to_string(),
            mode: mode.to_string(),
            run,
            wall_ns,
            peak_kib,
            ok: true,
        }
    }

    /// Ten identical pairs at `time` and `memory` ratios.
    fn steady(time: f64, memory: f64) -> Vec<Sample> {
        (0..10)
            .flat_map(|run| {
                [
                    sample("a.mojo", "baseline", run, 1000.0, 1000.0),
                    sample("a.mojo", "shadow", run, 1000.0 * time, 1000.0 * memory),
                ]
            })
            .collect()
    }

    #[test]
    fn the_budgets_are_strict() {
        for (time, expected) in [
            (1.19, Verdict::Pass),
            (1.20, Verdict::Inconclusive),
            (1.21, Verdict::Fail),
        ] {
            let rows = summarize(&steady(time, 1.0), SHADOW);
            assert_eq!(rows[0].time, expected, "time ratio {time}");
            assert_eq!(rows[1].input, AGGREGATE);
            assert_eq!(rows[1].time, expected, "aggregate at {time}");
        }
        for (memory, expected) in [
            (1.29, Verdict::Pass),
            (1.30, Verdict::Inconclusive),
            (1.31, Verdict::Fail),
        ] {
            assert_eq!(summarize(&steady(1.0, memory), SHADOW)[0].memory, expected);
        }
    }

    #[test]
    fn a_failed_or_unpaired_sample_is_incomplete() {
        let mut samples = steady(1.0, 1.0);
        samples[3].ok = false;
        let rows = summarize(&samples, SHADOW);
        assert_eq!(rows[0].time, Verdict::Incomplete);
        assert_eq!(rows[1].memory, Verdict::Incomplete);
        let mut samples = steady(1.0, 1.0);
        samples.pop();
        assert_eq!(summarize(&samples, SHADOW)[0].time, Verdict::Incomplete);
    }

    #[test]
    fn the_aggregate_sums_each_run_over_the_inputs() {
        let mut samples = steady(1.0, 1.0);
        samples.extend((0..10).flat_map(|run| {
            [
                sample("b.mojo", "baseline", run, 3000.0, 500.0),
                sample("b.mojo", "shadow", run, 4000.0, 500.0),
            ]
        }));
        let aggregate = summarize(&samples, SHADOW).pop().unwrap();
        assert!((aggregate.time_ratio.median - 1.25).abs() < 1e-9);
        assert_eq!(aggregate.time, Verdict::Fail);
        assert!((aggregate.baseline_peak_kib - 1000.0).abs() < 1e-9);
    }

    #[test]
    fn a_comparison_reads_its_own_modes() {
        let mut samples = steady(1.0, 1.0);
        for sample in &mut samples {
            sample.mode = match sample.mode.as_str() {
                "baseline" => LOWERING.baseline,
                _ => LOWERING.measured,
            }
            .to_string();
        }
        let rows = summarize(&samples, LOWERING);
        assert_eq!(rows[0].time, Verdict::Pass);
        assert!(summary_tsv(&rows, LOWERING).starts_with("input\tmir_median_ms\t"));
        assert_eq!(summarize(&samples, SHADOW)[0].time, Verdict::Incomplete);
    }
}
