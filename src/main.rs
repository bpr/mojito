use mojito::dialect::pliron::op::Op;
use mojito::dialect::pliron::operation::verify_operation;
use mojito::dialect::pliron::printable::Printable;
use mojito::{
    BackendKind, Compiler, CompilerError, LinkOptions, ModuleError, ParseError, lex,
    parse_diagnostics,
};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// mojito doubles as a small **syntax-analysis tool**. With no arguments it
/// runs the built-in demo; otherwise the first argument selects a pipeline stage
/// to run over a file (or stdin), so you can inspect the tokens or the AST:
///
/// ```text
/// mojito lex   [FILE]   # the token stream, one per line
/// mojito parse [FILE]   # the parsed AST (pretty-printed)
/// mojito check [FILE]   # compile through ownership; report ok / the error
/// mojito run   [FILE]   # the full pipeline; print output + final bindings
/// mojito emit-mir [FILE] # compile and print the program's artifact module
/// mojito import-mojo [FILE] # print the module the compile's first pass reads
/// mojito emit-dialect [FILE] # print the program's Pliron dialect module
/// mojito exec  [FILE]   # execute an artifact
/// mojito opt [--link] [--pass NAME]... [--emit-dialect] [FILE] # run named passes, print the result
/// mojito demo           # the built-in showcase (also the no-arg default)
/// ```
///
/// A `FILE` of `-`, or its absence, reads from standard input.
fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse_cli_args(raw) {
        Ok(cli) => cli,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };

    let (command, file) = (
        cli.args.first().map(String::as_str),
        cli.args.get(1).map(String::as_str),
    );
    if command != Some("compile") && cli.emit.is_some() {
        eprintln!("--emit is only valid with the compile command");
        return ExitCode::FAILURE;
    }
    if !matches!(command, Some("compile" | "link" | "precompile")) && cli.output.is_some() {
        eprintln!("--output is only valid with the compile, link, and precompile commands");
        return ExitCode::FAILURE;
    }
    if command != Some("compile") && cli.print_toolchain {
        eprintln!("--print-toolchain is only valid with the compile command");
        return ExitCode::FAILURE;
    }
    if !matches!(command, Some("compile" | "run"))
        && (cli.native_opt.is_some() || cli.native_debug.is_some() || cli.has_target_flags())
    {
        eprintln!(
            "--native-opt, --target, --target-cpu, --target-features, and --native-debug are \
             only valid with the compile and run commands"
        );
        return ExitCode::FAILURE;
    }
    warn_unknown_target_features(&cli);
    if !matches!(command, Some("compile" | "run" | "link")) && cli.runtime_lib.is_some() {
        eprintln!("--runtime-lib is only valid with the compile, run, and link commands");
        return ExitCode::FAILURE;
    }
    if command != Some("opt") && cli.opt.is_given() {
        eprintln!("--pass, --link, and --emit-dialect are only valid with the opt command");
        return ExitCode::FAILURE;
    }
    if cli.timings {
        mojito::timing::enable();
    }
    #[cfg(feature = "backend-pliron")]
    if let Some(path) = &cli.runtime_lib {
        mojito::backend::pliron::set_runtime_override(PathBuf::from(path));
    }
    #[cfg(not(feature = "backend-pliron"))]
    if cli.runtime_lib.is_some() {
        eprintln!("--runtime-lib requires a build with the backend-pliron feature");
        return ExitCode::FAILURE;
    }
    let code = run_command(command, file, &cli);
    // Failed commands report their phases too; the report is empty unless
    // `--timings` enabled collection.
    eprint!("{}", mojito::timing::report());
    code
}

fn run_command(command: Option<&str>, file: Option<&str>, cli: &CliArgs) -> ExitCode {
    let _total = mojito::timing::span("total");
    match command {
        None => ExitCode::SUCCESS,
        Some("lex") => stage("lex", file, run_lex),
        Some("parse") => stage_parse(file),
        Some("check") => stage_check("check", file, cli, CompilerError::to_string),
        Some("own") => stage_check("own", file, cli, describe_ownership),
        Some("run") => stage_run(file, cli),
        Some("emit-mir") => stage_emit_mir(file, cli),
        Some("import-mojo") => stage_import_mojo(file, cli),
        Some("emit-dialect") => stage_emit_dialect(file, cli),
        Some("compile") => stage_compile(file, cli),
        Some("link") => stage_link(file, cli),
        Some("precompile") => stage_precompile(file, cli),
        Some("exec") => stage_exec(file, cli),
        Some("opt") => stage_opt(file, cli),
        Some("-h" | "--help" | "help") => {
            print_usage();
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("unknown command '{other}'\n");
            print_usage();
            ExitCode::FAILURE
        }
    }
}

struct CliArgs {
    backend: BackendKind,
    args: Vec<String>,
    link_options: LinkOptions,
    /// `--emit KIND` for `compile` (parsed by the backend; raw here so the
    /// default build carries no backend types).
    emit: Option<String>,
    /// `-o`/`--output PATH` for `compile`, `link`, and `precompile`.
    output: Option<String>,
    /// `--native-opt LEVEL` for `compile`/`run --backend pliron` (parsed by
    /// the backend; raw here so the default build carries no backend types).
    native_opt: Option<String>,
    /// `--target TRIPLE` (the pin's `--target-triple`) for `compile`/`run`
    /// (parsed into the checked native target; raw here for the same
    /// reason).
    target: Option<String>,
    /// `--target-cpu CPU` for `compile`/`run` (parsed into the checked
    /// native target).
    target_cpu: Option<String>,
    /// `--target-features LIST` for `compile`/`run` (parsed into the checked
    /// native target).
    target_features: Option<String>,
    /// `--print-toolchain` for `compile`: report the resolved external
    /// toolchain (tools, versions, runtime archive) instead of compiling.
    print_toolchain: bool,
    /// `--timings`: print `timing\t<phase>\t<micros>...` lines to stderr for
    /// each pipeline phase (see `mojito_common::timing`) —
    /// the bench driver's channel.
    timings: bool,
    /// `--native-debug LEVEL` for `compile`/`run --backend pliron` (parsed
    /// by the backend; raw here so the default build carries no backend
    /// types).
    native_debug: Option<String>,
    /// `--runtime-lib PATH` for `compile`/`run`/`link`: explicit runtime
    /// archive, first in the backend's ordered discovery contract.
    runtime_lib: Option<String>,
    /// `-D NAME[=VALUE]` (also `--define`): the compile-time defines every
    /// compiling command folds `get_env` against, in occurrence order.
    defines: Vec<(String, String)>,
    /// The options only `opt` takes.
    opt: OptOptions,
}

/// What `opt` does to an artifact.
#[derive(Default)]
struct OptOptions {
    /// `--pass NAME`, repeatable: the passes to run, in order.
    passes: Vec<String>,
    /// `--emit-dialect`: print an artifact as plain dialect text, after its
    /// passes.
    emit_dialect: bool,
    /// `--link`: declare what the package the module links declares in the
    /// module itself, before the passes.
    link_package: bool,
}

impl OptOptions {
    const fn is_given(&self) -> bool {
        !self.passes.is_empty() || self.emit_dialect || self.link_package
    }
}

impl CliArgs {
    /// Whether any of `--target`, `--target-cpu`, or `--target-features` was
    /// given.
    const fn has_target_flags(&self) -> bool {
        self.target.is_some() || self.target_cpu.is_some() || self.target_features.is_some()
    }

    /// A compiler over the command line's module roots and compile-time
    /// defines that runs on `backend`.
    fn compiler(&self, backend: BackendKind) -> Compiler {
        Compiler::new(self.link_options.clone(), backend).with_defines(self.defines.clone())
    }
}

/// Extract global options from anywhere on the command line. Local imports win,
/// then CLI roots in occurrence order, then the bundled stdlib fallback.
fn parse_cli_args(raw: Vec<String>) -> Result<CliArgs, String> {
    let mut backend = BackendKind::Vm;
    let mut args = Vec::new();
    let mut roots = Vec::<PathBuf>::new();
    let mut emit = None;
    let mut output = None;
    let mut native_opt = None;
    let mut target = None;
    let mut target_cpu = None;
    let mut target_features = None;
    let mut print_toolchain = false;
    let mut timings = false;
    let mut native_debug = None;
    let mut runtime_lib = None;
    let mut opt = OptOptions::default();
    let mut defines = Vec::new();
    let mut iter = raw.into_iter();
    while let Some(arg) = iter.next() {
        if let Some(name) = arg.strip_prefix("--backend=") {
            backend = BackendKind::parse(name)?;
        } else if arg == "--backend" {
            let name = iter.next().ok_or("--backend requires a name")?;
            backend = BackendKind::parse(&name)?;
        } else if let Some(path) = arg.strip_prefix("--module-path=") {
            require_path("--module-path", path, &mut roots)?;
        } else if arg == "--module-path" || arg == "-I" {
            let path = iter
                .next()
                .ok_or_else(|| format!("{arg} requires a path"))?;
            require_path(&arg, &path, &mut roots)?;
        } else if let Some(path) = arg.strip_prefix("--stdlib=") {
            require_path("--stdlib", path, &mut roots)?;
        } else if arg == "--stdlib" {
            let path = iter.next().ok_or("--stdlib requires a path")?;
            require_path("--stdlib", &path, &mut roots)?;
        } else if let Some(kind) = arg.strip_prefix("--emit=") {
            emit = Some(kind.to_string());
        } else if arg == "--emit" {
            emit = Some(iter.next().ok_or("--emit requires a kind")?);
        } else if let Some(path) = arg.strip_prefix("--output=") {
            output = Some(path.to_string());
        } else if arg == "-o" || arg == "--output" {
            output = Some(
                iter.next()
                    .ok_or_else(|| format!("{arg} requires a path"))?,
            );
        } else if let Some(level) = arg.strip_prefix("--native-opt=") {
            native_opt = Some(level.to_string());
        } else if arg == "--native-opt" {
            native_opt = Some(iter.next().ok_or("--native-opt requires a level")?);
        } else if let Some(triple) = arg
            .strip_prefix("--target=")
            .or_else(|| arg.strip_prefix("--target-triple="))
        {
            target = Some(triple.to_string());
        } else if arg == "--target" || arg == "--target-triple" {
            target = Some(
                iter.next()
                    .ok_or_else(|| format!("{arg} requires a triple"))?,
            );
        } else if let Some(cpu) = arg.strip_prefix("--target-cpu=") {
            target_cpu = Some(cpu.to_string());
        } else if arg == "--target-cpu" {
            target_cpu = Some(iter.next().ok_or("--target-cpu requires a CPU")?);
        } else if let Some(features) = arg.strip_prefix("--target-features=") {
            target_features = Some(features.to_string());
        } else if arg == "--target-features" {
            target_features = Some(
                iter.next()
                    .ok_or("--target-features requires a feature list")?,
            );
        } else if arg == "--print-toolchain" {
            print_toolchain = true;
        } else if arg == "--timings" {
            timings = true;
        } else if let Some(level) = arg.strip_prefix("--native-debug=") {
            native_debug = Some(level.to_string());
        } else if arg == "--native-debug" {
            native_debug = Some(iter.next().ok_or("--native-debug requires a level")?);
        } else if let Some(path) = arg.strip_prefix("--runtime-lib=") {
            runtime_lib = Some(path.to_string());
        } else if arg == "--runtime-lib" {
            runtime_lib = Some(iter.next().ok_or("--runtime-lib requires a path")?);
        } else if arg == "-D" || arg == "--define" {
            let define = iter
                .next()
                .ok_or_else(|| format!("{arg} requires a NAME[=VALUE]"))?;
            defines.push(parse_define(&arg, &define)?);
        } else if let Some(define) = arg
            .strip_prefix("--define=")
            .or_else(|| arg.strip_prefix("-D"))
        {
            defines.push(parse_define("-D", define)?);
        } else if let Some(name) = arg.strip_prefix("--pass=") {
            opt.passes.push(name.to_string());
        } else if arg == "--pass" {
            opt.passes
                .push(iter.next().ok_or("--pass requires a name")?);
        } else if arg == "--emit-dialect" {
            opt.emit_dialect = true;
        } else if arg == "--link" {
            opt.link_package = true;
        } else if arg.starts_with('-') && arg != "-" && !matches!(arg.as_str(), "-h" | "--help") {
            return Err(format!("unknown option '{arg}'"));
        } else {
            args.push(arg);
        }
    }
    roots.extend(LinkOptions::default().search_roots);
    Ok(CliArgs {
        backend,
        args,
        link_options: LinkOptions {
            search_roots: roots,
        },
        emit,
        output,
        native_opt,
        target,
        target_cpu,
        target_features,
        print_toolchain,
        timings,
        native_debug,
        runtime_lib,
        opt,
        defines,
    })
}

/// One `-D NAME[=VALUE]` define: `NAME` alone defines it as the empty
/// string.
fn parse_define(option: &str, define: &str) -> Result<(String, String), String> {
    let (name, value) = define.split_once('=').unwrap_or((define, ""));
    if name.is_empty() {
        return Err(format!(
            "{option} requires a non-empty NAME in NAME[=VALUE]"
        ));
    }
    Ok((name.to_string(), value.to_string()))
}

fn require_path(option: &str, path: &str, roots: &mut Vec<PathBuf>) -> Result<(), String> {
    if path.is_empty() {
        Err(format!("{option} requires a non-empty path"))
    } else {
        roots.push(PathBuf::from(path));
        Ok(())
    }
}

fn format_module_error(err: &ModuleError, entry_path: &str, entry_source: &str) -> String {
    match err {
        ModuleError::Parse { module, err } => {
            if module == entry_path {
                format_parse_error(module, entry_source, err)
            } else {
                std::fs::read_to_string(module).map_or_else(
                    |_| format!("in module '{module}': {err}"),
                    |source| format_parse_error(module, &source, err),
                )
            }
        }
        _ => err.to_string(),
    }
}

/// Run a stage that operates on the **linked program** (so `from module import …`
/// is resolved when a file path is given). Used by `check`/`own`.
/// `check` and `own`: compile the program as `run` does, through ownership
/// analysis and drop elaboration, importing the bundled library's package,
/// and report `ok` or the first error, described by `describe`.
fn stage_check(
    name: &str,
    file: Option<&str>,
    cli: &CliArgs,
    describe: fn(&CompilerError) -> String,
) -> ExitCode {
    let compiler = cli.compiler(BackendKind::Vm);
    let _frontend = mojito::timing::span("frontend");
    match compile_input_describing(&compiler, file, describe) {
        Ok(_) => {
            println!("ok");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{name} error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `own`'s description of an error: an ownership violation names its source
/// byte range.
fn describe_ownership(error: &CompilerError) -> String {
    match error {
        CompilerError::Ownership(error) => {
            let (start, end) = error.span();
            format!("{error} (bytes {start}..{end})")
        }
        error => error.to_string(),
    }
}

/// `run`, routed through the selected backend (over the linked program).
fn stage_run(file: Option<&str>, cli: &CliArgs) -> ExitCode {
    let result = match cli.backend {
        BackendKind::Pliron => run_program_native(file, cli),
        backend => run_program(file, backend, cli),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("run error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `run --backend pliron`: compile the program natively (the advertised
/// subset — scalars, string literals, and `print` through the runtime ABI;
/// anything outside it rejects with the backend's contextual diagnostic,
/// never a VM fallback), link a temporary executable, run it, and forward its
/// output and exit status. Checked native traps map back to the VM's
/// runtime-error text for parity.
#[cfg(feature = "backend-pliron")]
fn run_program_native(file: Option<&str>, cli: &CliArgs) -> Result<(), String> {
    use mojito::backend::pliron;

    let opt = native_opt_level(cli)?;
    let debug = native_debug_level(cli)?;
    // Missing or incompatible external tools fail here, before any frontend
    // or lowering work — the same front door as `compile`.
    pliron::check_toolchain(&native_target(cli)?, opt, pliron::EmitKind::Exe)?;
    let mut module = compile_native_module(file, cli)?;
    let exe = std::env::temp_dir().join(format!(".mojito-run.{}", std::process::id()));
    let ran = module
        .write_executable(&exe, opt, debug)
        .map_err(|e| e.to_string())
        .and_then(|()| {
            // `output()` would silently null the child's stdin; `input()`
            // programs must see the CLI's own stdin (EOF included).
            std::process::Command::new(&exe)
                .stdin(std::process::Stdio::inherit())
                .output()
                .map_err(|e| format!("cannot run native executable: {e}"))
        });
    let _ = std::fs::remove_file(&exe);
    let output = ran?;
    print!("{}", String::from_utf8_lossy(&output.stdout));
    let trap = output
        .status
        .code()
        .and_then(pliron::TrapCategory::from_exit_code);
    // A recognized trap already reported itself on the executable's stderr;
    // suppress that line and re-render the category as the CLI diagnostic
    // (VM-parity text when the category has a VM analog).
    if trap.is_none() {
        eprint!("{}", String::from_utf8_lossy(&output.stderr));
    }
    match output.status.code() {
        Some(0) => Ok(()),
        Some(code) => match trap {
            // The runtime wrote `unhandled error: <message>` to stderr;
            // re-render that exact text as the CLI diagnostic — byte parity
            // with the VM's `RuntimeError::Raised` display.
            Some(pliron::TrapCategory::UnhandledError) => {
                Err(String::from_utf8_lossy(&output.stderr)
                    .trim_end()
                    .to_string())
            }
            Some(category) => match category.vm_message() {
                Some(message) => Err(format!("Type error: {message}")),
                None => Err(format!(
                    "native runtime trap: {}",
                    category.runtime_message()
                )),
            },
            None => Err(format!("native executable exited with status {code}")),
        },
        None => Err("native executable terminated by a signal".to_string()),
    }
}

#[cfg(not(feature = "backend-pliron"))]
fn run_program_native(_file: Option<&str>, _cli: &CliArgs) -> Result<(), String> {
    Err(
        "this mojito build lacks the `backend-pliron` feature; rebuild with \
         `cargo build --features backend-pliron` (requires LLVM 23.1 — see \
         docs/notes/pliron-stage0.md)"
            .to_string(),
    )
}

fn run_program(file: Option<&str>, backend: BackendKind, cli: &CliArgs) -> Result<(), String> {
    let compiler = cli.compiler(backend);
    let compiler = if cli.has_target_flags() {
        compiler.with_target(native_target(cli)?)
    } else {
        compiler
    };
    let compiled = {
        let _frontend = mojito::timing::span("frontend");
        compile_input(&compiler, file)?
    };
    // `mojo run` prints what the elaboration's compile-time applications
    // printed before the program's own output.
    let execution = {
        let _backend_span = mojito::timing::span("backend");
        compiler
            .execute_keeping_output(&compiled)
            .map_err(|failure| {
                print!("{}{}", failure.compile_time_output, failure.output);
                eprint!("{}{}", failure.compile_time_stderr, failure.stderr);
                failure.error.to_string()
            })?
    };
    print!("{}", execution.compile_time_output);
    eprint!("{}", execution.compile_time_stderr);
    print!("{}", execution.output);
    eprint!("{}", execution.stderr);
    // Echo final bindings only for stdin snippets: file-based programs run
    // through `main`, and their observable output must match `mojo run`
    // exactly (a module-scope `comptime` value would otherwise leak an extra
    // `NAME = value` line into differential comparisons).
    if !matches!(file, Some(path) if path != "-") {
        for (n, v) in execution.bindings {
            println!("{n} = {v}");
        }
    }
    Ok(())
}

/// `emit-mir`: compile source through ownership analysis and print the
/// post-drop artifact, the program's dialect module, that `exec` runs.
fn stage_emit_mir(file: Option<&str>, cli: &CliArgs) -> ExitCode {
    let compiler = cli.compiler(cli.backend);
    let result = compile_input(&compiler, file)
        .and_then(|compiled| compiled.emit_mir().map_err(|error| error.to_string()));
    match result {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("emit-mir error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// `import-mojo`, after upstream's `kgen-translate -import-mojo`: check
/// source and print the module the emitter builds of it, which the passes
/// begin from, its ownership not checked.
fn stage_import_mojo(file: Option<&str>, cli: &CliArgs) -> ExitCode {
    let compiler = cli.compiler(cli.backend);
    let result = read_input(file).and_then(|source| {
        let imported = match file {
            Some(path) if path != "-" => compiler.import_source(&source, Path::new(path)),
            _ => compiler.import_unlinked(&source),
        }
        .map_err(|error| describe_failure(&error, file, &source, CompilerError::to_string))?;
        print_warnings(imported.warnings(), file, &source);
        imported.text().map_err(|error| error.to_string())
    });
    match result {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("import-mojo error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// `emit-dialect`: compile source like `emit-mir` and print the module the
/// elaborator reads, no imported package linked into it.
fn stage_emit_dialect(file: Option<&str>, cli: &CliArgs) -> ExitCode {
    let compiler = cli.compiler(cli.backend);
    let result = compile_input(&compiler, file).and_then(|compiled| {
        let (ctx, module) = compiled
            .module_at(mojito::compiler::ModuleStage::Elaborable)
            .map_err(|error| error.to_string())?;
        verify_operation(module.get_operation(), &ctx)
            .map_err(|error| error.disp(&ctx).to_string())?;
        mojito::dialect::print::canonical_text(&ctx, module).map_err(|error| error.to_string())
    });
    match result {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("emit-dialect error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// `compile`: native compilation of the scalar subset through the Pliron
/// backend. Text kinds (`plir`, `ll`) print to stdout unless `--output` is
/// given; binary kinds (`bc`, `obj`, `exe`) require `--output`.
#[cfg(feature = "backend-pliron")]
fn stage_compile(file: Option<&str>, cli: &CliArgs) -> ExitCode {
    match run_compile(file, cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("compile error: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(feature = "backend-pliron")]
fn run_compile(file: Option<&str>, cli: &CliArgs) -> Result<(), String> {
    use mojito::backend::pliron;

    if cli.backend != BackendKind::Pliron {
        return Err(
            "compile requires --backend pliron (the only native compile backend)".to_string(),
        );
    }
    if cli.print_toolchain {
        print!(
            "{}",
            pliron::toolchain_report(&native_target(cli)?, native_opt_level(cli)?)
        );
        return Ok(());
    }
    let emit = match cli.emit.as_deref() {
        Some(kind) => pliron::EmitKind::parse(kind)?,
        None => pliron::EmitKind::LlvmIr,
    };
    if emit.is_binary() && cli.output.is_none() {
        return Err("--emit bc|obj|exe requires --output PATH".to_string());
    }
    let opt = native_opt_level(cli)?;
    let debug = native_debug_level(cli)?;
    // Missing or incompatible external tools fail here, before any frontend
    // or lowering work.
    pliron::check_toolchain(&native_target(cli)?, opt, emit)?;
    let mut module = compile_native_module(file, cli)?;

    let write_text = |text: &str| -> Result<(), String> {
        if let Some(path) = &cli.output {
            std::fs::write(path, text).map_err(|e| format!("cannot write {path}: {e}"))
        } else {
            print!("{text}");
            Ok(())
        }
    };
    let output_path = || Path::new(cli.output.as_deref().expect("checked for binary kinds"));
    match emit {
        pliron::EmitKind::Plir => write_text(&module.plir_text().map_err(|e| e.to_string())?),
        pliron::EmitKind::LlvmIr => {
            // Include the synthesized C `main` wrapper so the emitted IR can
            // be hand-linked against the runtime exactly like `--emit exe`
            // (the README's manual `opt`/`clang` flow).
            module.ensure_exe_wrapper().map_err(|e| e.to_string())?;
            let text = module.llvm_ir(opt).map_err(|e| e.to_string())?;
            write_text(&text)
        }
        pliron::EmitKind::Bitcode => {
            module.ensure_exe_wrapper().map_err(|e| e.to_string())?;
            module
                .write_bitcode(output_path(), opt, debug)
                .map_err(|e| e.to_string())
        }
        pliron::EmitKind::Object => module
            .write_object(output_path(), opt, debug)
            .map_err(|e| e.to_string()),
        pliron::EmitKind::Exe => module
            .write_executable(output_path(), opt, debug)
            .map_err(|e| e.to_string()),
    }
}

/// Compile the input through the production pipeline and hand its
/// elaborated module to the Pliron backend, entering from `main` (plus
/// `__toplevel__` when present). The shared front half of `compile` and
/// `run --backend pliron`.
#[cfg(feature = "backend-pliron")]
fn compile_native_module(
    file: Option<&str>,
    cli: &CliArgs,
) -> Result<mojito::backend::pliron::NativeModule, String> {
    // Read the source once (stdin cannot be re-read), compile it through the
    // production pipeline, and hand its elaborated module to the backend.
    let source = read_source(file).map_err(|e| format!("cannot read input: {e}"))?;
    let label = file.unwrap_or("-").to_string();
    let compiler = cli
        .compiler(BackendKind::Vm)
        .with_target(native_target(cli)?);
    let compiled = cli_timing("frontend", || {
        match file {
            Some(path) if path != "-" => compiler.compile_source(&source, Path::new(path)),
            _ => compiler.compile_unlinked(&source),
        }
        .map_err(|error| match &error {
            CompilerError::Module(module) => format_module_error(module, &label, &source),
            _ => error.to_string(),
        })
    })?;
    for warning in compiled.warnings() {
        eprintln!("{}", format_warning(warning, &label, &source));
    }
    let target = native_target(cli)?;
    compile_through_dialects(&compiled, vec![(label, source)], target)
}

/// The options compiling a program whose requested entries name the
/// instances `entries` maps them to: `main`, which is required (a program
/// without one fails in the backend, by name), and `__toplevel__` when the
/// program has one.
#[cfg(feature = "backend-pliron")]
fn native_options(
    entries: &std::collections::HashMap<String, String>,
    sources: Vec<(String, String)>,
    target: mojito::backend::pliron::NativeTarget,
) -> mojito::backend::pliron::CompileOptions {
    mojito::backend::pliron::CompileOptions {
        entries: std::iter::once("main".to_string())
            .chain(
                entries
                    .contains_key("__toplevel__")
                    .then(|| "__toplevel__".to_string()),
            )
            .collect(),
        sources,
        target,
        trace_lifecycle: false,
    }
}

/// Compile `compiled` through the dialects: its generators elaborated as
/// `kgen.func` ops (`CompiledProgram::elaborate_generators`), and the rest
/// of its pipeline run over them before they lower.
#[cfg(feature = "backend-pliron")]
fn compile_through_dialects(
    compiled: &mojito::CompiledProgram,
    sources: Vec<(String, String)>,
    target: mojito::backend::pliron::NativeTarget,
) -> Result<mojito::backend::pliron::NativeModule, String> {
    use mojito::backend::pliron;

    let (context, elaborated) = {
        let lines = pliron::SourceLines::new(&sources);
        cli_timing("elaborate", || {
            compiled.elaborate_generators_placed(&|span| lines.point(span))
        })
        .map_err(|error| error.to_string())?
    };
    // What the elaboration's compile-time applications printed is the
    // compiler's output, as `mojo build` prints it; the executable never does.
    print!("{}", elaborated.compile_time_output);
    eprint!("{}", elaborated.compile_time_stderr);
    let options = native_options(&elaborated.entries, sources, target);
    let locate = |span: &mojito::token::SourceSpan| compiled.source_point(span);
    let staged = pliron::StagedProgram {
        context,
        module: elaborated.module,
        entries: elaborated.entries,
        pipeline: compiled.concrete_pipeline(),
        exports: compiled.exports(),
        locate: &locate,
    };
    cli_timing("pliron-compile", || {
        pliron::compile_staged(staged, &options)
    })
    .map_err(|error| error.display_with_sources(&options.sources))
}

/// Run `work` as one `--timings` phase — the CLI half of the native lane's
/// phase-timing channel (the backend records its own internal phases under
/// the same collector).
#[cfg(feature = "backend-pliron")]
fn cli_timing<T>(phase: &'static str, work: impl FnOnce() -> T) -> T {
    let _span = mojito::timing::span(phase);
    work()
}

/// The `--native-debug` level (default `lines`).
#[cfg(feature = "backend-pliron")]
fn native_debug_level(cli: &CliArgs) -> Result<mojito::backend::pliron::DebugInfo, String> {
    match cli.native_debug.as_deref() {
        Some(level) => mojito::backend::pliron::DebugInfo::parse(level),
        None => Ok(mojito::backend::pliron::DebugInfo::Lines),
    }
}

/// The `--native-opt` level (default `O0`).
#[cfg(feature = "backend-pliron")]
fn native_opt_level(cli: &CliArgs) -> Result<mojito::backend::pliron::OptLevel, String> {
    match cli.native_opt.as_deref() {
        Some(level) => mojito::backend::pliron::OptLevel::parse(level),
        None => Ok(mojito::backend::pliron::OptLevel::O0),
    }
}

/// The checked `--target`, `--target-cpu`, and `--target-features`
/// (default: the build host's triple, when supported, and the host CPU).
fn native_target(cli: &CliArgs) -> Result<mojito::native::target::NativeTarget, String> {
    use mojito::native::target::{NativeTarget, TargetCpu, Triple};
    let target = match cli.target.as_deref() {
        Some(triple) => NativeTarget::new(Triple::parse(triple)?),
        None => NativeTarget::host().ok_or_else(|| {
            "this host is not a supported native target; pass an explicit --target TRIPLE"
                .to_string()
        })?,
    };
    Ok(target.with_cpu(TargetCpu::parse(
        cli.target_cpu.as_deref(),
        cli.target_features.as_deref(),
    )?))
}

/// Warn, as the pin does, about each `--target-features` name LLVM does not
/// recognize; the name stays in the feature list.
fn warn_unknown_target_features(cli: &CliArgs) {
    let Ok(cpu) = mojito::native::target::TargetCpu::parse(
        cli.target_cpu.as_deref(),
        cli.target_features.as_deref(),
    ) else {
        return;
    };
    for (name, enabled) in cpu.unknown_features() {
        let sign = if enabled { '+' } else { '-' };
        eprintln!("'{sign}{name}' is not a recognized feature for this target (ignoring feature)");
    }
}

/// `link`: turn a saved `--emit obj` object into an executable through its
/// sidecar `<obj>.link.tsv` manifest, which is validated (target, ABI
/// version, digests, toolchain major) before the deterministic clang link.
#[cfg(feature = "backend-pliron")]
fn stage_link(file: Option<&str>, cli: &CliArgs) -> ExitCode {
    let result = (|| -> Result<(), String> {
        if cli.backend != BackendKind::Pliron {
            return Err("link requires --backend pliron".to_string());
        }
        let object = file.ok_or("link requires an object file path")?;
        let output = cli.output.as_deref().ok_or("link requires --output PATH")?;
        mojito::backend::pliron::link_object(Path::new(object), Path::new(output))
            .map_err(|error| error.to_string())
    })();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("link error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `precompile DIR [-o PATH]`: write the package of the bundled library
/// directory `DIR` (its `std`), to `PATH` or `./std.mojoc`, as `mojo
/// precompile` writes `<DIR name>.mojoc` by default.
fn stage_precompile(file: Option<&str>, cli: &CliArgs) -> ExitCode {
    let result = (|| -> Result<(), String> {
        let directory = file.ok_or("precompile requires a package directory")?;
        if cli.link_options.search_roots != LinkOptions::default().search_roots {
            return Err(
                "precompile takes no --module-path or --stdlib: it packages the bundled library"
                    .to_string(),
            );
        }
        let output = cli.output.as_deref().unwrap_or("std.mojoc");
        mojito::package::precompile(Path::new(directory), Path::new(output))
    })();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("precompile error: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(feature = "backend-pliron"))]
fn stage_link(_file: Option<&str>, _cli: &CliArgs) -> ExitCode {
    eprintln!(
        "this mojito build lacks the `backend-pliron` feature; rebuild with \
         `cargo build --features backend-pliron` (requires LLVM 23.1)"
    );
    ExitCode::FAILURE
}

/// `compile` in a build without the Pliron backend: explain how to get one.
#[cfg(not(feature = "backend-pliron"))]
fn stage_compile(_file: Option<&str>, _cli: &CliArgs) -> ExitCode {
    eprintln!(
        "compile error: this mojito build lacks the `backend-pliron` feature; \
         rebuild with `cargo build --features backend-pliron` \
         (requires LLVM 23.1 — see docs/notes/pliron-stage0.md)"
    );
    ExitCode::FAILURE
}

fn compile_input(
    compiler: &Compiler,
    file: Option<&str>,
) -> Result<mojito::CompiledProgram, String> {
    compile_input_describing(compiler, file, CompilerError::to_string)
}

/// [`compile_input`], describing a failure other than a module error by
/// `describe`.
fn compile_input_describing(
    compiler: &Compiler,
    file: Option<&str>,
    describe: fn(&CompilerError) -> String,
) -> Result<mojito::CompiledProgram, String> {
    let source = read_input(file)?;
    let program = match file {
        Some(path) if path != "-" => compiler.compile_source(&source, Path::new(path)),
        _ => compiler.compile_unlinked(&source),
    }
    .map_err(|error| describe_failure(&error, file, &source, describe))?;
    print_warnings(program.warnings(), file, &source);
    Ok(program)
}

/// The source `file` or standard input holds, or why it was not read.
fn read_input(file: Option<&str>) -> Result<String, String> {
    let _read = mojito::timing::span("input.read");
    read_source(file).map_err(|e| format!("cannot read input: {e}"))
}

/// `error` of compiling `source`, a module error at its place in it and any
/// other by `describe`.
fn describe_failure(
    error: &CompilerError,
    file: Option<&str>,
    source: &str,
    describe: fn(&CompilerError) -> String,
) -> String {
    match error {
        CompilerError::Module(module) => format_module_error(module, file.unwrap_or("-"), source),
        error => describe(error),
    }
}

/// Print each of `warnings` on standard error.
fn print_warnings(warnings: &[mojito::checked::Warning], file: Option<&str>, source: &str) {
    for warning in warnings {
        eprintln!("{}", format_warning(warning, file.unwrap_or("-"), source));
    }
}

/// A warning on one line: `warning: FILE:LINE: message` for the input
/// (whose text gives the line), `warning: SOURCE: message` for a linked
/// module.
fn format_warning(warning: &mojito::checked::Warning, file: &str, source: &str) -> String {
    match &warning.span.source {
        Some(module) if module != file => format!("warning: {module}: {}", warning.message),
        _ => {
            let start = warning.span.span.0.min(source.len());
            let line = source[..start].matches('\n').count() + 1;
            format!("warning: {file}:{line}: {}", warning.message)
        }
    }
}

/// `exec`: read an artifact and execute it on the selected backend. Artifacts carry no imports, so the module-root
/// options are irrelevant here; the reader's verifiers are the artifact's
/// semantic gate.
fn stage_exec(file: Option<&str>, cli: &CliArgs) -> ExitCode {
    let bytes = match read_bytes(file) {
        Ok(bytes) => bytes,
        Err(e) => {
            eprintln!("exec: cannot read input: {e}");
            return ExitCode::FAILURE;
        }
    };
    let label = file.unwrap_or("-");
    match mojito::run_artifact(&bytes, label, cli.backend) {
        Ok(execution) => {
            // Artifacts are compiled programs: print their output verbatim and
            // never echo bindings, matching file-based `run`'s parity rationale.
            print!("{}", execution.output);
            eprint!("{}", execution.stderr);
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("exec error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// `opt`, after `mlir-opt`: run the named passes over the input in order,
/// verifying after each, and print the result.
///
/// The passes are those registered over the dialects
/// (`dialect::transforms::pass_named`) and the elaborator
/// ([`ELABORATE_GENERATORS`]), and none runs unasked. The input is dialect
/// text (`emit-dialect`'s or `import-mojo`'s form, `tests/dialect_passes`) or
/// an artifact (`dialect::artifact`), whose module the passes run on in
/// place. An artifact prints as an artifact until it is elaborated;
/// `--emit-dialect` prints it as plain dialect text. A module linking the
/// bundled library resolves through its package, and `--link` declares what
/// the package declares in the module itself.
fn stage_opt(file: Option<&str>, cli: &CliArgs) -> ExitCode {
    let printed = read_bytes(file)
        .map_err(|e| format!("cannot read input: {e}"))
        .and_then(|bytes| opt_input(&bytes, cli));
    match printed {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("opt error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// The module `bytes` spells, run through the passes `cli` names and
/// printed. Dialect text is an artifact when its module carries an artifact
/// version, which `--emit-dialect` takes off.
fn opt_input(bytes: &[u8], cli: &CliArgs) -> Result<String, String> {
    use mojito::dialect::artifact::{artifact_version, clear_artifact_version, read_module};
    let passes = opt_passes(&cli.opt.passes)?;
    let mut ctx = dialect_context()?;
    if !is_dialect_text(bytes) {
        return Err("the input is not dialect text: it opens no `builtin.module`".to_string());
    }
    let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    let module = mojito::dialect::print::parse_module(&mut ctx, text)
        .map_err(|e| e.disp(&ctx).to_string())?;
    if artifact_version(&ctx, module).is_some() {
        read_module(&ctx, module).map_err(|e| e.to_string())?;
        if cli.opt.emit_dialect {
            clear_artifact_version(&ctx, module);
        }
    }
    let package = load_linked_package(&mut ctx, module)?;
    if cli.opt.link_package {
        mojito::dialect::link::link_package(&mut ctx, module, None, &[])
            .map_err(|e| format!("the package does not link: {}", e.disp(&ctx)))?;
    }
    let bodies = package.as_deref().map(|package| &package.bodies);
    run_passes(&mut ctx, module, &passes, bodies)
}

/// The bundled library's package, its declarations loaded into `ctx`, when
/// `module` links one.
fn load_linked_package(
    ctx: &mut mojito::dialect::pliron::context::Context,
    module: mojito::dialect::pliron::builtin::ops::ModuleOp,
) -> Result<Option<std::sync::Arc<mojito::package::ImportedPackage>>, String> {
    use mojito::dialect::kgen::module::{links_package, load_package};
    if !links_package(ctx, module) {
        return Ok(None);
    }
    let package = mojito::package::bundled_std_package(true)
        .map_err(|e| e.to_string())?
        .ok_or("the module links a package, and there is no bundled library")?;
    let declarations = mojito::declarations::Declarations::of_package(std::sync::Arc::clone(
        &package.declarations,
    ));
    if let Some(imported) = declarations.imported {
        load_package(ctx, mojito::dialect::import::STD_PACKAGE, imported)
            .map_err(|e| e.disp(ctx).to_string())?;
    }
    package
        .bodies
        .declare_called_clones(ctx, module.get_operation())
        .map_err(|e| e.disp(ctx).to_string())?;
    Ok(Some(package))
}

/// Whether `bytes` is dialect text: a `builtin.module`.
fn is_dialect_text(bytes: &[u8]) -> bool {
    bytes.trim_ascii_start().starts_with(b"builtin.module")
}

/// The name of the elaborator among `opt`'s passes, after upstream's
/// `ElaborateGenerators`.
const ELABORATE_GENERATORS: &str = "elaborate-generators";

/// One of the passes `opt` runs.
enum OptPass {
    /// A pass over the dialects.
    Dialect(&'static mojito::dialect::transforms::RegisteredPass),
    /// The elaborator, which leaves a module of `kgen.func`s.
    ElaborateGenerators,
}

impl OptPass {
    const fn name(&self) -> &'static str {
        match self {
            Self::Dialect(pass) => pass.name,
            Self::ElaborateGenerators => ELABORATE_GENERATORS,
        }
    }
}

/// The passes `names` names, in order.
fn opt_passes(names: &[String]) -> Result<Vec<OptPass>, String> {
    use mojito::dialect::transforms::{pass_named, pass_names};
    names
        .iter()
        .map(|name| {
            if name == ELABORATE_GENERATORS {
                return Ok(OptPass::ElaborateGenerators);
            }
            pass_named(name).map(OptPass::Dialect).ok_or_else(|| {
                format!(
                    "unknown pass '{name}'; passes over the dialects: {}",
                    pass_names()
                        .chain([ELABORATE_GENERATORS])
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
        })
        .collect()
}

/// Elaborate the generators of `module`, against `bodies` when it links a
/// package, from upstream's roots: the program's entry roots, or, when it
/// has none, every generator declaring no parameter.
fn elaborate_generators(
    ctx: &mut mojito::dialect::pliron::context::Context,
    module: mojito::dialect::pliron::builtin::ops::ModuleOp,
    bodies: Option<&mojito::dialect::package::PackageBodies>,
) -> Result<(), String> {
    use mojito::dialect::kgen::module::elaboration_roots;
    use mojito::native::elaborate::{Elaborated, ElaboratorOptions, elaborate_module};
    let params = mojito::dialect::types::ExportContext::default();
    let declarations =
        mojito::dialect::export::export_declarations(ctx, &params, module, &|_| None)
            .map_err(|e| e.disp(ctx).to_string())?;
    let entries = elaboration_roots(ctx, module, &declarations, &[]);
    let target = mojito::native::target::NativeTarget::host();
    let options = ElaboratorOptions {
        target: target.as_ref(),
        optimize_interpreter: false,
    };
    elaborate_module(
        ctx,
        &|_| None,
        None,
        (module, &declarations),
        bodies,
        &entries,
        options,
    )
    .and_then(Elaborated::whole)
    .map_err(|e| e.to_string())?;
    mojito::dialect::artifact::clear_artifact_version(ctx, module);
    Ok(())
}

/// Whether `module` holds a `kgen.generator`, so it is not elaborated.
fn holds_generators(
    ctx: &mojito::dialect::pliron::context::Context,
    module: mojito::dialect::pliron::builtin::ops::ModuleOp,
) -> bool {
    use mojito::dialect::pliron::operation::Operation;
    mojito::dialect::transforms::lower_lit_types::module_functions(ctx, module)
        .into_iter()
        .any(|op| Operation::is_op::<mojito::dialect::kgen::ops::GeneratorOp>(op, ctx))
}

/// A context with every dialect registered.
fn dialect_context() -> Result<mojito::dialect::pliron::context::Context, String> {
    let mut ctx = mojito::dialect::pliron::context::Context::new();
    mojito::dialect::register(&mut ctx).map_err(|e| e.disp(&ctx).to_string())?;
    Ok(ctx)
}

/// `module` verified, run through `passes`, each followed by the verifier,
/// and printed with its values' names. A pass of the concrete pipeline alone
/// is refused while the module holds generators, which it would not read.
fn run_passes(
    ctx: &mut mojito::dialect::pliron::context::Context,
    module: mojito::dialect::pliron::builtin::ops::ModuleOp,
    passes: &[OptPass],
    bodies: Option<&mojito::dialect::package::PackageBodies>,
) -> Result<String, String> {
    use mojito::dialect::pliron::op::Op;
    use mojito::dialect::pliron::pass::AnalysisManager;
    let verify = |ctx: &mojito::dialect::pliron::context::Context, after: &str| {
        mojito::dialect::pliron::operation::verify_operation(module.get_operation(), ctx)
            .and_then(|()| mojito::dialect::kgen::call::verify_symbol_uses(ctx, module, &|_| None))
            .map_err(|e| format!("the module does not verify{after}: {}", e.disp(ctx)))
    };
    verify(ctx, "")?;
    for pass in passes {
        let name = pass.name();
        match pass {
            OptPass::ElaborateGenerators => elaborate_generators(ctx, module, bodies)
                .map_err(|e| format!("pass `{name}`: {e}"))?,
            OptPass::Dialect(pass) => {
                if !pass.generators && holds_generators(ctx, module) {
                    return Err(format!(
                        "pass `{name}` reads the elaborator's `kgen.func`s, and the module holds \
                         `kgen.generator`s: run `--pass {ELABORATE_GENERATORS}` before it"
                    ));
                }
                (pass.build)(&[])
                    .run(module.get_operation(), ctx, &mut AnalysisManager::default())
                    .map_err(|e| format!("pass `{name}`: {}", e.disp(ctx)))?;
            }
        }
        verify(ctx, &format!(" after pass `{name}`"))?;
    }
    mojito::dialect::print::named_text(ctx, module).map_err(|e| e.disp(ctx).to_string())
}

/// Read the named file, or standard input, as raw bytes — the artifact parser
/// owns UTF-8 validation and BOM rejection, so `exec` must not pre-decode.
fn read_bytes(file: Option<&str>) -> std::io::Result<Vec<u8>> {
    match file {
        None | Some("-") => {
            let mut bytes = Vec::new();
            std::io::stdin().read_to_end(&mut bytes)?;
            Ok(bytes)
        }
        Some(path) => std::fs::read(path),
    }
}

fn print_usage() {
    eprint!(
        "mojito — a compiler and register VM for a subset of Mojo\n\n\
         usage: mojito [COMMAND] [FILE]\n\n\
         global options:\n\
         \x20 -I, --module-path PATH  add a module search root (repeatable)\n\
         \x20 --stdlib PATH          add a stdlib search root (repeatable)\n\
         \x20 --backend NAME         select the run backend\n\
         \x20 --emit KIND            compile output: plir|ll|bc|obj|exe (default ll)\n\
         \x20 -o, --output PATH      compile or precompile output path (required for bc|obj|exe)\n\
         \x20 --native-opt LEVEL     native optimization profile: 0|release (alias: 1; default 0)\n\
         \x20 --target TRIPLE        native target triple (default: the host; alias --target-triple)\n\
         \x20 --target-cpu CPU       native target CPU (default: the host CPU)\n\
         \x20 --target-features LIST native target feature edits, e.g. +avx2,-fma (default: the CPU's)\n\
         \x20 --native-debug LEVEL   native debug info: none|lines (default lines)\n\
         \x20 --runtime-lib PATH     explicit runtime archive (first in discovery order)\n\
         \x20 --print-toolchain      report the resolved native toolchain (compile only)\n\
         \x20 --timings              print per-phase timings and counters to stderr\n\
         \x20 --pass NAME            a pass for opt to run (repeatable, in order)\n\
         \x20 --link                 declare the linked package's symbols in opt's module\n\
         \x20 --emit-dialect         print opt's artifact input as plain dialect text\n\
         \x20 -D, --define NAME[=VALUE] a compile-time define get_env reads (repeatable)\n\
\n\
         commands:\n\
         \x20 lex   [FILE]   print the token stream (one per line)\n\
         \x20 parse [FILE]   print the parsed AST\n\
         \x20 check [FILE]   compile and report ok or the first error\n\
         \x20 run   [FILE]   evaluate and print output + final bindings\n\
         \x20 emit-mir [FILE] compile and print the program's artifact (a dialect module)\n\
         \x20 import-mojo [FILE] print the module before lower-semantic-cf and check-lifetimes\n\
         \x20 emit-dialect [FILE] print the Pliron dialect module\n\
         \x20 compile [FILE] native-compile via --backend pliron\n\
         \x20 link  OBJ      link a saved object via its .link.tsv manifest (--backend pliron)\n\
         \x20 exec  [FILE]   execute an artifact (a dialect module)\n\
         \x20 opt   [FILE]   run the --pass passes over dialect text or an artifact\n\
         \x20 precompile DIR write the bundled library DIR's package (default ./std.mojoc)\n\
         \x20 demo           run the built-in showcase (default)\n\n\
         FILE defaults to '-' (standard input).\n"
    );
}

/// Read the named file, or standard input when it is absent or `-`.
fn read_source(file: Option<&str>) -> std::io::Result<String> {
    match file {
        None | Some("-") => {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s)?;
            Ok(s)
        }
        Some(path) => std::fs::read_to_string(path),
    }
}

/// Run one stage over the source, turning any I/O or stage error into a non-zero
/// exit code with a message on stderr.
fn stage(name: &str, file: Option<&str>, f: fn(&str) -> Result<(), String>) -> ExitCode {
    let source = match read_source(file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{name}: cannot read input: {e}");
            return ExitCode::FAILURE;
        }
    };
    match f(&source) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{name} error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn stage_parse(file: Option<&str>) -> ExitCode {
    let source = match read_source(file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("parse: cannot read input: {e}");
            return ExitCode::FAILURE;
        }
    };
    let report = parse_diagnostics(&source, 20);
    if report.errors.is_empty() {
        println!("{:#?}", report.program);
        ExitCode::SUCCESS
    } else {
        for e in &report.errors {
            eprintln!(
                "parse error: {}",
                format_parse_error(file.unwrap_or("-"), &source, e)
            );
        }
        if report.truncated {
            eprintln!("parse error: stopped after 20 diagnostics");
        }
        ExitCode::FAILURE
    }
}

fn format_parse_error(label: &str, source: &str, err: &ParseError) -> String {
    let Some(byte) = err.byte_pos() else {
        return err.to_string();
    };
    format_source_error(label, source, byte, &err.to_string())
}

fn format_source_error(label: &str, source: &str, byte: usize, message: &str) -> String {
    let byte = byte.min(source.len());
    let mut line_no = 1usize;
    let mut line_start = 0usize;
    for (idx, ch) in source.char_indices() {
        if idx >= byte {
            break;
        }
        if ch == '\n' {
            line_no += 1;
            line_start = idx + 1;
        }
    }
    let line_end = source[line_start..]
        .find('\n')
        .map_or(source.len(), |n| line_start + n);
    let line = source[line_start..line_end].trim_end_matches('\r');
    let col = source[line_start..byte].chars().count() + 1;
    let caret = format!("{}^", " ".repeat(col.saturating_sub(1)));
    format!("{label}:{line_no}:{col}: {message}\n{line}\n{caret}")
}

/// `lex`: print every token, one per line.
fn run_lex(source: &str) -> Result<(), String> {
    let tokens = lex(source).map_err(|e| e.to_string())?;
    for tok in tokens {
        println!("{tok:?}");
    }
    Ok(())
}

#[cfg(test)]
mod cli_tests {
    use super::*;

    #[test]
    fn module_roots_preserve_cli_order_before_bundled_stdlib() {
        let cli = parse_cli_args(vec![
            "check".into(),
            "main.mojo".into(),
            "--module-path".into(),
            "first".into(),
            "-I".into(),
            "second".into(),
            "--stdlib=third".into(),
        ])
        .unwrap();
        assert_eq!(
            &cli.link_options.search_roots[..3],
            &[
                PathBuf::from("first"),
                PathBuf::from("second"),
                PathBuf::from("third")
            ]
        );
    }

    #[test]
    fn precompile_takes_an_output() {
        let cli = parse_cli_args(vec![
            "precompile".into(),
            "stdlib/std".into(),
            "-o".into(),
            "lib/mojito/std.mojoc".into(),
        ])
        .unwrap();
        assert_eq!(cli.args, ["precompile", "stdlib/std"]);
        assert_eq!(cli.output.as_deref(), Some("lib/mojito/std.mojoc"));
    }

    #[test]
    fn module_root_options_require_paths() {
        assert!(parse_cli_args(vec!["check".into(), "--module-path".into()]).is_err());
        assert!(parse_cli_args(vec!["check".into(), "--stdlib=".into()]).is_err());
    }
}
