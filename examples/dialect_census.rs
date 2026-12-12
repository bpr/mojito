//! The dialect census: which MIR forms the Pliron dialects of
//! `docs/notes/hlcf-dialect.md` must cover, and in what order.
//!
//! ```text
//! cargo run --release --example dialect_census -- [--jobs N] [--tsv PATH] [PATH...]
//! ```
//!
//! Each `.mojo` file under the given paths (by default `assets/ok` and
//! `benchmarks/compile`) is compiled with `Compiler::default()`, and its
//! `CompiledProgram::elaborated_mir` is counted: instruction and terminator
//! mnemonics, `TyKind`s (nested ones included), `ParamKind`s and
//! `ParamOp`s, `Const` and `Proj` kinds, and declaration kinds. The SSA
//! precondition is checked per function: every register defined once, and
//! every use dominated by its definition across regions. The Markdown
//! tables go to stdout, with a greedy order of op families: from the region
//! ops R3049 covers, which family completes the most fixtures next.
//! `--tsv` writes the per-fixture counts, one `fixture category kind count`
//! row each.
//!
//! `--params`, in a build with the `pliron-dialect` feature, also imports
//! every parameter expression the census visits into a fresh Pliron context
//! as a `kgen.param_expr` attribute, exports it back, and counts each root
//! kind as `ok`, `refused` (import or export failed), or `mismatch` (the
//! export differs from the original by equality, display, or its
//! re-imported key).
//!
//! `--types`, in the same build, does the same for every root type a body
//! holds (each type site, type argument, variant alternative, and value
//! parameter's type) through `mojito_dialect::types`: each imports as its
//! upstream-named Pliron type and exports back, compared by equality,
//! display, the re-imported handle, and, when the type encodes, its
//! encoding's bytes, which keep decorations.
//!
//! `--decls`, in the same build, imports every function declaration the
//! program itself declares as its generator's signature
//! (`mojito_dialect::kgen::decl`) and exports it back, compared by its
//! `Debug` text, counting `ok`, `refused`, or `mismatch` per declaration
//! kind. It does the same for every body's header (the body with its
//! block emptied to a bare `return`), as a one-generator module with its
//! declaration, compared field by field, and for every struct and trait
//! declaration the program itself declares, as a one-declaration module
//! compared by its disassembled text.
//!
//! `--round-trip`, in the same build, runs the whole-program round trip
//! (`mojito_dialect::round_trip`) per fixture and counts each outcome: a
//! round trip, or the refusal, with symbols elided.
//!
//! `--regions`, in the same build, walks every region edge of every body
//! as `verify/structure.rs` resolves it and compares each value's type with
//! the type it defines by imported Pliron handle, upstream's
//! `verifyTypesAlongEdge` identity, which the `hlcf` and `lit` region ops
//! check. It counts the edges and flows, the flows whose types differ, the
//! terminators that leave more than their own region, the loop labels,
//! the `comptime if` values, and the `try` shapes, and keeps the first
//! mismatches.
//!
//! `--calls`, in the same build, round-trips each body's registered part
//! (`mojito_dialect::inventory::registered_part`: its calls, region ops,
//! constant ops, memory ops, aggregate ops, scalar ops, lifecycle ops,
//! subscript ops, array ops, compile-time ops, SIMD ops, atomics, external
//! calls, and LLVM intrinsic calls, every register another instruction
//! defines made an entry register) through
//! `mojito_dialect::round_trip`, with the program's declarations. It counts
//! each outcome per body and per call, constant, memory, aggregate, scalar,
//! lifecycle, subscript, array, compile-time, SIMD, and foreign mnemonic,
//! labels a verifier finding by its reason, keeps the first failures, and
//! counts the call fields the call ops carry: callee origins, raise edges, compile-time
//! registers, method-call resolution, and each `call`'s operands and
//! result against its callee's declared signature by imported Pliron
//! handle (upstream's identity). It counts the constant forms the
//! `mojito` gaps carry too (a compile-time string list typed at its
//! `Array` among them), and each other parameter constant whose meta-type
//! is not its register's type, which `kgen.param_constant` refuses, and
//! the memory forms the dialect carries as gaps: accesses through a
//! `!lit.ref` or a `Pointer`, element types alike only once origins
//! erase, and the `pointer.convert` and `pointer.bitcast` shapes, and the
//! aggregate forms: what a `struct.create` builds, a `field.get` reads,
//! a `struct.extract`'s index spells, and a `closure.make` captures, and
//! the scalar forms: each operator's operand and result kinds, whether a
//! method resolves it, and its fast-math flags, and the lifecycle forms:
//! whether each copy, move, and drop names its member, and how a copy's or
//! a move's result type stands to its operand's, and the subscript forms:
//! how each subscript dispatches, raises, binds compile-time registers,
//! returns a reference, and places a store's value, and how each storage
//! destroy addresses its element and names its member, and the array
//! forms: whether each array's size is known, how a create's operands
//! count against it, how a read's or a replace's index spells, and whether
//! each value is the element's type, and the compile-time forms: how each
//! rebind's types stand, how each assertion's value and message spell,
//! and what each type construction names, passes, and yields, and the SIMD
//! forms: how many elements each construction takes, how each operand's
//! and result's lanes stand to the op's rule, and how each shuffle's mask
//! spells, and the foreign forms: how each atomic's, external call's, and
//! intrinsic call's attributes spell, how its address, operands, and
//! result stand to its op's rule, and whether a `NoneType` result is read.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::{self, Write as _};
use std::io::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use mojito::Compiler;
use mojito::mir::text::{instruction_mnemonic, terminator_mnemonic};
use mojito::mir::verify::{instruction_operand_regs, instruction_result_regs};
use mojito::mir::visit::{
    ParamArgSite, ParamDeclSite, TySite, TypeVisitor, walk_function, walk_instruction, walk_place,
};
use mojito::mir::{
    Const, MirBlock, MirFunction, MirInstr, MirParamArg, MirPlace, MirProgram, Proj, Reg,
    direct_call_target, nested_instructions, terminator_regs,
};
use mojito::param_expr::{ParamExpr, ParamKind};
use mojito::types::{
    AddressSpaceSlot, ArraySize, DependentType, LaneMask, ParamDecl, SimdDtype, SimdWidth, Ty,
    TyArg, TyKind,
};

/// The op families a dialect slice covers, each a closed list of MIR
/// mnemonics. `region` is R3049's; the greedy order ranks the rest.
const FAMILIES: &[(&str, &[&str])] = &[
    (
        "region",
        &["if", "loop", "match", "comptime.if", "comptime.for", "try"],
    ),
    (
        "constants",
        &[
            "const",
            "literal.materialize",
            "param_list.address",
            "pop.global_constant",
            "kgen.source_loc",
            "is_run_in_comptime_interpreter",
            "store_to_mem",
        ],
    ),
    ("calls", &["call", "call.indirect", "call.method"]),
    ("foreign", &["external_call", "llvm.intrinsic", "atomic"]),
    (
        "scalar",
        &[
            "unary",
            "binary",
            "pop",
            "scalar.cast",
            "builtin.cast",
            "select",
        ],
    ),
    (
        "simd",
        &[
            "simd.make",
            "simd.cast",
            "simd.bitcast",
            "simd.shuffle",
            "simd.select",
            "simd.extract",
            "simd.insert",
            "simd.reduce",
        ],
    ),
    (
        "memory",
        &[
            "pop.stack_allocation",
            "pop.load",
            "pop.store",
            "kgen.struct.gep",
            "array.gep",
            "pointer.bitcast",
            "pointer.convert",
        ],
    ),
    (
        "aggregates",
        &[
            "struct.create",
            "struct.extract",
            "tuple.make",
            "field.get",
            "kgen.struct.concat",
            "kgen.struct.load_indirect",
            "closure.make",
        ],
    ),
    (
        "arrays",
        &["array.create", "array.repeat", "array.get", "array.replace"],
    ),
    (
        "refs",
        &[
            "ref.make",
            "ref.read",
            "ref.write",
            "lit.ref.pack.create",
            "lit.ref.pack.concat",
        ],
    ),
    (
        "variants",
        &[
            "variant.make",
            "variant.is",
            "variant.tag",
            "variant.get",
            "variant.take",
            "variant.copy",
            "pop.variant.bitcast",
            "pop.variant.discr_gep",
        ],
    ),
    (
        "slots",
        &[
            "var.use",
            "var.store",
            "var.declare",
            "place.load",
            "place.store",
            "place.store_ref",
            "place.move",
        ],
    ),
    (
        "subscripts",
        &[
            "index.get",
            "index.multi",
            "index.multi_set",
            "pointer.take",
            "pointer.destroy",
        ],
    ),
    (
        "lifecycle",
        &[
            "value.copy",
            "value.move",
            "drop.reg",
            "drop.var",
            "consume.var",
            "drop.place",
            "ownership.mark_initialized",
            "ownership.mark_destroyed",
            "loans.establish",
            "interiors.invalidate",
            "lifetime.keep_alive",
        ],
    ),
    (
        "params",
        &[
            "value.rebind",
            "type.construct",
            "type.construct_expr",
            "comptime.assert",
        ],
    ),
    ("unsupported", &["unsupported"]),
];

/// The families every fixture has since R3049 and R3052–R3062 landed.
const BASELINE: &[&str] = &[
    "region",
    "calls",
    "constants",
    "memory",
    "aggregates",
    "scalar",
    "lifecycle",
    "subscripts",
    "arrays",
    "params",
    "simd",
    "foreign",
];

const CATEGORIES: &[(&str, &str)] = &[
    ("instr", "Instructions"),
    (
        "operator",
        "Operators of `pop`, `binary`, `unary`, and `atomic`",
    ),
    ("term", "Terminators"),
    ("type", "Types (`TyKind`, nested included)"),
    ("param", "Parameter expressions (`ParamKind`)"),
    ("param_op", "Parameter operators (`ParamOp`)"),
    ("const", "Constants (`Const`)"),
    ("proj", "Place projections (`Proj`)"),
    ("decl", "Declarations"),
];

/// Whether `--params` asked for the parameter attribute round trip.
static PROBE_PARAMS: AtomicBool = AtomicBool::new(false);

/// Whether `--types` asked for the type round trip.
static PROBE_TYPES: AtomicBool = AtomicBool::new(false);

/// Whether `--decls` asked for the declaration round trip.
static PROBE_DECLS: AtomicBool = AtomicBool::new(false);

/// Whether `--round-trip` asked for the whole-program round trip.
static PROBE_PROGRAMS: AtomicBool = AtomicBool::new(false);

/// Whether `--regions` asked for the region-edge census.
static PROBE_REGIONS: AtomicBool = AtomicBool::new(false);

/// Whether `--calls` asked for the call round trip.
static PROBE_CALLS: AtomicBool = AtomicBool::new(false);

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("dialect_census: {message}");
            ExitCode::FAILURE
        }
    }
}

/// What one fixture holds.
#[derive(Default)]
struct Census {
    counts: BTreeMap<(&'static str, String), usize>,
    families: BTreeSet<&'static str>,
    violations: Vec<Violation>,
    functions: usize,
    invariant_errors: usize,
    /// The root parameter expressions visited, kept for `--params`.
    param_roots: Vec<ParamExpr>,
    /// The first failures of the `--params` round trip.
    param_failures: Vec<String>,
    /// The root types visited, kept for `--types`.
    type_roots: Vec<Ty>,
    /// The first failures of the `--types` round trip.
    type_failures: Vec<String>,
    /// The first failures of the `--decls` round trip.
    decl_failures: Vec<String>,
    /// The first failures of the `--round-trip` round trip.
    program_failures: Vec<String>,
    /// The first region flows whose types differ by identity.
    region_failures: Vec<String>,
    /// The first failures of the `--calls` round trip.
    call_failures: Vec<String>,
}

impl Census {
    fn add(&mut self, category: &'static str, kind: impl Into<String>) {
        *self.counts.entry((category, kind.into())).or_default() += 1;
    }
}

/// One break of the SSA precondition.
struct Violation {
    function: String,
    register: u32,
    /// `defined more than once`, `not dominated (defined by …)`, or
    /// `never defined`.
    shape: String,
    /// The mnemonic of the use, or of the definitions.
    site: String,
    /// The callee of a call that uses the register.
    callee: Option<String>,
}

/// A fixture's census, or why it has none.
enum Outcome {
    Counted(Box<Census>),
    Failed(String),
}

fn run() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let mut jobs = 8;
    let mut tsv = None;
    let mut roots = Vec::new();
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        match argument.as_str() {
            "--jobs" => {
                jobs = rest
                    .next()
                    .and_then(|value| value.parse().ok())
                    .ok_or("--jobs takes a number")?;
            }
            "--tsv" => tsv = Some(PathBuf::from(rest.next().ok_or("--tsv takes a path")?)),
            "--params" if cfg!(feature = "pliron-dialect") => {
                PROBE_PARAMS.store(true, Ordering::Relaxed);
            }
            "--params" => return Err("--params needs the `pliron-dialect` feature".into()),
            "--types" if cfg!(feature = "pliron-dialect") => {
                PROBE_TYPES.store(true, Ordering::Relaxed);
            }
            "--types" => return Err("--types needs the `pliron-dialect` feature".into()),
            "--decls" if cfg!(feature = "pliron-dialect") => {
                PROBE_DECLS.store(true, Ordering::Relaxed);
            }
            "--decls" => return Err("--decls needs the `pliron-dialect` feature".into()),
            "--round-trip" if cfg!(feature = "pliron-dialect") => {
                PROBE_PROGRAMS.store(true, Ordering::Relaxed);
            }
            "--round-trip" => {
                return Err("--round-trip needs the `pliron-dialect` feature".into());
            }
            "--regions" if cfg!(feature = "pliron-dialect") => {
                PROBE_REGIONS.store(true, Ordering::Relaxed);
            }
            "--regions" => return Err("--regions needs the `pliron-dialect` feature".into()),
            "--calls" if cfg!(feature = "pliron-dialect") => {
                PROBE_CALLS.store(true, Ordering::Relaxed);
            }
            "--calls" => return Err("--calls needs the `pliron-dialect` feature".into()),
            path => roots.push(PathBuf::from(path)),
        }
    }
    if roots.is_empty() {
        roots = vec!["assets/ok".into(), "benchmarks/compile".into()];
    }
    let mut paths = Vec::new();
    for root in &roots {
        collect(root, &mut paths).map_err(|error| format!("{}: {error}", root.display()))?;
    }
    paths.sort();
    let outcomes = census_all(&paths, jobs);
    if let Some(tsv) = tsv {
        std::fs::write(&tsv, per_fixture_rows(&paths, &outcomes))
            .map_err(|error| format!("{}: {error}", tsv.display()))?;
    }
    print!("{}", report(&paths, &outcomes));
    Ok(())
}

fn collect(path: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if path.is_dir() {
        for entry in std::fs::read_dir(path)? {
            collect(&entry?.path(), out)?;
        }
    } else if path
        .extension()
        .is_some_and(|extension| extension == "mojo")
    {
        out.push(path.to_path_buf());
    }
    Ok(())
}

fn census_all(paths: &[PathBuf], jobs: usize) -> Vec<Outcome> {
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let outcomes: Mutex<Vec<Option<Outcome>>> =
        Mutex::new(std::iter::repeat_with(|| None).take(paths.len()).collect());
    std::thread::scope(|scope| {
        for _ in 0..jobs.max(1) {
            std::thread::Builder::new()
                .stack_size(256 << 20)
                .spawn_scoped(scope, || {
                    loop {
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(path) = paths.get(index) else { break };
                        let outcome = census_path(path);
                        outcomes.lock().expect("no worker panics holding the lock")[index] =
                            Some(outcome);
                        let finished = done.fetch_add(1, Ordering::Relaxed) + 1;
                        eprint!("\r\x1b[2K[{finished}/{}] {}", paths.len(), path.display());
                        let _ = std::io::stderr().flush();
                    }
                })
                .expect("spawn a census worker");
        }
    });
    eprintln!();
    outcomes
        .into_inner()
        .expect("every worker finished")
        .into_iter()
        .map(|outcome| outcome.unwrap_or_else(|| Outcome::Failed("not reached".into())))
        .collect()
}

fn census_path(path: &Path) -> Outcome {
    let counted = catch_unwind(AssertUnwindSafe(|| {
        Compiler::default()
            .compile_path(path)
            .map(|compiled| {
                let mut census = census_program(compiled.elaborated_mir());
                round_trip_params(&mut census);
                round_trip_types(&mut census);
                round_trip_decls(&mut census, compiled.elaborated_mir());
                round_trip_headers(&mut census, &compiled);
                round_trip_program(&mut census, &compiled);
                census_regions(&mut census, path, compiled.elaborated_mir());
                round_trip_calls(&mut census, &compiled);
                census
            })
            .map_err(|error| error.to_string())
    }));
    match counted {
        Ok(Ok(census)) => Outcome::Counted(Box::new(census)),
        Ok(Err(error)) => Outcome::Failed(first_line(&error)),
        Err(_) => Outcome::Failed("panicked".into()),
    }
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or_default().to_string()
}

fn census_program(program: &MirProgram) -> Census {
    let mut census = Census {
        functions: program.functions.len(),
        invariant_errors: program.invariant_errors.len(),
        ..Census::default()
    };
    for (name, function) in &program.functions {
        let Ok(()) = walk_function(&mut Sites(&mut census), function);
        census_terminators(&function.body, &mut census);
        check_ssa(name, function, &mut census.violations);
    }
    let declarations = &program.declarations;
    for structure in &declarations.structs {
        let generic = if structure.param_decls.is_empty() {
            ""
        } else {
            " (generic)"
        };
        census.add("decl", format!("struct{generic}"));
    }
    for function in &declarations.functions {
        let kind = if function.has_receiver {
            "method"
        } else {
            "function"
        };
        let generic = if function.param_decls.is_empty() {
            ""
        } else {
            " (generic)"
        };
        census.add("decl", format!("{kind}{generic}"));
    }
    for _ in &declarations.traits {
        census.add("decl", "trait");
    }
    for (name, _) in &program.functions {
        let kind = if name == mojito::mir::MODULE_INITIALIZER {
            "body: module initializer"
        } else {
            "body"
        };
        census.add("decl", kind);
    }
    census
}

fn census_terminators(block: &MirBlock, census: &mut Census) {
    for instruction in &block.instrs {
        for region in mojito::mir::instruction_regions(instruction) {
            census_terminators(region, census);
        }
    }
    census.add("term", terminator_mnemonic(&block.term));
}

/// The census's [`TypeVisitor`]: every type, parameter, constant, and place
/// site of a body.
struct Sites<'a>(&'a mut Census);

impl TypeVisitor for Sites<'_> {
    type Error = std::convert::Infallible;

    fn visit_ty(&mut self, ty: &Ty, _: TySite) -> Result<(), Self::Error> {
        census_root_ty(ty, self.0);
        Ok(())
    }

    fn visit_ty_arg(&mut self, arg: &TyArg) -> Result<(), Self::Error> {
        match arg {
            TyArg::Ty(ty) => census_root_ty(ty, self.0),
            _ => census_ty_arg(arg, self.0),
        }
        Ok(())
    }

    fn visit_variant_alternatives(&mut self, alternatives: &[Ty]) -> Result<(), Self::Error> {
        for ty in alternatives {
            census_root_ty(ty, self.0);
        }
        Ok(())
    }

    fn visit_variant_index(&mut self, _: &mojito::types::VariantIndex) -> Result<(), Self::Error> {
        Ok(())
    }

    fn visit_field_index(&mut self, _: &mojito::types::FieldIndex) -> Result<(), Self::Error> {
        Ok(())
    }

    fn visit_field_step(&mut self, step: &Proj, _: Option<&Ty>) -> Result<(), Self::Error> {
        if let Proj::FieldAt(expr) = step {
            census_param(expr, self.0);
        }
        Ok(())
    }

    fn visit_lane_mask(&mut self, mask: &LaneMask) -> Result<(), Self::Error> {
        if let LaneMask::Attribute(expr) = mask {
            census_param(expr, self.0);
        }
        Ok(())
    }

    fn visit_param_arg(&mut self, arg: &MirParamArg, _: ParamArgSite) -> Result<(), Self::Error> {
        if let Some(expr) = &arg.expr {
            census_param(expr, self.0);
        }
        Ok(())
    }

    fn visit_param_decls(
        &mut self,
        decls: &[ParamDecl],
        _: ParamDeclSite,
    ) -> Result<(), Self::Error> {
        for decl in decls {
            if let ParamDecl::Value { ty, .. } = decl {
                census_root_ty(ty, self.0);
            }
        }
        Ok(())
    }

    fn visit_constant(&mut self, constant: &Const) -> Result<(), Self::Error> {
        let kind = match constant {
            Const::Value(value) => format!("Value({})", variant_name(value)),
            other => variant_name(other),
        };
        self.0.add("const", kind);
        match constant {
            Const::Param(expr) => census_param(expr, self.0),
            Const::FunctionInstance {
                arguments,
                receiver,
                ..
            } => {
                for argument in arguments {
                    census_ty_arg(argument, self.0);
                }
                if let Some(receiver) = receiver {
                    census_ty(receiver, self.0);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn visit_param_ref(&mut self, _: &mojito::param_expr::ParamRef) -> Result<(), Self::Error> {
        Ok(())
    }

    fn visit_sequence(&mut self, _: &mojito::checked::ComptimeSequence) -> Result<(), Self::Error> {
        Ok(())
    }

    fn visit_instruction(&mut self, instruction: &MirInstr) -> Result<(), Self::Error> {
        let mnemonic = instruction_mnemonic(instruction);
        self.0.add("instr", mnemonic);
        self.0.families.insert(family_of(mnemonic));
        let operator = match instruction {
            MirInstr::Pop { op, .. } => Some(variant_name(op)),
            MirInstr::BinOp { op, resolved, .. } => {
                let dunder = if resolved.is_some() {
                    " (resolved)"
                } else {
                    ""
                };
                Some(format!("{}{dunder}", variant_name(op)))
            }
            MirInstr::UnOp { op, .. } => Some(variant_name(op)),
            MirInstr::Atomic { op, .. } => Some(variant_name(op)),
            _ => None,
        };
        if let Some(operator) = operator {
            self.0.add("operator", format!("{mnemonic} {operator}"));
        }
        walk_instruction(self, instruction)
    }

    fn visit_place(&mut self, place: &MirPlace) -> Result<(), Self::Error> {
        for projection in &place.proj {
            self.0.add("proj", variant_name(projection));
        }
        walk_place(self, place)
    }
}

fn family_of(mnemonic: &str) -> &'static str {
    FAMILIES
        .iter()
        .find(|(_, mnemonics)| mnemonics.contains(&mnemonic))
        .map_or("unclassified", |(family, _)| family)
}

/// Count `ty` and keep it for `--types`.
fn census_root_ty(ty: &Ty, census: &mut Census) {
    if PROBE_TYPES.load(Ordering::Relaxed) {
        census.type_roots.push(ty.clone());
    }
    census_ty(ty, census);
}

fn census_ty(ty: &Ty, census: &mut Census) {
    census.add("type", variant_name(ty.kind()));
    match ty.kind() {
        TyKind::Func(func) => func.types().for_each(|ty| census_ty(ty, census)),
        TyKind::GenericFunc(generic) => generic.func.types().for_each(|ty| census_ty(ty, census)),
        TyKind::Overload(tys)
        | TyKind::Tuple(tys)
        | TyKind::RuntimePack(tys)
        | TyKind::Variant(tys)
        | TyKind::LitRefPack { elements: tys, .. } => {
            for ty in tys {
                census_ty(ty, census);
            }
        }
        TyKind::Param {
            callable_bound: Some(bound),
            ..
        } => census_ty(bound, census),
        TyKind::Assoc { base, args, .. } => {
            census_ty(base, census);
            for arg in args {
                census_ty_arg(arg, census);
            }
        }
        TyKind::Dependent(DependentType::Parameter(expr)) => census_param(expr, census),
        TyKind::Struct(_, args) => args.iter().for_each(|arg| census_ty_arg(arg, census)),
        TyKind::ComptimeList(ty)
        | TyKind::ParamList(ty)
        | TyKind::AnyStruct(ty)
        | TyKind::VariadicPack(ty) => census_ty(ty, census),
        TyKind::Generator(generator) => census_ty(&generator.result, census),
        TyKind::KgenSimd { dtype, width } => {
            if let SimdDtype::Expr(expr) = dtype {
                census_param(expr, census);
            }
            if let SimdWidth::Expr(expr) = width {
                census_param(expr, census);
            }
        }
        TyKind::KgenAddressSimd {
            width: SimdWidth::Expr(expr),
        } => census_param(expr, census),
        TyKind::PopArray { size, element } => {
            if let ArraySize::Expr(expr) = size {
                census_param(expr, census);
            }
            census_ty(element, census);
        }
        TyKind::KgenPointer {
            element,
            address_space,
        } => {
            census_ty(element, census);
            census_address_space(address_space, census);
        }
        TyKind::Ref(reference) => {
            census_ty(&reference.referent, census);
            census_address_space(&reference.address_space, census);
        }
        _ => {}
    }
}

fn census_ty_arg(arg: &TyArg, census: &mut Census) {
    match arg {
        TyArg::Ty(ty) => census_ty(ty, census),
        TyArg::Val(expr) => census_param(expr, census),
        TyArg::Origin(..) => {}
    }
}

fn census_address_space(slot: &AddressSpaceSlot, census: &mut Census) {
    if let AddressSpaceSlot::Expr(expr) = slot {
        census_param(expr, census);
    }
}

fn census_param(expr: &ParamExpr, census: &mut Census) {
    if PROBE_PARAMS.load(Ordering::Relaxed) {
        census.param_roots.push(expr.clone());
    }
    expr.visit(&mut |node| {
        census.add("param", variant_name(node.kind()));
        if let ParamKind::Op { op, .. } = node.kind() {
            census.add("param_op", variant_name(op));
        }
        for ty in node.embedded_types() {
            census_ty(ty, census);
        }
    });
}

/// The name of an enum value's variant, read from its derived `Debug`
/// output, which stops at the first character past the name.
fn variant_name(value: &impl fmt::Debug) -> String {
    struct Name(String);
    impl fmt::Write for Name {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            let end = text
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(text.len());
            self.0.push_str(&text[..end]);
            if end < text.len() {
                Err(fmt::Error)
            } else {
                Ok(())
            }
        }
    }
    let mut name = Name(String::new());
    // The writer fails on purpose once the name ends.
    let _ = write!(name, "{value:?}");
    name.0
}

/// Check the SSA precondition of `function`: each register defined once
/// (an entry register, an instruction result, or a region argument), and
/// each use inside the scope of its definition, as an MLIR region that is
/// not isolated from above sees the values defined before its op.
fn check_ssa(name: &str, function: &MirFunction, out: &mut Vec<Violation>) {
    let mut definitions: HashMap<u32, Vec<&'static str>> = HashMap::new();
    for reg in &function.entry_regs {
        definitions.entry(reg.0).or_default().push("entry");
    }
    for instruction in nested_instructions(&function.body) {
        let mut defined = Vec::new();
        instruction_result_regs(instruction, &mut defined);
        for reg in defined {
            definitions
                .entry(reg.0)
                .or_default()
                .push(instruction_mnemonic(instruction));
        }
    }
    let mut repeated: Vec<_> = definitions
        .iter()
        .filter(|(_, sites)| sites.len() > 1)
        .collect();
    repeated.sort_by_key(|(reg, _)| **reg);
    for (reg, sites) in repeated {
        let mut sites = sites.clone();
        sites.sort_unstable();
        sites.dedup();
        out.push(Violation {
            function: name.to_string(),
            register: *reg,
            shape: "defined more than once".into(),
            site: sites.join("+"),
            callee: None,
        });
    }
    let mut scope: HashSet<u32> = function.entry_regs.iter().map(|reg| reg.0).collect();
    let mut walk = ScopeWalk {
        function: name,
        definitions: &definitions,
        out,
        reported: HashSet::new(),
    };
    walk.block(&function.body, &mut scope);
}

struct ScopeWalk<'a> {
    function: &'a str,
    definitions: &'a HashMap<u32, Vec<&'static str>>,
    out: &'a mut Vec<Violation>,
    reported: HashSet<u32>,
}

impl ScopeWalk<'_> {
    fn block(&mut self, block: &MirBlock, scope: &mut HashSet<u32>) {
        let mut added = Vec::new();
        for instruction in &block.instrs {
            let site = instruction_mnemonic(instruction);
            let mut operands = Vec::new();
            instruction_operand_regs(instruction, &mut operands);
            let callee = direct_call_target(instruction);
            for reg in operands {
                self.use_of(reg, site, callee, scope);
            }
            let regions = regions_with_args(instruction);
            let arguments: HashSet<u32> = regions
                .iter()
                .flat_map(|(args, _)| args.iter().map(|reg| reg.0))
                .collect();
            for (args, region) in regions {
                let entered: Vec<u32> = args
                    .iter()
                    .map(|reg| reg.0)
                    .filter(|reg| scope.insert(*reg))
                    .collect();
                self.block(region, scope);
                for reg in entered {
                    scope.remove(&reg);
                }
            }
            let mut results = Vec::new();
            instruction_result_regs(instruction, &mut results);
            for reg in results {
                if !arguments.contains(&reg.0) && scope.insert(reg.0) {
                    added.push(reg.0);
                }
            }
        }
        let mnemonic = terminator_mnemonic(&block.term);
        for reg in terminator_regs(&block.term) {
            self.use_of(reg, mnemonic, None, scope);
        }
        for reg in added {
            scope.remove(&reg);
        }
    }

    fn use_of(&mut self, reg: Reg, site: &str, callee: Option<&str>, scope: &HashSet<u32>) {
        if scope.contains(&reg.0) || !self.reported.insert(reg.0) {
            return;
        }
        let shape = match self.definitions.get(&reg.0) {
            Some(sites) => format!("not dominated (defined by {})", sites.join("+")),
            None => "never defined".into(),
        };
        self.out.push(Violation {
            function: self.function.to_string(),
            register: reg.0,
            shape,
            site: site.to_string(),
            callee: callee.map(str::to_string),
        });
    }
}

/// Each region of `instruction` with the arguments it defines on entry.
fn regions_with_args(instruction: &MirInstr) -> Vec<(&[Reg], &MirBlock)> {
    match instruction {
        MirInstr::If {
            then,
            elifs,
            else_args,
            orelse,
            ..
        } => std::iter::once((&[][..], &**then))
            .chain(elifs.iter().flat_map(|elif| {
                [
                    (elif.cond_args.as_slice(), &elif.cond),
                    (elif.then_args.as_slice(), &elif.then),
                ]
            }))
            .chain(std::iter::once((else_args.as_slice(), &**orelse)))
            .collect(),
        MirInstr::Loop { args, body, .. } => vec![(args.as_slice(), &**body)],
        MirInstr::ComptimeIf { arms, orelse, .. } => arms
            .iter()
            .chain(std::iter::once(&**orelse))
            .map(|arm| (&[][..], arm))
            .collect(),
        MirInstr::ComptimeFor {
            args, body, orelse, ..
        } => vec![(args.as_slice(), &**body), (&[][..], &**orelse)],
        MirInstr::Match {
            cases,
            else_args,
            orelse,
            ..
        } => cases
            .iter()
            .map(|case| (case.args.as_slice(), &case.body))
            .chain(std::iter::once((else_args.as_slice(), &**orelse)))
            .collect(),
        MirInstr::Try {
            body,
            handlers,
            else_args,
            orelse,
            ..
        } => std::iter::once((&[][..], &**body))
            .chain(
                handlers
                    .iter()
                    .map(|handler| (handler.args.as_slice(), &handler.block)),
            )
            .chain(
                orelse
                    .iter()
                    .map(|orelse| (else_args.as_slice(), &**orelse)),
            )
            .collect(),
        _ => Vec::new(),
    }
}

fn per_fixture_rows(paths: &[PathBuf], outcomes: &[Outcome]) -> String {
    let mut rows = String::from("fixture\tcategory\tkind\tcount\n");
    for (path, outcome) in paths.iter().zip(outcomes) {
        let fixture = path.display();
        match outcome {
            Outcome::Counted(census) => {
                for ((category, kind), count) in &census.counts {
                    let _ = writeln!(rows, "{fixture}\t{category}\t{kind}\t{count}");
                }
                let _ = writeln!(
                    rows,
                    "{fixture}\tssa\tviolations\t{}",
                    census.violations.len()
                );
            }
            Outcome::Failed(error) => {
                let _ = writeln!(rows, "{fixture}\tfailed\t{error}\t1");
            }
        }
    }
    rows
}

fn report(paths: &[PathBuf], outcomes: &[Outcome]) -> String {
    let counted: Vec<(&PathBuf, &Census)> = paths
        .iter()
        .zip(outcomes)
        .filter_map(|(path, outcome)| match outcome {
            Outcome::Counted(census) => Some((path, &**census)),
            Outcome::Failed(_) => None,
        })
        .collect();
    let mut text = String::new();
    summary(&mut text, paths, outcomes, &counted);
    let upstream = upstream_names();
    for (category, title) in CATEGORIES {
        kind_table(&mut text, category, title, &counted, &upstream);
    }
    greedy_table(&mut text, &counted);
    violation_table(&mut text, &counted);
    if PROBE_PARAMS.load(Ordering::Relaxed) {
        round_trip_table(
            &mut text,
            &counted,
            "param_round_trip",
            "Parameter attribute round trip",
            |census| &census.param_failures,
        );
    }
    if PROBE_TYPES.load(Ordering::Relaxed) {
        round_trip_table(
            &mut text,
            &counted,
            "type_round_trip",
            "Type round trip",
            |census| &census.type_failures,
        );
    }
    if PROBE_DECLS.load(Ordering::Relaxed) {
        round_trip_table(
            &mut text,
            &counted,
            "decl_round_trip",
            "Declaration round trip",
            |census| &census.decl_failures,
        );
    }
    if PROBE_PROGRAMS.load(Ordering::Relaxed) {
        round_trip_table(
            &mut text,
            &counted,
            "program_round_trip",
            "Program round trip",
            |census| &census.program_failures,
        );
    }
    if PROBE_REGIONS.load(Ordering::Relaxed) {
        round_trip_table(
            &mut text,
            &counted,
            "region_edges",
            "Region edges",
            |census| &census.region_failures,
        );
    }
    if PROBE_CALLS.load(Ordering::Relaxed) {
        round_trip_table(
            &mut text,
            &counted,
            "call_round_trip",
            "Call round trip (registered parts)",
            |census| &census.call_failures,
        );
        round_trip_table(&mut text, &counted, "call_facts", "Call fields", |_| {
            const NONE: &Vec<String> = &Vec::new();
            NONE
        });
        round_trip_table(&mut text, &counted, "memory_facts", "Memory forms", |_| {
            const NONE: &Vec<String> = &Vec::new();
            NONE
        });
        round_trip_table(
            &mut text,
            &counted,
            "aggregate_facts",
            "Aggregate forms",
            |_| {
                const NONE: &Vec<String> = &Vec::new();
                NONE
            },
        );
        round_trip_table(&mut text, &counted, "scalar_facts", "Scalar forms", |_| {
            const NONE: &Vec<String> = &Vec::new();
            NONE
        });
        round_trip_table(
            &mut text,
            &counted,
            "lifecycle_facts",
            "Lifecycle forms",
            |_| {
                const NONE: &Vec<String> = &Vec::new();
                NONE
            },
        );
        round_trip_table(
            &mut text,
            &counted,
            "subscript_facts",
            "Subscript forms",
            |_| {
                const NONE: &Vec<String> = &Vec::new();
                NONE
            },
        );
        round_trip_table(&mut text, &counted, "array_facts", "Array forms", |_| {
            const NONE: &Vec<String> = &Vec::new();
            NONE
        });
        round_trip_table(
            &mut text,
            &counted,
            "param_facts",
            "Compile-time forms",
            |_| {
                const NONE: &Vec<String> = &Vec::new();
                NONE
            },
        );
        round_trip_table(&mut text, &counted, "simd_facts", "SIMD forms", |_| {
            const NONE: &Vec<String> = &Vec::new();
            NONE
        });
        round_trip_table(
            &mut text,
            &counted,
            "foreign_facts",
            "Foreign forms",
            |_| {
                const NONE: &Vec<String> = &Vec::new();
                NONE
            },
        );
        round_trip_table(
            &mut text,
            &counted,
            "constant_facts",
            "Constant forms",
            |_| {
                const NONE: &Vec<String> = &Vec::new();
                NONE
            },
        );
    }
    text
}

fn summary(
    text: &mut String,
    paths: &[PathBuf],
    outcomes: &[Outcome],
    counted: &[(&PathBuf, &Census)],
) {
    let functions: usize = counted.iter().map(|(_, census)| census.functions).sum();
    let instructions: usize = counted
        .iter()
        .flat_map(|(_, census)| &census.counts)
        .filter(|((category, _), _)| *category == "instr")
        .map(|(_, count)| count)
        .sum();
    let with_findings = counted
        .iter()
        .filter(|(_, census)| census.invariant_errors > 0)
        .count();
    let violations: usize = counted
        .iter()
        .map(|(_, census)| census.violations.len())
        .sum();
    let _ = writeln!(text, "## Summary\n");
    let _ = writeln!(text, "| Measure | Count |\n|---|---:|");
    let _ = writeln!(text, "| Fixtures | {} |", paths.len());
    let _ = writeln!(text, "| Counted | {} |", counted.len());
    let _ = writeln!(
        text,
        "| Failed to compile | {} |",
        paths.len() - counted.len()
    );
    let _ = writeln!(text, "| With verifier findings | {with_findings} |");
    let _ = writeln!(text, "| Function bodies | {functions} |");
    let _ = writeln!(text, "| Instructions | {instructions} |");
    let _ = writeln!(text, "| SSA violations | {violations} |\n");
    for (path, outcome) in paths.iter().zip(outcomes) {
        if let Outcome::Failed(error) = outcome {
            let _ = writeln!(text, "- failed: `{}`: {error}", path.display());
        }
    }
    text.push('\n');
}

/// The upstream op each instruction mnemonic is, from its core row.
fn upstream_names() -> HashMap<&'static str, &'static str> {
    mojito::mir::core::CORE_OPS
        .iter()
        .map(|row| (row.mnemonic, row.upstream))
        .collect()
}

fn kind_table(
    text: &mut String,
    category: &str,
    title: &str,
    counted: &[(&PathBuf, &Census)],
    upstream: &HashMap<&'static str, &'static str>,
) {
    let mut totals: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (_, census) in counted {
        for ((row_category, kind), count) in &census.counts {
            if *row_category == category {
                let entry = totals.entry(kind).or_default();
                entry.0 += count;
                entry.1 += 1;
            }
        }
    }
    let mut rows: Vec<_> = totals.into_iter().collect();
    rows.sort_by(|a, b| b.1.1.cmp(&a.1.1).then(b.1.0.cmp(&a.1.0)).then(a.0.cmp(b.0)));
    let _ = writeln!(text, "## {title}\n");
    if category == "instr" {
        let _ = writeln!(
            text,
            "| Mnemonic | Family | Upstream (core row) | Occurrences | Fixtures |\n|---|---|---|---:|---:|"
        );
        for (kind, (occurrences, fixtures)) in rows {
            let upstream = upstream.get(kind).copied().unwrap_or("no core row");
            let _ = writeln!(
                text,
                "| `{kind}` | {} | {upstream} | {occurrences} | {fixtures} |",
                family_of(kind)
            );
        }
    } else {
        let _ = writeln!(text, "| Kind | Occurrences | Fixtures |\n|---|---:|---:|");
        for (kind, (occurrences, fixtures)) in rows {
            let _ = writeln!(text, "| `{kind}` | {occurrences} | {fixtures} |");
        }
    }
    text.push('\n');
}

/// From [`BASELINE`], repeatedly add the family that completes the most
/// fixtures, ties broken by how many fixtures use it.
fn greedy_table(text: &mut String, counted: &[(&PathBuf, &Census)]) {
    let mut covered: BTreeSet<&str> = BASELINE.iter().copied().collect();
    let complete = |covered: &BTreeSet<&str>| {
        counted
            .iter()
            .filter(|(_, census)| {
                census
                    .families
                    .iter()
                    .all(|family| covered.contains(family))
            })
            .count()
    };
    let mut remaining: BTreeSet<&str> = counted
        .iter()
        .flat_map(|(_, census)| census.families.iter().copied())
        .filter(|family| !covered.contains(family))
        .collect();
    let _ = writeln!(text, "## Greedy op-family order\n");
    let _ = writeln!(
        text,
        "| Step | Family | Fixtures using it | Completed by it | Complete after |\n|---:|---|---:|---:|---:|"
    );
    let mut done = complete(&covered);
    let _ = writeln!(
        text,
        "| 0 | {} (R3049, R3052–R3062) | — | — | {done} |",
        BASELINE.join(", ")
    );
    let mut step = 1;
    while !remaining.is_empty() {
        let using = |family: &str| {
            counted
                .iter()
                .filter(|(_, census)| census.families.contains(family))
                .count()
        };
        let best = remaining
            .iter()
            .copied()
            .max_by_key(|family| {
                let mut trial = covered.clone();
                trial.insert(family);
                (complete(&trial), using(family), std::cmp::Reverse(*family))
            })
            .expect("remaining is not empty");
        covered.insert(best);
        remaining.remove(best);
        let now = complete(&covered);
        let _ = writeln!(
            text,
            "| {step} | {best} | {} | {} | {now} |",
            using(best),
            now - done
        );
        done = now;
        step += 1;
    }
    text.push('\n');
}

fn violation_table(text: &mut String, counted: &[(&PathBuf, &Census)]) {
    let mut shapes: BTreeMap<(String, String), (usize, BTreeSet<String>)> = BTreeMap::new();
    for (path, census) in counted {
        for violation in &census.violations {
            let entry = shapes
                .entry((violation.shape.clone(), violation.site.clone()))
                .or_default();
            entry.0 += 1;
            if entry.1.len() < 3 {
                let callee = violation
                    .callee
                    .as_ref()
                    .map_or_else(String::new, |callee| format!(" of `{callee}`"));
                entry.1.insert(format!(
                    "{} `{}` %r{}{callee}",
                    path.display(),
                    violation.function,
                    violation.register
                ));
            }
        }
    }
    let _ = writeln!(text, "## SSA precondition\n");
    if shapes.is_empty() {
        let _ = writeln!(text, "No violation.\n");
        return;
    }
    let _ = writeln!(
        text,
        "| Shape | Site | Count | Examples |\n|---|---|---:|---|"
    );
    for ((shape, site), (count, examples)) in shapes {
        let examples: Vec<_> = examples.into_iter().collect();
        let _ = writeln!(
            text,
            "| {shape} | `{site}` | {count} | {} |",
            examples.join("; ")
        );
    }
    text.push('\n');
}

/// Import each root parameter expression as a `kgen.param_expr` attribute
/// and export it back, counting the outcome by the root's kind.
#[cfg(feature = "pliron-dialect")]
fn round_trip_params(census: &mut Census) {
    use mojito::dialect::kgen::param::{export_param, import_param};
    use mojito::param_expr::ParamContext;

    let roots = std::mem::take(&mut census.param_roots);
    if roots.is_empty() {
        return;
    }
    let mut ctx = mojito::dialect::pliron::context::Context::new();
    if let Err(error) = mojito::dialect::register(&mut ctx) {
        census.param_failures.push(format!("register: {error}"));
        return;
    }
    let params = ParamContext::detached();
    for expr in roots {
        let kind = variant_name(expr.kind());
        // The re-import's key is exact identity: finer than `==`, it keeps
        // spellings, binder names, and type decorations apart.
        let outcome = import_param(&ctx, &expr)
            .and_then(|attr| Ok((export_param(&ctx, &params, &attr)?, attr)))
            .and_then(|(exported, attr)| Ok((attr, import_param(&ctx, &exported)?, exported)))
            .map_err(|error| format!("`{expr}`: {}", error.err))
            .and_then(|(attr, again, exported)| {
                if exported == expr && exported.to_string() == expr.to_string() && again == attr {
                    Ok(())
                } else {
                    Err(format!("`{expr}` exported as `{exported}`"))
                }
            });
        let label = match &outcome {
            Ok(()) => "ok",
            Err(message) if message.contains(" exported as ") => "mismatch",
            Err(_) => "refused",
        };
        census.add("param_round_trip", format!("{label}: {kind}"));
        if let Err(message) = outcome
            && census.param_failures.len() < 3
        {
            census
                .param_failures
                .push(format!("{label} {kind}: {message}"));
        }
    }
}

#[cfg(not(feature = "pliron-dialect"))]
fn round_trip_params(_: &mut Census) {}

/// Import each root type as its Pliron type and export it back, counting
/// the outcome by the root's kind.
#[cfg(feature = "pliron-dialect")]
fn round_trip_types(census: &mut Census) {
    use mojito::dialect::types::{export_type, import_type};
    use mojito::origin::encoding_packaged_owners;
    use mojito::param_expr::ParamContext;

    let roots = std::mem::take(&mut census.type_roots);
    if roots.is_empty() {
        return;
    }
    let mut ctx = mojito::dialect::pliron::context::Context::new();
    if let Err(error) = mojito::dialect::register(&mut ctx) {
        census.type_failures.push(format!("register: {error}"));
        return;
    }
    let params = ParamContext::detached();
    for ty in roots {
        let kind = variant_name(ty.kind());
        // The re-imported handle and the encoding's bytes are exact
        // identity: finer than `==`, they keep spellings and decorations.
        let outcome = import_type(&ctx, &ty)
            .and_then(|handle| Ok((export_type(&ctx, &params, handle)?, handle)))
            .and_then(|(exported, handle)| Ok((handle, import_type(&ctx, &exported)?, exported)))
            .map_err(|error| format!("`{ty}`: {}", error.err))
            .and_then(|(handle, again, exported)| {
                let bytes = |ty: &mojito::types::Ty| {
                    encoding_packaged_owners(|| postcard::to_stdvec(ty)).ok()
                };
                let same_bytes = bytes(&ty) == bytes(&exported);
                if exported == ty
                    && exported.to_string() == ty.to_string()
                    && again == handle
                    && same_bytes
                {
                    Ok(())
                } else {
                    Err(format!("`{ty}` exported as `{exported}`"))
                }
            });
        let label = match &outcome {
            Ok(()) => "ok",
            Err(message) if message.contains(" exported as ") => "mismatch",
            Err(_) => "refused",
        };
        census.add("type_round_trip", format!("{label}: {kind}"));
        if let Err(message) = outcome
            && census.type_failures.len() < 3
        {
            census
                .type_failures
                .push(format!("{label} {kind}: {message}"));
        }
    }
}

#[cfg(not(feature = "pliron-dialect"))]
fn round_trip_types(_: &mut Census) {}

/// Import each function declaration the program itself declares as its
/// generator's signature and export it back, counting the outcome by the
/// declaration's kind.
#[cfg(feature = "pliron-dialect")]
fn round_trip_decls(census: &mut Census, program: &MirProgram) {
    use mojito::dialect::kgen::decl::{export_declaration, import_declaration};
    use mojito::param_expr::ParamContext;

    if !PROBE_DECLS.load(Ordering::Relaxed) {
        return;
    }
    let mut ctx = mojito::dialect::pliron::context::Context::new();
    if let Err(error) = mojito::dialect::register(&mut ctx) {
        census.decl_failures.push(format!("register: {error}"));
        return;
    }
    let params = ParamContext::detached();
    for declaration in &program.declarations.functions {
        let kind = if declaration.has_receiver {
            "method"
        } else {
            "function"
        };
        let name = &declaration.lowered_name;
        let outcome = import_declaration(&ctx, declaration)
            .and_then(|(signature, extra)| export_declaration(&ctx, &params, &signature, &extra))
            .map_err(|error| format!("`{name}`: {}", error.err))
            .and_then(|exported| {
                let (before, after) = (format!("{declaration:?}"), format!("{exported:?}"));
                if before == after {
                    Ok(())
                } else {
                    let at = before
                        .bytes()
                        .zip(after.bytes())
                        .position(|(left, right)| left != right)
                        .unwrap_or_else(|| before.len().min(after.len()));
                    let window = |text: &str| {
                        text.get(at.saturating_sub(40)..(at + 40).min(text.len()))
                            .unwrap_or_default()
                            .to_string()
                    };
                    Err(format!(
                        "`{name}` exported as `…{}…` for `…{}…`",
                        window(&after),
                        window(&before)
                    ))
                }
            });
        let label = match &outcome {
            Ok(()) => "ok",
            Err(message) if message.contains(" exported as ") => "mismatch",
            Err(_) => "refused",
        };
        census.add("decl_round_trip", format!("{label}: {kind}"));
        if let Err(message) = outcome
            && census.decl_failures.len() < 3
        {
            census
                .decl_failures
                .push(format!("{label} {kind}: {message}"));
        }
    }
    round_trip_structs(census, program);
}

#[cfg(not(feature = "pliron-dialect"))]
fn round_trip_decls(_: &mut Census, _: &MirProgram) {}

/// Import each struct and trait declaration the program itself declares
/// as a one-declaration module and export it back, compared by its
/// disassembled text, which sorts its maps.
#[cfg(feature = "pliron-dialect")]
fn round_trip_structs(census: &mut Census, program: &MirProgram) {
    use mojito::mir::MirDeclarations;

    for declaration in &program.declarations.structs {
        let kind = if declaration.param_decls.is_empty() {
            "struct"
        } else {
            "generic struct"
        };
        let declarations = MirDeclarations {
            structs: vec![declaration.clone()],
            ..MirDeclarations::default()
        };
        round_trip_alone(census, kind, &declaration.name, declarations);
    }
    for declaration in &program.declarations.traits {
        let declarations = MirDeclarations {
            traits: vec![declaration.clone()],
            ..MirDeclarations::default()
        };
        round_trip_alone(census, "trait", &declaration.name, declarations);
    }
}

/// Round-trip the module holding `declarations` alone, counting the
/// outcome by `kind`.
#[cfg(feature = "pliron-dialect")]
fn round_trip_alone(
    census: &mut Census,
    kind: &str,
    name: &str,
    declarations: mojito::mir::MirDeclarations,
) {
    use mojito::dialect::export::export_program;
    use mojito::dialect::import::import_program;
    use mojito::dialect::pliron::op::Op;
    use mojito::mir::text::disassemble;
    use mojito::param_expr::ParamContext;

    let params = ParamContext::detached();
    let single = MirProgram {
        functions: Vec::new(),
        declarations,
        invariant_errors: Vec::new(),
    };
    let mut ctx = mojito::dialect::pliron::context::Context::new();
    let outcome = mojito::dialect::register(&mut ctx)
        .and_then(|()| import_program(&mut ctx, &single, &|_| None))
        .and_then(|module| {
            mojito::dialect::pliron::operation::verify_operation(module.get_operation(), &ctx)
                .map(|()| module)
        })
        .and_then(|module| export_program(&ctx, &params, module, &|_| None))
        .map_err(|error| format!("`{name}`: {}", error.err))
        .and_then(|exported| {
            let text = |program: &MirProgram| {
                disassemble(program).map_err(|error| format!("`{name}`: {error}"))
            };
            let (before, after) = (text(&single)?, text(&exported)?);
            match before
                .lines()
                .zip(after.lines())
                .find(|(left, right)| left != right)
            {
                None if before == after => Ok(()),
                found => {
                    let (left, right) = found.unwrap_or_default();
                    Err(format!("`{name}` exported as `{right}` for `{left}`"))
                }
            }
        });
    let label = match &outcome {
        Ok(()) => "ok",
        Err(message) if message.contains(" exported as ") => "mismatch",
        Err(_) => "refused",
    };
    census.add("decl_round_trip", format!("{label}: {kind}"));
    if let Err(message) = outcome
        && census.decl_failures.len() < 6
    {
        census
            .decl_failures
            .push(format!("{label} {kind}: {message}"));
    }
}

/// Import each body's header (the body with its block emptied to a bare
/// `return`) with its declaration as a one-generator module and export it
/// back, compared field by field, maps sorted.
#[cfg(feature = "pliron-dialect")]
fn round_trip_headers(census: &mut Census, compiled: &mojito::CompiledProgram) {
    use mojito::dialect::export::export_program;
    use mojito::dialect::import::import_program;
    use mojito::mir::{MirDeclarations, MirTerm};
    use mojito::param_expr::ParamContext;

    if !PROBE_DECLS.load(Ordering::Relaxed) {
        return;
    }
    let program = compiled.elaborated_mir();
    let params = ParamContext::detached();
    for (name, function) in &program.functions {
        let mut header = function.clone();
        header.body = MirBlock {
            instrs: Vec::new(),
            term: MirTerm::Return(None),
        };
        let declared = program.declarations.function(name).cloned();
        let kind = if declared.is_some() {
            "declared body"
        } else {
            "undeclared body"
        };
        let single = MirProgram {
            functions: vec![(name.clone(), header)],
            declarations: MirDeclarations {
                functions: declared.into_iter().collect(),
                ..MirDeclarations::default()
            },
            invariant_errors: Vec::new(),
        };
        let mut ctx = mojito::dialect::pliron::context::Context::new();
        let outcome = mojito::dialect::register(&mut ctx)
            .and_then(|()| import_program(&mut ctx, &single, &|span| compiled.source_point(span)))
            .and_then(|module| export_program(&ctx, &params, module, &|_| None))
            .map_err(|error| format!("`{name}`: {}", error.err))
            .and_then(|exported| {
                let (_, body) = &exported.functions[0];
                let (before, after) = (header_text(&single.functions[0].1), header_text(body));
                let declarations =
                    |program: &MirProgram| format!("{:?}", program.declarations.functions);
                if before == after && declarations(&single) == declarations(&exported) {
                    Ok(())
                } else {
                    Err(format!("`{name}` exported as `{after}` for `{before}`"))
                }
            });
        let label = match &outcome {
            Ok(()) => "ok",
            Err(message) if message.contains(" exported as ") => "mismatch",
            Err(_) => "refused",
        };
        census.add("decl_round_trip", format!("{label}: {kind}"));
        if let Err(message) = outcome
            && census.decl_failures.len() < 3
        {
            census
                .decl_failures
                .push(format!("{label} {kind}: {message}"));
        }
    }
}

#[cfg(not(feature = "pliron-dialect"))]
fn round_trip_headers(_: &mut Census, _: &mojito::CompiledProgram) {}

/// A body's header fields, its maps sorted.
#[cfg(feature = "pliron-dialect")]
fn header_text(function: &MirFunction) -> String {
    let reg_types: BTreeMap<_, _> = function
        .reg_types
        .iter()
        .map(|(reg, ty)| (*reg, format!("{ty:?}")))
        .collect();
    let spans: BTreeMap<_, _> = function.spans.0.iter().collect();
    format!(
        "{} {} {:?} {:?} {:?} {:?} {:?} {} {:?} {} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
        function.n_regs,
        function.n_params,
        function.entry_regs,
        function.param_types,
        function.owned_params,
        function.deinit_params,
        function.ref_params,
        function.returns_reference,
        function.ret_ty,
        function.raises,
        function.error_ty,
        function.error_slot,
        reg_types,
        spans,
        function.removed_params,
        function.callee_removed_params,
        function.removed_args,
        function.callee_removed_args,
    )
}

/// Run the whole-program round trip and count its outcome, symbols elided
/// from a refusal.
#[cfg(feature = "pliron-dialect")]
fn round_trip_program(census: &mut Census, compiled: &mojito::CompiledProgram) {
    use mojito::dialect::import::STD_PACKAGE;
    use mojito::dialect::round_trip::{RoundTripError, round_trip};

    if !PROBE_PROGRAMS.load(Ordering::Relaxed) {
        return;
    }
    let program = compiled.elaborated_mir();
    let imported = program.declarations.imported.clone();
    let outcome = round_trip(program, &|span| compiled.source_point(span), &|name| {
        imported.clone().filter(|_| name == STD_PACKAGE)
    });
    let label = match &outcome {
        Ok(_) => "ok".to_string(),
        Err(RoundTripError::Refused(message)) if is_registry_refusal(message) => {
            format!("refused: {message}")
        }
        Err(RoundTripError::Refused(message)) => format!("refused: {}", elide_symbols(message)),
        Err(RoundTripError::Invalid(_)) => "invalid".to_string(),
        Err(RoundTripError::Input(_)) => "input".to_string(),
        Err(RoundTripError::TextMismatch { .. }) => "text mismatch".to_string(),
        Err(RoundTripError::HashMismatch { .. }) => "hash mismatch".to_string(),
    };
    census.add("program_round_trip", label);
    if let Err(error) = outcome
        && !matches!(&error, RoundTripError::Refused(message) if is_registry_refusal(message))
        && census.program_failures.len() < 3
    {
        census.program_failures.push(error.to_string());
    }
}

#[cfg(not(feature = "pliron-dialect"))]
fn round_trip_program(_: &mut Census, _: &mojito::CompiledProgram) {}

/// Walk every region edge of `program`'s bodies for `--regions`.
#[cfg(feature = "pliron-dialect")]
fn census_regions(census: &mut Census, path: &Path, program: &MirProgram) {
    if !PROBE_REGIONS.load(Ordering::Relaxed) {
        return;
    }
    let fixture = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    for (name, function) in &program.functions {
        let mut ctx = mojito::dialect::pliron::context::Context::new();
        if mojito::dialect::register(&mut ctx).is_err() {
            census.add("region_edges", "register failed");
            continue;
        }
        let declared_raises = program
            .declarations
            .functions
            .iter()
            .find(|declaration| declaration.lowered_name == *name)
            .map(|declaration| declaration.raises);
        let mut walk = RegionWalk {
            declared_raises,
            census: &mut *census,
            ctx,
            fixture: &fixture,
            name,
            function,
            stack: Vec::new(),
        };
        walk.block(&function.body);
    }
}

#[cfg(not(feature = "pliron-dialect"))]
fn census_regions(_: &mut Census, _: &Path, _: &MirProgram) {}

/// The region a `--regions` walk is in, with what its edges define.
#[cfg(feature = "pliron-dialect")]
#[derive(Clone)]
enum RegionScope {
    IfArm(Vec<Reg>),
    ElifCond {
        then_args: Vec<Reg>,
        next_args: Vec<Reg>,
    },
    Loop {
        label: Option<mojito::mir::LoopLabel>,
        args: Vec<Reg>,
        results: Vec<Reg>,
    },
    ComptimeIfArm(Vec<Reg>),
    ComptimeForBody {
        args: Vec<Reg>,
        results: Vec<Reg>,
    },
    ComptimeForElse,
    MatchCase {
        next_args: Vec<Reg>,
        results: Vec<Reg>,
    },
    MatchElse(Vec<Reg>),
    TryBody {
        label: u32,
        handlers: Vec<Vec<Reg>>,
        completes: Vec<Reg>,
    },
    TryPart(Vec<Reg>),
}

/// One body's `--regions` walk.
#[cfg(feature = "pliron-dialect")]
struct RegionWalk<'a> {
    /// Whether the body's declaration raises; `None` without one.
    declared_raises: Option<bool>,
    census: &'a mut Census,
    ctx: mojito::dialect::pliron::context::Context,
    fixture: &'a str,
    name: &'a str,
    function: &'a MirFunction,
    stack: Vec<RegionScope>,
}

#[cfg(feature = "pliron-dialect")]
impl RegionWalk<'_> {
    fn add(&mut self, kind: impl Into<String>) {
        self.census.add("region_edges", kind);
    }

    /// One edge of kind `what`: `values` define `targets`.
    fn edge(&mut self, what: &str, values: &[Reg], targets: &[Reg]) {
        use mojito::dialect::types::import_type;
        self.add(format!("edge: {what}"));
        if values.len() != targets.len() {
            self.add(format!("count mismatch: {what}"));
            return;
        }
        for (value, target) in values.iter().zip(targets) {
            self.add("flow");
            let types = &self.function.reg_types;
            let (Some(found), Some(expected)) = (types.get(&value.0), types.get(&target.0)) else {
                self.add(format!("untyped flow: {what}"));
                continue;
            };
            match (
                import_type(&self.ctx, found),
                import_type(&self.ctx, expected),
            ) {
                (Ok(found_handle), Ok(expected_handle)) if found_handle != expected_handle => {
                    self.add(format!("identity mismatch: {what}"));
                    if self.census.region_failures.len() < 3 {
                        self.census.region_failures.push(format!(
                            "{} `{}`: %r{} {found} for %r{} {expected}",
                            self.fixture, self.name, value.0, target.0
                        ));
                    }
                }
                (Ok(_), Ok(_)) => {}
                _ => self.add(format!("import refused: {what}")),
            }
        }
    }

    /// Count the registers `regs` of an `op` that record no type.
    fn typed(&mut self, op: &str, regs: &[Reg]) {
        for reg in regs {
            if !self.function.reg_types.contains_key(&reg.0) {
                self.add(format!("untyped register: {op}"));
            }
        }
    }

    fn label(&mut self, what: &str, label: Option<mojito::mir::LoopLabel>) {
        use mojito::mir::LoopLabel;
        let kind = match label {
            None => "unlabelled",
            Some(LoopLabel::INLINED_CF_SCOPE) => "inlined_cf_scope",
            Some(LoopLabel::PARAM_FOR_OUTER) => "param_for_outer",
            Some(_) => "numbered",
        };
        self.add(format!("label: {what} {kind}"));
    }

    /// Whether the scope at `index` is the innermost one.
    const fn locality(&self, index: usize) -> &'static str {
        if index + 1 == self.stack.len() {
            "local"
        } else {
            "non-local"
        }
    }

    fn region(&mut self, scope: RegionScope, block: &MirBlock) {
        self.stack.push(scope);
        self.block(block);
        self.stack.pop();
    }

    fn block(&mut self, block: &MirBlock) {
        for instruction in &block.instrs {
            self.instruction(instruction);
        }
        self.terminator(&block.term);
    }

    fn instruction(&mut self, instruction: &MirInstr) {
        match instruction {
            MirInstr::If {
                results,
                then,
                elifs,
                else_args,
                orelse,
                ..
            } => {
                self.typed("if", results);
                self.typed("if", else_args);
                let entered = elifs.first().map_or(else_args, |elif| &elif.cond_args);
                self.edge("if entry", &[], entered);
                self.region(RegionScope::IfArm(results.clone()), then);
                for (index, elif) in elifs.iter().enumerate() {
                    self.typed("if", &elif.cond_args);
                    self.typed("if", &elif.then_args);
                    let next_args = elifs
                        .get(index + 1)
                        .map_or(else_args, |next| &next.cond_args)
                        .clone();
                    let scope = RegionScope::ElifCond {
                        then_args: elif.then_args.clone(),
                        next_args,
                    };
                    self.region(scope, &elif.cond);
                    self.region(RegionScope::IfArm(results.clone()), &elif.then);
                }
                self.region(RegionScope::IfArm(results.clone()), orelse);
            }
            MirInstr::Loop {
                label,
                operands,
                args,
                results,
                body,
            } => {
                self.typed("loop", args);
                self.typed("loop", results);
                self.label("loop", *label);
                self.edge("loop entry", operands, args);
                let scope = RegionScope::Loop {
                    label: *label,
                    args: args.clone(),
                    results: results.clone(),
                };
                self.region(scope, body);
            }
            MirInstr::ComptimeIf {
                results,
                values,
                arms,
                orelse,
            } => {
                self.typed("comptime.if", results);
                for value in values {
                    let kind = match value {
                        Const::Bool(_) => "Bool",
                        Const::Param(expr) if matches!(expr.kind(), ParamKind::Constant(_)) => {
                            "closed Param"
                        }
                        Const::Param(_) => "Param",
                        _ => "other",
                    };
                    self.add(format!("comptime.if value: {kind}"));
                }
                for arm in arms.iter().chain(std::iter::once(&**orelse)) {
                    self.region(RegionScope::ComptimeIfArm(results.clone()), arm);
                }
            }
            MirInstr::ComptimeFor {
                operands,
                args,
                results,
                body,
                orelse,
                ..
            } => {
                self.typed("comptime.for", args);
                self.typed("comptime.for", results);
                self.edge("comptime.for entry", operands, args);
                self.edge("comptime.for operands to results", operands, results);
                let scope = RegionScope::ComptimeForBody {
                    args: args.clone(),
                    results: results.clone(),
                };
                self.region(scope, body);
                self.region(RegionScope::ComptimeForElse, orelse);
            }
            MirInstr::Match {
                results,
                cases,
                else_args,
                orelse,
            } => {
                self.typed("match", results);
                self.typed("match", else_args);
                if let Some(first) = cases.first() {
                    self.edge("match entry", &[], &first.args);
                }
                for (index, case) in cases.iter().enumerate() {
                    self.typed("match", &case.args);
                    let next_args = cases
                        .get(index + 1)
                        .map_or(else_args, |next| &next.args)
                        .clone();
                    let scope = RegionScope::MatchCase {
                        next_args,
                        results: results.clone(),
                    };
                    self.region(scope, &case.body);
                }
                self.region(RegionScope::MatchElse(results.clone()), orelse);
            }
            MirInstr::Try {
                label,
                results,
                body,
                handlers,
                else_args,
                orelse,
            } => {
                use mojito::mir::{ErrorSlot, MirTerm};
                self.typed("try", results);
                self.typed("try", else_args);
                let shape = match orelse {
                    None => "no else",
                    Some(block)
                        if block.instrs.is_empty()
                            && matches!(&block.term, MirTerm::TryYield(values) if values == else_args) =>
                    {
                        "pass-through else"
                    }
                    Some(_) => "else",
                };
                self.add(format!("try: {shape}"));
                for handler in handlers {
                    self.typed("try", &handler.args);
                    let slot = match handler.error {
                        None => "none",
                        Some(ErrorSlot::Address(_)) => "address",
                        Some(ErrorSlot::Var(_)) => "variable",
                    };
                    self.add(format!("try handler error slot: {slot}"));
                }
                let completes = if orelse.is_some() {
                    else_args.clone()
                } else {
                    results.clone()
                };
                let scope = RegionScope::TryBody {
                    label: label.0,
                    handlers: handlers
                        .iter()
                        .map(|handler| handler.args.clone())
                        .collect(),
                    completes,
                };
                self.region(scope, body);
                for region in handlers
                    .iter()
                    .map(|handler| &handler.block)
                    .chain(orelse.as_deref())
                {
                    self.region(RegionScope::TryPart(results.clone()), region);
                }
            }
            _ => {}
        }
    }

    fn terminator(&mut self, terminator: &mojito::mir::MirTerm) {
        use mojito::mir::MirTerm;
        let innermost = self.stack.last().cloned();
        match terminator {
            MirTerm::Return(_) => {
                let depth = if self.stack.is_empty() {
                    "body"
                } else {
                    "nested"
                };
                self.add(format!("return: {depth}"));
            }
            MirTerm::Unreachable => {}
            MirTerm::ErrorReturn => {
                let raising = if self.function.raises {
                    "raising"
                } else {
                    "non-raising"
                };
                let declared = match self.declared_raises {
                    None => "undeclared",
                    Some(true) => "declared raising",
                    Some(false) => "declared non-raising",
                };
                self.add(format!("error_return: {raising} body, {declared}"));
            }
            MirTerm::Yield(values) => match innermost {
                Some(RegionScope::IfArm(results)) => self.edge("yield", values, &results),
                Some(RegionScope::MatchElse(results)) => {
                    self.edge("yield (match else)", values, &results);
                }
                _ => self.add("misplaced: yield"),
            },
            MirTerm::ComptimeYield(values) => match innermost {
                Some(RegionScope::ComptimeIfArm(results)) => {
                    self.edge("comptime.yield", values, &results);
                }
                _ => self.add("misplaced: comptime.yield"),
            },
            MirTerm::ElifCond { values, .. } => match innermost {
                Some(RegionScope::ElifCond {
                    then_args,
                    next_args,
                }) => {
                    self.edge("if.elifcond.yield (then)", values, &then_args);
                    self.edge("if.elifcond.yield (next)", values, &next_args);
                }
                _ => self.add("misplaced: if.elifcond.yield"),
            },
            MirTerm::TryYield(values) => match innermost {
                Some(RegionScope::TryBody { completes, .. }) => {
                    self.edge("try.yield (body)", values, &completes);
                }
                Some(RegionScope::TryPart(results)) => {
                    self.edge("try.yield (part)", values, &results);
                }
                _ => self.add("misplaced: try.yield"),
            },
            MirTerm::Break { label, values } | MirTerm::Continue { label, values } => {
                let is_break = matches!(terminator, MirTerm::Break { .. });
                let what = if is_break { "break" } else { "continue" };
                self.label(what, *label);
                let found = self.stack.iter().rposition(|scope| {
                    matches!(scope, RegionScope::Loop { label: own, .. } if label.is_none() || own == label)
                });
                let Some(index) = found else {
                    self.add(format!("misplaced: {what}"));
                    return;
                };
                self.add(format!("{what}: {}", self.locality(index)));
                let nearest = self
                    .stack
                    .iter()
                    .rposition(|scope| matches!(scope, RegionScope::Loop { .. }));
                if label.is_some() && nearest != Some(index) {
                    self.add(format!("{what}: label skips a nearer loop"));
                }
                if let RegionScope::Loop { args, results, .. } = self.stack[index].clone() {
                    let targets = if is_break { results } else { args };
                    self.edge(what, values, &targets);
                }
            }
            MirTerm::ComptimeBreak(values) | MirTerm::ComptimeContinue(values) => {
                let is_break = matches!(terminator, MirTerm::ComptimeBreak(_));
                let what = if is_break {
                    "comptime.for.break"
                } else {
                    "comptime.for.continue"
                };
                let found = self.stack.iter().rposition(|scope| {
                    matches!(
                        scope,
                        RegionScope::Loop { .. } | RegionScope::ComptimeForBody { .. }
                    )
                });
                match found.map(|index| (index, self.stack[index].clone())) {
                    Some((index, RegionScope::ComptimeForBody { args, results })) => {
                        self.add(format!("{what}: {}", self.locality(index)));
                        let targets = if is_break { results } else { args };
                        self.edge(what, values, &targets);
                    }
                    _ => self.add(format!("misplaced: {what}")),
                }
            }
            MirTerm::MatchNext(values) | MirTerm::MatchComplete(values) => {
                let is_next = matches!(terminator, MirTerm::MatchNext(_));
                let what = if is_next {
                    "match.next"
                } else {
                    "match.complete"
                };
                let found = self
                    .stack
                    .iter()
                    .rposition(|scope| matches!(scope, RegionScope::MatchCase { .. }));
                match found.map(|index| (index, self.stack[index].clone())) {
                    Some((index, RegionScope::MatchCase { next_args, results })) => {
                        self.add(format!("{what}: {}", self.locality(index)));
                        let targets = if is_next { next_args } else { results };
                        self.edge(what, values, &targets);
                    }
                    _ => self.add(format!("misplaced: {what}")),
                }
            }
            MirTerm::TryRaise {
                label,
                handler,
                values,
            } => {
                let found = self.stack.iter().rposition(
                    |scope| matches!(scope, RegionScope::TryBody { label: own, .. } if *own == label.0),
                );
                match found.map(|index| (index, self.stack[index].clone())) {
                    Some((index, RegionScope::TryBody { handlers, .. })) => {
                        self.add(format!("try.raise: {}", self.locality(index)));
                        let nearest = self
                            .stack
                            .iter()
                            .rposition(|scope| matches!(scope, RegionScope::TryBody { .. }));
                        if nearest != Some(index) {
                            self.add("try.raise: skips a nearer try");
                        }
                        match handlers.get(*handler as usize) {
                            Some(args) => self.edge("try.raise", values, args),
                            None => self.add("misplaced: try.raise handler"),
                        }
                    }
                    _ => self.add("misplaced: try.raise"),
                }
            }
        }
    }
}

/// Round-trip each body's registered part for `--calls`, the whole
/// program's parts at once and, when that fails, each alone, and count
/// the call fields.
#[cfg(feature = "pliron-dialect")]
fn round_trip_calls(census: &mut Census, compiled: &mojito::CompiledProgram) {
    use mojito::dialect::import::STD_PACKAGE;
    use mojito::dialect::inventory::registered_part;
    use mojito::dialect::round_trip::{RoundTripError, round_trip};

    if !PROBE_CALLS.load(Ordering::Relaxed) {
        return;
    }
    let program = compiled.elaborated_mir();
    count_call_facts(census, program);
    count_constant_facts(census, program);
    count_memory_facts(census, program);
    count_aggregate_facts(census, program);
    count_scalar_facts(census, program);
    count_lifecycle_facts(census, program);
    count_subscript_facts(census, program);
    count_array_facts(census, program);
    count_param_facts(census, program);
    count_simd_facts(census, program);
    count_foreign_facts(census, program);
    let imported = program.declarations.imported.clone();
    let packages = |name: &str| imported.clone().filter(|_| name == STD_PACKAGE);
    let locate = |span: &_| compiled.source_point(span);
    let declarations = program.declarations.clone();
    let mut parts = Vec::new();
    for (name, function) in &program.functions {
        match registered_part(function) {
            Some(part) => parts.push((name.clone(), part)),
            None => census.add("call_round_trip", "untyped: body"),
        }
    }
    let program_of = |functions| MirProgram {
        functions,
        declarations: declarations.clone(),
        invariant_errors: Vec::new(),
    };
    let whole = round_trip(&program_of(parts.clone()), &locate, &packages).is_ok();
    for part in parts {
        let outcome = if whole {
            Ok(())
        } else {
            round_trip(&program_of(vec![part.clone()]), &locate, &packages).map(|_| ())
        };
        let label = match &outcome {
            Ok(()) => "ok".to_string(),
            Err(RoundTripError::Refused(message)) => {
                format!("refused: {}", elide_symbols(&first_line(message)))
            }
            Err(RoundTripError::Invalid(message)) => {
                format!("invalid: {}", elide_symbols(verifier_reason(message)))
            }
            Err(RoundTripError::Input(_)) => "input".to_string(),
            Err(RoundTripError::TextMismatch { .. }) => "text mismatch".to_string(),
            Err(RoundTripError::HashMismatch { .. }) => "hash mismatch".to_string(),
        };
        census.add("call_round_trip", format!("{label}: body"));
        for instruction in mojito::mir::nested_instructions(&part.1.body) {
            let mnemonic = instruction_mnemonic(instruction);
            if matches!(
                family_of(mnemonic),
                "calls"
                    | "constants"
                    | "memory"
                    | "aggregates"
                    | "scalar"
                    | "lifecycle"
                    | "subscripts"
                    | "arrays"
                    | "params"
                    | "simd"
                    | "foreign"
            ) {
                census.add("call_round_trip", format!("{label}: {mnemonic}"));
            }
        }
        if let Err(error) = outcome
            && census.call_failures.len() < 6
        {
            census.call_failures.push(format!(
                "`{}`: {}",
                part.0,
                error.to_string().replace('\n', " ")
            ));
        }
    }
}

#[cfg(not(feature = "pliron-dialect"))]
fn round_trip_calls(_: &mut Census, _: &mojito::CompiledProgram) {}

/// Count the shapes of `program`'s memory ops the dialect carries as
/// gaps: an access through a `!lit.ref` or a `Pointer`, an element type
/// that differs from the accessed one by its origins alone, a
/// `pointer.convert` the gap op holds, a bitcast of `Pointer`s, a field
/// address into a nominal struct, and an allocation's lifetime counts.
#[cfg(feature = "pliron-dialect")]
fn count_memory_facts(census: &mut Census, program: &MirProgram) {
    use mojito::dialect::types::import_type;

    let mut ctx = mojito::dialect::pliron::context::Context::new();
    if mojito::dialect::register(&mut ctx).is_err() {
        return;
    }
    let address = |ty: Option<&Ty>| match ty.map(Ty::kind) {
        Some(TyKind::KgenPointer { .. }) => "!kgen.pointer",
        Some(TyKind::Ref(_)) => "!lit.ref",
        Some(kind) if kind.is_pointer_layout() => "Pointer",
        _ => "other",
    };
    let alike = |found: Option<&Ty>, element: Option<&Ty>| match (found, element) {
        (Some(found), Some(element)) => {
            match (import_type(&ctx, found), import_type(&ctx, element)) {
                (Ok(found), Ok(element)) if found == element => "identical",
                (Ok(_), Ok(_)) => "alike as LowerLIT lowers them",
                _ => "untyped",
            }
        }
        _ => "untyped",
    };
    let element = |ty: Option<&Ty>| {
        ty.and_then(|ty| {
            ty.kind()
                .address_parts()
                .map(|(element, _)| element.clone())
        })
    };
    for (_, function) in &program.functions {
        let ty = |reg: &Reg| function.reg_types.get(&reg.0);
        for instruction in mojito::mir::nested_instructions(&function.body) {
            let fact = match instruction {
                MirInstr::PopLoad { dest, pointer } => format!(
                    "pop.load through {}, result {}",
                    address(ty(pointer)),
                    alike(ty(dest), element(ty(pointer)).as_ref())
                ),
                MirInstr::PopStore { value, pointer } => format!(
                    "pop.store through {}, value {}",
                    address(ty(pointer)),
                    alike(ty(value), element(ty(pointer)).as_ref())
                ),
                MirInstr::PointerConvert { dest, value } => {
                    let to_pointer = matches!(
                        (ty(value).map(Ty::kind), ty(dest).map(Ty::kind)),
                        (Some(TyKind::Ref(reference)), Some(TyKind::KgenPointer { element, address_space }))
                            if import_type(&ctx, &reference.referent).ok() == import_type(&ctx, element).ok()
                                && reference.address_space == *address_space
                    );
                    format!(
                        "pointer.convert {} to {}{}",
                        address(ty(value)),
                        address(ty(dest)),
                        if to_pointer {
                            " (lit.ref_to_pointer)"
                        } else {
                            ""
                        }
                    )
                }
                MirInstr::PointerBitcast { value, .. } => {
                    format!("pointer.bitcast of {}", address(ty(value)))
                }
                MirInstr::StructGep { container, .. } => {
                    let kind = match element(ty(container)).as_ref().map(Ty::kind) {
                        Some(TyKind::Tuple(_) | TyKind::RuntimePack(_)) => "!kgen.struct",
                        Some(TyKind::Struct(..)) => "nominal !lit.struct",
                        Some(_) => "other",
                        None => "untyped",
                    };
                    format!("kgen.struct.gep into a {kind}")
                }
                MirInstr::StackAllocation {
                    lifetimes, ends, ..
                } => format!(
                    "pop.stack_allocation {} lifetimes",
                    if *lifetimes == 0 && *ends == 0 {
                        "without"
                    } else {
                        "with"
                    }
                ),
                _ => continue,
            };
            census.add("memory_facts", fact);
        }
    }
}

/// Count the shapes of `program`'s aggregate ops: the struct a
/// `struct.create` builds, the base a `field.get` reads, the constant form
/// of a `struct.extract`'s index and the struct it reads, the operands of
/// a `kgen.struct.concat`, whether a `kgen.struct.load_indirect`'s list is
/// open, and what a `closure.make` captures and binds.
#[cfg(feature = "pliron-dialect")]
fn count_aggregate_facts(census: &mut Census, program: &MirProgram) {
    use mojito::ct::CtValue;
    use mojito::mir::Const;

    let literal = |ty: Option<&Ty>| match ty.map(Ty::kind) {
        Some(TyKind::Tuple(_)) => "!kgen.struct",
        Some(TyKind::LitRefPack { .. }) => "!lit.ref_pack",
        Some(TyKind::Struct(..)) => "nominal !lit.struct",
        Some(TyKind::Param { .. }) => "!kgen.param",
        Some(TyKind::Ref(reference)) => match reference.referent.kind() {
            TyKind::Struct(..) => "!lit.ref to a nominal !lit.struct",
            TyKind::Param { .. } => "!lit.ref to a !kgen.param",
            TyKind::Tuple(_) => "!lit.ref to a !kgen.struct",
            _ => "!lit.ref to another type",
        },
        Some(TyKind::KgenPointer { .. }) => "!kgen.pointer",
        Some(_) => "other",
        None => "untyped",
    };
    for (_, function) in &program.functions {
        let ty = |reg: &Reg| function.reg_types.get(&reg.0);
        for instruction in mojito::mir::nested_instructions(&function.body) {
            let fact = match instruction {
                MirInstr::MakeStruct { dest, .. } => {
                    format!("struct.create of a {}", literal(ty(dest)))
                }
                MirInstr::GetField { base, .. } => {
                    format!("field.get of a {}", literal(ty(base)))
                }
                MirInstr::StructExtract { base, index, .. } => {
                    let form = match index {
                        Const::Int(_) => "Const::Int",
                        Const::Value(CtValue::Index(_)) => "Const::Value(Index)",
                        Const::Value(CtValue::Int(_)) => "Const::Value(Int)",
                        Const::Param(_) => "Const::Param",
                        _ => "another constant",
                    };
                    format!("struct.extract of a {} at a {form}", literal(ty(base)))
                }
                MirInstr::StructConcat { structs, .. } => format!(
                    "kgen.struct.concat of {} operands, {}",
                    structs.len(),
                    structs
                        .iter()
                        .map(|reg| literal(ty(reg)))
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect::<Vec<_>>()
                        .join(" and ")
                ),
                MirInstr::LoadIndirect { pack, .. } => {
                    let open = matches!(
                        ty(pack).map(Ty::kind),
                        Some(TyKind::Tuple(elements))
                            if mojito::types::pointer_struct_pointees(&Ty::new(TyKind::Tuple(elements.clone()))).is_none()
                    );
                    format!(
                        "kgen.struct.load_indirect of a {} list",
                        if open { "open" } else { "closed" }
                    )
                }
                MirInstr::MakeClosure {
                    captures,
                    captured,
                    arguments,
                    ..
                } => format!(
                    "closure.make of {} places, {} addresses ({}), {} arguments",
                    captures.len(),
                    captured.len(),
                    captured
                        .iter()
                        .map(|reg| match ty(reg).map(Ty::kind) {
                            Some(TyKind::KgenPointer { .. }) => "!kgen.pointer",
                            Some(TyKind::Ref(_)) => "!lit.ref",
                            Some(_) => "other",
                            None => "untyped",
                        })
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect::<Vec<_>>()
                        .join(", "),
                    arguments.len()
                ),
                _ => continue,
            };
            census.add("aggregate_facts", fact);
        }
    }
}

/// Count the shapes of `program`'s scalar ops: each operator's operand
/// and result kinds, whether a checker-selected method resolves it, and
/// its fast-math flags; a `builtin.cast`'s direction, and a `select`'s
/// operands.
#[cfg(feature = "pliron-dialect")]
fn count_scalar_facts(census: &mut Census, program: &MirProgram) {
    use mojito::types::{SimdDtype, SimdWidth};

    let kind = |ty: Option<&Ty>| -> String {
        let Some(ty) = ty else {
            return "untyped".to_string();
        };
        match ty.kind() {
            TyKind::KgenSimd { dtype, width } => {
                let dtype = match dtype {
                    SimdDtype::Known(dtype) => format!("{dtype:?}").to_lowercase(),
                    SimdDtype::Expr(_) => "param".to_string(),
                };
                match width {
                    SimdWidth::Known(1) => format!("scalar<{dtype}>"),
                    SimdWidth::Known(_) => format!("simd<N, {dtype}>"),
                    SimdWidth::Expr(_) => format!("simd<param, {dtype}>"),
                }
            }
            TyKind::Index => "index".to_string(),
            TyKind::I1 => "i1".to_string(),
            TyKind::Ui8 => "ui8".to_string(),
            TyKind::KgenString => "!kgen.string".to_string(),
            TyKind::KgenDtype => "!kgen.dtype".to_string(),
            TyKind::KgenPointer { .. } => "!kgen.pointer".to_string(),
            TyKind::Struct(symbol, _) => format!("struct {}", symbol.as_str()),
            TyKind::Param { .. } => "!kgen.param".to_string(),
            other => variant_name(other),
        }
    };
    for (_, function) in &program.functions {
        let ty = |reg: &Reg| kind(function.reg_types.get(&reg.0));
        for instruction in mojito::mir::nested_instructions(&function.body) {
            let fact = match instruction {
                MirInstr::BinOp {
                    op,
                    dest,
                    a,
                    b,
                    resolved,
                    raises,
                    refined_bound,
                    fastmath,
                } => format!(
                    "binary {op:?}{}{}{}{} over {}, {} -> {}",
                    if resolved.is_some() { " resolved" } else { "" },
                    if raises.is_some() { " raising" } else { "" },
                    if refined_bound.is_some() {
                        " refined"
                    } else {
                        ""
                    },
                    if fastmath.is_some() { " fastmath" } else { "" },
                    ty(a),
                    ty(b),
                    ty(dest)
                ),
                MirInstr::UnOp {
                    op,
                    dest,
                    a,
                    raises,
                } => format!(
                    "unary {op:?}{} over {} -> {}",
                    if raises.is_some() { " raising" } else { "" },
                    ty(a),
                    ty(dest)
                ),
                MirInstr::Pop {
                    dest,
                    op,
                    operands,
                    fastmath,
                } => format!(
                    "pop {}{} over {} -> {}",
                    op.mnemonic(),
                    if fastmath.is_some() { " fastmath" } else { "" },
                    operands.iter().map(&ty).collect::<Vec<_>>().join(", "),
                    ty(dest)
                ),
                MirInstr::BuiltinCast { dest, value } => {
                    format!("builtin.cast {} -> {}", ty(value), ty(dest))
                }
                MirInstr::Select {
                    dest, condition, ..
                } => format!("select on {} of {}", ty(condition), ty(dest)),
                _ => continue,
            };
            census.add("scalar_facts", fact);
        }
    }
}

/// Count the shapes of `program`'s lifecycle ops: whether each copy, move,
/// and drop names the member it runs, and whether a copy's or a move's
/// result is its operand's type, a reference pack's pointer struct, or
/// another.
#[cfg(feature = "pliron-dialect")]
fn count_lifecycle_facts(census: &mut Census, program: &MirProgram) {
    for (_, function) in &program.functions {
        let ty = |reg: &Reg| function.reg_types.get(&reg.0);
        let typing = |dest: &Reg, value: &Reg| match (ty(value), ty(dest)) {
            (Some(found), Some(result)) if found == result => "at its type",
            (Some(found), Some(result))
                if mojito::types::ref_pack_pointers(found).as_ref() == Some(result) =>
            {
                "of a !lit.ref_pack at its pointers"
            }
            (Some(_), Some(_)) => "at another type",
            _ => "untyped",
        };
        let named = |member: &Option<mojito::symbol_ref::SymbolRef>| {
            if member.is_some() { "named" } else { "unnamed" }
        };
        for instruction in mojito::mir::nested_instructions(&function.body) {
            let fact = match instruction {
                MirInstr::CopyValue {
                    dest,
                    value,
                    constructor,
                } => format!("value.copy {} {}", named(constructor), typing(dest, value)),
                MirInstr::MoveValue {
                    dest,
                    value,
                    constructor,
                } => format!("value.move {} {}", named(constructor), typing(dest, value)),
                MirInstr::Drop { destructor, .. } => format!("drop.reg {}", named(destructor)),
                _ => continue,
            };
            census.add("lifecycle_facts", fact);
        }
    }
}

/// Count the shapes of `program`'s subscript ops: how each subscript
/// dispatches (its accessor, or an intrinsic of a storage family), whether
/// it raises, binds compile-time registers, or returns a reference at its
/// register's type, where a store places its value, and how each storage
/// destroy addresses its element and whether it names its destructor.
#[cfg(feature = "pliron-dialect")]
fn count_subscript_facts(census: &mut Census, program: &MirProgram) {
    use mojito::mir::MirSubscriptCall;

    for (_, function) in &program.functions {
        let ty = |reg: &Reg| function.reg_types.get(&reg.0);
        let mut facts = Vec::new();
        let call_facts = |facts: &mut Vec<String>,
                          mnemonic: &str,
                          call: &MirSubscriptCall,
                          dest: Option<&Reg>| {
            facts.push(format!("{mnemonic} through its accessor"));
            if call.raises.is_some() {
                facts.push(format!("{mnemonic}: raise edge"));
            }
            if call
                .param_arg_regs
                .iter()
                .any(|argument| argument.value.is_some())
            {
                facts.push(format!("{mnemonic}: compile-time register"));
            }
            if call.arguments.is_empty() {
                facts.push(format!("{mnemonic}: no run-time argument"));
            }
            if let Some(reference) = &call.reference_result {
                let typed = dest.and_then(ty).is_some_and(|dest| {
                    matches!(dest.kind(), mojito::types::TyKind::Ref(found) if found == reference)
                });
                facts.push(format!(
                    "{mnemonic}: reference result {}",
                    if typed {
                        "at its register's type"
                    } else {
                        "at another type"
                    }
                ));
            }
            if call.refined_bound.is_some() {
                facts.push(format!("{mnemonic}: refined bound"));
            }
            if call.target.as_str().starts_with("__trait_dispatch.") {
                facts.push(format!("{mnemonic}: trait-dispatch target"));
            }
        };
        for instruction in mojito::mir::nested_instructions(&function.body) {
            match instruction {
                MirInstr::Index {
                    dest,
                    call: Some(call),
                    ..
                } => call_facts(&mut facts, "index.get", call, Some(dest)),
                MirInstr::Index {
                    intrinsic: Some(intrinsic),
                    ..
                } => facts.push(format!("index.get intrinsic {intrinsic:?}")),
                MirInstr::MultiIndex {
                    dest,
                    call: Some(call),
                    ..
                } => call_facts(&mut facts, "index.multi", call, Some(dest)),
                MirInstr::MultiSet {
                    call, value_slot, ..
                } => {
                    call_facts(&mut facts, "index.multi_set", call, None);
                    facts.push(format!(
                        "index.multi_set: value {}",
                        if value_slot.is_some() {
                            "before an index"
                        } else {
                            "last"
                        }
                    ));
                }
                MirInstr::PointerStorageDestroy {
                    pointer,
                    destructor,
                    ..
                } => {
                    let address = match ty(pointer).map(mojito::types::Ty::kind) {
                        Some(mojito::types::TyKind::Ref(_)) => "through a !lit.ref",
                        Some(kind) if kind.is_pointer() => "through a Pointer",
                        Some(_) => "through another type",
                        None => "untyped",
                    };
                    let named = if destructor.is_some() {
                        "named"
                    } else {
                        "unnamed"
                    };
                    facts.push(format!("pointer.destroy {named} {address}"));
                }
                _ => {}
            }
        }
        for fact in facts {
            census.add("subscript_facts", fact);
        }
    }
}

/// Count the shapes of `program`'s array ops: whether each result's size
/// is known, a create's element count against it, a read's or a replace's
/// index form, and whether each value is the element's type.
#[cfg(feature = "pliron-dialect")]
fn count_array_facts(census: &mut Census, program: &MirProgram) {
    use mojito::types::{Ty, TyKind};

    for (_, function) in &program.functions {
        let ty = |reg: &Reg| function.reg_types.get(&reg.0);
        let array = |reg: &Reg| match ty(reg).map(Ty::kind) {
            Some(TyKind::PopArray { size, element }) => Some((size.known(), element.clone())),
            _ => None,
        };
        let size = |reg: &Reg| match array(reg) {
            Some((Some(_), _)) => "known size",
            Some((None, _)) => "open size",
            None => "no array",
        };
        let typed = |value: &Reg, array_reg: &Reg| match (ty(value), array(array_reg)) {
            (Some(found), Some((_, element))) if *found == element => "at its element type",
            (Some(found), Some((_, element)))
                if mojito::mir::verify::accessible_as(found, &element) =>
            {
                "at its element type once lowered"
            }
            (Some(_), Some(_)) => "at another type",
            _ => "untyped",
        };
        let index = |index: &mojito::mir::Const| match index {
            mojito::mir::Const::Int(_) => "Const::Int",
            mojito::mir::Const::Param(_) => "Const::Param",
            mojito::mir::Const::Value(_) => "Const::Value",
            _ => "another Const",
        };
        for instruction in mojito::mir::nested_instructions(&function.body) {
            let facts = match instruction {
                MirInstr::MakeArray { dest, elems } => {
                    let count = match array(dest) {
                        Some((Some(known), _)) if usize::try_from(known) == Ok(elems.len()) => {
                            "one operand per element"
                        }
                        Some((Some(_), _)) => "another operand count",
                        _ => "unknown count",
                    };
                    let mut facts = vec![format!("array.create of {}: {count}", size(dest))];
                    facts.extend(
                        elems
                            .iter()
                            .map(|elem| format!("array.create operand {}", typed(elem, dest))),
                    );
                    facts
                }
                MirInstr::ArrayRepeat { dest, value } => vec![format!(
                    "array.repeat of {}, value {}",
                    size(dest),
                    typed(value, dest)
                )],
                MirInstr::ArrayGet {
                    dest,
                    array: from,
                    index: at,
                } => vec![format!(
                    "array.get of {} at {}, result {}",
                    size(from),
                    index(at),
                    typed(dest, from)
                )],
                MirInstr::ArrayReplace {
                    dest,
                    array: from,
                    value,
                    index: at,
                } => vec![format!(
                    "array.replace of {} at {}, value {}, result {}",
                    size(from),
                    index(at),
                    typed(value, from),
                    if ty(dest) == ty(from) {
                        "at its array's type"
                    } else {
                        "at another type"
                    }
                )],
                _ => continue,
            };
            for fact in facts {
                census.add("array_facts", fact);
            }
        }
    }
}

/// Count the shapes of `program`'s compile-time ops: how each rebind's
/// operand type stands to its result's, how each assertion's value and
/// message spell, and what each type construction names, passes, and
/// yields.
#[cfg(feature = "pliron-dialect")]
fn count_param_facts(census: &mut Census, program: &MirProgram) {
    use mojito::mir::Const;
    use mojito::types::{Ty, TyKind};

    let spelled = |k: &Const| match k {
        Const::Bool(_) => "Const::Bool",
        Const::Str(_) => "Const::Str",
        Const::Param(_) => "Const::Param",
        Const::Value(_) => "Const::Value",
        _ => "another Const",
    };
    for (_, function) in &program.functions {
        let ty = |reg: &Reg| function.reg_types.get(&reg.0);
        let kind = |ty: Option<&Ty>| match ty.map(Ty::kind) {
            None => "untyped",
            Some(TyKind::Param { .. }) => "a type parameter",
            Some(TyKind::Dependent(_)) => "a dependent type",
            Some(kind) if kind.is_non_simd_struct() => "a struct",
            Some(_) => "another type",
        };
        for instruction in mojito::mir::nested_instructions(&function.body) {
            let fact = match instruction {
                MirInstr::Rebind { dest, value } => {
                    let (from, to) = (ty(value), ty(dest));
                    let stands = match (from, to) {
                        (Some(from), Some(to)) if from == to => "at its own type",
                        (Some(from), Some(to)) if mojito::mir::verify::accessible_as(from, to) => {
                            "at its own type once lowered"
                        }
                        (Some(_), Some(_)) => "to another type",
                        _ => "untyped",
                    };
                    format!("value.rebind {stands}")
                }
                MirInstr::ComptimeAssert {
                    value,
                    message,
                    spliced,
                } => format!(
                    "comptime.assert of {}, message {}{}",
                    spelled(value),
                    message.as_ref().map_or("absent", spelled),
                    if *spliced { ", spliced" } else { "" }
                ),
                MirInstr::ConstructTypeParam {
                    dest,
                    kwargs,
                    element,
                    ..
                } => format!(
                    "type.construct with {} keyword argument(s), {}, result {}",
                    kwargs.len(),
                    match element {
                        None => "no element",
                        Some(element) if element.value.is_some() => "an element register",
                        Some(_) => "an element expression",
                    },
                    kind(ty(dest))
                ),
                MirInstr::ConstructType { dest, ty: built } => format!(
                    "type.construct_expr of {}, result {}",
                    kind(Some(built)),
                    if ty(dest) == Some(built) {
                        "at its type"
                    } else {
                        "at another type"
                    }
                ),
                _ => continue,
            };
            census.add("param_facts", fact);
        }
    }
}

/// Count the shapes of `program`'s SIMD ops: how many elements each
/// construction takes and what each is, whether each slot-carrying op's
/// slots are its result type's, how each operand's and result's lanes
/// stand to its op's rule, and how each shuffle's mask spells.
#[cfg(feature = "pliron-dialect")]
fn count_simd_facts(census: &mut Census, program: &MirProgram) {
    use mojito::types::{LaneMask, SimdDtype, SimdWidth, kgen_simd_slots};

    let lanes = |ty: Option<&Ty>| -> String {
        let Some(ty) = ty else {
            return "untyped".to_string();
        };
        match ty.kind() {
            TyKind::KgenSimd { dtype, width } => {
                let dtype = match dtype {
                    SimdDtype::Known(dtype) => format!("{dtype:?}").to_lowercase(),
                    SimdDtype::Expr(_) => "param".to_string(),
                };
                match width {
                    SimdWidth::Known(1) => format!("scalar<{dtype}>"),
                    SimdWidth::Known(_) => format!("simd<N, {dtype}>"),
                    SimdWidth::Expr(_) => format!("simd<param, {dtype}>"),
                }
            }
            TyKind::Index => "index".to_string(),
            TyKind::I1 => "i1".to_string(),
            TyKind::Struct(symbol, _) => format!("struct {}", symbol.as_str()),
            other => variant_name(other),
        }
    };
    for (_, function) in &program.functions {
        let ty = |reg: &Reg| function.reg_types.get(&reg.0);
        let slots = |reg: &Reg| ty(reg).and_then(|ty| kgen_simd_slots(ty.kind()));
        let at_slots = |dest: &Reg, dtype: &SimdDtype, width: &SimdWidth| {
            if slots(dest) == Some((dtype.clone(), width.clone())) {
                "at its result's slots"
            } else {
                "at other slots"
            }
        };
        let lane_of = |reg: &Reg, vector: &Reg| match (slots(reg), slots(vector)) {
            (Some((dtype, SimdWidth::Known(1))), Some((expected, _))) if dtype == expected => {
                "a lane of its dtype".to_string()
            }
            _ => lanes(ty(reg)),
        };
        let width_of = |reg: &Reg| slots(reg).map(|(_, width)| width);
        for instruction in mojito::mir::nested_instructions(&function.body) {
            let fact = match instruction {
                MirInstr::MakeSimd {
                    dest,
                    dtype,
                    width,
                    elems,
                } => format!(
                    "simd.make of {} element(s) {}, {} into {}",
                    elems.len(),
                    at_slots(dest, dtype, width),
                    elems
                        .first()
                        .map_or_else(|| "none".to_string(), |elem| lane_of(elem, dest)),
                    lanes(ty(dest))
                ),
                MirInstr::SimdCast {
                    dest,
                    value,
                    dtype,
                    width,
                    fastmath,
                } => format!(
                    "simd.cast {}, {} to {}, widths {}{}",
                    at_slots(dest, dtype, width),
                    lanes(ty(value)),
                    lanes(ty(dest)),
                    if width_of(value) == width_of(dest) {
                        "alike"
                    } else {
                        "differ"
                    },
                    if fastmath.is_some() {
                        ", fast-math"
                    } else {
                        ""
                    }
                ),
                MirInstr::SimdBitcast {
                    dest,
                    value,
                    dtype,
                    width,
                } => format!(
                    "simd.bitcast {}, {} to {}",
                    at_slots(dest, dtype, width),
                    lanes(ty(value)),
                    lanes(ty(dest))
                ),
                MirInstr::SimdShuffle {
                    dest,
                    value,
                    other,
                    mask,
                } => format!(
                    "simd.shuffle of {} operand(s), mask {}, dtypes {}",
                    if other.is_some() { "two" } else { "one" },
                    match mask {
                        LaneMask::Known(_) => "known",
                        LaneMask::Attribute(expr)
                            if matches!(
                                expr.kind(),
                                mojito::param_expr::ParamKind::Constant(_)
                            ) =>
                        {
                            "a constant attribute"
                        }
                        LaneMask::Attribute(_) => "an attribute",
                    },
                    if slots(value).map(|(dtype, _)| dtype) == slots(dest).map(|(dtype, _)| dtype) {
                        "alike"
                    } else {
                        "differ"
                    }
                ),
                MirInstr::SimdSelect {
                    dest,
                    mask,
                    on_true,
                    on_false,
                } => format!(
                    "simd.select of a {} mask {}, cases {}",
                    lanes(ty(mask)),
                    if width_of(mask) == width_of(dest) {
                        "at its result's width"
                    } else {
                        "at another width"
                    },
                    if ty(on_true) == ty(dest) && ty(on_false) == ty(dest) {
                        "at its result type"
                    } else {
                        "at another type"
                    }
                ),
                MirInstr::SimdExtract { dest, value, index } => format!(
                    "simd.extract at {}, result {}",
                    lanes(ty(index)),
                    lane_of(dest, value)
                ),
                MirInstr::SimdInsert {
                    dest,
                    value,
                    element,
                    index,
                } => format!(
                    "simd.insert of {} at {}, result {}",
                    lane_of(element, value),
                    lanes(ty(index)),
                    if ty(dest) == ty(value) {
                        "at its vector's type"
                    } else {
                        "at another type"
                    }
                ),
                MirInstr::SimdReduce { dest, value, op } => format!(
                    "simd.reduce {} of {}, result {}",
                    op.mnemonic(),
                    lanes(ty(value)),
                    lane_of(dest, value)
                ),
                _ => continue,
            };
            census.add("simd_facts", fact);
        }
    }
}

/// Count the shapes of `program`'s atomics, external calls, and LLVM
/// intrinsic calls: how each attribute spells, how each address, operand,
/// and result stand to the op's rule, and whether a result upstream's op
/// does not yield is read.
#[cfg(feature = "pliron-dialect")]
fn count_foreign_facts(census: &mut Census, program: &MirProgram) {
    use mojito::ct::CtValue;

    let form = |constant: &Const| -> String {
        match constant {
            Const::Value(CtValue::MlirAttr(attribute)) => {
                let head = attribute.split('<').next().unwrap_or(attribute);
                format!("attribute {head}")
            }
            Const::Value(value) => format!("value {}", variant_name(value)),
            Const::Param(expr) if matches!(expr.kind(), ParamKind::Constant(_)) => {
                "constant expression".to_string()
            }
            Const::Param(_) => "expression".to_string(),
            other => variant_name(other),
        }
    };
    for (_, function) in &program.functions {
        let ty = |reg: &Reg| function.reg_types.get(&reg.0);
        let mut read = HashSet::new();
        read_registers(&function.body, &mut read);
        let none = |dest: &Reg| {
            ty(dest).is_some_and(|ty| matches!(ty.kind(), TyKind::None) || ty.kind().is_none_type())
        };
        let result = |dest: &Reg| -> String {
            let shape = if none(dest) {
                "none".to_string()
            } else {
                ty(dest).map_or_else(|| "untyped".to_string(), |ty| variant_name(ty.kind()))
            };
            let used = if read.contains(&dest.0) {
                "read"
            } else {
                "unread"
            };
            format!("{shape} {used}")
        };
        for instruction in nested_instructions(&function.body) {
            let fact = match instruction {
                MirInstr::Atomic {
                    dest,
                    op,
                    reference,
                    operands,
                    ordering,
                    failure_ordering,
                    syncscope,
                } => {
                    let element = reference
                        .and_then(|reference| ty(&reference))
                        .and_then(|ty| match ty.kind() {
                            TyKind::Ref(reference) => Some(reference.referent.clone()),
                            TyKind::KgenPointer { element, .. } => Some(element.clone()),
                            kind => kind.pointer_element().cloned(),
                        });
                    let address = reference
                        .and_then(|reference| ty(&reference))
                        .map_or_else(|| "none".to_string(), |ty| variant_name(ty.kind()));
                    let operands = operands
                        .iter()
                        .map(|operand| match (ty(operand), &element) {
                            (Some(found), Some(element)) if found == element => "element",
                            (Some(_), Some(_)) => "other",
                            _ => "untyped",
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    let held = match (ty(dest), &element) {
                        (Some(found), Some(element)) if found == element => "the element",
                        (Some(found), Some(element)) => match found.kind() {
                            TyKind::Tuple(elements)
                                if elements.first() == Some(element)
                                    && elements.get(1)
                                        == Some(&mojito::types::kgen_simd_ty(
                                            mojito::ast::Dtype::Bool,
                                            1,
                                        )) =>
                            {
                                "the element beside a scalar bool"
                            }
                            _ => "other",
                        },
                        _ => "",
                    };
                    format!(
                        "atomic {} through {address}, ordering {}, failure {}, syncscope {}, \
                         operands [{operands}], result {} {held}",
                        op.mnemonic(),
                        form(ordering),
                        failure_ordering
                            .as_ref()
                            .map_or_else(|| "absent".into(), form),
                        syncscope.as_ref().map_or_else(|| "absent".into(), form),
                        result(dest)
                    )
                }
                MirInstr::ExternalCall { dest, args, .. } => format!(
                    "external_call of {} argument(s), result {}",
                    args.len(),
                    result(dest)
                ),
                MirInstr::CallLlvmIntrinsic {
                    dest,
                    intrinsic,
                    has_side_effect,
                    args,
                    spread,
                } => format!(
                    "llvm.intrinsic named by {}, side effect {}, {} argument(s), {}, result {}",
                    form(intrinsic),
                    form(has_side_effect),
                    args.len(),
                    if spread.is_some() {
                        "spread"
                    } else {
                        "no spread"
                    },
                    result(dest)
                ),
                _ => continue,
            };
            census.add("foreign_facts", fact);
        }
    }
}

/// The registers `block`'s instructions and terminators read, at every
/// depth, into `read`.
#[cfg(feature = "pliron-dialect")]
fn read_registers(block: &MirBlock, read: &mut HashSet<u32>) {
    let mut operands = Vec::new();
    for instruction in &block.instrs {
        operands.clear();
        instruction_operand_regs(instruction, &mut operands);
        read.extend(operands.iter().map(|reg| reg.0));
        for region in mojito::mir::instruction_regions(instruction) {
            read_registers(region, read);
        }
    }
    read.extend(terminator_regs(&block.term).iter().map(|reg| reg.0));
}

/// Count the fields of `program`'s calls the call ops carry, and each
/// `call`'s operands and result against its callee's declared signature
/// by imported Pliron handle.
#[cfg(feature = "pliron-dialect")]
fn count_call_facts(census: &mut Census, program: &MirProgram) {
    use mojito::dialect::kgen::decl::import_declaration;
    use mojito::dialect::kgen::ops::signature_func;
    use mojito::dialect::pliron::builtin::type_interfaces::FunctionTypeInterface;
    use mojito::dialect::pliron::builtin::types::FunctionType;
    use mojito::dialect::types::import_type;

    let mut ctx = mojito::dialect::pliron::context::Context::new();
    if mojito::dialect::register(&mut ctx).is_err() {
        return;
    }
    let declarations = &program.declarations;
    let mut signatures = HashMap::new();
    for (_, function) in &program.functions {
        let handle = |reg: &Reg| {
            function
                .reg_types
                .get(&reg.0)
                .and_then(|ty| import_type(&ctx, ty).ok())
        };
        for instruction in mojito::mir::nested_instructions(&function.body) {
            let mnemonic = instruction_mnemonic(instruction);
            if let Some(raises) = instruction.raise_edge() {
                census.add("call_facts", format!("{mnemonic}: raise edge"));
                let slot = raises
                    .error
                    .address()
                    .and_then(|slot| function.reg_types.get(&slot.0));
                let typed = matches!(slot.map(Ty::kind),
                    Some(TyKind::KgenPointer { element, .. }) if *element == raises.ty);
                if !typed {
                    census.add(
                        "call_facts",
                        format!("{mnemonic}: raise edge, slot not of its type"),
                    );
                }
            }
            let param_args = match instruction {
                MirInstr::Call { param_arg_regs, .. }
                | MirInstr::CallIndirect { param_arg_regs, .. }
                | MirInstr::MethodCall { param_arg_regs, .. } => param_arg_regs.as_slice(),
                _ => continue,
            };
            census.add("call_facts", mnemonic);
            for argument in param_args {
                if argument.value.is_some() {
                    census.add("call_facts", format!("{mnemonic}: compile-time register"));
                }
                if argument.expr.is_some() {
                    census.add("call_facts", format!("{mnemonic}: compile-time expression"));
                }
            }
            match instruction {
                MirInstr::Call {
                    func,
                    args,
                    dest,
                    spread,
                    ..
                } => {
                    let own = declarations
                        .functions
                        .iter()
                        .any(|declaration| declaration.lowered_name == *func.0);
                    let Some(declaration) = declarations.function(&func.0) else {
                        census.add("call_facts", "call: undeclared callee");
                        continue;
                    };
                    census.add(
                        "call_facts",
                        if own {
                            "call: own callee"
                        } else {
                            "call: package callee"
                        },
                    );
                    if spread.is_some() {
                        continue;
                    }
                    let signature = signatures
                        .entry(func.0.to_string())
                        .or_insert_with(|| {
                            let generator = import_declaration(&ctx, declaration)
                                .ok()?
                                .0
                                .func_type_generator;
                            let values = signature_func(&ctx, generator).ok()?.values;
                            let values = values.deref(&ctx);
                            let values = values.downcast_ref::<FunctionType>()?;
                            Some((values.arg_types(), values.res_types()))
                        })
                        .clone();
                    let Some((mut inputs, results)) = signature else {
                        census.add("call_facts", "call: signature refused");
                        continue;
                    };
                    if declaration.error_ty.is_some() {
                        inputs.pop();
                    }
                    if inputs.len() == args.len() + 1 {
                        census.add("call_facts", "call: one operand short of its signature");
                        continue;
                    }
                    if inputs.len() != args.len() {
                        census.add("call_facts", "call: arity unlike its signature");
                        continue;
                    }
                    let same = args
                        .iter()
                        .zip(&inputs)
                        .all(|(arg, input)| handle(arg) == Some(*input));
                    census.add(
                        "call_facts",
                        if same {
                            "call: operands identical to its signature"
                        } else {
                            "call: operands unlike its signature"
                        },
                    );
                    let result = handle(dest) == results.first().copied();
                    census.add(
                        "call_facts",
                        if result {
                            "call: result identical to its signature"
                        } else {
                            "call: result unlike its signature"
                        },
                    );
                }
                MirInstr::CallIndirect { callee, .. } => {
                    let kind = match function.reg_types.get(&callee.0).map(Ty::kind) {
                        Some(TyKind::Func(_)) => "Func",
                        Some(TyKind::GenericFunc(_)) => "GenericFunc",
                        Some(_) => "other",
                        None => "untyped",
                    };
                    census.add("call_facts", format!("call.indirect: callee {kind}"));
                }
                MirInstr::MethodCall {
                    resolved,
                    reference_result,
                    result_adapter,
                    refined_bound,
                    ..
                } => {
                    let resolution = match resolved {
                        None => "unresolved",
                        Some(symbol) if declarations.function(symbol).is_some() => {
                            "a declared method"
                        }
                        Some(symbol) if mojito::symbol::is_trait_dispatch_symbol(symbol) => {
                            "a trait-dispatch symbol"
                        }
                        Some(_) => "an undeclared symbol",
                    };
                    census.add(
                        "call_facts",
                        format!("call.method: resolves to {resolution}"),
                    );
                    if reference_result.is_some() {
                        census.add("call_facts", "call.method: reference result");
                    }
                    if result_adapter.is_some() {
                        census.add("call_facts", "call.method: result adapter");
                    }
                    if refined_bound.is_some() {
                        census.add("call_facts", "call.method: refined bound");
                    }
                }
                _ => {}
            }
        }
    }
}

/// Count, per constant-family instruction, the forms the `mojito` gaps
/// carry: a `Const` form the value alone does not say, a compile-time
/// string list typed at the `Array` it materializes as, a parameter
/// expression whose value is otherwise not its register's type (upstream's
/// `kgen.param.constant` requires the two equal), and a literal
/// materialized into a register its target does not type.
#[cfg(feature = "pliron-dialect")]
fn count_constant_facts(census: &mut Census, program: &MirProgram) {
    use mojito::CtValue;
    use mojito::dialect::kgen::constant::import_constant;
    use mojito::dialect::mojito::constant::{ConstFormAttr, PayloadConstForm};
    use mojito::dialect::types::import_type;

    let mut ctx = mojito::dialect::pliron::context::Context::new();
    if mojito::dialect::register(&mut ctx).is_err() {
        return;
    }
    let constant = |census: &mut Census, site: &str, k: &Const, ty: Option<&Ty>| {
        let kind = match k {
            Const::Value(
                CtValue::Int(_)
                | CtValue::Float(_)
                | CtValue::IntLiteral(_)
                | CtValue::FloatLiteral(_)
                | CtValue::Bool(_)
                | CtValue::Str(_)
                | CtValue::FuncSymbol(_)
                | CtValue::Dtype(_)
                | CtValue::None,
            ) => "value a closed form spells",
            Const::Param(expr) if matches!(expr.kind(), ParamKind::Constant(_)) => {
                "parameter of a constant node"
            }
            Const::FunctionInstance { receiver, .. } if receiver.is_some() => {
                "function instance with a receiver"
            }
            Const::FunctionInstance { arguments, .. } if arguments.is_empty() => {
                "function instance without arguments"
            }
            _ => "",
        };
        if !kind.is_empty() {
            census.add("constant_facts", format!("{site}: form gap: {kind}"));
        }
        if let (Const::Param(expr), Some(ty)) = (k, ty) {
            let constant = import_type(&ctx, ty)
                .and_then(|handle| import_constant(&ctx, k, handle).map(|k| (k, handle)));
            match constant {
                Ok((constant, _))
                    if matches!(
                        constant.form,
                        Some(ConstFormAttr(PayloadConstForm::NameList(_)))
                    ) =>
                {
                    census.add(
                        "constant_facts",
                        format!("{site}: form gap: string list read at its `Array`"),
                    );
                }
                Ok((constant, handle)) if constant.value.ty(&ctx) == handle => {}
                Ok(_) => {
                    let mut meta_text = String::new();
                    let _ = write!(meta_text, "{} read at {ty}", expr.meta());
                    census.add(
                        "constant_facts",
                        format!(
                            "{site}: parameter meta-type unlike its register: {}",
                            elide_symbols(&meta_text)
                        ),
                    );
                }
                _ => census.add("constant_facts", format!("{site}: parameter refused")),
            }
        }
    };
    for (_, function) in &program.functions {
        for instruction in mojito::mir::nested_instructions(&function.body) {
            match instruction {
                MirInstr::Const { dest, k } => {
                    census.add("constant_facts", "const");
                    constant(census, "const", k, function.reg_types.get(&dest.0));
                }
                MirInstr::SourceLoc { inline_count, .. } => {
                    constant(census, "kgen.source_loc", inline_count, None);
                }
                MirInstr::MaterializeLiteral { dest, target, .. }
                    if function.reg_types.get(&dest.0) != Some(target) =>
                {
                    census.add(
                        "constant_facts",
                        "literal.materialize: target unlike its register (R1958)",
                    );
                }
                _ => {}
            }
        }
    }
}

/// Whether `message` is the registry's refusal of a MIR form, which names
/// the form's mnemonic and no symbol.
#[cfg(feature = "pliron-dialect")]
fn is_registry_refusal(message: &str) -> bool {
    message.starts_with('`') && message.contains("` is never in `elaborated_mir`'s own bodies")
}

/// The reason a verifier finding gives: the line after its location and
/// kind.
#[cfg(feature = "pliron-dialect")]
fn verifier_reason(message: &str) -> &str {
    message.lines().last().unwrap_or(message)
}

/// `message` with each backquoted symbol and register number elided.
#[cfg(feature = "pliron-dialect")]
fn elide_symbols(message: &str) -> String {
    let mut out = String::new();
    for (index, part) in message.split('`').enumerate() {
        if index % 2 == 1 {
            out.push_str("`…`");
        } else {
            out.push_str(part);
        }
    }
    out.split_whitespace()
        .map(|word| {
            if word.starts_with("%r") {
                "%r…"
            } else {
                word
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn round_trip_table(
    text: &mut String,
    counted: &[(&PathBuf, &Census)],
    category: &str,
    title: &str,
    failures: impl Fn(&Census) -> &Vec<String>,
) {
    let mut rows: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for (_, census) in counted {
        for ((row_category, kind), count) in &census.counts {
            if *row_category == category {
                let row = rows.entry(kind.as_str()).or_default();
                row.0 += count;
                row.1 += 1;
            }
        }
    }
    let _ = writeln!(
        text,
        "## {title}\n\n| Outcome: root kind | Roots | Fixtures |\n|---|---:|---:|"
    );
    for (kind, (count, fixtures)) in rows {
        let _ = writeln!(text, "| {kind} | {count} | {fixtures} |");
    }
    text.push('\n');
    for (path, census) in counted {
        for failure in failures(census) {
            let _ = writeln!(text, "- `{}`: {}", path.display(), first_line(failure));
        }
    }
}
