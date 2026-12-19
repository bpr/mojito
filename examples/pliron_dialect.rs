//! The dialects' measurement tool: one input, one mode per process, so a
//! wrapper (`scripts/bench-pliron-dialect`) can read each process's own
//! wall time and peak memory.
//!
//! ```text
//! pliron_dialect --input PATH --mode baseline|shadow|mir|dialects --metrics PATH
//! pliron_dialect --summarize SAMPLES.tsv --comparison shadow|lowering
//! ```
//!
//! `baseline` compiles the input with `Compiler::default()` to the shadow
//! point, `CompiledProgram::elaborated_mir` (`docs/notes/hlcf-dialect.md`,
//! decision 2). `shadow` compiles it the same way and then runs what the
//! shadow adds per compile (`mojito_dialect::measure::shadow`: import,
//! verify, `operation_hash`, export), each phase timed on its own. The
//! export hands back one item at a time and holds none. No text is made.
//!
//! `mir` and `dialects`, in a build with the `backend-pliron` feature,
//! compile the input to its drop-elaborated
//! program and take that to a verified `llvm` dialect module: `mir`
//! elaborates it by `mono`, runs the concrete pipeline over MIR, and lowers
//! it by the MIR-to-LLVM lowering; `dialects` elaborates its generators to
//! `kgen.func` ops, runs the pipeline over them, and lowers them through
//! the dialects (`docs/notes/dialect-lowering.md` §Measurement). Their
//! metrics row holds two windows, each its time and the most the process's
//! live heap grew over where it began: the lowering alone (`lowering_*`),
//! from the `LoweredMir` for `mir` and from the elaborator's module, its
//! passes run, for `dialects`; and the whole path around it (`path_*`),
//! from the drop-elaborated program on.
//! `functions` counts the concrete functions the mode's lowering takes:
//! after the MIR pipeline for `mir`, and as the elaborator builds them,
//! before the pipeline, for `dialects`.
//!
//! A failure writes an error row and exits nonzero: an input a mode cannot
//! cover never reports a fast one in its place.

use std::alloc::{GlobalAlloc, Layout, System};
use std::fmt::Write as _;
use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Instant;

use mojito::Compiler;
use mojito::dialect::measure::{self, Comparison, Sample};

#[global_allocator]
static HEAP: CountingHeap = CountingHeap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Baseline,
    Shadow,
    Mir,
    Dialects,
}

impl Mode {
    const ALL: [Self; 4] = [Self::Baseline, Self::Shadow, Self::Mir, Self::Dialects];

    const fn name(self) -> &'static str {
        match self {
            Self::Baseline => measure::SHADOW.baseline,
            Self::Shadow => measure::SHADOW.measured,
            Self::Mir => measure::LOWERING.baseline,
            Self::Dialects => measure::LOWERING.measured,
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
    /// The lowering alone, without the concrete pipeline's passes.
    lowering: Option<Window>,
    /// The whole path from the drop-elaborated program, the lowering
    /// included.
    path: Option<Window>,
}

/// What one window of the run cost on its own.
#[derive(Clone, Copy)]
struct Window {
    nanoseconds: u128,
    /// The most the process's live heap grew over where the window began.
    heap_peak_bytes: i64,
}

/// The system allocator, keeping the process's live heap and its peak.
///
/// Both elaborators run on a thread of their own
/// (`mojito::native::mono::on_elaborator_stack`), which the caller waits
/// on, so one thread allocates at a time, and the counters are read and
/// written without a locked instruction, which would slow every
/// allocation the windows time.
struct CountingHeap;

static LIVE: AtomicI64 = AtomicI64::new(0);
static PEAK: AtomicI64 = AtomicI64::new(0);

impl CountingHeap {
    fn count(bytes: i64) {
        let live = LIVE.load(Ordering::Relaxed) + bytes;
        LIVE.store(live, Ordering::Relaxed);
        if live > PEAK.load(Ordering::Relaxed) {
            PEAK.store(live, Ordering::Relaxed);
        }
    }

    /// Run `work`, and return what it cost: its time, and the most the
    /// process's live heap grew while it ran. A window may hold another.
    #[cfg(feature = "backend-pliron")]
    fn window<T>(work: impl FnOnce() -> T) -> (T, Window) {
        let before = LIVE.load(Ordering::Relaxed);
        let enclosing = PEAK.load(Ordering::Relaxed);
        PEAK.store(before, Ordering::Relaxed);
        let started = Instant::now();
        let done = work();
        let nanoseconds = started.elapsed().as_nanos();
        let peak = PEAK.load(Ordering::Relaxed);
        PEAK.store(enclosing.max(peak), Ordering::Relaxed);
        let window = Window {
            nanoseconds,
            heap_peak_bytes: peak - before,
        };
        (done, window)
    }
}

// SAFETY: every call forwards to `System` with the caller's own arguments;
// the counters are atomics, so counting allocates nothing.
unsafe impl GlobalAlloc for CountingHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        Self::count(layout.size() as i64);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        Self::count(-(layout.size() as i64));
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        Self::count(layout.size() as i64);
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        Self::count(new_size as i64 - layout.size() as i64);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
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
        Some("lowering") => Ok(measure::LOWERING),
        other => Err(format!("unknown comparison `{}`", other.unwrap_or(""))),
    }
}

fn run(options: &Options) -> Result<(), String> {
    let measured = measure_input(options);
    std::fs::write(&options.metrics, metrics_row(options, &measured))
        .map_err(|error| format!("{}: {error}", options.metrics.display()))?;
    measured.map(drop)
}

fn measure_input(options: &Options) -> Result<Metrics, String> {
    match options.mode {
        Mode::Baseline | Mode::Shadow => measure_shadow(options),
        Mode::Mir | Mode::Dialects => measure_lowering(options),
    }
}

fn measure_shadow(options: &Options) -> Result<Metrics, String> {
    let mut metrics = Metrics::default();
    let started = Instant::now();
    let compiled = Compiler::default()
        .compile_path(&options.input)
        .map_err(|error| error.to_string())?;
    let program = compiled.elaborated_mir();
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

/// Compile the input to its drop-elaborated program and take that to the
/// `llvm` dialect by the mode's lowering, elaboration and the concrete
/// pipeline included, whose phases are the lowering's own `--timings`
/// spans: `mir` elaborates by `mono` and runs the pipeline over MIR, and
/// `dialects` elaborates the program's generators and runs the pipeline
/// over their `kgen.func` ops. Within that path, the lowering alone is
/// `lower/` from the `LoweredMir` for `mir`, and for `dialects` the
/// conversions from the elaborator's module once the rest of the pipeline
/// has run over it, as the MIR path runs it before `lower-memory`. Its
/// time adds that of `place-for-lowering`, which readies the module for
/// the lowering before the passes, as `lower/` places its own spans.
#[cfg(feature = "backend-pliron")]
fn measure_lowering(options: &Options) -> Result<Metrics, String> {
    use mojito::backend::pliron::{
        self, CompileOptions, NativeLowering, NativeTarget, StagedProgram,
    };

    let started = Instant::now();
    let triple = mojito::native::target::Triple::host().ok_or("no native target for this host")?;
    let target = NativeTarget::new(triple);
    let source = std::fs::read_to_string(&options.input).map_err(|error| error.to_string())?;
    let compiled = Compiler::default()
        .with_target(target.clone())
        .compile_source(&source, &options.input)
        .map_err(|error| error.to_string())?;
    compiled.elaborated_mir();
    let lowering = NativeLowering::parse(options.mode.name())?;
    let sources = vec![(options.input.display().to_string(), source)];
    let compile_options = |entries: &std::collections::HashMap<String, String>| CompileOptions {
        entries: ["main", "__toplevel__"]
            .into_iter()
            .filter(|entry| entries.contains_key(*entry))
            .map(ToString::to_string)
            .collect(),
        sources: sources.clone(),
        target: target.clone(),
        trace_lifecycle: false,
        lowering,
    };
    let mut metrics = Metrics {
        phases: vec![("front_end".to_string(), started.elapsed().as_nanos())],
        ..Metrics::default()
    };

    mojito::timing::enable();
    let (lowered, path) = CountingHeap::window(|| -> Result<_, String> {
        match lowering {
            NativeLowering::Mir => {
                let concrete = compiled.concrete_mir().map_err(|error| error.to_string())?;
                let options = compile_options(&concrete.entries);
                let lowered = mojito::mir::lower_memory(concrete.program.clone())
                    .map_err(|findings| findings.join("\n"))?;
                let (module, window) =
                    CountingHeap::window(|| pliron::lower_to_llvm(concrete, &lowered, &options));
                let module =
                    module.map_err(|error| error.display_with_sources(&options.sources))?;
                Ok((module, concrete.program.functions.len(), window))
            }
            NativeLowering::Dialects => {
                let mut context = mojito::dialect::pliron::context::Context::new();
                mojito::dialect::register(&mut context).map_err(|error| error.to_string())?;
                let lines = pliron::SourceLines::new(&sources);
                let elaborated = compiled
                    .elaborate_generators_placed(&mut context, Some(&|span| lines.point(span)))
                    .map_err(|error| error.to_string())?;
                let options = compile_options(&elaborated.entries);
                let functions = elaborated.instances.len();
                let mut staged = StagedProgram {
                    context,
                    module: elaborated.module,
                    entries: elaborated.entries,
                    pipeline: compiled.concrete_pipeline(),
                    exports: compiled.exports(),
                    locate: &|span| compiled.source_point(span),
                };
                pliron::finish_staged_program(&mut staged, &options)
                    .map_err(|error| error.display_with_sources(&options.sources))?;
                let (module, window) =
                    CountingHeap::window(|| pliron::lower_finished_to_llvm(staged, &options));
                let module =
                    module.map_err(|error| error.display_with_sources(&options.sources))?;
                Ok((module, functions, window))
            }
        }
    });
    metrics.path = Some(path);
    let (module, functions, mut window) = lowered?;
    black_box(module);
    metrics.functions = functions;
    metrics.phases.extend(spans(&mojito::timing::report()));
    window.nanoseconds += metrics
        .phases
        .iter()
        .filter(|(phase, _)| phase == PLACE_FOR_LOWERING)
        .map(|(_, nanoseconds)| nanoseconds)
        .sum::<u128>();
    metrics.lowering = Some(window);
    Ok(metrics)
}

/// The phase that gives the elaborator's ops the lowering's locations and
/// names before the rest of the pipeline runs over them
/// (`mojito_dialect::lowering_detail::place_for_lowering`).
#[cfg(feature = "backend-pliron")]
const PLACE_FOR_LOWERING: &str = "place-for-lowering";

/// The top-level spans of a `--timings` report, in nanoseconds.
#[cfg(feature = "backend-pliron")]
fn spans(report: &str) -> Vec<(String, u128)> {
    report
        .lines()
        .filter_map(|line| {
            let mut cells = line.strip_prefix("timing\t")?.split('\t');
            let path = cells.next().filter(|path| !path.contains('.'))?;
            let microseconds: u128 = cells.next()?.parse().ok()?;
            Some((path.to_string(), microseconds * 1_000))
        })
        .collect()
}

#[cfg(not(feature = "backend-pliron"))]
fn measure_lowering(options: &Options) -> Result<Metrics, String> {
    Err(format!(
        "mode `{}` needs a build with the `backend-pliron` feature",
        options.mode.name()
    ))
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
            for (name, window) in [("lowering", metrics.lowering), ("path", metrics.path)] {
                if let Some(window) = window {
                    let _ = write!(
                        row,
                        ",\"{name}_ns\":{},\"{name}_heap_peak_bytes\":{}",
                        window.nanoseconds, window.heap_peak_bytes
                    );
                }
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
