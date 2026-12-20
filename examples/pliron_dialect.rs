//! The dialect shadow's measurement tool: one input, one mode per process,
//! so a wrapper (`scripts/bench-pliron-dialect`) can read each process's
//! own wall time and peak memory.
//!
//! ```text
//! pliron_dialect --input PATH --mode baseline|shadow --metrics PATH
//! pliron_dialect --summarize SAMPLES.tsv --comparison shadow
//! ```
//!
//! `baseline` compiles the input with `Compiler::default()` to the shadow
//! point, `CompiledProgram::lit_lowered_mir` (`docs/notes/hlcf-dialect.md`,
//! decision 2). `shadow` compiles it the same way and then runs what the
//! shadow adds per compile (`mojito_dialect::measure::shadow`: import,
//! verify, `operation_hash`, export), each phase timed on its own. The
//! export hands back one item at a time and holds none. No text is made.
//!
//! A failure writes an error row and exits nonzero: an input a mode cannot
//! cover never reports a fast one in its place.

use std::fmt::Write as _;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use mojito::Compiler;
use mojito::dialect::measure::{self, Comparison, Sample};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Baseline,
    Shadow,
}

impl Mode {
    const ALL: [Self; 2] = [Self::Baseline, Self::Shadow];

    const fn name(self) -> &'static str {
        match self {
            Self::Baseline => measure::SHADOW.baseline,
            Self::Shadow => measure::SHADOW.measured,
        }
    }
}

struct Options {
    input: PathBuf,
    mode: Mode,
    metrics: PathBuf,
}

/// What one run measured, as the fields of its metrics row.
#[derive(Default)]
struct Metrics {
    phases: Vec<(String, u128)>,
    functions: usize,
    hash: Option<u64>,
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let outcome = match value_of(&arguments, "--summarize") {
        Some(samples) => {
            comparison(&arguments).and_then(|comparison| summarize(Path::new(&samples), comparison))
        }
        None => parse(&arguments).and_then(|options| run(&options)),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("pliron_dialect: {message}");
            ExitCode::FAILURE
        }
    }
}

fn value_of(arguments: &[String], flag: &str) -> Option<String> {
    arguments
        .iter()
        .position(|argument| argument == flag)
        .and_then(|position| arguments.get(position + 1))
        .cloned()
}

fn parse(arguments: &[String]) -> Result<Options, String> {
    let required =
        |flag: &str| value_of(arguments, flag).ok_or_else(|| format!("{flag} is required"));
    let name = required("--mode")?;
    let mode = Mode::ALL
        .into_iter()
        .find(|mode| mode.name() == name)
        .ok_or_else(|| format!("unknown mode `{name}`"))?;
    Ok(Options {
        input: required("--input")?.into(),
        mode,
        metrics: required("--metrics")?.into(),
    })
}

/// The comparison `--comparison` names.
fn comparison(arguments: &[String]) -> Result<Comparison, String> {
    match value_of(arguments, "--comparison").as_deref() {
        Some("shadow") => Ok(measure::SHADOW),
        other => Err(format!("unknown comparison `{}`", other.unwrap_or(""))),
    }
}

fn run(options: &Options) -> Result<(), String> {
    let measured = measure_shadow(options);
    std::fs::write(&options.metrics, metrics_row(options, &measured))
        .map_err(|error| format!("{}: {error}", options.metrics.display()))?;
    measured.map(drop)
}

fn measure_shadow(options: &Options) -> Result<Metrics, String> {
    let mut metrics = Metrics::default();
    let started = Instant::now();
    let compiled = Compiler::default()
        .compile_path(&options.input)
        .map_err(|error| error.to_string())?;
    let program = compiled.lit_lowered_mir();
    metrics
        .phases
        .push(("front_end".to_string(), started.elapsed().as_nanos()));
    metrics.functions = program.functions.len();
    if options.mode == Mode::Shadow {
        let shadow = measure::shadow(program, &|span| compiled.source_point(span))
            .map_err(|error| error.to_string())?;
        if shadow.bodies != metrics.functions {
            return Err(format!(
                "the export holds {} bodies, not the program's {}",
                shadow.bodies, metrics.functions
            ));
        }
        metrics.phases.extend(
            shadow
                .phases
                .into_iter()
                .map(|(phase, nanoseconds)| (phase.to_string(), nanoseconds)),
        );
        metrics.hash = Some(shadow.hash);
    }
    black_box(compiled);
    Ok(metrics)
}

fn metrics_row(options: &Options, measured: &Result<Metrics, String>) -> String {
    let mut row = format!(
        "{{\"input\":{},\"mode\":\"{}\"",
        quoted(&options.input.display().to_string()),
        options.mode.name()
    );
    match measured {
        Ok(metrics) => {
            let _ = write!(row, ",\"status\":\"ok\",\"phases_ns\":{{");
            for (index, (name, nanoseconds)) in metrics.phases.iter().enumerate() {
                let comma = if index == 0 { "" } else { "," };
                let _ = write!(row, "{comma}\"{name}\":{nanoseconds}");
            }
            let _ = write!(row, "}},\"functions\":{}", metrics.functions);
            if let Some(hash) = metrics.hash {
                let _ = write!(row, ",\"hash\":\"{hash:016x}\"");
            }
        }
        Err(error) => {
            let _ = write!(row, ",\"status\":\"error\",\"error\":{}", quoted(error));
        }
    }
    row.push_str("}\n");
    row
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            control if control.is_control() => {
                let _ = write!(out, "\\u{:04x}", control as u32);
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Summarize raw samples: tab-separated `input`, `mode`, `run`,
/// `wall_ns`, `peak_kib`, `status`, under one header line.
fn summarize(samples: &Path, comparison: Comparison) -> Result<(), String> {
    let text = std::fs::read_to_string(samples)
        .map_err(|error| format!("{}: {error}", samples.display()))?;
    let parsed = text
        .lines()
        .skip(1)
        .filter(|line| !line.is_empty())
        .map(sample)
        .collect::<Result<Vec<_>, _>>()?;
    let rows = measure::summarize(&parsed, comparison);
    print!("{}", measure::summary_tsv(&rows, comparison));
    Ok(())
}

fn sample(line: &str) -> Result<Sample, String> {
    let fields: Vec<&str> = line.split('\t').collect();
    let [input, mode, run, wall_ns, peak_kib, status] = fields.as_slice() else {
        return Err(format!("a sample has six fields: `{line}`"));
    };
    let number = |field: &str| {
        field
            .parse::<f64>()
            .map_err(|error| format!("`{field}`: {error}"))
    };
    Ok(Sample {
        input: (*input).to_string(),
        mode: (*mode).to_string(),
        run: run.parse().map_err(|error| format!("`{run}`: {error}"))?,
        wall_ns: number(wall_ns)?,
        peak_kib: number(peak_kib)?,
        ok: *status == "ok",
    })
}
