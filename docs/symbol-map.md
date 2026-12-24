# Symbol-Level Architecture Map

This map answers “where does this rule live?” It names the production entry
points and the symbols that own cross-phase contracts. Keep it synchronized with
refactors; implementation details belong in `docs/architecture.md`.

Module paths below (`checker::…`, `mir::…`) are the root `mojito` facade's
paths; since the crate split each phase lives in its own workspace crate
(`crates/mojito-<phase>/`) and the facade re-exports it unchanged. The crate
map and dependency DAG live in `docs/architecture.md` §Workspace Layout.

## Production Path

| Stage | Owning symbols | Output / invariant |
|---|---|---|
| Driver | `compiler::Compiler::{compile_path, compile_source, check_source, execute, execute_on, with_std_package, elaborate_generators, elaborate_generators_placed}`, `compiler::{CheckedSource, FinishedProgram, finish_elaborated}`, `compiler::CompiledProgram::{mir, lit_lowered_mir, elaborated_mir, drop_elaborated_mir, concrete_mir, concrete_before_final_passes, concrete_pipeline, exports, artifact_mir, emit_mir, imported_package}` | The only whole-program stage ordering. Holds the MIR phases apart, each computed once: parametric MIR (`mir`), the program's own drop-elaborated MIR (`elaborated_mir`, the elaborator's input), the whole drop-elaborated program with every imported package body joined (`drop_elaborated_mir`, what `emit_mir` serializes), and concrete MIR (`concrete_mir`, refused when the program's own bodies carry verifier findings: the elaborator's `kgen.func` ops placed for the VM, finished by `finish_elaborated`, and exported by `native::elaborate::concrete_program` into a cached `FinishedProgram` with its entries, counts, imported package functions, and compile-time output, for a consumer that inspects it; no backend reads it). `concrete_before_final_passes` is the elaborator's ops unplaced and exported before `finish_elaborated` runs, which the oracles of the dialects' passes read. `elaborate_generators` runs the elaborator over the imported generators, refusing a program with any instance it refuses, which the lowering through the dialects stages; `elaborate_generators_placed` also places each generator as it is imported (`native::elaborate::Placing`, the lowering's `pliron::SourceLines::point`), as `mojito_pliron` and the CLI's dialect path call it. |
| Bundled library package | `package::{bundled_std_package, precompile, installed_package, ImportedPackage, BUILD_ID, NO_LIBRARY_SOURCE}`, `module::{installed_prefix, ModuleError::InstalledPackage}`, `checked_package::LibraryRoot`, root `build.rs` (`MOJITO_BUILD_ID`, over the compiler's and the bundled library's sources) | The bundled library compiled once per compiler build into a `std` package, and read once per process: an installed compiler (`module::installed_prefix`) maps `<prefix>/lib/mojito/std.mojoc`, which `mojito precompile` writes (`package::precompile`), and fails with `ModuleError::InstalledPackage` without it; a development build caches its own in `target/mojito-cache`. The package names every library file relative to the library's root (`LibraryRoot`: `CheckedUnit::{encode, decode}`'s file table, `DeclarationRecords::encode`/`PackageDeclarations::read`'s module table), and the build refuses one naming its root (`package::refuse_install_paths`). `Compiler::{compile_path, compile_source, compile_unlinked}` link once, with its module records (`Compiler::compile_linking`), and import it, a link error being the compile's error; `MOJITO_STD_PACKAGE=0` compiles the library from source in a development build and is refused by an installed one (`package::NO_LIBRARY_SOURCE`), which ships no library source; `Compiler::compile_linked`, given a source link, compiles the library from source. The check looks a package name up in the declaration directory, read in place (`ImportedPackage::checked`, `checker::DeclarationInterfaces::new` over `ImportedPackage::declarations`); each compilation marks the modules the link read from the package, by their positions in its module table (`module::LinkedProgram::packaged`) and decodes no record (`checker::InstalledInterfaces::reaching`), and prepares, elaborates, and checks the program's own statements alone, with the records as context, each decoded on first lookup (`Compiler::check_importing`, the front half `Compiler::compile_importing` and the check-only `Compiler::check_source` share); no module has a checker record. A package build exports its check's rows (`Compiler::compile_for_package`), and makes the declaration records of them once the library is lowered (`checker::InterfaceExport::records`); it slices the compiled program's checked tables into one checked record per lowering unit (`package::packaged_units`, `CheckedProgram::units`, `CheckedTables::extract`), each placing the functions the whole library's lowering attributes to it first (`mir::lower_checked_program_units`), and refuses the package unless every unit, read back and lowered alone, gives each function it places as the library's lowering did (`package::refuse_unequal_units`, `mir::text::package::same_body`). |
| Package format | `mir::text::package::{write_package, read_package, same_body, Package, PackageHeader, PackageBodies, PackageUnit, BodyFinish, FinishedPipeline, Removals}` (`PackageBodies::unit` decodes the unit placing a function row, a `PackageUnit` of its checked program and the declarations it is read against, which `get` lowers and the emitter's library sweep emits; `PackageBodies::staged`/`staged_removals` answer a body, or its removals, as its finish's own run of a pipeline pass left it; `get` the finished body; each also answers the `_REMOVED_ARG` clone a body's finish made, `FinishedPipeline::clone`, held in the private `ClonedBody` inside its generator's cell and finished on first use, `contains`/`row` answering it by its generator's row, `all` listing it after its generator (`CompiledProgram::drop_elaborated_mir` and `artifact_mir` add its declaration), `PackageBodies::register_clone` registering its declaration with `PackageDeclarations::register_clone`, and `PackageBodies::on_cycle_through_another` the cycle walk without a self-call's own cycle); `checked_unit::{LoweringUnit, UnitKind, CheckedUnit, UnitProgram}` (a unit names nodes, never syntax: every unit names its statement node, `root`: a `def`'s or constant's own, a method's, a wrapper's, or a synthesized fieldwise constructor's, destructor's, copy constructor's, or move constructor's struct's, a trait default's trait's; a method and a trait default also name their `index` among their declaration's methods, a wrapper its `index` among the default wrappers) and `CheckedProgram::{lowering_units, installed}`, `checked::DeclarationSites`, `CheckedProgram::units`, `checked::encoding` (the `masked_node!` encodings of `CheckedExpr` and `CheckedStmt`: an encoding mask, the node's parts, then only the attributes the mask names) (crate `mojito-checked`); `token::{encoding_occurrences, decoding_occurrences, node_syntax}` (crate `mojito-common`); `checked::package::{PackageBytes, Payload, PackageDeclarations, DeclarationDirectory, ModuleEntry, PackagedModule, DeclarationEntry, PackagedBody, LoweredDeclaration, DeclarationRecords, DeclarationRecord, DeclaringModules, InterfaceTable, PackageScope, ProgramOverloads}` (crate `mojito-checked`, re-exported as `mojito::checked_package`); `checked::declaration::{StructDeclaration, FunctionDeclaration, TraitDeclaration, TraitRequirement, ExplicitDestroyObligation, InlineLevel, FunctionProvenance}` (`InlineLevel::of` reads a callable's inline decorators, which the checker validates and `CheckedDef`/`CheckedMethod`/`CheckedTraitDefault` carry to `FunctionDeclaration::inline`; `InlineLevel::names` tells an inline decorator apart, the only kind a trait method may carry) (a `TraitRequirement` carries its requirement's signature — parameters, receiver convention, compile-time parameters, result — and dispatch symbol; MIR's `MirStructDeclaration`, `MirFunctionDeclaration`); `origin::encoding_packaged_owners` (crate `mojito-types`) | The container: a header (the package's identity and the byte ranges of the interface and the declaration directory) followed by bytecode records. The declaration directory is read in place: one string section holds every name once, and fixed-width tables hold the one module table, each declaration record's range, the struct table, one function row per library function in lowering order (name, declaration, runtime parameter count, `ref_params` mask, the range of the unit it lowers from; `PackageDeclarations::{bodies, body_row, body_range, ref_param}`) beside a by-name permutation, which answers a name prefix as one range (`PackageDeclarations::functions_prefixed`, `PackageBodies::{functions_prefixed, row}`), and the checker's key, method, and binding indexes (`DeclarationDirectory::{key_declaration, table_keys, methods_declaring, binding_position}`). The payload holds the interface (the package's declared names), one record per library declaration (its lowered part, the one exact value of the integer constant the declaration is included, naming each function by its directory row (`LoweredDeclaration::function_rows`), its struct, trait, and constant by the declaration's row (a nested closure's storage struct by its own name, `LoweredDeclaration::struct_names`; a nested `def` or closure belongs to the record of the declaration enclosing it), each effect summary by its function's index in the record (`LoweredDeclaration::function_index`), and each `ref_params` by its conventions (`FunctionDeclaration::conventions_mask`), all joined back on decode; then its checker residue as opaque bytecode, whose keys and projected names the checker restores from the declaration's directory keys), each module's link record as opaque bytecode (`PackageDeclarations::{modules, link_record}`; `PackageDeclarations::compiles` answers whether a statement comes from a package module), and one checked record per lowering unit (`CheckedUnit`: a module `def`, a struct method with its struct's name and lowered symbol, an inherited default's wrapper, a trait default, or a module constant; its `CheckedTables` (its checked expression and statement nodes, each holding its own op, type, and attributes, its roots, and the locations of spelled sugars beside their constructions' nodes; a node's identity is its position, given back on install), beside the rows of its own declaration sites, a member's struct's parameter list left to the struct's declaration and given back by `CheckedUnit::program`'s `struct_parameters`; written under `encoding_occurrences`, which numbers each `SyntaxId` densely within the unit and names each source file by an index in the unit's own file table, and decoded under `decoding_occurrences`, which draws one fresh identity per number and keeps each derivation; its binding owners encoded under `encoding_packaged_owners`, R561, R611, R616). `PackageBytes` is the file mapped (`memmap2`) or owned when just built; `PackageDeclarations::{function, structure, lowered_owning}` decode a declaration record's lowered part on first lookup, once per process, keeping its verdict in the record's own cell (`PackageDeclarations::decode`; `failures` is the whole package's, for the artifact alone), and `residue` hands the check its bytes; `PackageDeclarations::{struct_entry, function_entry, trait_entry, owning}` name a lookup's record decoding nothing, and `ReachedFailures` is one compilation's record of the failed records its view reached (`PackageScope`, `InstalledInterfaces`, `declarations::ImportedDeclarations`, whose `failures` `mir::verify` reports); `PackageScope` implements `OverloadLookup` by looking a name up: its overload set is the reached function declarations under the name and its `$ov$` run (`FunctionDeclaration::overload_member`), or, for a reached trait's `Trait.method`, its trait declaration's requirements (`TraitDeclaration::requirements`), and a constant its record's (`LoweredDeclaration::constant`), under the program's own sets (`ProgramOverloads`); `PackageBodies::get` lowers a body's unit on first use, once per process (`PackageBodies::lowered`: `CheckedUnit::decode`, `CheckedUnit::program` over a view of the package's own `ProgramOverloads`/`ProgramConstants` and struct declarations of its own, as the body's finish and verify are, each noting the records it reaches that do not decode into the body's verdict, `PackageBodies::reached`, which installs the unit's tables as its checked program with no arena or syntax rebuilt (`CheckedProgram::installed`, whose program holds no statements), then `mir::lower_package_unit`), and finishes the body (`PackageBodies::finishing(finish)`: the driver's `BodyFinish` hook `dialect::transforms::pre_elaboration::finish_package_body`, the dialects' drop elaboration, `lower-lit`, and pre-elaboration pipeline, or `lower_package_body`, drop elaboration and `lower-lit` alone, with the pipeline off; then `verify::verify_function_in`, its findings joined with the hook's own); `PackageBodies::findings` is that body's verdict (why its unit does not lower, or its finish's and verifier's findings), which the elaborator refuses when it materializes the body, and `PackageBodies::failures` every finished body's findings in the process, not one compilation's. `DeclarationRecords::{place_struct, place_function, place_transfer_effects, place_call_through_effects, place_constant}` put a lowered declaration or summary in the record of the declaration its name belongs to, refusing a constant not its declaration's own, a summary of no function of its record, and a function placed after a summary (`DeclaringModules::declaration_of`; `DeclaringModules::declare` adds a module constant the elaboration folded away). |
| Lex | `lexer::Lexer`, crate-level `lex` | Spanned token stream. A number or string literal token carries its value and its source spelling (`Token::IntLiteral(value, spelling)`, `Lexer::spelling`), which `parser/patterns.rs`'s `parse_spelled_operand` keeps on `MatchPatternKind::Literal`/`Equal` for coverage. |
| Parse | `parser::Parser::{parse_program, parse_program_diagnostic}`, crate-level `parse` | Spanned AST; diagnostic partial AST is quarantined. |
| Enum and union members | `mojito_parser::enums::{parse_module, synthesize_enum_members}` (the source parse every module load and the crate-level `parse` take), `ast::SumCases` (`SumKind` and `ast::EnumCase`s) on `StmtKind::Struct::enum_cases`, `comptime::synth::stamp_enum_storage_writes`, `LangItem::{SumType, UnionLike, Enum, Union}` (`mojito_ast::lang_items`; the bundled traits `checker/patterns.rs` matches cases through, and the `__Enum`/`__Union` conformance each declaration gets) | An `enum` or `union` is a struct whose members are generated from its cases as Mojo text and parsed, as upstream's `StructEmitter::synthesizeEnumMembers` declares them; an enum also gets `ImplicitlyCopyable`, or the conformance its `not` opt-outs leave (the private `implicit_value_conformance`), and the `Equatable`/`Comparable`/`Hashable` members it lists and does not opt out of. A conformance-list `not NAME [else STRING]` entry parses (`Parser::parse_struct_conformance`) to `NAME where False` or `where (False, STRING)`, which `ast::Expr::{is_never_condition, never_condition_reason}` recognize, keeping the entry's span in `StmtKind::Struct::conformance_opt_outs`, over which the check's private `traits::check_opted_out_conformances` rejects a resolved trait both listed and opted out or opted out twice: the checker skips its requirements (`verify_conformance_and_bodies`) and defaults (`trait_defaults::inherited_defaults`), comptime synthesis its `Hashable` hash (`comptime::synth::synthesize_hashable_hash`), and a `Deinitable` reason is the abandonment message (`check_struct_shell`). After elaboration the members `std.builtin._enum` would supply carry that module's source, so they reach the case-indexed `__EnumStorage` intrinsic (`checker::enum_support_source`, `ENUM_STORAGE_TYPE_NAME`). |
| Link | `module::{link_with_options, link_source_with_options, LinkOptions, ModuleError}`; with a package, `module::{link_with_package, link_source_with_package, inject_prelude_with_package}` (each a `module::LinkedProgram`: the statements and the modules read from records), and for a package build `module::link_source_recording`; `module::package::{PackageModules, PackageModule, ModuleIdentity}` (`PackageModules::entry`, `Linker::{resolve_module, find_at_root, load_packaged}`, `ResolvedModule`) | Dependency-first flat program with `SourceSpan` module identity, explicit-binding collision checks, the prelude's bindings as every public name `stdlib/std/prelude.mojo` imports, as upstream wildcard-imports its prelude, with the compiler-called `std.builtin._stubs` and `std.builtin._enum` loaded beside it by path (`Linker::ensure_prelude`), an entry declaration of an explicitly imported name refused (`ModuleError::Redefinition`), an entry declaration whose name a loaded module links bare, a builtin identity, or a prelude name qualified by the entry module (`module::entry_item_name`, in `Linker::resolve_entry`), `std.*` resolved at the bundled root alone (`Linker::find_module`), canonical self-import checks, and provisional exports for mutual cycles, a loading module's pending imports resolved on a peer's lookup (`Linker::{resolve_pending, force_pending}`, `ModuleError::RecursiveReference`), a qualified `import` of a loading module's member included (`Linker::resolve_namespace_members`), and a dots-only `from . import name` read as the package's member before its submodule (`Linker::{relative_package, package_member, publish_relative}`). `builtin_module_exports` gives the docstring-only `std.traits`/`std.origin` homes their builtin identity exports. `std.builtin.builtin_slice` declares `Slice`, `slice`, `ContiguousSlice`, and `StridedSlice` as ordinary library code; the prelude binds `Slice` (a bare lang-item row) and `slice` (`__module$std$builtin$builtin$slice$slice`), so only an import binds the two kinds, as at the pin. An import resolves once to a `ResolvedModule` (path, canonical identity, dotted name) that every later step reads; at the package's library root the package's module table, keyed by dotted name and built from the declaration directory's, answers with no filesystem probe. A module a package records links from its record (loads by dotted name and export tables, bytecode; no declaration), with no source read; a package build records each module as it links it from source. |
| Lang items | `mojito_ast::lang_items::{LangItem, LangMethod, LangItemRow, LangItemKind, STUBS_MODULE}` (one row per library declaration the compiler names: module, name, kind — struct, trait, function, or module `comptime` — linked identity; `SymbolRef::from(LangItem)` in `mojito-types`), `module::{resolve_lang_items, ModuleError::LangItem}`, and the package build's completeness check (`package.rs::build`) | The linker resolves each row against every module it loads from source and fails naming a row the module does not declare with its kind and identity, or a lang method's missing member; `implicit_public_identity` keeps a bare row unqualified, and every other bundled declaration links module-qualified; the `len` and `range` function rows are what the checker's reflection-length, constraint-display, scalar-`range`, and compile-time-request tests read (`builtins::{names_len, names_range}`, which also accept the checker's own prelude-less builtins); the package build fails on a row whose module no link loads or a lang method whose symbol the library does not lower. Readers spell the row's `linked()` for an identity and `name()` for a printed spelling, and ask `LangItem::of_linked` which row a linked name is when one test spans several (the checker's collection construction arms and keyed-display tests). The checker asks whether the link declared a struct row through `Checker::declares_lang_struct`, which an unlinked program (a phase test's) answers `false` for, so a `SIMD`-declared operator stays the built-in one there. Whether a declared trait is a lang trait or refines it (`RegisterPassable`, `TrivialRegisterPassable`) is `Checker::is_or_refines` above MIR and `MirDeclarations::is_or_refines` below it, both keyed by the row. A default construction (`T()`, `Ts[i]()`, a reflected `FT()`) asks `Checker::default_constructs`, whose bound test (`bound_default_constructs`) finds the nullary `__init__` requirement in the trait declarations and whose conformance test reads the `Defaultable` row; the check records the selected requirement on the call (`CheckedInitializer`), and MIR's `MirDeclarations::witness` reads the struct's member for it. A library type's bounds are never re-tested by name: `Checker::check_declared_application` checks a `Set`/`Dict` application, a display's or comprehension's included, against the declaration's type parameters through the bound check `resolve_param_arg` uses. `scripts/check-stdlib-names` ratchets the string literals compiler code still spells a bundled declaration's name with against `conformance/stdlib-names.tsv`; the table file is exempt. |
| Scalar-kind names | `types::ScalarKind::{ALL, item, name, named, of, ty, materialized_name}` (crate `mojito-types`, beside `TyKind`), the `std.simd` `comptime` lang-item rows `LangItem::{Int, UInt, Float64}` and the sized aliases `LangItem::{Int8, …, Float32, Byte}`, and `ast::Dtype::{scalar_alias_item, scalar_alias, repr_alias, from_scalar_alias}` (crate `mojito-ast`) | `Int`, `UInt`, `Float64`, `Bool`, and the three literal types each have one spelling, their lang-item row's. Every map to or from a kind's name (MIR text's `TYPE_SPELLINGS`, `type_spelling`, writer, and reader; the VM's `type_name`; Pliron's capability table and return kinds; the elaborator's and checker's value-parameter scalar tables; `ScalarConversion`; `ct::source_expr`) and every diagnostic that names a kind reads `ScalarKind::name`, and the sized aliases read their rows through `Dtype::scalar_alias_item`. A materialized literal is named by `materialized_name` (`Int`, `Float64`, `String`). |
| `assert` statement | `Token::Assert`, `StmtKind::Assert` (`Parser::parse_assert_operands`; `driver.rs:reject_comptime_statement_outside_function` and the struct/trait body parsers reject it outside a function), lowered by `module.rs:rewrite_stmt` through `debug_assert_call` to the call of `stdlib/std/builtin/debug_assert.mojo`'s `debug_assert` (a prelude export); `Checker::check_stmt` rejects one an unlinked program keeps | The run-time assertion, upstream's `debug_assert` call. |
| Compile-time defines | `ParamOp::GetEnv` (`mojito-types/param_expr.rs`, admitted by `Checker::mlir_bracket_attribute` as `#kgen.param.expr<get_env>` at `i1`/`!kgen.string`/`index`), `fold::{fold_get_env, compile_time_define, with_compile_time_defines}` (the per-thread define table, installed by `Compiler::with_defines` around the check and the elaboration, and reinstalled on the elaborator thread by `mono::on_elaborator_stack`; `-D`/`--define` in `src/main.rs`); `mlir::{MojoVersionOp, MOJO_VERSION}` (`mojito-types/mlir.rs`) with `Checker::infer_mojo_version_op` (`checker/method_calls/mlir_op.rs`, a `DecidedOp::ParamConstant`); `stdlib/std/sys/defines.mojo`, `stdlib/std/sys/_build.mojo` | `is_defined`, `get_defined_*` (incl. `get_defined_dtype`), `MojoVersion`/`MOJO_VERSION` (the `lit.mojo.version` ops), `is_debug_build`; the bundled package is built with no defines and folds them when a program elaborates it. |
| Comptime | `comptime::elaborate`, `ct::CtValue` | Ordinary AST with compile-time control resolved. |
| Check | `checker::{check_program, Checker}`, `checked::CheckedProgram` | Authoritative semantic handoff and side tables. A package callable's effect summaries are read from its declaration record on the first call naming it and kept in the pass's effect maps (`Checker::{callee_transfer_effects, callee_call_through_effects}`, `InstalledInterfaces::{transfer_effects, call_through_effects}`); `CheckContext::install` takes the reached modules' `InstalledInterfaces`, which every pass attaches (`Checker::attach_interfaces`) in place of the package's declarations: the declaration-keyed tables (`checker::declaration_table::{DeclarationTable, DeclarationSet}`) answer a key their own entries miss from its declaration's record, whose residue decodes on first lookup and joins its lowered part (`InstalledInterfaces::{declaration, has_key, keys, structs_declaring}`, `DeclarationInterface::join`), and a package module binding resolves below the module scope with a reserved owner (`Checker::installed_binding`, `InstalledInterfaces::binding`); a record that does not decode is reported by `InstalledInterfaces::failures`, which joins the records its package scope and effect lookups reached (`ReachedFailures`). `CheckContext::{record_interfaces, take_interfaces}` give a package build its library export (`Checker::export_interfaces`, `checker::InterfaceExport`): one `checker::interface::DeclarationInterface` per library declaration, which `InterfaceExport::records` encodes as its record's residue less what the record's lowered part says (`DeclarationInterface::project`: struct facts, method signatures beside a `MethodResidue` naming its function by its index in the record, whose name `symbol::method_of_symbol` splits back into the method's name and overload qualifier, and a `def`'s type beside a `ProjectedBinding`, each compared byte for byte first), the check's effect summaries, and its integer constants as its check folded them (`InterfaceExport::checked_constants`, placed by `DeclarationRecords::place_constant`; each constant's integer row is left out by `DeclarationInterface::project` and joined back from `LoweredDeclaration::constant` by `DeclarationInterface::join`), after refusing a library whose lowered declarations imply other overload sets than its check scanned (`checked::declaration::declared_overloads`, `OverloadSets::differing_name`); a module alias, generic or not, travels only as the check's `Aliases` row, which `InstalledInterfaces::type_alias` reads for the elaborator's prepare-time folds, and a residue also carries its module-scope compile-time facts, which a scope lookup the checker's own scopes miss reads (`Checker::{installed_comptime_dtype, installed_comptime_parameter, installed_comptime_value}`). The checker's overload sets are a shared `checked::package::ProgramOverloads`, which an importer attaches over its `PackageScope` (`InstalledInterfaces::package_scope`) and `CheckedProgram::overloads` carries to MIR. Its module integer constants are a shared `checked::package::ProgramConstants`, built by the one parameter-expression builder once before anything spells a symbol (`Checker::fold_module_constant`, which also folds every other closed module constant it can build there), answered for a package name by `PackageScope::constant`, and carried to MIR by `CheckedProgram::constants`. Struct shells, struct method signatures, module functions, module aliases, and traits register in upstream's demand order (`checker::demand::{Demand, DemandDriver}`, `Checker::with_demands` in `checker/demand.rs`): a struct's methods are pending from its shell's registration (`Checker::mark_methods_pending`), a module `def` until its signature binds (`Checker::pending_functions`), a module struct until its shell registers, and a module trait and a module `comptime`, generic or not, until they register (`DeclarationTable::{begin_pending, settle, registered, take_demands}` on `Checker::{structs, traits, comptime_aliases}`), and each `comptime` member a struct declares, and its typed fields, from its shell's registration until that member or the fields register (`StructInfo::{begin_types_pending, settle_member, settle_fields, settle_types, take_member_demands, take_fields_demand}`, demanded from the start of the shells phase on as `Demand::Member` and `Demand::Fields`, `DemandDriver::open_struct_types`); a struct's `checker::method_table::MethodTable`, its `checker::struct_types::{MemberMap, FieldList}`, and those tables record a lookup of a pending key as a demand (`MemberMap::registered` and `FieldList::registered` read without recording), and `Checker::lookup` a pending `def` (`Checker::demand_function`). `with_demands` wraps a struct's header, each of its members, and its fields (`check_struct_{header,member,fields}_demanded`, run in turn by `check_struct_types_demanded`, `checker/statements.rs`, over `Checker::{check_struct_header, check_struct_member_of, check_struct_fields}`, `checker/traits.rs`), each method signature (`register_method_signature`, `checker/traits.rs`), each module constant's fold (`Checker::fold_module_constant`, `checker/constraints.rs`) and predeclaration (`predeclare_module_constant`), each alias registration (`register_alias_demanded`) and the binding of a value it settles (`bind_settled_constant`), each struct shell (`check_struct_shell_demanded`) and its deferred defaults (`Checker::complete_shell_defaults`), each trait constant's binding (`bind_module_trait_constants`), and each trait check (`check_trait_demanded`), forgets an attempt that recorded a demand, serves it (`Checker::serve_method_group`, `checker/traits.rs`, in the owner's struct scope; `Checker::{serve_struct_member, serve_struct_fields}`, in the owner's struct scope after its header; `Checker::{serve_module_function, serve_alias, serve_trait, serve_shell}`, `checker/statements.rs`, at module scope, a served shell recorded by `DemandDriver::shell_served` so its own pass skips it), and types the item again; and from the module-constant folds before the shells on (`Checker::open_builtin_folds`), a builtin body is a demand (`Demand::Fold`, keyed by `ApplicableFunction::owner`, recorded through `builtin_fold::BuiltinFolds::record` and served by `Checker::serve_fold`). A demand reaching a registration under way that leaves the item untyped is `TypeError::RecursiveReference`; a trait's is the error at once. |
| HIR | `hir::Cfg::{build_checked_fn, build_checked_fn_with_captures, build_checked_thunk}` | Statement region tree over checked nodes, as upstream's `hlcf` ops: `Cfg::root` is the body's `HirRegion` (its one block, a node of `Cfg::g`; a body's statements after a `return`, `break`, `continue`, `raise`, a `comptime assert` that folds to `False`, an expression statement whose value is `Never` (`CheckedTables::never_returns`, which `Lower::stmt` also seals with `Terminator::Unreachable`), or an `if`/`comptime if` with an `else` whose every arm ends that way are erased before they lower, `Lower::block` and `CheckedTables::nested_defs` reading `CheckedTables::live_statements`, as `LowerSemanticCF`'s `eraseOpToEndOfBlock` erases them); a run-time `if` is `HirInstr::If` (`HirCond` operand, `HirElif` condition regions ended by `Terminator::ElifCond`, arms ended by `Terminator::Yield`), a `while`/`for` a labeled `HirInstr::Loop` opening with an `If` whose else arm holds the loop's `else` body and `Terminator::Break` (`Lower::{if_statement, while_loop, for_loop, loop_test}`), a `comptime for` `HirInstr::ComptimeFor` (`Lower::comptime_for`), `break`/`continue` `Terminator::{Break, Continue, ComptimeBreak, ComptimeContinue}` (`Lower::leave`), a `raise` `Terminator::Raise`, which MIR lowers to `MirTerm::TryRaise` after a store into its `try`'s error slot, or to `MirTerm::ErrorReturn` after a store into the function's error slot (`MirFunction::error_slot`, declared by `lower_cfg_nested`) outside every `try` body (MIR text 1.108, package format 100; `Flatten::{lower_term, raise_exit}`, a string stored into an `Error` slot converted by `mir::{converts_to_error, error_conversion}`), as upstream's `raise` ends its block, and a `comptime if` `HirInstr::ComptimeIf`, conditions first, arms ended by `Terminator::ComptimeYield` (`Lower::{comptime_if, comptime_arm}`), so no terminator jumps and `Cfg::g` holds no edge; a `try` is `HirInstr::Try`, its parts regions of the same walk ended by `Terminator::TryYield` and its `except` part an `HirExcept` whose handler slot is declared in the part's scope (`Lower::{try_statement, try_part, declare_handler}`); labels are unique per function (`Lower::label`, `Cfg::labels`), and `break`/`continue` name the innermost enclosing loop (`EnclosingLoop`, `LoopTarget`). `HirExpr`/`HirStmt` name a `CheckedNodeId`/`CheckedStmtId`, `Cfg::slots` records the slot each local-name node resolves to, its checked binding's slot (`Cfg::bindings`), a CFG types no slot (MIR types each from its declaring op, a frame's parameters and named result from `lower_cfg_nested`'s `declared` map), and `Cfg::body` holds the statement nodes of the body the CFG lowers. `build_checked_thunk` lowers an expression thunk's prologue, then returns its value, handed as its checked node (`FunctionLowering::returned`: a lifted request's `ThunkRequest::node`, a default's `CheckedFnParam::default`); every builder takes its body's statement ids (`FunctionLowering::statements`, a `def`'s or method's op's body, `CheckedTables::{roots, wrapper_roots}`, a trait member's `def` node, which its trait's `CheckedTraitMethod, CheckedTraitDefault::default` names, a nested `def`'s `CheckedDef::body`). |
| MIR | `mir::{lower_checked_program, lower_declared_program, lower_checked_program_units, lower_unit, lower_package_unit}`, `declare::{declare_program, declare_unit, Declared, UnitFrame, LiftedThunk, body_parameter_ty}` (crate `mojito-ir`, `declare.rs`, `body_parameter_ty` typing a collector's one body slot for the lowering and the emitter's frame, re-exported as `mir::{declare_program, Declared}`), `declarations::{link_declarations, ImportedDeclarations}` and `declarations::Declarations::{function, structure, declares_trait, trait_declaration, trait_refines, materialized}` (crate `mojito-checked`, MIR's `mir::MirDeclarations`), `mir::MirProgram`, `mir::{Raises, MirInstr::raise_edge, past_error_region}`, `mir::call_subscript_accessors` (`mir/subscript_calls.rs`), `mir::{call_resolved_methods, witness_calls_as_method_calls, call_witnesses}` (`mir/method_calls.rs`), `mir::MirInstr::CallParam` (`mir/ir.rs`), `mir::MirWitness` (crate `mojito-ir`), `symbol::requirement_method`, `mir::{MirOp, OpBuilder, MirBlock::{instructions, splice_for}, unlocated}` (`mir/ir.rs`) and `mir::{MirLoc, InlinedAt}` (crate `mojito-ir`, `location.rs`: an op and its own location, as an MLIR op's, `MirLoc` MLIR's call-site chain, which `MirLoc::inlined` stacks a call onto, as the inliner does; `MirOp::replacing`/`with`, `splice_for`, and `OpBuilder` give a rewrite's ops the replaced op's location; lowering's `Flatten::at` sets the location each HIR statement and instruction lowers at, from `hir::BasicBlock::statements`), `declarations::Declarations::{declaring_trait, witness_requirement}` | A subscript naming an accessor (`index.get`, `index.multi`, `index.multi_set`) becomes the `call.method` of that accessor once the argument fill has placed its operands, its compile-time arguments its instantiated arguments alone, as upstream's `a[i]` is a `kgen.call` of `__getitem__` (`call_subscript_accessors`, run as each body closes, before `call_resolved_methods`; `mir::verify` rejects one that survives). A method call resolving to a declared method taking its receiver is the `call` of that method's symbol, its receiver operand 0, as upstream's `kgen.call` (`call_resolved_methods`, run as each body closes and after an `inline-parametric` splice and the removed-argument rewrite; a `ref self` receiver an immutable reference reaches is lent immutably, and a reference result's copy adapter becomes a `ref.read`/`pop.load` and copy after the call's error region); a call through a trait bound whose bound's trait declares the requirement is the `call.param` of its witness (`MirInstr::CallParam`, a `MirWitness` of the receiver's value type, the declaring trait, and the requirement's dispatch symbol), as upstream's `kgen.call_param` over `#kgen.get_witness` (`call_contract::method_witness`, by `MirDeclarations::declaring_trait`; `call_witnesses` upgrades a MIR text artifact older than 1.277 as it loads; the elaborator's `Specializer::substituted` reads it back in the method-call form, `witness_calls_as_method_calls`, and `register_ends::Callee::of_method_call` binds either form); a `def(...)` bound's `__call__`, a dispatch symbol no bound declares, and an unresolved call stay `call.method`. Fully register-typed A-normal IR, places, declaration metadata, source table. A raising instruction carries `Raises { ty, flag, error }` (`MirInstr::raise_edge`), its flag and error its results, as upstream's throwing call returns its error flag; lowering's `Flatten::emit` follows it with its error region (`Flatten::{raises, error_region}`, upstream's `addErrorRegions`), or `Flatten::emit_call` leaves the region to the call's lowering, after its tail; a call whose error converts to the type its context propagates (`CheckedCallee::raise_conversion`, which `Checker::require_call_error` records from that type's `@implicit` initializers, `Checker::raise_conversion`) has its region call the initializer on the error before the raise (`Flatten::{call_raises, convert_raised}`), passing a memory-only error by its edge slot's address where the initializer reads it; inside a handling `try` the check records those conversions once the body's raise sites unify (`Checker::unify_try_errors`, upstream's `finalizeErrorSlots`), and the `try`'s error slot takes the unified type before its body lowers (`HirInstr::Try::error_ty`, `Flatten::emit_try`); `mir::verify` requires the region (`verify/calls.rs` `verify_error_region`). Lowering reads the checker's overload sets (`CheckedProgram::overloads`, one `Arc<ProgramOverloads>` every lowered function shares, through `symbol::OverloadLookup`). The program is declared before any body: `declare_program` (crate `mojito-ir`, `declare.rs`) declares each struct, each inflated function type, each unit's frame (`declare_unit`, over `UnitFrame::of`, the one mapping of a lowering unit to its checked nodes, which `lower_unit` reads too), and each `$default$` function a frame's evaluated default lifts (`ParameterDefault`), and what each body nests (`declare/nested.rs`: the functions its compile-time expressions lift, `ComptimeThunks::declared`, its nested `def`s and lambdas, and each closure storage with its members and `__call__`), then links the package's declarations, adopts the wrappers' member defaults, and records each struct's lifecycle members; `Compiler` declares and then lowers (`lower_declared_program`), a frame's body reading its result from its declaration (`declared_frame`), and the lowering declares only what it lifts (nested `def`s, closure storages with their synthesized members and `__call__` witness, `$comptime$` functions). A package unit lowered alone declares its own frame first (`lower_package_unit`). A struct's spelled methods and its trait-default wrappers (`CheckedProgram::default_wrappers`) lower through one `lower_struct_member` over a `StructMember` view, whose parameters are any `ast::DeclaredParam` (a method's `CheckedFnParam`s, read off its struct's op at `LoweringUnit::Method::member`, or a wrapper's `SignatureParam`s); a module `def` and a trait's member (`CheckedProgram::trait_members`) lower through one `lower_function`, which reads the `def`'s op, a trait member's its `def` node, which its trait's op names (`CheckedTraitMethod::default`). MIR reads no declaration from syntax: the declaration pass's `struct_declaration` reads each root's `CheckedStruct`, and a default folds from its node (`CheckedConst::from_node`). A struct's synthesized destructor (`CheckedProgram::synthesizes_destructor`, `LoweringUnit::Destructor`) lowers through `lower_synthesized_member` to `S.__deinit__(deinit self)` with an empty body, `nodebug` and `synthesized`. An `@fieldwise_init` struct's synthesized `S.__init__` (`CheckedProgram::synthesizes_fieldwise_constructor`, `LoweringUnit::FieldwiseConstructor`, `UnitKind::FieldwiseConstructor`) is declared by `fieldwise_declaration` and lowered by `lower_fieldwise_members`, its parameter conventions the check's (`CheckedField::fieldwise_convention`, from `ConformanceFacts::fieldwise_conventions`, which `Checker::fieldwise_conventions` decides), and `lower_fieldwise_members` takes a `ref` parameter from that convention, never from the field's type; the fieldwise tail of `Checker::infer_construction` names it as the construction's `overload_target` and binds the arguments as its call (`record_constructor_call` over `ConstructorBinding::fieldwise`). A program lowers unit by unit (`CheckedProgram::lowering_units`, `lower_unit`), against its declarations, a module constant's lifted applications after the module initializer's. An importer declares its own declarations and attaches a package's, adding nothing to them, before lowering any body; every phase looks a declaration up by name through `MirDeclarations::{function, structure}`, own first, then the package's, decoded on first lookup. A slot's `ref` binding is `MirFunction::ref_bindings` (`MirFunction::{binds_reference, binds_address}`; a parameter's by-address slot is `mir::address_parameters_of`), recorded where lowering binds it (`Flatten::bind_reference`) and kept by every slot-making pass; `verify/calls.rs` `verify_function` requires a binding to be `ref`-typed and every `ref`-typed slot to bind. |
| Emitter | crate `mojito-emit` (`mojito::emit`): `emit_unit` and `emit_module_initializer`, each returning every function its unit lowers to with what emitting it gave (`Emitted`), `EmitInput`, `EmitError` (`emitter.rs`, a unit's functions by the private `unit_functions` and `member_functions`, each body built by `Frame::emit` over its `BodySource`), the members the compiler synthesizes for a struct (`synthesized.rs`'s `fieldwise_frame`, `lifecycle_frame`, and `Emitter::synthesized_member` over `SynthesizedBody`), the functions lifted for evaluated defaults and compile-time expressions (`thunks.rs`'s `emit_defaults`, `emit_thunks`, and the private `LiftedExpression`), the reads of a compile-time name, an application, and a display, and what crosses to run time (`Emitter::{denoted_name, display_read, crossing_operand}`, `crossing`, `thunks.rs`, a lifted body's memory by `Emitter::comptime_memory`), the closures a body declares, each emitted where its declaration stands as upstream's `ClosureEmitter` emits it and returned beside the body (`Emitter::closures`, a lifted body framed by `emitter.rs`'s `emit_closure_body` in its declaration's `closures::ClosureScope`), its declaration, a call of it by name, and its value as a `mojito.closure_make` (`Emitter::{closure, emit_closure, emit_unreached_closures, closure_declaration, nested_call, closure_value, lambda_value, nested_bracket}`, `closures.rs`, over `mojito_ir::closures`), a capturing closure's storage, the receiver its call passes, and its method's `self` and captures (`Emitter::{closure_storage, lambda_slot, closure_receiver, capture_loans, capture_storage_prologue}`, `StorageReceiver`, `closure_storage.rs`), the move of the enclosing binders that storage declares as its own in every function emitted under it (`Emitter::own_storage_binders`, `closures.rs`), that storage's synthesized members and `__call__` witness (`StorageReceiver::{emit_members, emit_call_witness}`, `StorageCall`, `Emitter::storage_call`, `storage_members.rs`, the call by `calls.rs`'s `Emitter::forwarding_call`), and the captured owners a call accesses and keeps alive (`CallCaptures`, carried by `calls.rs`'s `CallTail`), a function inflated where it binds a `def(...)` bound (`exprs.rs`'s `Emitter::inflated_value`, a temporary operand by `calls.rs`'s `Emitter::inflates`), the statements, control flow, bindings (`Emitter::bind`), `ref` declarations (`ref_declaration`), stores into a field place (`store_place`), `try` regions and raises (`try_region`, `Emitter::raise_exit`, a slot's error moved out by `Emitter::move_out_of`), and a frame's exits (`stmts.rs`), the slots the walk interns (`Emitter::intern_slot`, `declare_binding_slot`, `define_after_steps`) and the body's `ref` bindings (`ref_binding_slots`), the places (`Emitter::{place, used, place_operand, establish_loans, establish_loans_into, payload_path}`, over the `aliases` and `aggregate_loans` tables, `places.rs`), a field chain over an owned expression temporary rooted at its storage (`Emitter::rooted_at_temporary`, `places.rs`'s `temporary_root` and `temporary_root_place`, over `Emitter::loaned_call_result` and `conversions::fresh_temporary`, one the check materialized stored by `unstored_place` where no op has yet) and a `ref` binding of a materialized temporary (`stmts.rs`'s `materialized_binding`, over `Emitter::materialized_operand`), the leaf expressions, reads and transfers of a local, member reads of a place and their copies (`member_read`, `load_place`), functions read as values (`callable_constant`, `Emitter::function_name`, `exprs::callable_value`), parameters read through a value (`parameter_receiver`, `dtype_constant`), reference results, literals and parameter constants, a literal's materialization, and a value its consumer takes from its call-result slot among them (`Emitter::{local_slot, return_value, materialize_at, call_result_operand, slot_forward}`, `exprs.rs`), the operators, truthiness tests, and conditional expressions (`Emitter::{prefix, infix, truth, conditional, conditional_into_slot}`, `operators.rs`, a value-result `and`/`or` by the private `value_short_circuit`, `short_circuit_into_slot`, `hold_tested_operand`, and `convert_tested` over `TestedOperand`), a truthiness test's `__bool__` call (`Emitter::{bool_call, bool_call_on}`, `methods.rs`, the callee named by `Emitter::method_callee`), a chained comparison (`Emitter::compare_chain`, `operators.rs`, its links by the private `chain_link`, `chain_side`, `chain_address`, and `chain_middle` over `ChainMiddle`, a link's operand adapted by `Emitter::value_adjustments`, `conversions.rs`, the place a read loaded recorded in `Emitter::value_places`, and lent instead of loaded for a consumer that takes its address: `exprs::Uses::addressed`, `Emitter::{place_use, lent_place}`), and the calls: a direct call, its operands and setup (`calls::CallSetup`, shared with the operators, its reads and forwards ranked by parameter by `CallSetup::rank` from `Emitter::close_setup`), its keyword operands, evaluated after the positional ones and passed at the parameters they name, and each default it leaves out (`Emitter::keyword_operands`, `calls::written`, the placement by `defaults.rs`'s `Emitter::{place_filled, place_filled_call}` into a `defaults::FilledCall`, a method's by `methods.rs`'s `place_method_operands`, a subscript's by `subscripts.rs`'s `place_subscript_operands`, and an `@implicit` constructor's by `conversions.rs`'s `constructor_operands`, over `mojito_ir::call_shape` and `mojito_ir::call_defaults`, their bindings by `Emitter::callee_bindings`; each default built right before the call op by `Emitter::filled_defaults`, its values reserved by `Emitter::{reserve_filled, define_filled}` and its slot declared by `Emitter::filled_slot`, numbered and named after the body's by `emitter.rs`'s `number_pending`, each call's part of the fill, begun by `Emitter::begin_fill`, by where `fill_places` finds it in the finished body), a display or an initializer list bound to a parameter, built at its consumer's setup (`Emitter::bound_operand` over the private `setup_display` and `awaited_operand`), its call-result slot (`Emitter::{result_storage, produced_in_place}`), its error region (`Emitter::raise_edge`, a converting raise's edge taking the conversion `calls::raise_conversion` reads and its region converting the error by `conversions.rs`'s `Emitter::converted_error`), a `copy=` construction, an expression statement's call (`Emitter::eval`, `stmts.rs`), the anchor a loan-carrying temporary argument takes (`Emitter::{anchors_allowed, pending_anchors}`, `calls.rs`'s `anchor`, kept alive by `Emitter::flush_anchors`, `stmts.rs`), and an `external_call` (`Emitter::{call, external_call}`, `calls.rs`, the `kgen.call` built by `Emitter::{callee_symbol, call_op}` and a call-result slot by `call_result_slot`, a reference's mutability narrowed by `place_handle_ty` over the frame's `read_params` and `handle_binders`), and the `@implicit` conversions and the hidden slots temporaries take (`Emitter::{conversion, convert_value, held_result, view_loans, materialize_in_slot, materialized_operand, converts}`, `conversions::owned_temporary`, `conversions.rs`, over the `conversion_view_loans` table), the loans a value carries into its storage, a construction's, a view's, an origin-bearing pointer's, and any other call's (`Emitter::{aggregate_borrows, call_loans}`, `loans.rs`), each over the storage a borrowed place's origins name (`Emitter::{storage_loans, reference_places}`, with the private `container_place` and `element_interiors`), a call's, an accessor's, or a method's reference result, its handle, the hidden slot holding it, its value, and a `ref` binding of it (`Emitter::{read_reference, reference_handle, reference_result_place, reference_value, reference_binding, chain_root_reads_place}`, `references.rs`, with the private `place_chain`, `chain_objects`, `uses_materialized`, `reference_borrows_argument`, and `place_root_binding`, the call built by `Emitter::call_returning`, `Emitter::subscript_call_returning` (`subscripts.rs`), or `Emitter::method_call_returning` (`methods.rs`), the slot bound by `Emitter::bind_reference`, a place below it built by `Emitter::lvalue`, and an operand or a receiver reading it deferred to its consumer's setup by `calls::AwaitedSetup` through `Emitter::{setup_reference, awaiting_setup, awaits_setup_read, begin_awaited_setup_read}`), a call operand, conversion source, or copy source a reference reaches (`Emitter::{retained_operand, addressed_read, stored_handle_operand, whole_reference_parameter, slot_handle}`, `places::read_origin`, `conversions::ReadSource`), with the synthetic slots the walk declares typed (`Emitter::{synthetic_slot, typed_slot}`), and the method calls and operator dunders the check resolved, their receivers a place's read or reference or a temporary in its call-result or `$view_recv_r<N>` slot (`Emitter::{method_call, operator_call}`, `methods.rs`'s `member_call`, `receiver`, `place_receiver`, and `temporary_receiver`, a static method's call by `static_method_call` and `elided_receiver_call` over `calls.rs`'s `Emitter::function_call` (the direct call's emission, its `FunctionCall` carrying the static receiver), a `deinit` receiver by `consuming_receiver` and `consumed_copy`, a `rebind` receiver by `rebound_receiver` over `exprs.rs`'s `Emitter::rebound_value`, and a method called at explicit compile-time parameters by `parameterized_method_call`, which picks among them, its spelled parameters by `method_param_args` and its receiver by `Emitter::method_receiver`, over `CheckedOp::{is_method_call, call_arguments}` and `CheckedTables::method_receiver`, the test of a method call the lowering's `Node::object` shares, the receiver read at the setup by `CallSetup::defer_first`, and the loans a method's result carries by `loans.rs`'s `method_loans`), a call through a trait bound, the `kgen.call_param` of its witness (`methods.rs`'s `member_call` over `MethodCallee` and `witness_target`, the op built by `Emitter::call_op` from a `calls::CallTarget`, the `#kgen.get_witness` by `Emitter::witness_call_target`), a construction through an initializer's witness (`Emitter::initializer_witness_call`, its `copy=` source read by `calls.rs`'s `copy_source`, shared with `copy_construction`), a membership test (`Emitter::contains_call`, negated by `Emitter::unary`), an integer literal's `__mlir_index__` (`methods.rs`'s `literal_index`), and a field the check copies for a `var` receiver (`field_copy`, shared with `consumed_copy`), and a call's transfers of its arguments' loans into a destination, installed by `Emitter::call_op` after the call op and before its error region (`loans.rs`'s `Emitter::{transfer_roots, install_call_transfers}` and `TransferRoots`, over the `transfer_domain_loans` table); a subscript read through its accessor (`subscripts.rs`'s `Emitter::subscript_call`, a type-keyed one by `type_keyed_read`, a compile-time index passed none and its unpassed definition removed by `retire_unpassed`, the calls it makes kept from `produced_in_place` by `Emitter::subscript_calls`), over the method call's `method_target`, `method_lends`, `setup_receiver`, `receiver`, and `method_call_target`, and the loans a view's result carries (`loans.rs`'s `Emitter::subscript_loans`); the stores through an accessor or an in-place dunder, as upstream's `emitAugAssign` and `SubscriptDLValue` build them (`stores.rs`'s `Emitter::{augmented_assignment, subscript_store, destroy_pointee, element_place}` and `element_store`, the accessor call shared with the read as `subscripts.rs`'s `Emitter::accessor` over `AccessorCall` and `ResultRegister`, a setter's result numbered after the body's values by `Emitter::{late, define_late}` and `pending_stores` (`emitter.rs`), its defaults by `Emitter::filled_defaults_spanned` and `locate_appended`, a call's boundary invalidations by `calls.rs`'s `Emitter::call_boundary`, a getter's reference held by `references.rs`'s `Emitter::held_reference_place` and an operand reading it uncopied by `Emitter::{uncopied_reference_value, placed_reference_read}`, and the receivers by `methods.rs`'s `Emitter::{setter_receiver, receiver_of_place}`, and a setter opened before its value by `Emitter::open_setter` over `OpenSetter` and `AccessorEdge`); a destructuring assignment, as upstream's tuple unpacking builds it (`destructuring.rs`'s `Emitter::destructure`, its leaves stored by `stores.rs`'s `Emitter::set_element` and `stmts.rs`'s `Emitter::{write_through_binding, store_into}`); a call of a function value, as upstream's call emission over an expression callee builds it (`callables.rs`'s `Emitter::{named_value_call, invocation, value_target}`, a `CallTarget::{Value, Bound}` of `calls.rs`'s `Emitter::call_op`); a written-back subscript, a `SubscriptDLValue` loaded and stored (`write_backs.rs`'s `Emitter::{write_back_place, with_write_backs}`); a comprehension, as upstream's `emitComprehension` builds it (`comprehensions.rs`'s `Emitter::comprehension`, its clauses built from the `for` loop's steps in `iteration.rs`, the `try` whose handler leaves the loop by `Emitter::next_or_break`); the builders it shares with the import: `dialect::mojito::slot::declare_slots`, `dialect::location::locate_op`, `dialect::kgen::decl::undeclared_signature`, `dialect::import::{place_reference, binary_op, unary_op, pointer_conversion}`, `dialect::types::import_ty_args`; the rules it shares with MIR: `mojito_checked::checked::{CheckedOp::{callable_target, resolved_callable, selected_call}, CheckedExpr::{static_receiver, static_value_receiver}}`, `mojito_ir::binders::{EnclosingBinders, value_and_type_binders, comptime_binding_value}`, `mojito_ir::{Const::value_ty, mir_place_handle_ty, place_holds_reference, place_value_ty, stored_handle, StoredHandle, lifecycle_rules::{use_constructor_member, initializer_arguments}, slots::{ARG_LOAN_SLOT, BINDING_SLOT_TAG, CALL_REF_SLOT, CALL_RESULT_SLOT, MATERIALIZED_SLOT, VIEW_RECEIVER_SLOT, VIEW_SLOT}, call_bindings::{OperandBinding, passes_receiver, reads_receiver_by_value, receiver_by_address, lends_receiver_immutably, lends_parameter_immutably}, call_contract::method_witness, collectors::{CollectedOperands, collector_type, element_lit_ref_type, kept_order}, MirPlace::rebound, move_lattice::owns_droppable_storage, type_facts::carries_references, origin_loans::{borrowed_ref_arguments, is_construction, place_fields, source_within, origin_place_roots, construction_origin_places, pointer_place_loan, pointer_origin_loans, view_type_interior_loans, reference_origin_places, interior_path, reference_loan_mutable, reference_binding_loans, anchors_call_arguments, transfer_destination, transferred_loans, TransferDomains}}`, `mojito_types::types::literal_materializes_to`, `mojito_symbol::symbol::single_nominal_string_ctor`, a member's owner (`mojito_checked::unit::MemberOwner`, its binders and `self` type, `declaration::StructDeclaration::self_type`), and where an initializer's result is passed (`declarations::Declarations::initializer_byref_result`) | Upstream's `IREmitter`: a lowering unit's `kgen.generator` (a top-level `def`, a method or initializer, a trait default, a trait default's wrapper, each with its receiver and its named result) or the module initializer's, built straight from its HIR region tree, a direct, method, or witness call's or an `@implicit` constructor's `VariadicPack`, borrowed or owned, built by `Emitter::collector` and `Emitter::{reference_pack, concatenated_pack, converted_pack, reference_list}` (a call's written operands gathered by `calls.rs`'s `Emitter::written_collector`, a pack it unpacks read by `Emitter::unpacked_operand`, an accessor's by `subscripts.rs`'s `Emitter::accessor` over its `AccessorShape`, a conversion's source by `conversions.rs`'s `constructor_operands`), a `**kwargs` collector's `StringDict` by `keyword_collectors.rs`'s `Emitter::keyword_collector` (both collectors placed by `defaults.rs`'s `Emitter::place_collectors`, a function value's operands by `callables.rs`'s `Emitter::place_value_operands`), and the referents it borrows kept live after the call by `Emitter::postlude` (`collectors.rs`, its late values numbered by `Emitter::number_late` and slotted by `SlotName` in `emitter.rs`), as the import makes it of the MIR lowering's body, a construct it does not build refused by a stable label. A `for` loop's iteration protocol is built as upstream's `emitForStmt` by `iteration.rs`'s `Emitter::{borrow_iteration_source, get_iter, call_next, bind_iteration}`, its `__iter__` and `__next__` member calls over the contracts `mojito-checked`'s `IterationProtocol::prepare_contract` and `CheckedIteratorCall::contract` state, with `emitter.rs`'s `Emitter::mark_ref_binding` (a `ref` binding no read goes through) and `places.rs`'s `Emitter::establish_copied_loans`. An inline `__mlir_op` (`CheckedOp::Mlir`) is built by `mlir_ops.rs`'s `Emitter::mlir_op`, the counterpart of upstream's `emitMLIROperatorCall`, over the builders it shares with the import (`mojito_dialect::import::{pop_op, atomic_op, AtomicAttributes, builtin_cast, binary_op, unary_op, pointer_conversion}`), and the assertions a folded builtin puts ahead of its op by `exprs.rs`'s `Emitter::{assertions, asserted}`. An address builtin is built by `address_ops.rs`'s `Emitter::{address_op, store_uninitialized}`, a variant storage op by `variant_ops.rs`'s `Emitter::variant_op` (an `init_with=` factory's call by `callables.rs`'s `Emitter::placed_payload`), a walrus by `walruses.rs`'s `Emitter::{walrus_read, walrus_place, walrus_transfer, store_walrus_root, yields_destination, yield_stored}` over the `Stored` a store reports and the `walrus_destinations` of the statement, a storage subscript and a payload as a place or a read by `places.rs`'s `Emitter::{storage_read, index_step, takes_ops, lends_place}`, and a reflected `field_ref` by `references.rs`'s `Emitter::reflected_place`. It depends on no MIR (`Cargo.toml`). No pipeline reads it yet; `tests/emit_test.rs` (the library's bodies by `library_bodies_emit_as_they_lower`) and `tests/heavy/emit.rs` (the corpus's) check that each emitted body exports to the MIR lowering's text, by the oracle they share, `tests/emit_support`. |
| Program declarations | `declarations::{Declarations, ImportedDeclarations, link_declarations, Signature, CollectorParams, ListDecls, struct_instance_in, entry_parameter_ty, receiver_value_ty, addressed_receiver, has_no_destructor}` (crate `mojito-checked`, `declarations.rs`); MIR re-exports `Declarations` as `mir::MirDeclarations` and types a body's receiver and collectors through `mir::BodySignature` (`mir/signature.rs`) | One table of a program's struct, function, and trait declarations, its package's attached and decoded on first lookup, which the MIR lowering, the dialects, the elaborator, and the backends read: a struct's fields, register-passability, and lifecycle members, whether a copy or drop runs code, a call's requirement, and a body's `Signature` (`Signature::param_ty_with` types the receiver and collectors by the body's entry: a MIR body's entry slots, or a function op's entry-block arguments). It sits below `mojito-mir` and `mojito-dialect` alike, as upstream's passes read the module's own declarations. |
| MIR text | `mir::text::{disassemble, disassemble_functions, parse_artifact, verify_artifact, load_artifact, ParsedArtifact, ArtifactSourceMap, ArtifactReport}` | Canonical MIR serialization (inspection and the package format's bodies), and the reader of artifact format 1 (`docs/mir-text-format.md`): source-located parsing and the parse-then-verify loading gate that maps canonical `mir::verify` findings to artifact spans. Nothing writes a format 1 artifact since R3285. |
| Verify | `mir::verify::{verify, verify_concrete, verify_function_in, concrete_function_findings}`; `mir::{stray_registers, StrayRegisters, retire_unnamed_registers, register_bound, trim_registers}` (`mir/ir.rs`; `verify_register_tables` in `verify/registers.rs` rejects a span on a register nothing defines and a type on one nothing defines or reads, through the same `stray_registers` walk `retire_unnamed_registers` retires by, as MLIR erases a value's location and type with its op; every seam retires them: the end of MIR lowering, `lower-lit`, `BodyPass::apply`/`BodiesPass::apply`/`CallGraphPass::apply`; `trim_registers` sets a finished body's `n_regs` to `register_bound`, as a function op's values are numbered, after `lower_lit_artifact`, `pre_elaborate_program`, `run_pipeline`, and `lower_memory`; `load_artifact` retires an artifact older than MIR 1.281 before verifying); `mir::{Signature, MirDeclarations::signature, body_slot_ty, entry_parameter_ty, signature_findings}` (`mir/signature.rs`; a body's signature is its declaration's, the receiver and collectors typed by their entry registers or slots, an undeclared body taking nothing, returning `None`, and never raising; `verify_signature` in `verify/signature.rs` refuses a declared body whose slots are not its declaration's or whose receiver or collector its entry does not type, and an undeclared body that takes parameters; the dialect's import and export refuse by the same findings; the dialects' `symbol_uses::SymbolUses` walks a body's ops, values, and declaration); `types::nested_placeholder` (the nested half of `verify_application`'s unbound-origin rule, which `placeholder_kind` judges at the top level; an undecided binder, its own declaration reference, is the scope rule's); `mir::{instruction_slots, for_each_instruction_slot_mut, instruction_regions, instruction_regions_mut}` | `verify/structure.rs` checks the structured region ops (`MirInstr::{If, Loop, ComptimeIf, ComptimeFor, Match}`, `MirElif`, `LoopLabel`) and their region terminators (`MatchNext`/`MatchComplete` inside a `match` case) in every mode, and a region is one block by its type, the body included (`MirFunction::body`, `Box<MirBlock>` in a region op, `MirBlock` in a `MirElif`/`MirCase` and a `comptime if` arm, so `instruction_regions{,_mut}` return blocks), as upstream's `hlcf` regions are `SizedRegion<1>`, and a finding names its function without a block (`MIR function 'f': …`), the text reader rejecting a block list of any other length; `verify_slot_ends` walks a body only when it ends a slot or holds an owned register. `verify_register_destroys` (`verify/drops.rs`) rejects a named `drop.reg` or a `deinit`-receiver call of a memory-only register, exempting a receiver a forwarding `var.use` defines. `verify_concrete` is the mode for elaborated MIR: `verify` plus the rules of `verify/concrete.rs`, which reject symbolic types, compile-time parameters, layout queries, any compile-time argument slot, and a reference slot read as its handle (a whole-root `LoadPlace` typed as the handle, or a `UseVar` copy) (the elaborator leaves a concrete call none, as Mojo's concrete call has no parameter list); `verify/scope.rs` is the parametric mode's binder-scope and kind rule for every type a body names (`docs/notes/param-expr-attributes.md` §Register types), a call's contract declarations held to its callee's scope; both modes read every instruction's sites through `mir::visit::TypeVisitor` (`ScopeCx`, `ConcreteCx`), naming each finding's role by the instruction's `Family`; `concrete_function_findings` is the same rules for one body, which the elaborator asks of each instance it builds (`Specializer::check_instance`, over `ensure_concrete_function`), accepting its runtime region ops. `verify` is semantic verification of typed MIR: register/place types, concrete and inline abstract call contracts, variadic ABI conventions, structured shape, effects, reference capabilities, loans, and interior origins. `verify/instr.rs` owns `verify_instruction`: the place and register checks every instruction gets, then a dispatch on the instruction's family over one `InstrCx`. Each family's checks sit with the rules they use: loans and interior invalidation in `loans.rs`, subscripts in `subscripts.rs` (a subscript naming an accessor is rejected, since lowering names it as its accessor's call; a storage `index.get` is checked against its intrinsic), calls in `calls.rs` (whose `verify_application` requires a `call`, `call.method`, bound call, or checker-instantiated `call.indirect` to carry one compile-time argument per binder its callee declares, and a call naming an instance to carry none; the checker's side of it is `Checker::record_display_application` for a display's construction, `CheckedCallContract::instantiated_args` for a selected method call or subscript, `Checker::tuple_unpack_plan` for a destructuring's element read, and `mir::lower_copies_and_moves`' `applied` argument for copies and moves), and references, value construction, private storage, SIMD, and raise/`try` effects in `instr.rs`. A literal materialization whose source the target cannot take is rejected only where `RegionContext::judged_per_instance` is false: inside a `comptime if` arm or after a `comptime assert`, as `inline-parametric` splices it, the elaborator judges it per instance, as the pin judges its constrained literal `__init__`. A rebind is never judged here: the elaborator judges every one per instance (`native::mono`'s `discharge_rebinds`), as the pin judges `kgen.rebind`. `verify/drops.rs` (`verify_slot_ends`) is the one dataflow rule, upstream's `UninitializedValueScan` applied to destroys: a must-analysis of slots held on every path (parameters held at entry, a `var.declare` emptying a slot, an end or a consumed iteration source ending one), over the function's structured body as upstream's `CheckLifetimes` walks it (an `if` or `match` joining its arms, a loop iterated to a fixpoint with its break set as live-out, region exits resolved through `RegionFrame`/`region_exit`, a labeled raise to its `try`'s body frame, each op's non-reporting flow memoized), reporting a `drop.var` or `var.consume` of a slot some path reaching it does not hold, and, tracking the fields and tuple elements a `place.move`, `drop.place`, `deinit` receiver call, or `move` capture ended (joined by union, refilled by a write naming them, as upstream's `ValueSet`), a `drop.var`, `drop.place`, or `deinit` receiver call destroying an ended part, so every drop's slot state is static and no backend guards it with a flag or a partial-value test, and, keeping the owned registers some path has ended (joined by union, started again at each definition and region argument), an owned register ended twice or read after some path ended it, as `CheckLifetimes` rejects a use of a consumed owned SSA value; `mir::RegisterEnds` (`mir/register_ends.rs`, over `mir::owned_result_regs` and `mojito_ir::call_contract::{owned_register, owned_convention, callable_contract}`, an argument bound through `ParameterContract::{bind_arguments, takes}`, which the dialects' `check_lifetimes::register_ends` reads too) is that rule's classification, built once per function: which registers hold an owned value (`RegisterEnds::owned_registers`, which drop elaboration numbers and Pliron's `mark_temp` skips; a borrowed pack over a shallow read, a compile-time argument a call passes, a compile-time-only value, and a thin function value are not one), and which operands each instruction (`RegisterEnds::consumed`) and terminator (`RegisterEnds::consumed_by`) take ownership of, as each call's conventions say (a `call.method`'s recorded `receiver_convention`), binding arguments through `mir::{CallArguments, BoundArgument}` and `mojito_ir::call_contract::{ParameterContract, ArgumentBinding}`, and the callee `mojito_ir::call_contract::Callee` resolves (`Callee::direct`, a declared function; `Callee::resolve`, a declaration or a bound's requirement, over the call's recorded `refined_bound` (`MirRefinedBound` on a `call.method` or `binary`, `MirSubscriptCall::refined_bound`) else `mojito_ir::call_contract::receiver_ty`'s type-parameter bounds), the one binder and resolver drop elaboration's register-loan facts read too (`check_lifetimes/register_loans.rs`); `verify/places.rs` requires a `try.raise` to name an enclosing `try` body with a handler (`RegionContext::raise_target`) and an `error_return` to sit in a raising function; `mir::instruction_slots` is the slot inventory it revives by. |
| Core MIR | `mir::core::{CORE_OPS, core_op, Effects, EffectRule, Typing, Evaluator}` (crate `mojito-ir`, `effects.rs`, re-exported by `mir::core`, which the dialects' `MemoryEffectsInterface` reads without MIR), `mir::core::{instruction_row, effects}` (`crates/mojito-mir/src/mir/core.rs`, over a MIR instruction) | The ops concrete MIR may hold, one row each (mnemonic, upstream op, effects, `Effects::ALLOCATES` for `pop.stack_allocation` as MLIR's `MemAlloc`, and for `pop.stack_alloc.lifetime.start` on each allocation it names, `Effects::FREES` for `pop.stack_alloc.lifetime.end` on each allocation it names as its `MemFree`, none for a marker naming none, which is then trivially dead as upstream's `getEffects` makes it (`EffectRule::Markers`), operand typing, and for a pure lane op the `mojito_types::mlir` evaluator computing its lanes, which the dialects' folds (`mir::fold`) and the VM both call). `verify/concrete.rs::require_core` refuses an op with no row (`instruction_row`), and the VM loads one as `Op::Unsupported`. `cse::free_of_effects` and `hoist-trivial-invariants`' speculatability test read `effects`; `docs/core-mir-plan.md` is the staged plan that closed the core. |
| The ops' values | crate `mojito-ir`: `value::{Reg, Const, FuncRef, MirParamArg, witness_arguments, MirWitness, MirRefinedBound, MirResultAdapter, MirIntrinsicSubscript (the storage a subscript no accessor serves reads, by `of`), Raises, ErrorSlot}`, `place::{MirPlace (its `rebound` step, shared by the MIR lowering and the emitter), Proj, OwnedStep, UseMode, MirLoan, MirInteriorOrigin, MirClosureCapture, MirCaptureAccess, LoopLabel, TryLabel}`, `location::{SourcePoint, MirLoc, InlinedAt, SpanTable, inline_frames, unknown_source_location}`, and `effects` (the core rows), each re-exported at its `mir::` path | What a MIR instruction and a dialect op both hold, below `mojito-mir` and `mojito-dialect`, so the dialects name them through `mojito_ir` alone. |
| Shared pass rules | crate `mojito-ir`: `call_bindings::{passes_receiver, lends_parameter_immutably, call_operand_parameters, signature_operand_parameters, by_address_parameter, by_address_receiver, parameter_bindings_of, ParameterBinding, loaded_call_operands, spilled_call_operands, owned_operand_positions, addressed_operand, Callees, Contract, BoundCall, OperandBinding, reads_receiver_by_value, receiver_by_address, lends_receiver_immutably, lends_receiver, lends_argument, chain_link_sides, LinkSides, chain_link_binding, chain_operand_binding}`, `type_facts::{types_compatible, types_agree, rebound_types, accessible_as, atomic_holds, erased_instance_of, is_untranslatable, integer_constant, llvm_index_finding}`, `fold`, `scalar_truth`, `inline_cost::{FreshSplice, fresh_splice, SymbolicReads}`, `splice`, `instantiation::{Instantiation, binding_of, call_owner, owner_instance}`, `aggregate_parts`, `read_only_memory`, `pack_spreads`, `memory_rules::{entry_rebinding, field_index, index_constant, projections_agree, spreads_open_pack}`, `parameter_rules::{has_parameters, RecursiveCall, is_view_cast, argument_candidates, declaration_without_arguments, removed_call_operands}`, `struct_reads::{StructReads, LIFECYCLE_MEMBERS}`, `symbol_table::SymbolTable`, `call_order::{bottom_up, BottomUp}`, `call_contract::{method_witness, calls_bound_callee}` (the witness a method call through a trait bound calls, which `mir::call_witnesses`, the dialects' `method_calls::method_call_witness`, and the emitter's `witness_target` read), `call_contract::{index_parameter, IndexParameter}` (the expression a subscript's compile-time index denotes, which the lowering's `record_index_parameter` and the emitter's `subscript_call` read), `call_shape::{CallShape, ShapedCallee, resolve_callee, requirement_member, place_operands, Unplaced, subscript_keyword_names}` (what a call binds its written arguments against and where each goes, which the argument fill's `place_positionally` and the emitter share), `call_defaults::{DefaultBindings, Omitted, OmittedDefault, PassedArgument, omitted_arguments, passes_positionally, omits_any, bindings_of, passed_bindings, requirement_self_bindings, close_parameter_type, literal_type, literal_constant, constructed_arguments}` (what each argument a call leaves out takes and the bindings its default closes over, which the argument fill and the emitter's `defaults.rs` share), `collectors::{CollectedOperands, Bound, CollectorKind, collector_type, element_lit_ref_type, element_origin, list_array_type, array_lit_ref_type, list_constructor_args, Concatenation, Segment, pack_value_type, converted_pack_type, kept_order, keyword_collector_type, collected_keywords}` (which operands a `*args` collector takes, its type and kind, the segments of a concatenated pack, the type of a pack's references and of an owned pack rebuilt for its callee, each element reference's type, the array a list's constructor takes and that constructor's arguments, and the order its borrowed places are kept live after the call, which the fill's `variadics.rs` and the emitter's `collectors.rs` share), each re-exported at its `mir::` path | The rules of calls, the inliners, instantiation, folds, memory lowering, and unused parameters and arguments that the dialects' passes and MIR's both read, over declarations, types, and constants alone, so the dialects reach none of them through `mojito-mir`. `construction::{initializer_construction, copy_construction, InitializerConstruction, TypeConstructionError}` decides what an initializer witness call constructs, and `parameter_reads::{ParameterReads, LiftedBodies, drop_arguments, drop_receiver_arguments}` which compile-time parameters a serialized value or a type reads and which lifted bodies it names. A dialect pass builds and reads no MIR instruction: it reads an op's attributes as the values they hold through `attr_type_walker::{AttrPart, attribute_parts}` (crate `mojito-dialect`, private), upstream's `AttrTypeWalker`. |
| Lowered memory ops (`pop.stack_allocation`, its `pop.stack_alloc.lifetime.start`/`.end` markers, `kgen.struct.gep`, `pop.load`, `pop.store`, `pop.variant.bitcast`, `pop.variant.discr_gep`) | `MirInstr::{StackAllocation, StackAllocLifetimeStart, StackAllocLifetimeEnd, StructGep, PopLoad, PopStore, VariantBitcast, VariantDiscrGep}` and `mir::{lifetime_marker_values, erase_lifetime_markers}` (`mir/ir.rs`, a marker's allocations, their erasure with an allocation a pass removes along with each marker that removal empties, and `mem-2-reg`'s removal of promoted operands, upstream's `eraseOperands`, which keeps an emptied marker for `canonicalize`); `verify_lifetime_markers` (`mir/verify/lowered.rs`, each operand an allocation, none repeated); `MirDeclarations::struct_gep_fields` (`mir.rs`, the fields a struct GEP indexes); `types::{IndexAttr, FieldIndex, VariantIndex}` (`mojito-types/types.rs`, a GEP's or bitcast's index, a template's a parameter the elaborator closes: `close_field_index` and `close_variant_index` in `mono/substitute.rs`, through `TypeVisitor::{visit_field_index, visit_variant_index}`); `verify_lowered_memory` (`mir/verify/instr.rs`) | Upstream's ops after `LowerLIT`, M1 of `docs/memory-lowering-plan.md`: core rows with effects (`mir/core.rs`), text (schema 1.262), the VM's `Op::StackAllocation`/`Op::Gep` and `RefRead`/`RefWrite` (`machine/load.rs`, `machine/access.rs`), and Pliron's `kgen_to_llvm/lower_pop_to_llvm/memory.rs` and `kgen_to_llvm/lower_kgen_to_llvm/aggregates.rs` (`struct_gep`). `lower-memory` emits them; `tests/lowered_memory/mod.rs` also splices them into a program both backends run. |
| `lower-memory` | `mir::{lower_memory, lower_functions_memory, spill_to_allocation, pass_result_slots, entry_rebinding, EntryRebinding, entry_parameter_bindings_of, LoweredMir, ErrorSlot, ParameterBinding, parameter_bindings, parameter_bindings_of, passes_result_slot}` (`mir/lower_memory.rs`, `mir/ir.rs`, `mir/call_addresses.rs`); an initializer's `out self` as its result, `mir::{out_self_slot, returns_out_self, upgrade_initializer_results}` (`mir/out_results.rs`) over `FunctionDeclaration::byref_result` and `SlotParameter::Result` (`mojito-checked/declaration.rs`) and `Signature::{result_slot, byref_result}` and `Declarations::declares_register_passable` (`mojito-checked/declarations.rs`); `MirFunction::{is_lowered, is_lowered_only}` (`mir/ir.rs`); `mir::verify::verify_lowered` (`mir/verify/lowered.rs`) | M2 and M6 of `docs/memory-lowering-plan.md`: the first pass of both concrete pipelines (`LOWER_MEMORY`, a `BodiesPass` running `lower_functions_memory`, which lowers each body `is_lowered_only` does not answer); the elaborator's `kgen.func` ops arrive lowered, so `finish_concrete` runs only the passes after it. Before the pre-elaboration pipeline, as upstream runs it after `LowerLIT`, `lower-lit`'s type phase lowers each body, at both seams on the dialects (`dialect::transforms::lower_lit_types`, R3371); no corpus body keeps its slots past it, and the pipeline's passes have only their lowered forms; the callee half of the dialects' `lower-arg-conventions` (upstream's `lowerFuncOp`, `mojito_dialect::transforms::lower_arg_conventions`) rebinds an instance's entry registers its concrete types pass differently by `entry_rebinding` (`EntryRebinding::{Store, Load}`, upstream's `applyPointerTransform` and `applyValueTransform`), retyping the function by `kgen::ops::FuncOp::retype_arguments`, and what the elaborator adds to an instance of a lowered body is lowered ops (`mir::variadics::FrameTables::lowered`, through `spill_to_allocation`), so it fails an instance of a lowered body that keeps a slot. Each slot becomes a `pop.stack_allocation` (at its one `var.declare` when every use follows it there, else at the entry), each place a `kgen.struct.gep`/`array.gep`/`pop.offset`/`pop.variant.bitcast` chain, each slot, place, or reference access a `pop.load`/`pop.store`, each parameter an entry register (`MirFunction::entry_regs`), each error slot its allocation's address (`ErrorSlot::Address`), and each closure capture an address (`closure.make`'s `captured`). An access it cannot address becomes `unsupported`. `LoweredMir::verified` admits only what `verify_lowered` passes. Pliron's `lower-kgen-to-llvm` (`kgen_to_llvm/lower_kgen_to_llvm.rs`) binds the readers of each entry argument to the value its `parameter_bindings` binding gives (`convert_entry`), and a raising return copies the function's error slot into its outcome (`error_slot`, `convert_error_return`). `types::lit_lowered_type` (`mojito-types/src/types.rs`) is the type `LowerLIT` gives a value, which decides where `lower-memory` bitcasts an address, which loads and stores `verify_lowered_memory` admits, and which accesses `mem-2-reg` and `sroa` read as their allocation's. `lower_memory` lowers a concrete program exported from the elaborator's output for the concrete dialect round trip (`round_trip_concrete`), and `lower_functions_memory` is the same lowering over any program's functions, unverified, which no registered pass runs; `opt` verifies a program every body of which `MirFunction::is_lowered` answers with `verify_lowered` too. The inliners splice a callee with `transforms::inlining_utils`, binding each entry register as `parameter_bindings` passes its parameter, and `lower-arg-conventions` loads a lowered body's operands with `pop.load` (`loaded_call_operands`). A lowered direct call of an initializer that keeps its result in memory (`passes_result_slot`: its struct does not declare `RegisterPassable`, or it raises) passes its `byref_result` slot as `MirInstr::Call::result`, its `dest` the call's `None` and the value loaded after it, past its error region (`pass_result_slots`, run at the end of `lower_function`, after the copies and moves are called in `lower-lit` and `inline-parametric`, and over every instance and compile-time fragment the elaborator emits, which also promotes a slot back to a returned value where the instance's callee returns one, as `LowerArgConventions` rewrites a call site); the VM, Pliron, and the inliner bind the callee's `out self` to that slot, and the elaborator infers the initializer's instance from the slot's element (`Specializer::infer_call`) (R3084). |
| MIR visitor | `mir::visit::{TypeVisitor, MutTypeVisitor, TySite, ParamArgSite, ParamDeclSite, walk_function, walk_blocks, walk_instruction, walk_place, walk_function_mut, walk_blocks_mut, walk_instruction_mut, walk_place_mut}` | The one exhaustive inventory of every site of a body that holds a type or names a compile-time parameter, expanded once read-only (`TypeVisitor`, as MLIR's `AttrTypeWalker`) and once mutating (`MutTypeVisitor`, as its `AttrTypeReplacer`) by the `type_visitor!` macro, as MLIR derives both from one sub-element declaration: the function's type tables, every instruction's types, places, variant indices, lane masks, bracket arguments, contracts, constants, and parameter references, each region after its instruction, the `comptime if` conditions, `comptime for` binders and sequences, and `comptime assert` values. It matches every `MirInstr` variant by name; a terminator names no site. `inline-parametric`'s `Instantiation` is one mutating implementor; the verifier's scope and concrete modes are read-only ones. |
| `lower-semantic-cf` | `dialect::transforms::lower_semantic_cf::{lower_semantic_cf, LowerSemanticCfPass, PASS_NAME}` (`crates/mojito-dialect/src/transforms/lower_semantic_cf.rs`), upstream's `LowerSemanticCF`'s `lowerTryFinally`: each `lit.try`'s `finally` (`lit::ops::TryOp::{has_finally, has_trivial_finally}`) copied before every exit of its other parts, later copies named past the function's last register (`export::ops_defined_values`, `dialect::rename_error_slots`, which the elaborator's `unroll.rs` shares). It runs at the head of every seam importing the MIR lowering's bodies: `check_lifetimes::check_program`, `pre_elaboration::{lower_lit_pipeline, lower_artifact_module}`; golden cases under `tests/dialect_passes/lower-semantic-cf/`. |
| Ownership | `dialect::transforms::check_lifetimes::{check_program, check_module}` (the compile's check, in `Compiler::compile_importing`; `mojito::check_ownership` for unchecked callers); the shared lattice `mojito_ir::move_lattice::{Own, Key, Node, join_node, join_states, keys_overlap, place_path, place_display, field_needs_drop, may_alias_owned_storage, owns_droppable_storage}` and the loan lattice `mojito_ir::loan_lattice::{LoanAccess, CalleeRefParams, LoanPlace, Loan, Lends, LoanGenerationState, join_loan_generation_states, places_overlap, reaching_loans, reborrow_conflict, access_conflict, loan_conflict, convention_access, receiver_access}` and the interior lattice `mojito_ir::interior_lattice::{InteriorState, InteriorGeneration, InteriorGenerations, interior_origin_invalidated_by, interior_origin_display, first_use_per_reference}` (crate `mojito-ir`, below MIR and the dialects, which both read them) | Move/init, interior-origin, and loan validation over the `kgen.generator` ops the parametric import makes of the MIR lowering's output: per function in module order, the lifetime scan, moves and interior origins in one walk, as upstream's `TrackedAndInteriorLiveness`, then the check of loans (`check-lifetimes` below). A call into an imported package reads the callee's declaration, or its `ref_params` mask from the package's function table on lookup (`PackageDeclarations::ref_param`). No ownership check runs on MIR. |
| `check-lifetimes` | `dialect::transforms::check_lifetimes::{LifetimeCheck, check_program, check_module, elaborate_drops, MODULE_INITIALIZER}` (`LifetimeCheck::check_function`, `LifetimeCheck::check_loans`, `LifetimeCheck::owned_values`); `check_lifetimes/region_walk.rs` (`walk_forward`, `ForwardScan`, `ForwardObserver`, `Flow`; `walk_backward`, `BackwardScan`, `BackwardRecorder`, `BackWalk`); `check_lifetimes/facts.rs` (`MoveFacts`, and `Slots` and `Body`, which the interior and loan readers share); `check_lifetimes/interior.rs` (`InteriorFacts`); `check_lifetimes/moves.rs` (`check_lifetimes`, `check_module_scope_refills`, `LifetimeState`); `check_lifetimes/loans.rs` (`LoanFacts`, `check_loans`, `ReferenceLiveness`, `LoanScan`); `check_lifetimes/register_ends.rs` (`RegisterEnds`, and `owned_results_of`, which results of an op own a value, which the emitter's collector reads too) and `check_lifetimes/values.rs` (`DropValues`), drop elaboration's owned values and layout read off the ops (`Body::owned_path`); `LifetimeCheck::insert_destructors` with `check_lifetimes/destructors.rs` (`plan`, `DropLiveness`, `ExitDemands`, `DropPlan`; region_walk's `BackwardScan::{terminate, enter, loop_entry, op_defines, op_uses, region_args}` and `BackwardRecorder::block` with `BlockLiveness`) and `check_lifetimes/destructors/splice.rs` (`Splice`, `BlockReplay`, `Edits`, `apply`, and `Placed`, `Kill`, whose `Kill::Stored` copies a write's own steps before the old value's `mojito.destroy`), with the deaths at the writes the walk does not follow before it (`check_lifetimes/destructors/stores.rs`, `plan`, `apply`, `StoreDrops`, `Stores::in_place_initializer`, replayed by `moves.rs`'s `observe_move_states` over `MoveFacts` read as `facts::Reading::Replay`) and the deaths of a partly built receiver after it (`check_lifetimes/destructors/receiver.rs`, `plan`, `apply`, `ReceiverDrops`), both deciding by `mojito_ir::destructor_rules` (`entry_states`, `receiver_entry`, `receiver_fields`, `receiver_end`, `ReceiverEnd`, `overwrites_initialized`, `overwrites_through_reference`, `refills_maybe_moved`, `droppable_store`, `owns_its_bits`, `INITIALIZER_OPERAND_DEPTH`); upstream's `DestructorInsertion`, over each op's accesses (`check_lifetimes/register_loans/accesses.rs`, `OpAccesses`, `DropFacts::{stands, accesses}`), the import's `import::place_reference` building a dying part's steps; `LifetimeCheck::optimize_copy_destroys` with `check_lifetimes/copy_destroys.rs` (`plan`, `apply`, `CopyDestroys`), upstream's `optimizeCopyDestroys` over the insertion's output, deciding by `destructor_rules::{copy_elidable, is_copy_initializer, is_call_result_slot}`, reading `Body::{moved_slots, defined_slot}` (shared with `register_loans`), and setting a lent load's origin with `location::{with_origin, set_result_origin}`; `LifetimeCheck::emit_destructor_calls` with `check_lifetimes/destructor_calls.rs` (`emit`, `refine_packs`, `spill_register_deaths`, `call_destructors`, `death_spans`), upstream's `emitDestructorCall` over copy elision's output, refining by `mojito_mir::mir::{pack_deaths, PackDeath}`, typing a death's reference by `mojito_ir::consumed_place_handle`, naming by `mojito::lifecycle::{set_destructor, clear_destructor}`, calling through `transforms::lifecycle_calls::{lower_drop, lower_destroy_death}`, and numbering its values from the caller's count (`PatternRewriter::{numbered_from, define_spanned}`); `LifetimeCheck::lower_copies_and_moves` with `check_lifetimes/constructor_calls.rs` (`lower`, `name`, `plan`, `apply`, `Planner`, `Site`), constructor naming and the lowering of copies and moves to their constructors' calls over the destructor calls' output, naming by `mojito_ir::lifecycle_rules::use_constructor_member`, `mojito::variant::{set_constructor, clear_constructor}`, and `transforms::spliced_lifecycles::name_constructors`, judging each site by `mojito_mir::mir::{constructor_call_arguments, mir_place_handle_ty, place_holds_reference, place_value_ty}` and the slot ops' effects (`effects::op_effects`), and calling through `transforms::lifecycle_calls::{lifecycle_member, lower_copy, lower_move}` | Upstream's `CheckLifetimes`, the only ownership check and drop elaboration, its move/init and interior-origin scan in one walk (`LifetimeState`, upstream's `TrackedAndInteriorLiveness`), and the check of loans of places over the parametric import's `kgen.generator` module of the MIR lowering's output: the forward walk keys a frame by the node `parent_node` names and a raise's by `matching_try`, and the backward walk is `DestructorInsertion`'s shape over the same frames; `MoveFacts` reads each op's uses and effects once, its place as the key path of its steps; `InteriorFacts` reads a body's interior generations and each op's reference reads and transfers once, only for a body installing one; `LoanFacts` reads each op's loan accesses, generation, uses, and definition once, a marker keyed by its result's register; the slot table is `export::slot_values` (shared with the export and `lower_lit_types`), and a `deinit` receiver and a by-address call operand are `transforms::callees::{deinit_receiver, passed_by_address}` (shared with `lower_lit_types`). |
| Drops | `dialect::transforms::check_lifetimes::elaborate_drops` (both seams, in `pre_elaboration::lower_lit_pipeline`; the pass `check_lifetimes::{CheckLifetimesPass, PASS_NAME}`, `mojito opt`'s `check-lifetimes`, runs `check_module` before it, golden cases under `tests/dialect_passes/check-lifetimes/`) over `LifetimeCheck::{insert_destructors, optimize_copy_destroys, emit_destructor_calls, lower_copies_and_moves}` (`check-lifetimes` above); its layout `mojito_ir::value_set` (`ValueSet`, upstream's `ValueSet`, laid out from a reader's `StoredParts` and `RootRules`, with `droppable_root`, `mojito_ir::slots::out_self_slot_of`, `DenseSet`, `ValueRef`, `ValueDeath`) and its rules `mojito_ir::{destructor_rules, register_loan_lattice}`, `mojito_ir::pack_deaths::{pack_deaths, PackDeath}` with `mojito_ir::slots::owned_pack_slot`, `mojito_ir::consumed_place_handle` (`place.rs`), `mojito_ir::lifecycle_rules::{use_constructor_member, constructor_call_arguments, constructs_from_one_value, forwards_trivially, LifecycleSite, relocated_types}` (crate `mojito-ir`, which `mojito_mir::mir` re-exports), `MirDeclarations::destructor`; the MIR lowering names each copy's and move's constructor and each storage destroy's destructor as it lowers (`mir::{name_constructors, name_teardown_destructors}`); `mir::{lower_pointer_consumes, destroy_witness_call, fold_destroy_witnesses}` (`mir/pointer_consumes.rs`) over `mojito_ir::consumes::{ConsumeJudge, destroy_lowering, DestroyLowering, destroy_witness, is_destroy_witness, untracked_reference_ty}`; `mir::{destroy_storage_by_parts, DropParts}` (`mir/by_type_drops.rs`) and `mir::{copy_storage_by_parts, CopyParts}` (`mir/by_type_copies.rs`), run by `Specializer::{expand_storage_destroys, expand_storage_copies}`; `mir::destroyed_structs`, `lifecycle_rules::{relocated_types, close_over_fields, Relocated, Destroyed}` (crate `mojito-ir`); `mir::{RegionFrame, region_exit}` (`mir/ir.rs`) | Each owned value's death, a `mojito.destroy` of a slot or part or a `mojito.drop_reg` of a register, is placed after its last use over the structured body, upstream's `DestructorInsertion`, with the old value's death before each write the walk does not follow and a partly built `out self`'s fields' deaths at a raise; a dying copy becomes its source's move, forwarding, or loan; each death names its type's `__deinit__` and becomes that destructor's call taking its `deinit self`, a pack's death refined per element and a dying memory-only register spilled to a `$drop_r<N>` slot; each copy and move names its constructor and is lowered to its call. The module initializer gets the deaths at its writes, the destructor calls, and the lowering of its copies and moves alone. The elaborator respells a lifecycle call to its instance (`Instantiation::lower_lifecycle`), writes each destroy still naming none as the named drops of its parts (`destroy_storage_by_parts`), and each `Variant` storage copy naming none as a `variant.is` switch of `variant.copy`s (`copy_storage_by_parts`), so concrete MIR holds no drop and neither backend runs one; a `pointer.take` or `pointer.destroy`, upstream's `lit.load.consume`, is lowered by `lower-lit` (`destroy_lowering`; the elaborator's `lower_pointer_consumes` on an instance), one it cannot call becoming the call of `Deinitable.__deinit__`'s witness, which each instance folds. Re-verified before execution. |
| `lower-lit` | `mir::{truth_lowering, TruthLowering, zero_literal}` (crate `mojito-ir`, `scalar_truth.rs`), `mir::{destroy_witness, untracked_reference_ty}` (`mir/pointer_consumes.rs`); `dialect::transforms::lower_lit_ops::{lower_lit_ops, lower_function_ops}` (`crates/mojito-dialect/src/transforms/lower_lit_ops.rs`), `dialect::transforms::lower_lit_types::{lower_lit_types, lower_function_types, function_bindings, module_functions}` (`transforms/lower_lit_types.rs`), `dialect::transforms::lower_lit::{lower_lit, LowerLitPass, PASS_NAME}` (`transforms/lower_lit.rs`), `dialect::transforms::pre_elaboration::lower_lit_pipeline`, `dialect::transforms::callees::witness_signature` | Upstream's `LowerLIT` in two phases, as `lowerLITOps` runs before `lowerLITTypes`. `lower_lit_ops` erases a body's lifetime-only markers, calls a drop still naming its destructor, lowers each consuming pointer load at index 0, each truth test, and each reference pack; `lower_lit_types` lowers memory, calls the destroys that writes, and calls or forwards each copy and move. `exec` lowers an artifact's unlowered bodies with the dialects' copy (`pre_elaboration::lower_artifact_module`, or `lower_lit_artifact` over MIR text, which imports the whole artifact keeping its slots first), as a compile's seams lower theirs. The dialects' copy of the op phase runs over a module the parametric import made, one walk per step in MIR's order, naming each value it makes after a fresh register in MIR's minting order, so it exports to MIR's text; its unit tests pin the printed module (`transforms::lower_lit_ops::tests`, goldens in `transforms/lower_lit_ops/expected/`), and the cases under `tests/dialect_passes/lower-lit/` pin the whole pass. The dialects' copy of the type phase lowers each slot to a `pop.stack_allocation` placed as MIR's census places it, each parameter slot to an entry argument, each access to a `pop.load` or `pop.store`, each place's steps to the GEPs, offsets, variant bitcasts, and rebinds MIR's `place_address` writes (`transforms/lower_lit_types/places.rs`, reading `mojito_ir::memory_rules::{field_index, index_constant, spreads_open_pack}`), each reference made of a place, each access through a reference or an address, each place reached through a reference binding or a by-address parameter (the binding's recorded prefix read with `mojito_ir::memory_rules::projections_agree`), each error slot that is a variable, and the lifetime end after a call consuming a slot as its `deinit` receiver (`mojito::memory::passes_address_at` reading a by-address operand), and each destroy, copy, and move as MIR's does, reading each place as MIR names it (`export::chain_place`) and exporting to MIR's text for every drop-elaborated body of the corpus; its unit tests pin the printed module (`transforms::lower_lit_types::tests`, goldens in `transforms/lower_lit_types/expected/`). Both seams run it (`lower_lit_pipeline`, upstream's `buildLowerLITPipeline`) on the module the parametric import made of the MIR lowering's bodies, after their drop elaboration and before the pre-elaboration pipeline runs on it (R3371, R3275). The decisions it shares with the elaborator are MIR's: `destroy_lowering`, `truth_lowering`, `untracked_reference_ty`, `destroy_witness`. |
| Pre-elaboration pipeline | The program seam: `dialect::transforms::pre_elaboration::{PIPELINE, PreElaborationPass, PipelineInputs, PackageInputs, run_pipeline}` (`crates/mojito-dialect/src/transforms/pre_elaboration.rs`), which `CompiledProgram::elaborated_mir` runs over the program's `kgen.generator` ops once `lower_lit_pipeline` lowered them (the private `CompiledProgram::{pre_elaborate_generators, lit_lowered_module, dropped_mir}`; `lit_lowered_mir` exports that lowered module, the elaborator's input with the pipeline off), its call-graph passes reading package callees across a `PackageSeam` keyed by `dialect::transforms::pre_elaboration::package_successors`. The package seam: the root's private `package::finish_package_body`, the `BodyFinish` hook, runs `dialect::transforms::pre_elaboration::finish_package_body` on each body as it is first materialized, in a `Context` of its own, its sites placed by `locations::package_locate`, after importing the drop-elaborated body keeping its slots and running `lower_lit_pipeline` on it (a `_REMOVED_ARG` clone, already lowered, imports as it is); with the pipeline off the hook is `package::lower_package_body` (`pre_elaboration::lower_package_body`, `lower-lit` alone), its call-graph passes in package-caller mode (`transforms::callees::SeamCaller::PackageBody`, which `remove_unused_params::RemoveUnusedParamsRun::seed` hands the body's `_REMOVED_ARG` clone from, `PackageCallees::staged_removals` answering a package callee's removals), each `inline-parametric` stage carrying `InlineParametricRun::{fresh_registers, registers}`. No pass runs on MIR since R3275. `PackageBodies::on_cycle` (and, for `inline-parametric`, `PackageBodies::reaches_cycle`) keeps the package seam from finishing a body on a cycle of its bodies' calls, read after drop elaboration and `lower-lit` (`package_successors`), and `PackageBodies::finishing_body` from re-entering one a pass's rewrite closed. The switch picks the hook, and `package::bundled_std_package(pre_elaboration)` imports the package once per setting. |
| Post-elaboration pipeline | `dialect::transforms::finish::{ConcretePipeline, FinishPlan, finish_concrete, run_named}` (`crates/mojito-dialect/src/transforms/finish.rs`; `ConcretePipeline::{Optimizing, Mandatory}` names a pipeline and its `final_body_passes`, every pass after `lower-memory`, which the program's MIR runs before the elaborator imports it, and `ConcretePipeline::plan` is what `finish_concrete` runs over the elaborator's `kgen.func` ops by the names `transforms::pass_named` registers, rooted at the entries and the compilation's exports: the elaborator's symbol passes, `eliminate-duplicate-functions` (which merges each set of functions identical up to the numbering of their registers into its first and redirects the others' references) then `eliminate-dead-symbols`, then the final body passes, then the pipeline's symbol passes; its callers are `compiler::finish_elaborated` (from `CompiledProgram::concrete_mir`, `Compiler::execute_on`, and `artifact::run_artifact`) and `mojito_pliron::kgen_to_llvm::finish_staged`, and the driver's export recounts the elaboration counts (`ElaborationCounts::recount`), dropping the instances it removed. `sccp` clears the in-place flag of a binding whose producer it folds. The elaborator writes a dispatched `copy()` on a receiver the instance makes a built-in as the receiver's read or copy (`native::mono::method_call::copies_builtin_receiver`; `Copyable.copy` is `Self(copy=self)`), so `canonicalize` forwards it. An instance keeps the substituted generic register types, which type a whole-root load of a reference root by its referent, so a receiver read through a `ref` binding folds too; `verify/concrete.rs` rejects a reference slot read as its handle. |
| Execute | `compiler::Compiler::{execute, execute_keeping_output, execute_on}`, `compiler::{Execution, ExecutionFailure, finish_elaborated}`, `backend::Backend::{run_module, load_fragment, evaluate}`, `backend::{VmBackend, ConcreteProgram}`, `artifact::run_artifact` | Production execution (`Compiler::execute_on`, on the configured backend or one the caller gives) elaborates the generators placed for the VM (`CompiledProgram::elaborate_generators_for`, `lowering_detail::{PlacementFor::Interpreter, place_for_interpreter}`), runs the rest of the pipeline over the instances (`finish_elaborated`, over `dialect::transforms::finish::finish_concrete`), and runs the module through `run_module`; `Backend::evaluate` is its CTFE twin, over a `ConcreteProgram` that `load_fragment` loads from a compile-time application's fragment (`ConcreteProgram::loaded_from`). `execute_keeping_output` returns what the compile-time applications wrote (`Execution::compile_time_output`, on a failure too) and the output a failed run wrote, which the CLI prints ahead of the error; a loaded artifact is elaborated the same way first. The VM runs the structured instances as they stand, each frame's `RegionCursor` (`machine/regions.rs`) stepping the region ops the loader laid out (`LoadedProgram::load_module`, `machine/dialect.rs`); only Pliron lowers them. The VM (`machine/`, `docs/vm-memory-plan.md`) runs both at the native layout, the elaborator's compile-time evaluation through `VmBackend::evaluate` (`machine/comptime.rs`). |
| Artifacts | `dialect::artifact::{write_artifact, write_module, read_artifact, read_module, artifact_module, artifact_version, clear_artifact_version, ReadArtifact, ModuleArtifact, ArtifactError, ArtifactVersionAttr, ARTIFACT_VERSION, ATTR_KEY_MOJITO_ARTIFACT_VERSION}` (`crates/mojito-dialect/src/artifact.rs`); `artifact::{run_artifact, ArtifactRunError}` | The artifact format (`docs/artifact-format.md`): `write_artifact` (`CompiledProgram::emit_mir`, `mojito opt`) prints the program's module, its declarations materialized, verified, and carrying `mojito.artifact_version`, once in a fresh context with its given names kept; `write_module` (`CompiledProgram::import_mojo`, `mojito import-mojo`) prints the module of the lowering's bodies so, before `lower-semantic-cf` and `check-lifetimes`, with no version, so `exec` refuses it; `read_artifact` reads it (parse, version, verifiers, export, MIR verifier) or a format 1 MIR text artifact (`load_artifact`). `run_artifact` composes read-then-execute: the reader, then the elaborator from the artifact's entry roots, no package (`native::elaborate::elaborate_module` over the module read, its unlowered bodies lowered in place by `pre_elaboration::lower_artifact_module`; `elaborate` for MIR text), `compiler::finish_elaborated` with `ConcretePipeline::Optimizing`, and `Backend::run_module`, shared by the CLI `exec` subcommand and tests. |

## Cross-Phase Contracts

| Concern | Sole owner | Consumers |
|---|---|---|
| Structural call binding | `call::{match_call_slots, match_fieldwise_slots, ArgSlot, CallSlots}`, `call::{CallLayout, LayoutSlot, LayoutOperands}` (a callee's positional operand layout; `FunctionDeclaration::call_layout`, `TraitRequirement::call_layout`, `FuncTy::call_layout`), `call::{match_parameter_slots, bracket_keywords, CompileTimeParam, ParamMatchError}` (`CompileTimeParam::keyword_only`, recorded by the parser on `TypeParam::keyword_only` and enforced for the checker's `BuiltinParam` lists, `Pointer`'s `address_space`), `call::{unbound_marker, bracket_unbound_slots, Unbound, UnboundSlots}` | Checker call adapters and `mir::fill_omitted_arguments`, which writes each call in its callee's `CallLayout` (`place_positionally`, `CallLayout::place`), reading a call's keyword names from its lowering record (`mir::LoweredCall::keywords`, the names of its trailing operands, which `Flatten::record_keyword_call` and `Flatten::append_keywords` write and `LoweredCall::split_operands` splits back out) and reporting a keyword it cannot place as an invariant error, except a struct-named `S(copy=x)`, whose one operand `constructor_calls::struct_named_copy` makes the struct's copy; no `call`, `call.method`, or `call.indirect` carries a keyword list; below lowering the verifier, ownership (`register_ends::ParameterContract`, `CalleeRefParams`), `inline-parametric`, `remove-unused-params` (`removed_argument_operands`), the elaborator, the VM's call loading (`Loader::decode_call`, `machine/load.rs`), and Pliron's `lower_kgen_to_llvm/calls.rs` bind operand *i* to `CallLayout::slot(i)`, and only a subscript's keyword operands still reach `match_call_slots` (`ir.rs`'s `placed_operands` writes a subscript converted to a call positionally); `match_fieldwise_slots` binds a `@fieldwise_init` construction's keywords to fields for the checker only (R218); MIR keeps the construction's keywords as any call's, and `fill_omitted_arguments` places them by the parameter names of the synthesized `S.__init__` declaration. `match_parameter_slots` binds a compile-time bracket list as Mojo does (positional arguments to the slots that are not infer-only, then keywords by name) for the checker's `bracket_bindings`, `bracket_argument_slots`, and `bound_bracket_origins`, and `bind_parameter_slots` is the same rule per argument (each binding or its mismatch) for the consumers that tolerate an argument binding nothing: the checker's `callable_value_argument` (`checker/origins/subst.rs`) and, over a lowered list whose erased origin arguments bind no declaration, `mir::supplied_parameter_arguments` (`mir/ir.rs`) and `verify_param_arguments` (`mir/verify/subscripts.rs`); `ParamDecl` implements `CompileTimeParam` and records the parser's keyword-only flag (`ParamDecl::is_keyword_only`), which its `CompileTimeParam::keyword_only` does not yet enforce (R1735). `unbound_marker` recognizes a `_` or `...` argument for `partially_bound_generator`, `auto_parameterize`, and `bracket_unbound_slots`, which marks the slots a list leaves unbound for `resolve_partial_use_params`. |
| Parser-to-call marker normalization | `call::{regular_marker_index, effective_keyword_only_index}` | Checker and MIR declaration lowering. |
| Callable identity, overload/dispatch, and native instance names | `symbol::{SignatureKey, VariadicKey, InstanceArg, OverloadSets, OverloadLookup, OverloadFamily, overload_family, CallableLookup, resolve_callable_symbol, resolve_method_symbol, instance_symbol, removed_argument_symbol, canonical_specialization_type, unqualified_instance_name, static_method_symbol, applicable_owner, declaration_owner, declaration_owner_name, owns_binder, qualified_method_symbol, method_of_symbol}`; lifted functions' names `symbol::{lifted_constant_name, lifted_check_name, lifted_default_name, lifted_owner, LiftedOwner}` | Checker, MIR, VM, native monomorphization, symbol tests, and the package build, which places a lifted function in the record of the declaration `lifted_owner` names and refuses one whose owner is no function it packages. The elaborator's callable resolution asks a `CallableLookup` table for an exact name and a base's `$ov$` family rather than taking a candidate list; its `Bodies` answers by name. A receiver-overloaded static (`Tuple.__len__()` beside the instance `__len__`) keys as `static_method_symbol`; an overload that takes no run-time parameter keys its explicit compile-time parameter names (`SignatureKey::with_parameter_names`, `bit_width_of[T: ...]()` beside `bit_width_of[dtype: ...]()`), which the check spells from a typed signature (`overload_support::{callable_lowered_name, method_lowered_name}` over `function_parts_symbol` and `method_parts_symbol`) for a declaration and a call alike; a minted Tuple instance spells bare in overload keys and with its elements in instance names (`KeyMode`). An instance's arguments leave out each parameter its template's body removed (`MirFunction::removed_params`), and such a template's instance is always spelled by `instance_symbol`, `f$mono` when no argument is left. An `instance_symbol` whose argument spelling passes 96 characters names its arguments by a SHA-256 digest (`W$mono$H…`), and a nested instance argument spells as its own symbol, so a symbol's length is bounded at any nesting depth. An overloaded module `def`'s symbol is the checker's, spelled once from its typed signature by the key its call spells (`Checker::def_signature`, `overload_support::callable_lowered_name`; its signature is typed once, its binders owned by the declaration-relative `symbol::declaration_owner`, its position among the module's `def`s of that name, which no lowered symbol spells, and which MIR's and the analysis' own-binder readers match through `symbol::owns_binder`), recorded per declaration (`DeclarationSites::declaration_symbols`, which the seal's `Signatures` reads), and read as `CheckedDef::symbol`. Its compile-time-applicable entry (`comptime_validation::ApplicableFunction`) owns its builtin body's slots under the declaration-relative `symbol::applicable_owner`, and, overloaded, is named by its registration, which publishes the symbol it spelled (`Checker::{publish_def_symbol, publish_method_symbol}`), so an application, which applies a call its check bound, names the symbol MIR declares. An overloaded struct method's symbol is the checker's the same way, its binders owned by `declaration_owner` over its index in its struct (`Checker::method_binder_owner`), spelled once from its registered `MethodSig` (`register_struct_method_signatures`, `overload_support::method_lowered_name`), recorded per `GenericSite::Method`, and read as `CheckedMethod::symbol` and `MethodSig::overload`; an overloaded trait requirement is named from its typed `MethodSig` the same way (`Checker::requirement_signature`), which names its default's member. The lifecycle-constructor name (`lifecycle_name` over a `LifecycleShape`; `lifecycle_method_name` for syntax) takes any `ast::AnnotatedParam`; the seal records each method op's symbol and registered name once (`Seal::structure`, `CheckedMethod::{symbol, registered}`), and every later reader reads the op. The backends run the constructor a call names and resolve none by arity; the elaborator rejects a call naming a struct. |
| Call through a `def(...)` bound | `mir::{bound_call_contract, callable_bound_requirement, inflated_bound_call_contract}` (`mir/bound_calls.rs`, with the lowering-side `bound_call_from_indirect`), `mojito_ir::call_contract::{is_callable_bound, called_bound_requirement}` (which the emitter's `Emitter::value_target` shares), `symbol::{callable_requirement_target, is_callable_contract_dispatch}`, `MirDeclarations::callable_witness` | MIR lowering (`call_through_value`, `emit_indirect_invocation`, the `Variant(init_with=)` factory) emits the bound's `__call__` requirement `MethodCall`; `register_ends::Callee::Contract` binds its arguments for `register_ends`/`register_loans`; `loans.rs` classifies its places and capture accesses; `dialect::transforms::witness_folds::fold_witnesses` and the elaborator's `Instantiation::process_method_call` fold it to a struct's witness or an inflated function type's callee (a function value conforms to no bound: `Checker::callable_bound_argument` rejects one, and `Checker::declared_callable_contract` answers only a declared conformance, `Checker::callable_value_contract` the signature a call of a value binds); `verify/calls.rs` checks it (`verify_bound_call` against the bound, `verify_inflated_bound_call` against an inflated nested callee's signature at the receiver's application, which `inline_parametric` leaves for the elaborator to fold) and rejects a `CallIndirect` through any `def(...)` bound, a generic one included. |
| Inflated function types at a `def(...)` bound | `Checker::{callable_bound_argument, inflate_function_argument}` (`checker/constraints.rs`), `Checker::register_inflated_function` (`checker/statements.rs`), `Checker::{inflated_signature, inflates_to}` (`checker.rs`), `types::{same_generic_callable, canonical_generic_callable}`, `package::SYNTHESIZED_MODULE` and `DeclarationRecords::record_of` (`mojito-checked/src/package.rs`), `DeclarationTable::synthesize` (`checker/declaration_table.rs`), `checked::ImplicitOp::Inflate`, `symbol::{inflated_function_name, is_inflated_function_name, inflated_callee, INFLATED_CALLEE, INFLATED_FUNCTION_CONFORMANCES}`, `inflated_function_declarations` (`mojito-ir/src/declare.rs`) | The checker binds a module function's compile-time reference at a `def(...)` bound to its signature's field-less inflated struct applied to the callee, as upstream's `inflated$<signature>` with `#__CALL__#`; `record_implicit_conversion` records the inflation, the seal wraps the reference in its node, MIR's `implicit_value` (`lower_expr/entry.rs`) lowers it as an empty `MakeStruct`, `declare_program` declares each struct, and `witness_folds::fold_witnesses` makes the requirement call the callee's direct call. A capture-free nested `def` or lambda, generic or not, inflates through `Checker::nested_callable_symbol`, a generic one applied to its enclosing binders with its own left open; `inflated_function_name` digests the signature with its own binders alpha-normalized (`canonical_generic_callable`) and each enclosing binder it names by identity (`types::referenced_binders`) and `inflates_to` accepts a generic signature equal up to them (`same_generic_callable`), so one inflated type serves every such spelling; the bundled package holds each inflated type its library synthesizes as its own record, under no module (`SYNTHESIZED_MODULE`), found by name; and `Specializer::apply_nested_generator` (`mono/specializer.rs`) names its direct call as the nested generator under the instance its leading arguments spell. |
| Checked semantic facts | `checked::{CheckedProgram, CheckedTables, Walked, WalkResult, CheckedExpr, CheckedOp, CheckedStmt, CheckedStmtId, CheckedStmtOp, CheckedDef, CheckedSignature, CheckedFnParam, CheckedStruct, CheckedField, CheckedStructComptime, CheckedMethod, CheckedTrait, CheckedTraitMethod, CheckedTraitComptime, CheckedWithItem, CheckedParameter, CheckedParamArg, bracket_arguments, BracketBinding, CheckedKwArg, CheckedSubscriptArg, CheckedSliceLiteral, OmittedSliceOperand, CheckedComprehensionClause, CheckedComprehensionUnpack, CheckedTStringPart, CheckedConst, AnnotationSite, CheckedCallContract, CheckedCallParameter, CheckedCallParameterArgument, CheckedSubscriptLValue, CheckedSubscriptStore, CheckedSubscriptWriteBack, CheckedIteratorCall, CheckedResultAdapter}` | MIR, ownership driver, backends. `CheckedProgram::tables` is the one `Arc<CheckedTables>` (expressions, statements, and declarations) that every `hir::Cfg` and MIR `Flatten` shares — lowering never copies program-wide tables. A `CheckedExpr` holds its own `CheckedOp`, whose `operands()` are its child nodes (an annotation's lifted applications are named apart, in `TypeValue`/`CheckedParamArg::Attribute`/`VarDecl`'s `applications`); a type operand is what the check resolved, never annotation syntax: `CheckedParamArg::Attribute` holds the `TyArg` of a type-shaped bracket argument or of a value-shaped one the check bound to a type or an origin (`NodeFacts::parameter_attributes`, a `BracketBinding` recorded once by `Checker::record_declared_attributes`, holding what the binder of the bracket list returned keyed by declaration (`DeclaredAttributes`), which the seal's call shaping (`Seal::shape_expression` over `parameter_layout`) builds into a call's `CheckedParameter`s, one per declared parameter in declaration order, and the method call contract's `checked_parameter_arguments` (`checker/method_calls/call_contract.rs`) into its `CheckedCallParameter`s, a run-time operand named by its source occurrence, which `Flatten::mir_subscript_call_contract` (`mir/facts.rs`) finds among the `SubscriptOperand`s its caller evaluated: `resolve_use_params`'s `BoundParameters::attributes` (a struct application's origin arguments in their declared slots, bound over `StructInfo::params` as a call's are, an explicit specialization's in their origin binders' slots of the callee's whole declared list, which `bind_bracket_params` binds in one pass through `bound_bracket_origins`, the bound origins returned in `BoundParameters::origins` and substituted into the callee's signature by `bind_bracket_origins`), and a compiler builtin's — `applied_type`/`applied_type_value`, `simd_application`, the builtin type constructors, `external_call`, `reflect`, the `Variant` storage methods, the one-type-argument trait tests — keyed by the upstream list its `BuiltinParam` table spells (`DeclaredAttributes::of_builtin`, `checker/type_resolution.rs`); a value-shaped one's attribute is carried by the call alone, `resolve_param_arg` answering it as a `BoundArgument`, and the checker's `runtime_param_arg_expressions` and `checked_parameter_arguments` read the call's attributes) and `CheckedOp::TypeValue` its `Ty` (`NodeFacts::type_operand`, `Checker::type_value`), which MIR's `EnclosingBinders::named_by` reads (the last also a `CheckedOp::Lambda` node's checked function type, in place of its hidden `def`'s annotations); `CheckedTables::live_statements` is a statement list's live prefix, through its first `return`, `break`, `continue`, `raise`, or `comptime assert` that folds to `False` (or a scope ending in one, or an `if`/`comptime if` with an `else` whose every arm does); `CheckedTables::{walk, walk_expression}` visit a body's statement and expression nodes in source preorder, a `Walked` visitor answering a `WalkResult` (`SkipBodies` leaves a statement's `CheckedStmtOp::bodies` or a lambda's `def` unwalked), as upstream's `Operation::walk` does; MIR rebuilds no body syntax: it lowers each expression through its handle (`Flatten::handle`, a `mir/node.rs` `Node`), which carries its node and HIR tree, spelling a name as its `Cfg::slots` slot through `name_spelling` (no checked expression is looked up by its source location), and literals and names lower from the node's op (`Flatten::literal_or_name`, `identifier_read`, `read_slot`, `name_place_root`, `value_binder_node` in `mir/lower_expr/expr.rs` and `mir.rs`). A `CheckedStmt` holds its own `CheckedStmtOp` (bodies as statement-id lists), binding, binding type, and declaration; a declaration op holds no signature syntax: a `CheckedDef` or `CheckedMethod` holds its symbol (a method also its registered name) and its `CheckedSignature` (compile-time `ParamDecl`s, each declared parameter's `Ty`, result `Ty`, `DeclarationEffect`), which the seal's declaration composition (`Seal::def`, `Seal::structure`, `Seal::trait_declaration`) reads from the check's declaration sites through `Signatures` (a package method unit takes its symbol and member index from its `LoweringUnit`, since its struct shell spells neither), `CheckedDefaultWrapper::signature` is filled the same way by the seal, and a `CheckedStruct`'s fields are `CheckedField`s holding their checked types; the declaration pass (`mojito-ir/src/declare.rs`), MIR's `lower_function` and `lower_struct_member`, and `nested.rs` read these and look up no `AnnotationSite` but a nested closure's `FunctionType`; `CheckedTables::roots`/`wrapper_roots` are the module's and each default wrapper's root lists, and a trait's op holds each requirement's checked signature at its trait's method sites (`CheckedTraitMethod::signature`) and names each default's member `def` node (`CheckedTraitMethod::default`), built once, where the trait is. MIR lowers an opaque statement by matching its `CheckedStmtOp` alone (`Flatten::lower_stmt`, `mir/lower_stmt.rs`), its operands the handles of `HirStmt::expressions` in the op's operand order, a `ref` declaration binding `HirStmt::declared`, and lowers a `try`'s parts, HIR regions, through `Flatten::try_part`, which scopes each part's alias, loan, display, and pack tables (`Flatten::emit_try`, which labels the `try` from `Flatten::next_try`, declares its error slot (`Flatten::try_error_slot`), and lowers its body under `Flatten::raise_target`, the label and slot `Flatten::raise_exit` stores into and names for `Flatten::error_region` and a `raise` statement); `emit_try` keeps the `finally` as the `try`'s region (`MirInstr::Try::finally`, `lit.try`'s `finally` region, which the dialects' `lower-semantic-cf` copies); `mir/try_handlers.rs` is upstream's `parseTryStmt`'s handlers: `Flatten::try_error_slot`, and `Flatten::reraising_handler`, which gives a raising body without an `except` the parser's re-raising handler, moving the error out of the `try`'s slot (a `finally` ending in its own exit leaves it there); `reassigned_names` walks the ops. No checked statement is found by its source location: nested discovery walks statement ids (`CheckedTables::nested_defs`, `NestedDefSite`, in `mojito-checked`'s `closure_uses.rs`), each nested `def` and lambda and enclosing `comptime for` its node, a lambda found among its statement's own value expressions (`statement_lambda_operands`). Nothing rebuilds syntax from the nodes. A lifted function's request (`ThunkRequest`, from `ComptimeThunks::{request_applications, bind_display}`) carries its returned node and no syntax, which `lower_fn_nested` hands HIR after the prologue (`Cfg::build_checked_thunk`). |
| Closure uses from above | `closure_uses::{NestedDefSite, LoopIndex}`, `CheckedTables::{nested_defs, expression_lambda_defs, lifted_lambda_defs, lifted_function, comptime_loop_index}`, `CheckedProgram::collect_closure_uses`, `checked::{CheckedClosureUses, StorageReference}` (crate `mojito-checked`); the type walk `checked/rewrite_types.rs` (`RewriteTypes`, `CheckedProgram::rewrite_types`); `ParamDecl::is_callable_binder`, `types::{reown_as_own_parameters, own_parameter_bindings}` (crate `mojito-types`) | The check's last step, as upstream's `usesFromAbove` runs once a closure's body is emitted: `CheckedProgram::new` walks every lowering unit from its root scope (a function's or trait default's parameters, a method's or default wrapper's struct's then its own, none at module scope), a closure's scope adding the `comptime for` indices around it and each enclosing declaration's parameters (`BinderScope`), registers each lexical scope's closures before entering their bodies, and records on each `CheckedClosureStorage::uses` the binders its fields, signature, and body name, in scope order, declared as the storage's own (`CheckedClosureUses::parameters`), and whether its body is its storage's method (not when it names a callable binder); `None` where a field names an unbound binder. It names each nested declaration as it goes (`CheckedDef::symbol`, `CheckedClosureStorage::name`, `symbol::{nested_lifted_name, nested_lifted_declaration_name, closure_storage_name, closure_method_name, MODULE_INITIALIZER}`) under the symbol of the body declaring it. As `liftClosure` replaces every use of a nested op's symbol, it renames each reference the check made to a capture-free nested body by its check-time symbol (`symbol::nested_check_name`, which `Checker::nested_function_ref` records) to the lifted symbol applied to the binders its lowered generator closes over (`rename_nested_references`, a `NestedReferences` rewrite through the `TyRewrite::func_symbol` hook; `BinderScope::applied`, restarted at a closure's storage parameters in its method and at a lifted function's parameters in a compile-time expression). Then, as `liftClosure` replaces every reference to the nested storage struct, it types each closure by its storage struct throughout the program (`type_closures_by_storage`: every type the checked program records, through the exhaustive `RewriteTypes` walk, the program's overload and constant tables excepted) and points each call through one at `<storage>.__call__`. The closure analysis below MIR (`mojito_ir::closures`: `analyze_root_children`, `scope_registry`, and the private `closure_storage`), which MIR's `nested.rs` and the emitter's `closures.rs` read, and `nested.rs::own_storage_binders` (over `own_parameter_bindings`) read these. |
| Source annotation syntax | The annotation `Expr`; `Checker::{emit_expr_type, ty_from_anno}` | Parser, checker input, HIR/MIR source metadata. Every annotation slot (`VarDecl`/`Comptime` `ty`, `StructComptime::ty`, `TraitComptime::ty`, `Param::ty`, `EnumCase::payload`, `FnParam::ty`, a `def`/method/trait method's `ret`, `raises_type`, and `self_type`, `Struct::callable_conformance`, `TypeParam::{value_type, callable_bound}`) stores the annotation `Expr`, which `emit_expr_type` types with the one compile-time builder (`annotation_type`, whose member subscripts reach the resolver leaf `Checker::indexed_projection_type`; `body_type` types a parameterized `comptime` body the same way under its binders, but keeps the builder's failure rather than reading the body as a runtime expression), and every structural reader reads the expression itself: the origin, binder (`declarations.rs::origin_application`), field, trait (`traits.rs::{binder_type_name, names_member_type}`), alias, builtin-fold, constraint (`constraints.rs::spells_member_root`), and initializer-list (`initializer_list.rs::type_member_read`) readers. A reader that asks whether a chain is rooted at a type resolves the root name (`Checker::may_denote_type`), never its letter case. The AST has no type node: a synthesized slot stores the expression source would spell, the checker stores annotation expressions (`ApplicableFunction::{result, refined_self}`, `StructInfo::{associated_spellings, declared_field_types}`) and reads them as expressions, `Expr::is_self_annotation` tests for `Self`, `initializer_list.rs::type_spelling_at` rebuilds a member's name-chain spelling at its use site, and `Checker::trait_value` reads a struct or trait `comptime` member's `&` composition. The unit tests of the expression predicates are `constraints.rs::body_spelling_tests` and `initializer_list.rs::type_spelling_tests`, over the builders in `checker/expr_builders.rs`. Walks report a slot through `visit::{walk_annotation, walk_annotation_mut}` (`Visitor::visit_annotation`, `MutVisitor::visit_annotation_mut`), an elaborator rewrite substitutes along a slot's type positions with `visit::walk_annotation_names_mut` (`auto_parameterize.rs::Substitute`, `constraints.rs::BoundSiblings`), the linker renames it through `module.rs::rewrite_expr`, and comptime substitutes it with `comptime/rewrite.rs::{retype_annotation, retype_composition}`, which substitute as the converted type's substitution does. |
| Bracket view | `ast::Expr::bracket_application`, `ast::Expr::{is_sentinel, spread_pack_name, self_member}`, `ast::ParamArg::spread_operand` (structural reads of an annotation's sentinel and pack-spread operand), `ast::{subscript_param_args, multi_subscript_param_args, subscript_param_arg, subscript_arg, subscript_application, named_subscript}`, `Checker::parameter_application` (`checker/generics.rs`) | A bracket after a name read as `name[operands]` whatever subscript node it is (`Index` or `MultiIndex`; empty brackets as no operand, a parenthesized tuple as one), upstream's `SubscriptNode` before sema classifies it; each caller decides what the name denotes. `subscript_param_arg` reads an index as its operand expression and `subscript_arg` is the inverse operand conversion, shared by `comptime/rewrite.rs`'s `retype_bracket_head`; `ast::ParamArg::spread_operand` is a positional spread's operand, whose `spread_pack_name` is the pack it spreads (`*Ts`, `*Self.Ts`); `subscript_application` builds the subscript node from compile-time operands, the one builder the parser's bracket suffix and pattern head and every synthesizer of an application (the checker's `view_expression`, alias, and contextual-root spellings, the elaborator's `with_contextual_base`) share, and `named_subscript` is its form over a bare name. `parameter_application` is the shared classification: a bracket whose base is no value binding, or a callable `bracket_callable` binds, is an application; a runtime value's is a subscript. `Checker::denotes_type_value` (`checker/constraints.rs`) is upstream's `emitExprType` question, whether an expression evaluates to a type: the `var` binding check, `infer_impl`'s type-read-as-value arm, `type_of`, and type comparisons ask it. |
| Source location/provenance | `token::{Span, SourceSpan}` | AST, checker side tables, MIR diagnostics. |
| Compile-time values | `ct::CtValue` | Elaborator, specialization, checked constants. A residual is never a `CtValue`: a type's value argument holds a `ParamExpr` (the `TyArg` value API, below). A binder no argument decides is no `CtValue` but its own declaration reference (`TyArg::deferred`, R2776). `CtValue::FuncSymbol` is a thin function's symbol bound to a callable-typed parameter, upstream's `#kgen.func.symbol` (MIR text `ct_func_symbol`), held as a `ct::FuncSymbolRef`: the symbol and, for a specialization (`twice[4]`, `S.gst[3]`), the arguments its bracket bound in declaration order, read from the bracket's `GenericInstantiation` fact. It is part of identity (`symbol::encode_specialization_value`'s `c` code, `C` with arguments) and closed when its arguments are, the checker's callable argument and default (`Checker::callable_value_symbol`, `checker/declarations.rs`, shared with `compile_callable_default`; `CallableDefault::Symbol` holds the same reference) and the elaborator's callable binding, read as `Const::Function`, or as `Const::FunctionInstance` for a specialization, which the elaborator names (`function_value_instance`; a callable pack's element in place, its arguments substituted by `substitute_func_ref`). A capture-free nested `def` or lambda is the symbol of its lowered body applied to the binders in scope where it is declared (`Checker::{nested_function_ref, record_nested_symbol, nested_callable_symbol}`, `checker/comptime_validation.rs`, read by `resolve_callable_param_arg`), which `function_value_instance` names at the nested body's instance (`Specializer::bound_enclosing_arguments`, then `nested_bindings`) at a `Func` register; at a `def[...] thin` value binder (a `GenericFunc` slot) the argument is the symbol with its own binders open, a generic lambda's included, and `Specializer::name_nested_value` names a nested one as its generator under the enclosing instance (`apply_nested_generator`), which each call through the binder applies; a callable binder bound to one reads as it directly (`Specializer::param_constant`). A function named where a compile-time value is read is that symbol too, typed by its signature: `Checker::function_symbol_value` (`checker/constraints.rs`, reached from `build_ct_name`), over a signature the constant's fold registers on demand (`Checker::serve_module_function`, `checker/statements.rs`); a bracket over a function, and a non-parametric struct's static read bare or bracketed (`S.inc`, `S.twice[5]`, `Checker::{static_method_bracket, static_method_read}`), is its specialization's symbol (`Checker::function_specialization_symbol`, over `Checker::specialized_callable_value`, `checker/generics.rs`), and `Checker::annotated_function_value` selects an overload at a `comptime`'s declared function type; `Checker::folded_function_callee` names the function a call through such a constant calls (`infer_call`, which records a specialization's `GenericInstantiation` at the call, over the declared list `Checker::function_symbol_signature` reads for a module function or a static; `Checker::ct_value_ty` types a bare symbol by the same signature, so a callable slot's open binders solve from it). A closed constant's leaves are walked by `CtValue::{func_symbols, visit_func_symbols_mut}`, which the elaborator's instance walk (`mono/specializer.rs`), and `SymbolTable::closed_function_uses` read. `CtValue::RemovedArg` is an erased struct argument, upstream's `_REMOVED_ARG` (MIR text `ct_removed_arg`): closed and concrete, never a runtime value; `types::erases_an_argument` finds one in a type. |
| Parameter expressions | `param_expr::{ParamContext, ParamExpr, ParamKind, ParamOp, MetaTy, ParamId, ParamRef, ParamBindings, ParamEval, ParamError, ConstraintVerdict, ParamConstraint, identity_eq, LayoutQuery, GET_SIZEOF_FUNCTION, GET_ALIGNOF_FUNCTION, builtin_application_value}` (`ParamContext::layout_query` builds KGEN's `get_sizeof`/`get_alignof` application) and `param_expr::fold::{fold_infix, fold_comparison, fold_neg, fold_invert, compare, comparison_holds}` (crate `mojito-types`; `fold_infix` is `pop.cmp`, elementwise over lanes under the ordered predicates (a NaN lane is unequal to nothing), and `fold_comparison` upstream's folded `SIMD` comparison dunder, a `Bool` — `==` every lane, `!=` its negation over every operand kind, an ordered operator any lane — which `ParamOp::{Eq, Lt, Le}` and the checker's constant comparisons fold by; `comparison_holds` is its verdict, which the checker's constraint leaves and the elaborator's `constraint_holds` both decide by) | The typed, canonical, per-compilation-interned form of a value argument, a value default, a callable default's condition, and a dependent type (`types::DependentType::Parameter`). `ParamContext` owns construction, canonical form, `rebuild` (an operator rebuilt from its parts as the constructors kept it, for the dialect attribute's export check and the MIR text reader), `decode` (the raw builder an importer of a canonical encoding calls: `kgen.param_expr`'s export), `replace` (type identity) and `evaluate`/`fold` (a required value); `fold` is the one implementation of compile-time scalar operators. `ParamKind::StructValue` (`ParamContext::struct_value`) is the struct value a builtin `__init__`'s call folds to, equal by its fields and carrying the call's `Apply` as a `param_expr::Spelling` that equality ignores, which `Display` prints, `ParamContext::field` reads through, and the elaborator answers (`answer_queries`; `mono/unify.rs`'s `struct_value_agrees` compares one not yet answered by its fields). `ParamOp::DtypeToUi8` and `ParamOp::DtypeFromUi8` are `pop.dtype.to_ui8` (a `!kgen.dtype` to its builtin `ui8` code) and `pop.dtype.from_ui8`, inverse over binders, and `build_cast`'s `build_ui8_cast` is the `ui8` ↔ `!kgen.scalar<ui8>` builtin cast pair; a closed `pop` op over `!kgen.simd` storage keeps the storage type. `ParamContext::store_to_mem` builds `ParamOp::StoreToMem`, upstream's `store_to_mem`, the reference a compile-time call passes at a `ref` parameter (the frozen `CtValue::StoreToMem` over a constant, which the VM's `thaw` stores in compile-time memory), and `ParamContext::referent` reads one back for a folded builtin body. `ParamContext::load_from_mem` builds `ParamOp::LoadFromMem`, upstream's `load_from_mem`: a compile-time call of a callable returning a reference (`ApplicableFunction::returns`) is its `apply` at the reference, read by the op, which folds over a frozen `CtValue::StoreToMem` once the elaborator answers the application and cancels a `store_to_mem`; it shows as `(load_from_mem …)`, and a getter's application as `l[i]` or `t.__getitem_param__[i]()`, as the pin spells them. `ParamKind::Apply` (`ParamContext::{apply, size_of}`) is a compile-time application, never folded by `replace` and equal by structure (`evaluate` answers a builtin one, `answer_builtin_applications`), carrying the value the compile-time route established when one has; the checker builds one for a module constant whose initializer applies a function (`Checker::applied_constant_expr`), and a type argument naming such a constant carries that application. Users: the checker (`constraints.rs`), MIR text and the verifier, native monomorphization (`mono/symbolic.rs`), the VM's default resolution, and `symbol::mangle`. `types::{TyRewrite, rewrite_ty, replace_parameters, referenced_parameters, referenced_binders}` is the one type traversal behind replacement (`substitute` binds a type pack's list binder that a caller's open pack fills to that pack's list, so `Us[idx]` becomes `Ts[idx]`); `types::replace_constraint_parameters` (over `GenericConstraint::try_map`, which `map` wraps), `LaneMask::try_map_exprs`, and `VariantIndex::try_map_expr` replace through a constraint, a lane mask, and a variant index. A `SIMD` application's slots are `types::{SimdDtype, SimdWidth}`; a lane gather's mask is `types::LaneMask`, known or a `pop.simd.shuffle` mask a template computes from its parameters (`Attribute`, `_shuffle_list`'s, which the declared `shuffle` and `join` reach), which the elaborator closes per instance (`Specializer::close_mask`, over `close_lane_mask`); `simd_ty_from_slots` is the constructor of a symbolic vector type from new slots (`Ty::simd` reassembles slots read off another vector), and `simd_shape`, `simd_slots`, `is_scalar_simd`, `scalar_simd_dtype`, and `TyKind::{as_simd, known_simd, is_simd}` read the slots (`as_simd` returns them owned), while `kgen_simd_slots` reads a `!kgen.simd` storage's, the only form MIR's builtin vector instructions take, as upstream's `pop` ops verify `!pop.simd` operands (an `llvm.intrinsic` takes struct values, read through `MirDeclarations::{translated_type, translated_intrinsic_type}` as `LowerKGENToLLVM` lowers them): code outside `mojito-types` never builds or decodes a `SIMD` application's arguments itself, and an exhaustive walk spells a `SIMD` through an accessor arm above its `TyKind::Struct` arm. A type binder is the same identity: `TyKind::Param { binder: ParamRef, .. }` and `ParamDecl::{Type, Value}.id` carry the declaration's `ParamId`, `types::TySubst` (`HashMap<ParamId, Ty>`) is every type substitution's key, `types::CONTRACT_BINDER_OWNER` owns a canonicalized contract's slots, and `types::GENERATOR_BINDER_OWNER` a generator type's: `Ty::generator` reowns its binders by position, as upstream's `!kgen.generator` input parameters, while a generator value (`ct::GeneratorValue`) keeps its body's own, which `ParamContext::bind_params` binds. The identity crosses the waist on an initializer witness's type and on a call's instantiated arguments (`TyKind::Param`), and native monomorphization's `Bindings.types` and `Bindings.values` are keyed by `ParamRef`. Design: `docs/notes/param-expr-attributes.md`. The checker's `DependentValues` (`checker/type_resolution.rs`) is the environment `Checker::resolve_dependent_ty` closes a use's value parameters under: `DependentValues::own` binds a callee's arguments by their declarations' `ParamId`s, as upstream substitutes a signature's own parameter declarations, so a caller binder an argument mentions is never rebound by a callee binder of its spelling; `DependentValues::named` binds by spelling where a site holds only a name map of the value arguments (`TyArg`) it solved (`close_pack_elements`, a constructor's struct binders). |
| Semantic types | `types::{Ty, TyKind, TyArg, ParamDecl}`; a callable type's signature is `types::FuncTy` (`TyKind::Func`), and `types::GenericFuncTy` (`TyKind::GenericFunc`) adds its declarations; `Ty::callable` reads either; `FuncTy::variadic_convention` is how its `*args` collector takes each argument, and `FuncTy::keyword_only_start` drops a declaration's marker no parameter follows; `FuncTy::defaults` names the function whose defaults a call through a value of the type takes, put on by the checker's `with_named_defaults` and `with_declared_defaults` (`checker/generics.rs`) through `shared_defaults` (`checker/comptime_validation.rs`), which gives functions declaring equal defaults one representative | Checker, checked data, MIR declarations, VM coercion. A `Ty` is a handle to a shared `TyNode` (private to `types.rs`), which holds its `TyKind` and caches its digest and closedness (`Ty::is_closed`); `Ty::kind` reads the variant, `Ty::new` (and `From<TyKind>`) builds one, sharing one node per dataless variant (`Ty::bool()`, `Ty::none()`, …) and per named scalar (`Ty::int()`, `uint()`, `float64()`: the width-one `SIMD` struct applications, which code outside `mojito-types` tests by `TyKind::{is_int, is_uint, is_float64}`; `types::canonical_simd_ty` builds every known vector and `types::has_host_scalar_value` is the one test that still sets the three apart, for their division, `**`, and literal operands, and for their comparison's `Bool` value below the waist), `Ty::update` is the only in-place write, and `Ty::reusing` keeps a handle a rewrite left equal. `ParamContext::intern_ty` uniques the types the check records (`body_carry`'s `interned` and `uniqued`), refusing a type `Ty::carries_decorations` reports. Design: `docs/architecture.md` (Types). |
| Type value arguments | `types::TyArg::{value, expr, trait_value, pack_trait, type_list, value_list, deferred, unsolved, is_unsolved, as_value, as_residual, as_type_value, spelled_value, as_decl_ref, defers, leaves_open, as_bool, is_removed, value_expr, value_list_elements, type_list_elements, names_binder, is_pack_value, is_parameter_list, is_trait_valued, is_function_valued, is_metatype_valued, is_compile_time_only, is_parameter_attribute, is_symbolic, is_elaborated_symbolic, as_expr}`; `param_expr::ParamExpr::{of_value, leaves_open, is_unsolved, is_removed, is_placeholder, spelled_value, type_list_elements, value_list_elements}`; `param_expr::same_parameter`; `param_expr::ParamBindings::{from_named_values, bind_named_values}`; `param_expr::ParamContext::{elaborated_constant, elaborated_constant_typed, trait_argument, placeholder, unsolved, value_argument, argument_node, typed_value_argument}`; `AddressSpaceSlot::{of_argument, argument, into_argument, parameter, into_parameter}` | Every phase that builds or reads a struct's value argument. Upstream's type parameter is one typed attribute, closed or not; `TyArg::Val` holds that attribute as a `ParamExpr`: a closed value its constant node, a placeholder the constant node `ParamContext::placeholder` builds (a `RemovedArg`, or a function symbol over a binder, R2152), and anything else the residual itself. A binder's own declaration reference (`TyArg::deferred`, `ParamDecl::reference`) is its read in its declaration, the node `Self` holds at the slot, or a callee binder an application leaves open, as upstream binds it to its `#kgen.param.decl.ref`: `defers` and `leaves_open` ask whether an argument is its slot's own reference. A struct type's slot inference has not solved (an annotation's unbound `mut=`, a callee's `mut=` before its call decides it) is `TyArg::unsolved` (`ParamKind::Unsolved`, `ParamContext::unsolved`), upstream's `?`, which names no binder and which every reader asks for through `is_unsolved`; two of one meta-type are one node, and the MIR verifier rejects one. The checker asks whether an origin decides a `mut=` slot through `Checker::slot_mutability`. Code outside the payload's owners builds and reads it only through this API. `TyArg::value` holds a closed value or a placeholder (`RemovedArg`), `TyArg::expr` a parameter expression, a closed one as its constant; a type with a free parameter is its type node (`ParamKind::TypeShape`), as upstream's attribute over a parameter is, so `as_value` reads only a closed value, `as_residual` the expression (an open type's node included), `as_type_value` a type closed or not, `spelled_value` the value a key or spelling reads (a type node as its type), `value_expr` the expression a value binder bound to the argument takes (`None` for a placeholder), and `as_expr` the payload itself, a placeholder's constant node included. A solution is one `ParamExpr`, as upstream's unifier binds a parameter to one typed attribute: `ParamContext::value_argument` builds the node a value argument holds for a `CtValue` (a type its type node, any other value or placeholder its constant node; `ParamExpr::of_value` detached) and `argument_node` remakes a node so (`TyArg::expr` holds a node through it), a constant keeping its declared type as upstream's typed attribute does (`typed_value_argument`), one naming a binder included, which `rewrite_tyargs` and `erase_origins` rewrite with the value (`MetaTy::try_map_types`), `map_tyargs` through `ParamContext::map_leaf_type`, and `ParamContext::replace_at` through `replace_leaf_type`, a constant's or an unbound binder reference's alike; such a constant leaves its struct open (`closed_argument`) and decorated (`argument_decorated`), and `Ty::reusing` rebuilds a node whose argument a rewrite retyped (R2824), and `same_parameter` compares two by parameter identity, a constant by its declared type and then its value, as `TyArg`'s `PartialEq` does; `TyArg::{trait_value, pack_trait}` (`ParamContext::trait_argument`) build a trait argument at its trait-valued slot's type. `ParamBindings::from_named_values` binds a name → `ParamExpr` map, a placeholder binding nothing (`ParamExpr::is_placeholder`), so its references stay. `type_list` is `ParamContext::type_list`'s list: the constant tuple when no type is open, and otherwise the tabulation selecting among them, the one form of an open list, which `Display` and the overload key (`value_argument_raw`) spell by its elements and `rewrite_tyargs` rewrites type by type. `value_list` is a value pack's list of its elements' arguments, upstream's one `#kgen.param_list<[…]>` attribute (`ParamContext::value_list`): a list of closed values is their tuple, a list of types `type_list`'s, and any other list the `ParamKind::ListLiteral` node listing them, typed as the list of its elements' one kind (the tuple of their kinds when they differ, which a list binder and the verifier's `ScopeWalk::argument` accept through `MetaTy::is_list_of`); no value argument holds a residual inside a closed aggregate. The checker speaks no `CtValue` residual: its solved value maps (`solve_value_args`, `AssocBindings::values`, `DependentValues::named`, the declaration solutions, `trait_solutions`, and the environment of earlier arguments), its origin `mut=` slots (`origin_mutability_slot`, `OriginBindings::{mutabilities, read_mutabilities}`, `StructBracket::mutabilities`), its reflection answers (`eval_reflection`, `reflection_list`), and `StructInfo::associated` hold a `ParamExpr`. Neither does the elaborator: its value bindings (`native::mono`'s `Bindings::values`) and instance keys (`symbol::InstanceArg::Value`) hold a `ParamExpr`, a closed value through `ParamContext::elaborated_constant` (which admits a function symbol whose arguments keep a closed application unevaluated) and the `_REMOVED_ARG` key through `ParamContext::placeholder`; `instance_symbol` spells a constant by its value's display, so names do not change. `AssociatedMember::values` (`mojito-checked`) holds a `ParamExpr`. A site that may read a type pack's element list asks `type_list_elements` first, which reads a closed list's constant tuple or an open list's tabulation. The payload's owners, the only code that names it, are listed on `impl TyArg`. The literal-type slots (`TyKind::{string_literal_value, int_literal_slot, float_literal_slot, numeric_literal_slot, literal_value_slot}`) and `Ty::{string_literal_at, int_literal_at, float_literal_at}`, `types::array_type_of`, and `ParamDecl::{place_origins_with, static_mutability_slot, push_type_pack}` take or return the `TyArg`. |
| Package type section | `type_section::{TypeSection, encoding_types, decoding_types}` (crate `mojito-types`) | Every type a package's records hold, once; inside `encoding_types` a `Ty` encodes as its entry's index and inside `decoding_types` decodes from it, its entry on first reference. `mir::text::package::write_package` runs every record encode (its `records` closure, which encodes the checker residues, included) in one scope and appends the section; `checked::package::Payload::{with_types, decoding}` holds the read section and runs every record decode (`PackageBodies`' units, `PackageDeclarations::lowered`, the checker's residues through `PackageDeclarations::decoding`) inside it. |
| Runtime values/operations | `runtime::{RuntimeError, ExactNum, literal_of, integer_dtype_bits, bounds_check}`, `mojito_types::mlir::{binary_lane, unary_lane}` | The VM, for programs and compile-time applications alike: a register holds its type's bytes at the native layout. `binary_lane` computes a `binary` over lanes of one storage type or `Bool`, the operands concrete verification admits (`mir::core::lane_typing_violation`). |
| Backend contract | `backend::{Backend, BackendKind}` | Compiler driver and CLI. |
| Phase timing (`--timings`) | `timing::{enable, enabled, span, round, count, report}` (crate `mojito-common`) | Every phase crate records spans; the CLI enables collection and prints the report; `scripts/bench-compile`, `scripts/instantiation-report`, and `tools/bench` parse it. Disabled, a span is one relaxed atomic load. |
| `print` | `stdlib/std/io/io.mojo` (`print`, linked as `__module$std$io$io$print`), over `stdlib/std/format/_utils.mojo`'s `_FlushingWriteBuffer` and, through the `RawFileDescriptor` its `BorrowedFileDescriptor` `file` views (`stdout` by default, `stdlib/std/sys/_io.mojo`), `RawFileDescriptor.write_bytes`'s `external_call["write"]` | An ordinary library call on every phase; the prelude re-exports it as upstream's does. The elaborator's `effectful_member` (`native/elaborate/fragments.rs`) refuses a compile-time application reaching its template. |
| `repr` and `String(x)` | `stdlib/std/format/repr.mojo` (`repr[T: Writable]`, `repr(None)`, linked as `__module$std$format$repr$repr`); `stdlib/std/string.mojo` (`String.__init__[*Ts: Writable]` and the `StringLiteral`/`StaticString` initializers) | Ordinary library calls and constructions on every phase; `std.format` and the prelude re-export `repr` as upstream's do. An intrinsic receiver's `write_to`/`write_repr_to` (`DType`, `Error`) is the writer's `$write_formatted`/`$write_repr_formatted` (`mojito-symbol`'s `WRITE_FORMATTED`, `WRITE_REPR_FORMATTED`). |
| Constructed defaults (`dir: Optional[String] = None`) | `CheckedConst::Construct` in the callee's declaration | The VM's `bind_for_call`; the native monomorphizer's `instantiate_constructed_defaults` (enqueues the constructor instance for the parameter type and respells the default's target), and Pliron's call lowering (`lower_kgen_to_llvm/calls.rs`, which runs the instance over fresh storage). |
| Evaluated defaults (`s: String = String("a")`) | `mir::lower_default` lowers the default as the zero-parameter function `$default$<owner>$<parameter>` recorded as `CheckedConst::Evaluate`; the checker's `dynamic_default_reference` rejects one naming runtime storage. A default that solves the binders its parameter's type names (`s: StringSpan[O] = StaticString("d")`) is checked against the type it solves (`check_default_fits` in `checker/statements.rs`, over `call_inference.rs::solved_default_parameter`, and `signature_default_solve` for a method or requirement signature, typed before its check); the signature carries it (`CallableOriginSignature::default_solves`, `MethodSig::default_solves`, the package's `MethodResidue`), `infer_generic_call` and `instantiate_method_generics` add it to a call's solve for an omitted argument, and `AnnotationSite::{FunctionParamDefault, MethodParamDefault}` hands it to `lower_default` (`CheckedSignature::default_param`) | Every omitted argument is the call's: the lowering of each checked call records its callee (`MirFunction::lowered_calls`, `mir::LoweredCall`, written by `Flatten::record_call` at every call emitter) and `mir::fill_omitted_arguments` (`crates/mojito-mir/src/mir/call_defaults.rs`) writes each omitted argument into the recorded call once every declaration is lowered, before ownership analysis: a literal materialized at the parameter type, a conversion's constructor, or the compile-time application (`Const::Param`, `mojito_ir::call_defaults`' private `default_application`) of the default function to the call's `instantiated_args`, receiver struct arguments, and enclosing binders, which the elaborator folds once per instance, through a read-temporary or forwarding slot (what each omitted argument takes and the bindings it closes over are `mojito_ir::call_defaults`' `omitted_arguments`, `bindings_of`, `DefaultBindings`, and `passes_positionally`, which the emitter's `defaults.rs` shares); a subscript becomes a `MultiIndex`, a call through a bound (a method call or a subscript) takes its trait member's declared defaults when the requirement has a body, else its requirement's (`DefaultedCallee`, `resolve_callee`; `TraitRequirement::defaults`, which `lower_requirement_defaults` in `mir.rs` lowers from the defaults `Checker::check_requirement_defaults` types at the trait), binding the requirement's own binders to the compile-time arguments the call passes (`mojito_ir::call_defaults::passed_bindings` over the call's `param_arg_regs` and `register_constants`, the lowering's `Caller::passed`) and a trait member's `_Self` to its receiver, a lifted default declaring only the binders it reads (`EnclosingBinders::read_by`), and a function value's call to the function whose defaults the value's type holds (`FuncTy::defaults`, bound by `mojito_ir::call_defaults::value_bindings`, which the emitter's `callables.rs` shares; `Site::of_value`), after which `types::EraseDefaults` drops it from every type the bodies name. The callee evaluates none: `native::mono` enqueues no default function from a declaration, the VM's `bind_for_call` errors on an `Evaluate` slot a call left out, and Pliron's call lowering refuses a call leaving a default (`lower_kgen_to_llvm/calls.rs`). A call of a generator without the argument passes none, and the private `erase_unpassed_defaults` (same file) erases a left-out default's `$default$` application and its read temporary, destruction included, unless that destruction runs code (`MirDeclarations::drop_runs_no_code`), from the view `mir::without_removed_argument_forwards` builds. The same pass builds each call's positional collector (R1102): the private `build_collector` emits a `read` heterogeneous one's `VariadicPack` (`mojito_types::types::bound_variadic_pack_type`, the body's type `variadic_pack_type`) over the `!lit.ref.pack` (`MirInstr::MakeRefPack`, `lit.ref.pack.create`) of references to the elements through `mojito_mir::mir::variadics::build_variadic_pack` (each element addressed where it lies by the private `pack_reference`), an owned one's `tuple.make` of the overflow typed by `collector_type`, or a homogeneous one's `VariadicList` (`mojito_types::types::variadic_list_type`), a `call` of its `@implicit` constructor (`LangMethod::VariadicListInit`, recognized by `mojito_symbol::symbol::is_variadic_list_constructor`) on the `!lit.ref` of the `!pop.array` (`MirInstr::MakeArray`, `array.create`, typed `TyKind::PopArray`) of the elements' `!lit.ref`s (`element_lit_ref_type`) through `mojito_mir::mir::variadics::build_variadic_list`; each collector type and the constructor's application are built over the declared lists binder by binder (`ParamDecl::apply_named`), read from `mojito_types::types::CollectorDecls` (the checker's `Checker::variadic_collector_ty`, MIR's `MirDeclarations::{collector_decls, list_decls}` and, before the package links, `MirDeclarations::collectors` / `mir::variadics::CollectorParams`, the elaborator's `ConstructionDecls`) (a `read` element the caller's place, `borrowed_element`, or a variable it copies, `copied_variable`; a register-passable `read` parameter a temporary, `reads_value_parameter`, as upstream's `emitMBValue` materializes it), and passes it as the call's `spread` operand (the elaborator's `array_display_construction` builds an `Array` literal's through the same builder, its slots in `FrameSlots`), a call through a bodiless requirement builds its collectors from the requirement's call shape (`DefaultedCallee::shape`; `MirDeclarations::call_requirement` finds it, a package's included), `collect_subscript_store` an `index.multi_set`'s, and `collect_contract_arguments` names the collector in a subscript's contract; `verify_collector_passed` (`verify/calls.rs`) rejects a call of a declared collecting callee that passes none. |
| Keyword-pack collectors (`var **kwargs: T`) | The callee declaration's `kw_variadic`, collected into the `StringDict` instance `instance_symbol("StringDict", [T])` | The call builds the collector, as upstream's call emission does: `mir::fill_omitted_arguments`'s private `build_keyword_collector` (`mir/call_defaults.rs`, a call through a bodiless requirement by the requirement's shape, and `collect_through_contract` for one through a function value or a `def(...)` bound, by `CallShape::from` its function type), and the emitter's `Emitter::keyword_collector` (`keyword_collectors.rs`), which share `mojito_ir::collectors::{keyword_collector_type, collected_keywords}`, emit `LangMethod::StringDictInit` into a forwarding slot and one `LangMethod::StringDictInsert` (`StringDict._insert` over a `StringLiteral` key, `stdlib/std/collections/string_dict.mojo`) per collected keyword, passing the slot at the collector's layout slot, the call's last operand, as a forwarded `**kwargs^` is passed; `call::bind_keyword_forward` (`mojito-ast`) rejects a keyword beside a forward, and the verifier (`verify/calls.rs`) a call passing no collector at its slot, and `Checker::refuse_keyword_collecting_accessor` (`checker/indexing.rs`, over `symbol::dispatches_keyword_collector` for a bound's requirement) a subscript whose accessor collects keywords. The VM's call loading (`Loader::decode_call`), Pliron's `lower_kgen_to_llvm/calls.rs`, and `inline-parametric` (`CallArguments::keyword_collector`) bind that operand to the collector slot whole. |
| By-address call operands (`same(p, p)`, `bump(p)` over `mut a: Pt`, `p.bump(q)`, `b[k]`) | `Flatten::address_operand` (`crates/mojito-mir/src/mir/calls.rs`, a `mut`/`ref` argument, and a `read` one whose `OperandBinding::Read` carries the check's `CheckedCallArgument::by_address`/`CheckedArgumentConvention::by_address` verdict (`Checker::declared_by_address`, judged on the declared parameter; `Flatten::read_by_address_binding`), as `lower_call_operand` lowers it, keeping a field chain's place where `setup_read` refuses it (`Flatten::reads_value`) and giving an operand with no place its load's storage or a hidden `$mat_r` slot (`Flatten::materialize_operand`, `Flatten::materialize_in_slot`; a pointer formed from a place, `Pointer(to=x)`, is an owned temporary, `Flatten::owned_temporary`), a field chain or intrinsic subscript read through a reference (`len(p[].items)`, `total(es[0].value)`, `len(q[unsafe_offset=1])`) the projected place (`Flatten::projected_read_place`, not one rooted in a temporary), each chained-comparison link's argument its place or a hidden slot the middle's next link reads (`Flatten::chain_link_address`, `lower_expr/ctrl.rs`, over `Flatten::materializable` and `Flatten::materialize_operand_in_slot`), a pointer's pointee (`p[]`, `p[i]`) its place projected through the pointer (`Flatten::lower_borrowed_element_read`), a `ref` getter's result its handle whatever the referent (`Flatten::lower_borrowed_reference_result`), a `__VariantStorage` payload read (`unsafe_get[T]()`) the `Proj::Variant` place `v[T]` has (`simple_place`/`try_place`, `lower_stmt.rs`), a filled default's call-result slot (`Omitted::by_address`, `bind_temporary`, `record_filled_conventions`, `call_defaults.rs`), a slice literal argument (`Flatten::address_subscript_argument`, `lower_expr/expr_access.rs`), a conversion's source, judged on the converting constructor's declared parameter (`SelectedConversion::declared_by_address`, `checker.rs`) and materialized where it has no place (`Flatten::apply_conversion`, `lower_expr/entry.rs`; a field source read where it lies, `Flatten::read_in_place`), a closure storage's reference capture (`Flatten::build_closure_storage`, `lower_stmt.rs`), and a by-address receiver, as `lower_receiver_value` (`receiver_by_address`, `Flatten::address_receiver`; a receiver with no place given its storage by `Flatten::materialize_operand`, a pointer subscript's pointee through a hidden pointer slot by `Flatten::pointee_place`, a conditional's or capturing lambda's receiver read in its slot by `Flatten::lower_method_receiver`, and a chained comparison's left operand addressed by `Flatten::chain_link`; also for `type_keyed_accessor_read`), `emit_in_place_dunder` (a `Tuple` element's augmented store over a compile-time index, `t[0] += x`, on the element in place, `lower_augmented_subscript`, `lower_stmt.rs`), `call_iter`, and `call_raising_next` lower it, a subscript store's, augmented store's, and write-back's getter receiver (`Flatten::address_receiver` over the getter's contract), the setter's fresh `ref.make` of the base (`Flatten::setter_receiver`), an augmented setter's `read` stored value, converted or not, and the getter result its by-address conversion reads (`augmented_setter_value`, `CheckedCallValueAdjustment::ImplicitConversion::source_by_address`), a plain store's converted value at a by-address `read` setter parameter its conversion's call-result slot (`lower_subscript_set` binding it by the setter's `Keyword(0)`), a memory-only closure storage's `read self` (`lower_direct_nested_call`, `lower_storage_call_witness`), a copy construction's source (`Flatten::copy_construction_keywords`, folded to a value copy by `struct_named_copy` through `RegisterTable::read_through`, `constructor_calls.rs`/`type_construction.rs`), a comprehension's insertion receiver (`Flatten::insert_nominal_collection`, `lower_expr/ctrl.rs`), a `**kwargs` collector's `_insert` receiver (`build_keyword_collector`, `call_defaults.rs`), a closure storage's by-address `var` capture (`Flatten::build_closure_storage`, `CheckedStorageField::by_address`) and its `__call__` witness's forwarded parameters (`lower_storage_call_witness`, `CheckedClosureStorage::parameters_by_address`), a subscript store's slice operand (`slice_set_argument` through `address_subscript_argument`) and an augmented store's (`Flatten::share_augmented_slice`, `augmented_slice_operand`), and a materialized conversion source (`Flatten::apply_conversion`, `ConversionMaterialization::by_address`); `Flatten::place_handle_ty` gives the reference's mutability, a `ref` parameter's its declared `!lit.ref` type's (`FunctionDeclaration::{handle_mutability, ref_argument, receiver_ref, value_ty, value_types, writes}` in `mojito-checked`, from the check's `DeclarationEffect::ref_arguments`, computed by `ref_argument_types` in `checker/origins/sig.rs` and declared by `mir::declared_argument_ty`; `inline_parametric::argument_mutabilities` binds it at a splice); a place holding a reference passes it, `Flatten::forward_stored_handle` (and `emit_stored_handle`, the setter's base) over `mojito_ir::place::stored_handle`, whose `StoredHandle` is a `ref` binding's `ref.make` of its slot through itself, the only place holding a reference, as upstream has no `ref` field; a `ref.make` never forwards a handle its place stores, so the verifier's `verify_reference_instruction`, the VM's `MakeRef` decoding (`machine/load.rs`), and Pliron's `lower_make_ref` read it as a borrow of its place's storage, a whole `ref` binding's slot re-borrowing its handle; the inliner binds a parameter passed such a loaded handle, which addresses no place (`OperandAddresses`), to the register (`argument_binding`, `HandleSource::Register`); the registers a function's calls pass as `ref<P>` operands against their parameter's `P` are `addressed_registers_in` (`call_addresses.rs`), which `canonicalize` precomputes per function, and `Flatten::destructured_base` (`mir/lower_stmt.rs`, a destructured tuple place's element extraction); `upgrade_call_operands` (`crates/mojito-mir/src/mir/call_addresses.rs`, crate-private), run by the MIR text reader for an artifact older than 1.192, addresses each by-address operand by its contract (the private `address_call_operands`, a fresh `ref.make` before the call where it cannot rewrite the operand's own read), and `upgrade_stored_handles`, for one older than 1.198, forwards each operand over a place holding a reference, both reading each call's places from the reader's `LegacyOperandTables` (`crates/mojito-mir/src/mir/legacy_places.rs`), never the IR (an artifact older than 1.241 that declares a `ref` field is rejected at load, `parse/decls.rs`); `mir::passes_receiver` (`call_addresses.rs`) says whether a `call` passes its callee's receiver as operand 0, as upstream's `kgen.call` of a method passes `self`, `mir::call_operand_parameters` maps a direct call's operands after any such receiver to parameters, `mir::method_operand_parameters` a resolved `call.method`'s, and `mir::signature_operand_parameters` a call through a function type's (each binding its `spread` pack operand to the positional collector), `mir::signature_by_address_operands` the last to their by-address verdicts, and `mir::by_address_parameter` decides the convention, `mir::by_address_receiver` a method receiver's; `MirDeclarations::call_requirement` (`mir.rs`) binds a call through a trait bound to its requirement for lowering (`Callees::requirement`, `register_ends::Callee::resolve`) and the verifier, whose `verify_requirement_call` (`verify/calls.rs`) judges its receiver and operands by `mir::{requirement_by_address_receiver, requirement_operand_parameters, requirement_by_address_parameter}` (`call_addresses.rs`, the same rule `Contract::Required` applies) | A `mut`/`ref` or memory-only `read` operand of a direct `call`, resolved `call.method`, or checked subscript (`index.get`, `index.multi`, `index.multi_set`, bound by its accessor's declaration), the receiver or base included, with a retained place is a `ref.make` of it (R1425, R1918, R1919); a `call.method` through a trait bound (`__trait_dispatch.…`) binds the requirement `MirDeclarations::bound_requirement` finds over the receiver's bounds or its `refined_bound` (a compiler-known lifecycle trait by `TraitDeclaration::lifecycle`, so `x.copy()` binds `Copyable`'s `copy`; R2180), with the call's own `receiver_convention`, and a memory-only temporary `read` receiver's place is its call-result slot (`Flatten::lower_method_receiver`; R2177); a `call.indirect` binds its callee's function type (`instantiated_contract`, else the callee's register type), and a `def(...)` bound's `__call__` the bound's (`mojito_ir::call_contract::callable_bound_requirement`), its receiver an immutable `ref.make` of the callee's place (`Flatten::address_bound_callee`) and a pre-1.199 artifact gains on load (`bound_calls::upgrade_bound_receivers`, the callee's place read from `LegacyOperandTables`); a `T(copy=x)` witness call's `copy=` source binds the `Copyable` initializer's `read copy: Self` under the same pointer guard, and `mir::construct_type_parameters` reads it through from its `mir::RegisterTable` where the bound type copies by value (R2179). Where the elaborator answers such a call itself (`resolved: None`), it reads the receiver passed as a reference and each operand the check's recorded verdict passes by address through (`mono/specializer.rs`); its devirtualized call of a capturing closure passes each captured place as a mutable `ref.make`. Readers: `verify_direct_call` (`verify/calls.rs`) compares every bound operand's type against its parameter's (`verify_operand_types`, also from `verify_callable_contract_call`), rejects a call whose operands do not bind, and requires a reference at every operand, keyword operands included, of a `call` or resolved `call.method` bound by its declaration (`mir::call_operand_parameters`, `mir::method_operand_parameters`) that `mir::by_address_parameter` takes by address, a memory-only `read` one included (an instance's register-passable `read` takes the value), `verify_callable_contract_call` (`verify/intrinsics.rs`) one at every slot of a `call.indirect` or a `def(...)` bound's call that `mir::signature_by_address_operands` takes by address, keyword operands included (a subscript is its accessor's call, so its receiver and arguments are checked as a call's), `verify_by_address_receiver` (`verify/calls.rs`) one at a resolved `call.method`'s or checked subscript accessor's receiver `mir::by_address_receiver` takes by address, at every verify point, and `verify_call_instruction` an immutable one where a `def(...)` bound's `__call__` receiver is a reference, and it compares a borrowed slot's referent, every by-address test asking whether the operand is `ref<P>` against its parameter `P` (`mir::addressed_operand`; a receiver, `mir::addressed_receiver`, `call_addresses.rs`), `canonicalize`'s `direct_call` passes a devirtualized closure's captured places as `ref.make`s, the elaborator's `infer.rs` infers from it, `moves.rs`'s `place_uses` reads the addressed place at the `ref.make`, `copy_elision.rs` takes a `ref.make` copy operand, `lower-arg-conventions` (`crates/mojito-dialect/src/transforms/mem_2_reg.rs`) reads one through (`mir::loaded_call_operands`) at a register-passable instance parameter, and takes a `deinit` receiver an instance makes register-passable out of its `ref.make`'s place (`take_register_passable_receiver`, `MirInstr::take_place`; at a direct `call`, `mir::loaded_call_operands` and `mir::spilled_call_operands` give the dialects' copy the same picks from the operands' types alone); an owned operand (a regular parameter's, a receiver's, or a `var **kwargs` collector's, `BoundCall::owned_operands`, which `mir::owned_operands` shares) of a memory-only type or a register-passable one over `mir::MEM_TO_REG_SIZE_LIMIT` bytes, a collector's pack excepted (`mir::owned_in_memory`), is stored into a temporary of its own whose reference it passes (`mir::spilled_call_operands`, its lifetime ended at the call's location), which `address_parameters_of` binds as the callee's address, the verifier's `verify_operand_types` accepts at the `var` parameter, Pliron's signatures (`native_signature`, the contract ABI) pass as a pointer, and `inline_cost` prices as its ops, an in-place result's store excepted (`splice::owned_temporaries`) (R1351, R3035); the inliner binds a method's addressed receiver to its place, and a `read` parameter passed a reference with no place to that reference (`argument_binding`), the VM binds each operand as the callee's `Binding` for its slot says (`parameter_bindings` over `mir::address_parameters_of`, `machine/load.rs`): a by-address slot the address its reference operand holds, a value operand there copied into the callee's storage, and a by-value slot passed a reference its referent's bytes (`Operand::Referent`), in `call` (`Loader::decode_call`) and `call.indirect` (`VmBackend::indirect`) alike, and Pliron passes a by-address operand's pointer (never at a slot its lowered signature takes as a scalar, which `lower-arg-conventions` loads first; `lower_kgen_to_llvm/calls.rs`, `pass_at`); a `deinit` receiver is a reference to the storage the call consumes, passed as the aggregate receiver's address (`kgen_to_llvm/lower_kgen_to_llvm/calls.rs`), or the owned value moved out of it. A `deinit` receiver is lowered by `Flatten::consume_receiver` (`calls.rs`; a memory-only one a mutable `ref.make` of the consumed place, a register-passable one, `ImplicitOp::Consume { by_address: false }`, moved out by `MirInstr::take_place`), a dying part by drop elaboration's destructor call (`LifetimeCheck::emit_destructor_calls`), and an older artifact's by `deinit_receivers::upgrade_deinit_receivers` (the consumed place read from `LegacyOperandTables`); `MirInstr::consumed_receiver` reads the consumed place from `OperandAddresses::made`; the inliner binds such a receiver to the owned slot it addresses whole, else to the part or referent the call consumes in place (`argument_binding`, `Binding::Part`, `holds_handle`, `inline_parametric.rs`). A memory-only `read` temporary's place is its storage slot (`Flatten::temporary_operand`, `read_by_address`; R1917). |
| Operand addresses (what storage a call's `ref.make` operand addresses) | `mir::{operand_addresses, OperandAddresses, AddressedOperands, call_operands, CallOperand, OperandSlot, callee_slots}` (`crates/mojito-mir/src/mir/call_operands.rs`); `mir::LegacyOperandTables` (`mir/legacy_places.rs`) and `Decoder::legacy_call_places` (`mir/text/parse/instrs.rs`) for MIR text older than 1.202 | `operand_addresses` maps each `ref.make` that a call passes by address — a `ref<P>` at a `P` parameter, as `LowerArgConventions` reads it (`call_addresses.rs` `addressed_registers_in`) — to its place, so a `!lit.ref` value at a `!lit.ref` parameter (`__get_mvalue_as_litref`, a parameter list's address) addresses none, whatever either register's type; `OperandAddresses::address` answers an operand from it, none for an operand that is no `ref.make`, since no call-shaped instruction carries a place table beside its operands (upstream's `lit.call` carries none); `OperandAddresses::operands` gives one instruction's addresses by slot. A `call.indirect`'s callee is a function or closure value naming no place: `callee_slots` maps each register read whole from a slot (a `var.use`, a whole-root `place.load`, a `ref.read` of a whole-root `ref.make`) to that slot, the callee's defining load, which the inliner (`inline_parametric.rs` `Closures::called`, extended per spliced body) and the loan check's capture accesses (`loans.rs` `loan_accesses`) follow. The MIR text reader requires an older artifact's place fields and keeps them only in `LegacyOperandTables`, for the load-time upgrades, rejecting one in a 1.202 artifact. Readers: the loan check (`loans.rs` `loan_accesses`), the drop facts (`register_loans.rs` `ArgumentPassing::by_value`, `RegisterLoanStep::new`'s receiver seeds and liveness), `RegisterEnds` (`CallArguments::new`, `SubscriptArguments`, `RegisterEnds::addresses`), the inliner (`inline_parametric.rs` `Inliner::addresses`, which `Inliner::splice` extends with each spliced body's `ref.make`s through `OperandAddresses::extend`, `bound_place`, `subscript_operands`), the liveness scan (`scan.rs` `instruction_uses`/`var_uses`, `drops.rs` `effects`), the move check (`moves.rs` `place_uses`' subscript-set receiver), the interior check (`interior.rs` `interior_reference_uses`), copy elision (`copy_elision.rs` `retained_operand_places`, `Elision::addresses`), and unused-parameter removal (`unused_params.rs` `SelfCall::of`, `receiver_type`). `MirInstr::consumed_receiver` reads a `deinit` receiver's place, and `RegisterLoanStep`'s `origin_operands` a pointer construction's by-address argument, from `OperandAddresses::made`; and its type from its register (`register_ends.rs` `receiver_ty`, `param_uses.rs` `member_receiver_ty`, `call_addresses.rs` `bound_call`, `call_defaults.rs` `Site::of`), and `verify::instruction_places`/`instruction_places_mut` list no call's places, its operands' `ref.make`s listing their own; a free call's tracked-pointer result inherits the provenance of the operands whose types name its origin (`RegisterLoanStep`'s `origin_operands`, through `types::named_origins`). |
| Narrow float lanes (`Float16`, `Float32`) | `ast::Dtype::{is_narrow_float, round_lane, float_literal_lane}` over `common::float::{f16, round_f16, f16_bits}` and `literal::FloatLiteral::{to_f16, to_f32}` (crate `mojito-common`) | The VM's lane encoding (`machine/lanes.rs`) and the shared materializer (`mojito_native_core::materialize`); `CtLane::{from_value, of_int_literal, of_float_literal}` (`mojito-types/ct.rs`), the last two the one literal-to-lane rule shared, through `CtLane::from_value`, by the VM's materializer and, with `ct::simd_construction_lanes`, by the comptime evaluator; `mlir::binary_lane` (`mojito-types/mlir.rs`, by `Dtype::round_lane`), the lane rounding of `+ - * /` shared by the VM and `param_expr::fold`; Pliron's `widen`, `round`, and `narrow_float_binary` (`kgen_to_llvm/lower_pop_to_llvm/arith.rs`). |
| `DType` values | `stdlib/std/builtin/dtype.mojo`'s `struct DType` (upstream's, bundled; exported by the prelude), its value model `LangItem::DType`, `types::{is_dtype, dtype_value, dtype_of_value}` and `Ty::dtype()` (crate `mojito-types`: a closed `DType` is `CtValue::Struct` over its one `_mlir_value` field, a `CtValue::Dtype` `#kgen.dtype.constant` attribute typed `TyKind::KgenDtype`), and `ast::Dtype::{code, is_integral, is_floating_point, is_signed, is_unsigned, is_numeric, is_float8, is_half_float, repr_alias, write_name, has_lane}` with the `DTYPE_*_MASK` bits (crate `mojito-ast`; host-side mirrors of the declared bodies for the VM, layout, and native code), and the lane guard `types::{laneless_simd_dtype, laneless_simd_message}` (crate `mojito-types`) with its sites `mir::verify::laneless_simd_lane` (read by `concrete_function_findings` and the elaborator's `ensure_concrete_function`), `ct::simd_construction_lanes`, and `ParamContext::build_lane_op` | The struct's declared members answer `==`, the `is_*` queries, display, `repr`, `hash`, and the four float queries (`mantissa_width`, `max_exponent`, `exponent_width`, `exponent_bias`) on both backends. The checker's `dtype_constant` (`checker/indexing.rs`) reads a `SIMD` type operand's or value's `dtype`, and `DType.<name>` by name only before the bundled struct's members register, or to reject a name it does not declare; Every `@always_inline("builtin")` body of the struct folds in `fold_builtin_bodies` (`checker/builtin_fold.rs`), so `build_ct` decides a `DType` predicate or comparison in a `where` clause or symbolic `comptime if` through `folded_builtin_application`, as upstream's `foldInlineBuiltinFunction` does; `builtin_fold::dtype_code_op` reads the bodies' `pop.dtype.to_ui8`/`pop.dtype.from_ui8` and `ui8` builtin casts as `ParamOp::{DtypeToUi8, DtypeFromUi8, CastToBuiltin, CastFromBuiltin}`, `ParamOp::DtypeToUi8` typed the builtin `ui8`. Every upstream member is a `Dtype`, but only a dtype `has_lane` admits forms a `SIMD` lane: an elaborated instance holding any other is refused. MIR's `Const::Dtype` is the `!kgen.dtype` attribute; the VM holds a `DType` as its field's one-byte code at the native layout, and pliron as `ScalarTy::Dtype`. |
| `Error` values | `stdlib/std/builtin/error.mojo`'s `struct Error` (upstream's, bundled without `StackTrace`; exported by the prelude), `LangItem::Error`, `types::is_error`, `TyKind::is_error`, and `Ty::error()` (crate `mojito-types`); a raised `String` converts through the checker's `@implicit` selection (`StmtKind::Raise` in `checker/statements.rs`, `Checker::direct_conversion_constructor`, whose `@implicit` initializer may default its later parameters or be a lone positional collector, `check_method_inner` in `checker/declarations.rs`); the VM reads an unhandled one's message (`VmBackend::{unhandled, string_text}`, `machine/mod.rs`, at `runtime::ERROR_MESSAGE_FIELD`); Pliron lays it out as the runtime's `MjError` (`kgen_to_llvm/lower_kgen_to_llvm.rs`, `lower_kgen_to_llvm/drops.rs`, `lower/release.rs`). | The one `Error` the language raises by default: its initializers, `write_to`, and `write_repr_to` are the library's; `format._utils.Repr` is upstream's repr wrapper its `write_repr_to` builds on. |
| Scalar construction from a literal | `ParamOp::{IntLiteralConvert, FloatLiteralConvert}` (`mojito-types/param_expr.rs`), `fold::fold_literal_convert` (`param_expr/fold.rs`), `Checker::literal_initializer_body` (`checker/constraints.rs`), `literal_convert_op` (`checker/constraints.rs`) | `UInt(7)`, `Int8(300)`, and `Float32(2.5)` select `std.simd`'s declared `@implicit __init__(value: IntLiteral)` and `__init__(value: FloatLiteral)`, whose bodies read `#pop.int_literal_convert<v> : T` and `#pop<float_literal_convert<v>> : T` (`Checker::mlir_bracket_attribute`): two ops over the result type and the literal, folding the literal into every lane once the operands are constant (wrapping an integer lane, rounding a float lane once, a `bool` lane nonzero). The compile-time domain types the node as the `SIMD` vector, and a run-time read as its `!kgen.simd` storage (`read_bracketed_attribute`). A literal construction through a vector alias evaluated before `SIMD` registers its initializers folds to that attribute directly (`literal_initializer_body`, R2743); `std.hash`'s `DefaultHasher` (`AHasher[SIMD[DType.uint64, 4](0)]`) applies the declared initializer its call check resolves (`Checker::selected_application`), so the alias registers beside the shells and the shell defaults naming it (`S: HasherBuilder = DefaultHashBuilder[DefaultHasher]`) complete right after (`Checker::complete_shell_defaults`). `default_scalar_construction` (`lower_expr/calls.rs`) materializes `UInt()` from the literal `0` |
| A literal's conversion at a call argument, pointer write, or default | `checked::ImplicitConstruct::source_literal` and `CheckedConst::Construct`'s `parameter` (crate `mojito-checked`), `SelectedConversion::parameter` and `Checker::record_selected_conversion` (`checker.rs`), `Checker::infer_uninit_storage_method`'s write arm (`method_calls/builtin_types.rs`), `Checker::comprehension_element_ty` (`checker/inference.rs`), `Flatten::apply_conversion` (`mir/lower_expr/entry.rs`), `call_defaults::evaluate_constant` (`mir/call_defaults.rs`), `verify::types::types_compatible` (`mir/verify/types.rs`), `Flatten::converted_parameter_arguments` (`mir/facts.rs`) | Upstream's IR has no implicit conversion: a literal reaches a non-literal slot only through `#pop.int_literal_convert`. An `@implicit` conversion whose source is a numeric literal records the constructor's substituted scalar parameter (`ImplicitConstruct::source_literal`), which `apply_conversion` materializes before the constructor's `call` (`g(5)` at a `Tag` parameter, `var o: Optional[Int] = 8`); a converted default carries the same type as `Construct`'s `parameter`, closed per call (`fill_omitted_arguments`) and per instance (`substitute_declaration`). `Pointer.unsafe_write`/`write` record the materialization of a literal value, as does a comprehension element at the type its collection deduces. `types_compatible` admits a numeric literal only at its own type, so the verifier rejects a literal register at any closed non-literal slot it compares, and a literal compile-time subscript argument converts at its closed value parameter (`converted_parameter_arguments`) |
| A `@__nonmaterializable` value's conversion through its target | `checked::ConversionMaterialization`, `ImplicitConstruct::materialization`, and `CheckedCallValueAdjustment::MaterializeSource` (crate `mojito-checked`), `Checker::implicit_conversion_constructor`, `materializing_conversion_constructor`, `direct_conversion_constructor`, and `conversion_instantiation` (`checker.rs`), `Flatten::apply_conversion` (`mir/lower_expr/entry.rs`), `Flatten::materialize_conversion_source` (`mir/calls.rs`) | Upstream materializes a value whose struct declares `@__nonmaterializable(T)` to `T` before converting it: when no `@implicit` constructor of the parameter type takes the value itself, the checker selects `T`'s constructor from the value and the parameter type's from `T`, recording both. MIR lowering calls the materializing constructor first, binding a memory-only `T` the converting constructor reads to a call-result slot (`g("a")` at an `Optional[String]` parameter, `big(Lit(4))` at an `Optional[Big]` one) |
| Built-in scalar conversion | `MirInstr::ScalarCast` (`mir/ir.rs`, `scalar.cast`), `ct::ScalarConversion::{named, to, kind, name, ty, casts_from}` (`mojito-types/ct.rs`, named through `types::ScalarKind`) | `Bool(x)` binds `Bool`'s declared initializers; `Int(x)`, `UInt(x)`, and `Float64(x)` bind `SIMD`'s declared initializers, a literal its `IntLiteral` or `FloatLiteral` one; MIR's `scalar_truth` (`lower_expr/ctrl.rs`, the truthiness test of a numeric scalar, literal, or `Bool`, the folded body of its `@always_inline("builtin")` `__bool__`) emits it; any other truthiness test is its operand's `__bool__` `call.method`, which `Flatten::truthiness_test` emits from the `checked::CheckedTruthinessCall` the check records on its operand (`Checker::record_truthiness`) and the seal carries on the `checked::ImplicitOp::Truthy` node wrapping it, and which the elaborator resolves like any method call; the dialects' `lower-lit` (`lower_lit_ops::lower_truth_tests`, by `mir::truth_lowering` in `mojito-ir`'s `scalar_truth.rs`) writes it as that `__bool__` body (a `binary ne` of the `_mlir_value` against zero, a symbolic `Scalar[dtype]`'s zero a `literal.materialize` at its storage, and the `Bool`'s `struct.create`, a literal's `const`, a `Bool` itself), so concrete MIR and finished library bodies hold none and neither backend runs one; `sccp` folds one a template still holds by `CtValue::folded_conversion` |
| `SIMD` construction | `Checker::{infer_unbound_call, infer_instance_construction}` (`checker/call_inference.rs`), `Checker::infer_construction_of` (`checker/declarations.rs`), `overload_support::is_bundled_ownership_marker_source`, `ct::{CtLane::from_element, CtLane::from_value, simd_construction_lanes}` (`mojito-types/ct.rs`) | A `SIMD` construction selects among the `__init__` overloads `std.simd` declares, as any struct's does: a call through an alias (`Int`, `Int32`, `Scalar[dt]`, a vector alias, `Self` in `SIMD`'s body) arrives through `infer_type_alias_read` as the construction of the instance the alias names (`infer_instance_construction`), and `infer_construction_of` binds the struct's parameters from that instance before matching the overloads (`instance_argument_subst` types each argument under its type arguments, so a display at a `Self.T` slot is built at the bound type); the struct's own bracket arrives through `infer_unbound_call`'s struct arm. No checker rule keys on an alias's name. A `_` slot is bound by the selected initializer from the arguments (`Checker::bind_bracket_params` solving the slots `bracket_unbound_slots` opens), and a call of the partial alias `Scalar` arrives through `Checker::unbound_alias_application` as `SIMD[_, length=1](…)`. A module alias constructing `SIMD` before its initializers register (`AHasher[SIMD[DType.uint64, 4](0)]`) demands them (`Demand::Methods`), as the pin resolves the initializer on demand. An instance construction's `mlir_value=` tries the declared path before `infer_storage_construction`. The declared element list marks `out self` initialized (`is_bundled_ownership_marker_source` admits `std/simd.mojo`'s marker) and writes it lane by lane, each lane of the unwritten `SIMD` slot holding no value on the VM until its write. The constraint evaluator builds lanes by `simd_construction_lanes`, a single value by `from_value` and each element by `from_element`; the evaluator builds only the constructions `Checker::staged_simd_construction` stages (a vector alias's one argument and a lone literal through it, folded by `literal_initializer_body`), every other compile-time construction being its declared initializer's application or fold: a literal at a symbolic `Scalar[dtype]` parameter is `SIMD.__init__(FloatLiteral)`'s application (`Checker::implicit_parameter_application`, which reads the `SIMD` bridge). Among tied generic candidates, an initializer binding a lane-carrying argument through a `SIMD` or literal pattern beats one binding it to a bare type parameter (`GenericConstructorMatch::simd_erasures`), so `Float64(2.5)` selects the `FloatLiteral` initializer beside `[T: Floatable]`. |
| `__mlir_op` `pop` and `index` ops | `mlir::{MlirOp, MlirOpError, MlirLowering, LaneKinds, CmpPredicate, PopOp, SimdReduction, FastMathFlags, is_fastmath_attribute, storage_bits, pop_int_lane, pop_float_lane, pop_bool_lane, Lane, LaneFault, binary_lane, unary_lane, cast_lane, splat_lane}` (`mojito-types/mlir.rs`; the last four are the evaluators of `binary`, `unary`, `simd.cast`, and `simd.make` the core table names, which the folder and the VM (`machine/mod.rs`, `machine/vector.rs`) both call), `checked::{CheckedOp::Mlir, MlirOpKind::{Pop, SimdShuffle, ArrayRepeat, ArrayGet, ArrayReplace, ArrayGep}}` (crate `mojito-checked`), `MirInstr::{Pop, Select, SimdSelect, SimdExtract, SimdInsert, SimdReduce, SimdShuffle, BuiltinCast, ArrayRepeat, ArrayGet, ArrayReplace, ArrayGep}` (`mir/ir.rs`, `pop`, `select`, `simd.select`, `simd.extract`, `simd.insert`, `simd.reduce`, `builtin.cast`, `array.repeat`, `array.get`, `array.replace`, `array.gep`), `types::ArraySize` and `ct::CtValue::PopArray` (`mojito-types`) | The checker's `infer_mlir_op` (`checker/method_calls/mlir_op.rs`) passes every name but the two ownership markers and `pop.call_llvm_intrinsic` to `infer_pop_op` (`method_calls/pop_ops.rs`), which reads the `pred`/`fastmathFlags`/`_type` attributes (`fastmathFlags` only on the ops `MlirOp::takes_fastmath_flags` names), verifies the operands as upstream's op verifiers do, and records the op with its flag as `MlirOpKind::Pop` (`Checker::record_mlir_op`, which the seal installs as the node's `CheckedOp::Mlir`); MIR carries the flag as the `fastmath` constant of `binary`, `pop`, and `simd.cast` (`MirInstr::fastmath`), the elaborator closes it per instance (`Specializer::close_attribute`, set back by `pop::scalar::set_fastmath`), `inline_parametric`'s `fold_parameter_constants` folds an inlined closed one, the concrete verifier requires a closed `#pop.fmf<flag>`, and Pliron's `fastmath_attr` (`lower/support.rs`) maps it to the LLVM flags `kgen_to_llvm/lower_pop_to_llvm.rs` writes on each float op; `Bool(value=b)` is `infer_storage_construction` (`checker/call_inference.rs`) and `SIMD[dt, n]._mlir_type` is `associated_type_from_base` (`checker/type_resolution.rs`); MIR's `lower_mlir_op` (`lower_expr/mlir_op.rs`, reached from `Flatten::mlir_expr`) emits the instruction `MlirOp::lowering` names (`binary`, `unary`, `simd.make`, `simd.cast`, `pop`, `builtin.cast`, or a lane instruction); `verify_pop` (`mir/verify/instr.rs`) checks a `pop`; the VM runs it as `Op::Pop` over the `pop_*_lane` evaluators, Pliron through `kgen_to_llvm/lower_pop_to_llvm.rs` and `lower_pop_to_llvm/arith.rs`. `pop.dtype.to_ui8` and `pop.dtype.from_ui8` (`MlirOp::PopDtypeToUi8`/`PopDtypeFromUi8`, `PopOp::DtypeToUi8`/`DtypeFromUi8`) are typed by `dtype_code_result` (`pop_ops.rs`) over `TyKind::KgenDtype` and `TyKind::Ui8` (`types::mlir_type_named`), the `#kgen.dtype.constant` attribute is `comptime_validation::dtype_attribute`, a typed constant of either type is `ParamContext::typed_constant`; the VM as a copy of the one-byte code (`Op::Copy`), Pliron as the identity on the `i8` (`kgen_to_llvm/lower_pop_to_llvm.rs`), and `builtin_cast_result` admits the `ui8`/`!kgen.scalar<ui8>` pair. A `pop.cast` to or from `bool` lanes is `simd.cast`, run by the VM's `Op::Cast` (`cast_lane`) and Pliron's `numeric_cast` (`lower_pop_to_llvm/arith.rs`). `pop.bitcast` is `simd.bitcast` (`MirInstr::SimdBitcast`): `pop_op_result` rejects closed operand and result types whose `mlir::storage_bits` differ, the concrete verifier's `bitcast_width` (`verify/concrete.rs`) an elaborated one, and the VM runs it as a copy of the operand's bits (`Op::Bitcast`), Pliron through one LLVM `bitcast` (`lower_pop_to_llvm/simd.rs`). `stdlib/std/memory/unsafe.mojo` bundles upstream's `bitcast` and `pack_bits` over it. `pop.select` is typed by `select_result` (`pop_ops.rs`) over the one-lane `bool` vector `Bool.__mlir_bool__()` gives (`mc_infer.rs`, lowered to a `simd.make` splat in `lower_expr/expr_method.rs`), lowers to `select`, is checked by `verify_select` (`mir/verify/instr.rs`), and runs as the VM's `Op::Select` and Pliron's `select` (`kgen_to_llvm/lower_pop_to_llvm.rs`); `builtin_fold::mlir_op_operator` reads it as `a if c else b` in a builtin body. The lane ops are typed by `lane_op_result` (`pop_ops.rs`); `Bool(mlir_value=s)` and `Scalar[dt](mlir_value=s)` are `call_inference.rs`. `SIMD`'s `reduce_and`/`reduce_or` are declared members over `llvm.vector.reduce.and`/`or`, whose `bool` lanes `LlvmIntrinsic::signature_error` (`mojito-types/llvm_intrinsic.rs`) admits and `llvm_intrinsic::evaluate` reduces; a lane subscript `v[i]` is the declared `SIMD.__getitem__`/`__setitem__` call (`infer_index` and `subscript_lvalue` through `Checker::nominal_struct`, `checker/indexing.rs`), whose `pop.simd.extractelement`/`insertelement` bodies lower to `simd.extract`/`simd.insert`, and `inline_parametric`'s private `setter_call` turns a `MultiSet` store into the `__setitem__` call it inlines; a SIMD lane is no MIR place. `verify_simd_lane_instruction` (`mir/verify/instr.rs`) checks them; the VM runs them as `Op::{LaneSelect, LaneExtract, LaneInsert, Reduce}` (`machine/vector.rs`), Pliron through `simd_select`/`extract`/`insert_lane`/`reduce` (`kgen_to_llvm/lower_pop_to_llvm/simd.rs`). `pop.simd.shuffle` is not an `MlirOp`: `infer_mlir_op` passes it to `infer_simd_shuffle_op` (`pop_ops.rs`), which reads its `mask` through `shuffle_mask` (a compile-time `!pop.array<n, index>`, the typed `CtValue::PopArray` attribute `comptime_validation::index_array_attribute` reads, or an attribute whose type a template leaves open, `LaneMask::Attribute`), checks it by `shuffle_result`, and records `MlirOpKind::SimdShuffle` with a known `LaneMask` or that attribute; MIR's `lower_pop_simd_shuffle` (`lower_expr/mlir_op.rs`) emits a two-operand `simd.shuffle`, and the elaborator's `close_blocks` (`native/mono/gather.rs`) lowers an attribute mask, closed by `visit_lane_mask` (`native/mono/substitute.rs`), to its lanes through `LaneMask::attribute_lanes` (`mojito-types/types.rs`), and `verify_shuffle_op` re-checks the mask against an instance's widths. The `pop.array` ops are `infer_pop_array_op` (`method_calls/pop_array_ops.rs`), which reads `_type` and the `index` attribute (`pop_array_index`) and checks the element rule (`pop_array_element`: a register-passable element, an element type parameter bounded `RegisterPassable` included); a `!pop.array`'s drop and copy run no code whatever its element (`MirDeclarations::drop_runs_no_code` and `copy_runs_no_code`, `mojito-mir/mir.rs`), and the elaborator's `Specializer::trivially` (`native/mono/availability.rs`) answers its `IsTrivially*` by its shape; the `!pop.array` spellings are `mlir_applied_type`'s arms (`mlir_array_size_operand`, `mlir_type_operand`, `checker/type_resolution.rs`) and `types::mlir_type_named`; MIR's `lower_pop_array_op` (`lower_expr/mlir_op.rs`) emits them, `verify_array_op` (`mir/verify/instr.rs`) checks them, the elaborator closes a template's index (`Specializer::close_index`, `mono/seam.rs`) and checks it per instance in `verify_array_index` (`native/mono/gather.rs`, through `Specializer::check_array_index`), and the VM runs them as `Op::{Assemble, Extract, Replace}` at byte offsets fixed at load, Pliron in `kgen_to_llvm/lower_pop_to_llvm/memory.rs` (`array_repeat`, `array_index`, `array_replace`). `pop.array.gep` is `infer_pop_array_gep` (`method_calls/pop_array_ops.rs`), which infers the element `!kgen.pointer` from its operand; `lower_pop_array_op` emits `array.gep`, reached from `mlir_expr`; `verify_array_gep` (`mir/verify/instr.rs`) checks it; the VM's `Op::Offset` advances the address by the element stride, and Pliron's `kgen_to_llvm/lower_pop_to_llvm/memory.rs` offsets the address by the element stride |
| `__mlir_op` pointer ops | `mlir::PointerOp`, `PopOp::PointerToIndex`, and `PopOp::Offset` (`mojito-types/mlir.rs`), `checked::MlirOpKind::Pointer` (crate `mojito-checked`) | `infer_mlir_op` (`checker/method_calls/mlir_op.rs`) passes `lit.ref.to_pointer`, `lit.ref.from_pointer`, `pop.pointer.bitcast`, `pop.offset`, `pop.pointer_to_index`, `pop.load`, and `pop.store` to `infer_pointer_op` (`method_calls/pointer_ops.rs`), which checks the attributes `PointerOp::attributes` lists, types the operands as the pin's verifiers do, admits a volatile access only where `isVolatile` is false (an instance assertion for a parameter one), and records the op; MIR's `Flatten::lower_pointer_op` (`lower_expr/mlir_op.rs`) writes the conversions as `pointer.convert`, the bitcast as `pointer.bitcast` (`verify_pointer_bitcast` admits two `!kgen.pointer`s), the offset as `pop offset` over the `!kgen.pointer` and its `index` (`verify_pop`; the VM's `Op::Offset` advances the address by the element stride, Pliron's `lower_pop_to_llvm/memory.rs` a byte `getelementptr`), the address as `pop pointer_to_index` (`verify_pop`; the VM copies the address, Pliron's `lower_pop_to_llvm/memory.rs` a `ptrtoint`), and the load and store as `ref.read` and `ref.write` through an untracked reference. A `pop.load` or `pop.store` carrying an `ordering` is atomic: `infer_pointer_op` records it as `MlirOpKind::Atomic` (next row) |
| Atomic `__mlir_op`s (`std.atomic`) | `mlir::{AtomicOp, AtomicOrdering, AtomicBinOp}` and `AtomicOp::ordering_error`, the one statement of which orderings each op takes (`mojito-types/mlir.rs`); `checked::MlirOpKind::Atomic`; `MirInstr::Atomic` (`mojito-mir/mir/ir.rs`, text `atomic`) | `infer_mlir_op` passes `pop.atomic.rmw`, `pop.atomic.cmpxchg`, and `pop.fence` to `infer_atomic_op` (`checker/method_calls/atomic_ops.rs`), which with `atomic_ordering_attribute`, `syncscope_attribute`, and `record_atomic_op` also serves the atomic load and store; MIR's `Flatten::lower_atomic_op` (`lower_expr/mlir_op.rs`) retypes the address to an untracked `ref` and emits `atomic`, a store and a fence with no destination and their expression's value a `Flatten::none_value` (as `lower_llvm_intrinsic` and `lower_external_call` give a call that yields nothing; the text reader's `upgrade_none_results`, `text/parse/instrs.rs`, rewrites an older artifact's `NoneType` destination so); `verify_atomic` (`verify/instr.rs`) types it and `concrete_atomic` (`verify/concrete.rs`) requires closed orderings the op takes; the elaborator closes the attributes per instance (`Specializer::close_attribute`) and rejects a refused ordering (`Specializer::check_instance`, `atomic_failure`); the VM's `Op::Atomic` (`machine/access.rs`) reads and writes at the reference's address (one thread; refused under compile-time evaluation, `VmBackend::gated`); Pliron's `lower_atomic` (`mojito-pliron/src/kgen_to_llvm/lower_pop_to_llvm/atomics.rs`, over `lower/atomics.rs`) emits LLVM's atomic load, store, `atomicrmw`, `cmpxchg`, and `fence` |
| `__is_run_in_comptime_interpreter` | `Token::IsRunInComptimeInterpreter` (crate `mojito-common`), `ast::ExprKind::IsRunInComptimeInterpreter`, `checked::CheckedOp::IsRunInComptimeInterpreter` (crate `mojito-checked`), `MirInstr::IsRunInComptimeInterpreter` (`mir/ir.rs`, `is_run_in_comptime_interpreter`) | `parse_prefix` (`parser/exprs.rs`) builds the node; inference types it `Bool`; `reads_comptime_interpreter_query` (`checker/comptime_validation.rs`) makes `reads_compile_time_alone` false over it, and the checker's `comptime` statement, `dynamic_default_reference` (`checker/statements.rs`), and `infer_template_materialize` reject an initializer, a default, or an operand reading it; MIR's `literal_or_name` (`lower_expr/expr.rs`) emits the instruction, which `sccp` leaves overdefined and no pass folds; the VM answers whether a compile-time evaluation runs the frame (`VmBackend::gated`, `machine/comptime.rs`), Pliron writes `False` (`kgen_to_llvm/constants.rs`) |
| `kgen.source_loc`, `SourceLocation`, `source_location`, `call_location` | `stdlib/std/reflection/location.mojo` (exported by `std.reflection`), `Checker::infer_kgen_source_loc_op` (`checker/method_calls/mlir_op.rs`), `MlirOpKind::SourceLoc` (crate `mojito-checked`), `MirInstr::SourceLoc` (`mir/ir.rs`, `kgen.source_loc`), `mir::resolve_source_locations` (`mir/source_locations.rs`), `mir::{SourcePoint, inline_frames, unknown_source_location}` (crate `mojito-ir`, `location.rs`), `locations::SourceTexts` (root crate, `src/locations.rs`, each text indexed by line start), `token::{line_column, LineIndex}` (crate `mojito-common`; the index places a byte by search, for `SourceTexts` and both native lowerings) | The checker types the op's `inlineCount` and `_type`; MIR's `lower_kgen_source_loc` (`lower_expr/mlir_op.rs`) emits it with its own span as its chain; the elaborator closes its count (`mono/specializer.rs`); `extend_source_locations` (`crates/mojito-dialect/src/transforms/inline_parametric.rs`) relocates it at each splice; `CompiledProgram::concrete_mir` and `artifact::run_artifact` resolve it through `SourceTexts::resolve` after the post-elaboration pipeline's body passes; the lowering through the dialects folds it instead by `mojito_dialect::transforms::resolve_source_locations`, over sites the import placed; the VM answers the parameter-context placeholder, the materialized `unknown_source_location()` (`machine/load.rs`); `verify::llvm_translation_findings` and Pliron refuse an unresolved one |
| `global_constant` and `pop.global_constant` | `stdlib/std/builtin/globals.mojo` (upstream's `global_constant`), `Checker::infer_global_constant_op` (`checker/method_calls/mlir_op.rs`), `MlirOpKind::GlobalConstant`, `Flatten::lower_global_constant` (`mir/lower_expr/mlir_op.rs`), `MirInstr::GlobalConstant`, `Instantiation::process_global_constant` (closes its value, `pop::memory::GlobalConstantOp::set_constant`), `Loader::decode_global_constant` (VM), `kgen_to_llvm/lower_global_pop_to_llvm.rs` (Pliron); the `#pop.variadic_to_array` value `ParameterList.get_span` passes it is `ParamOp::VariadicToArray` (`ParamContext::variadic_to_array`, built by `Checker::mlir_bracket_attribute`) | The static, read-only address of a compile-time value, laid out once per program. |
| `llvm_intrinsic` and `pop.call_llvm_intrinsic` | `llvm_intrinsic::{LlvmIntrinsic, FloatMath, IntMath, VectorReduction, SpliceDirection, OverloadSlot, IntrinsicFault, LaneVector, evaluate, int_lane, float_lane, fpclass_lane, reduce_ints, reduce_floats, step_lanes, scalef_lane}` (`mojito-types/llvm_intrinsic.rs`; `evaluate` computes a call's result vectors over its operands' lanes for the VM; `is.fpclass`'s `bool` lanes are `fpclass_lane`, its class test an `immarg` `index_operand`; AVX-512 `scalef`'s lanes are `scalef_lane`, its rounding an `immarg` `index_operand`; `pshuf.b.128`'s and `tbl1`'s lanes are `LlvmIntrinsic::table_lookup`; a shuffle's lanes are `LlvmIntrinsic::shuffle_sources`, its index operand `index_operand`/`index_is_immediate`/`index_error`, the comptime interpreter's refusal `compile_time_error`, and `deinterleave2`'s literal-struct arity `result_elements`), `checked::MlirOpKind::{LlvmIntrinsic, StructExtract}` (crate `mojito-checked`), `MirDeclarations::translated_type` (`mir.rs`, the result type LLVM translation sees), `MirInstr::CallLlvmIntrinsic` and `Const::llvm_intrinsic` (`mir/ir.rs`, `llvm.intrinsic`), `stdlib/std/sys/intrinsics.mojo` (`llvm_intrinsic`, `_RegisterPackType`, `expect`, `likely`, `unlikely`, `assume`) | `infer_mlir_op` sends `pop.call_llvm_intrinsic` to `infer_llvm_intrinsic_op` (`checker/method_calls/llvm_intrinsic.rs`) and `kgen.struct.extract` to `infer_kgen_struct_extract_op` (`checker/method_calls/mlir_op.rs`, the element typed by `Checker::tuple_storage_element`, `indexing.rs`; MIR's `lower_kgen_struct_extract`, `lower_expr/mlir_op.rs`, reads it as a tuple-storage `index.get`), and `mlir_applied_type` resolves `!kgen.struct<~Ts.values>` to tuple storage (`mlir_param_pack_struct`, `type_resolution.rs`); `infer_llvm_intrinsic_op` which builds `intrin` and `hasSideEffects` with the one compile-time builder (a `StringLiteral` binder's `s.value` is `ParamContext::field`, folded per instance), rejects a closed name outside the table or a closed non-struct signature it refuses, and records the call with the position of a heterogeneous collector operand (`types::is_heterogeneous_collector`); `Bool.__mlir_i1__` is an identity in `mc_infer.rs` and `lower_expr/expr_method.rs`; a `VariadicPack`'s `get_loaded_kgen_pack` is its declared member (`stdlib/std/builtin/variadics.mojo`). MIR's `lower_llvm_intrinsic` (`lower_expr/mlir_op.rs`) emits the instruction; `inline-parametric` substitutes and folds its constants (`fold_parameter_constants`); the elaborator closes them and rejects a reached call outside the table or its signatures on the translated result type (`Specializer::decide_llvm_intrinsic`, `mono/seam.rs`, over `check_llvm_intrinsic` and `translated_type`), and `Instantiation::expand_pack_spreads` (`native/elaborate/spreads.rs`) passes the pack's elements. `verify_llvm_intrinsic` (`verify/instr.rs`) checks the spread and `concrete_llvm_intrinsic` (`verify/concrete.rs`) the elaborated call; after the post-elaboration pipeline, `check-llvm-translation` (`mojito_dialect::transforms::translation_check`, the last of `finish_concrete`'s optimizing passes) refuses what LLVM translation does, by the rule `verify::llvm_translation_findings` states (`verify/concrete.rs`: a non-constant `immarg` index or one LLVM's verifier rejects), the index folded by `canonicalize`'s `lit.ref.pack.extract` fold, `sroa`, `mem-2-reg`, and `sccp`; the VM runs it through `machine/vector.rs` by `llvm_intrinsic::evaluate` (refusing under compile-time evaluation what LLVM cannot constant fold, `VmBackend::gated`), Pliron through `lower_llvm_intrinsic` (`kgen_to_llvm/lower_pop_to_llvm/simd.rs`) |
| `Pointer`'s raw values `!kgen.pointer` and `!lit.ref` | `TyKind::{KgenPointer, Ref}` (`mojito-types/types.rs`, MIR types `kgen_pointer`/`ref`, `lit_ref` read as an alias of `ref`; a `!lit.ref` is `TyKind::Ref`, upstream's one reference type, holding a `RefTy`, whose `origin` and `mutability` are a `Pointer`'s `origin` and `mut` arguments, `Origin::canonical_pointer_parts` in `mojito-types/origin.rs` their canonical form), `MirInstr::PointerConvert` (`mir/ir.rs`, `pointer.convert`) | `Checker::associated_type_from_base` (`checker/type_resolution.rs`) reads `Pointer[T, o]._mlir_type` and `._mlir_lit_ref` as the declaration's `comptime` members, through its declared-member arm, and `mlir_applied_type` the brackets ``__mlir_type[`!kgen.pointer<`, T, `>`]`` and ``__mlir_type[`!lit.ref<`, T, `, `, o._mlir_origin[, `, `, `0`], `>`]`` (`mlir_lit_ref_type`, its origin read by `mlir_origin_operand`, which `mlir_ref_pack_type` shares). `p._get_kgen_pointer()`, the casts, and both `Pointer[T, o](_mlir_value=)` overloads are the declared struct's bodies in `std/memory/pointer.mojo`, reached as any declared member or initializer is (`declared_receiver_member`, `infer_construction`); `Checker::infer_member`'s field arm (`indexing.rs`) types the `p._mlir_value` read from the declared field through `member_struct`; `Checker::infer_mvalue_as_litref` types `__get_mvalue_as_litref(place)` through `infer_place_address` (a call's reference result, `p[]` included, is the `!lit.ref` itself under its declared origin; any other place's is the `RefTy` under the place's origin and `mut`, a `ref[o]` binding's, receiver included, the binder its clause names (the struct's or the signature's own) and its declared `mut`, through `Checker::clause_bound_place` (`origins/ref_params.rs`), which `origin_of`, `reference_argument`, and `solving_reference_actual` read too), recording the call as `AddressOp::MvalueAsLitRef`, which MIR lowers as a `ref.make` of the place (`lower_expr/address_op.rs`); the declared `Pointer.__init__(to=)` body takes it. `Checker::infer_address_builtin` (`operators.rs`, reached from `infer`'s `Call` arm) checks `__get_litref_as_mvalue(r)` as the builtin node `AddressOp::LitRefAsMvalue` and `__get_address_as_owned_value(k)` as `AddressOp::OwnedValue` over `k` (the declared `unsafe_take_pointee` body calls the builtin), which a discard (`record_discarded_owned_address_value`, reached from the checker's `_ =` arm) turns into `AddressOp::DestroyOwnedValue`, and rejects a read of `__get_address_as_uninit_lvalue(k)`; `Checker::check_uninit_lvalue_assignment` (`operators.rs`, reached first from `check_set_place`) checks `__get_address_as_uninit_lvalue(k) = value` by recording the place as the builtin node `AddressOp::UninitLvalue` over `k`, which `Flatten::lower_set_place` (`lower_stmt.rs`) finds (`Node::uninit_lvalue`) and stores through with `write_uninit_lvalue` (`lower_expr/address_op.rs`), at offset 0 of `k` held as the untracked `Pointer[T, MutUntrackedOrigin]` the storage instructions address through; the checked arena's `spelled_construction` carries a `mut`/`ref` argument's or `ref` binding's place use onto the spelled node, and `reference_actual` and the returned-reference origin rules read through it. MIR's `Flatten::pointer_convert` (`lower_expr/expr_call.rs`) emits `pointer.convert` for a member read (`expr_access.rs`), keyed on the object's checked pointer type (`Node::is_pointer_mlir_value_read`, `mir/facts.rs`), as `lower_pointer_field_store` does the store; the facts' `CheckedOp::Call` arm lends the place a declared `Pointer` initializer's checked result names. `verify_pointer_convert` (`mir/verify/instr.rs`) checks it, `reference_capability` (`verify/subscripts.rs`) takes a `!lit.ref` as a handle, the VM copies the address (each of the three types is one pointer at the native layout), and Pliron copies the `ptr`. A write to `p._mlir_value` is rejected in `check_place` (R1681). `infer_pointer_method`'s `unsafe_bitcast` arm records `PointerConvert { origin: Some(o), bitcast: true }` and binds `[U]` as a `U_PARAMS` attribute; `Flatten::invoke_expr` (`expr_call.rs`) lowers it to `MirInstr::PointerBitcast` (`pointer.bitcast`, `Node::is_pointer_bitcast`), the facts' method arm lends the receiver's place as an origin cast's does, `verify_pointer_bitcast` checks it, Pliron copies the `ptr`, and the VM copies the address (`Op::Copy`). A typed access through it reads or writes the bytes at the address at the access's type, so a retype from a `!pop.array` to its element (`MaybeUninit.unsafe_ptr()`) addresses element 0 as `pop.array.gep` does, and a view of differing layout covers the bytes it addresses. A libc byte buffer is a byte range of an allocation (`machine/host.rs`), so a byte view or a frame byte array is a buffer too. |
| `Pointer`'s memory members and `__get_address_as_owned_value` | `stdlib/std/memory/pointer.mojo` (upstream's `unsafe_write` overloads, `unsafe_write_move_from`, `unsafe_take_pointee`, `unsafe_deinit_pointee`, `unsafe_deinit_pointee_with`), `Checker::infer_spelled_address_builtin` and `record_discarded_owned_address_value` (`checker/operators.rs`), `checked::AddressOp::{OwnedValue, DestroyOwnedValue}` (crate `mojito-checked`), `Flatten::address_expr` (`lower_expr/address_op.rs`), `is_pointee_destroy` (`mojito-hir/hir.rs`) | The members are declared bodies over the two `!kgen.pointer` builtins, resolved as any declared member (`POINTER_RULE_MEMBERS` no longer names them). The owned value's take lowers as a `var` transfer: `pointer.take` into a fresh slot, then `var.use` (`forward` when the operand is bound owned, else `move`, which `name_constructors` names the element's move initializer), so a bound, returned, or written value runs one move as at the pin; a discard lowers to `pointer.destroy` with the element only as a type operand, binding nothing. |
| `VariadicPack`'s reference pack `!lit.ref.pack` | `TyKind::LitRefPack` (`mojito-types/types.rs`, MIR type `lit_ref_pack`; its origin an `Origin` beside a `Mutability`, as a `!lit.ref`'s), `stdlib/std/builtin/variadics.mojo` (`VariadicPack`, exported by the prelude and `module::implicit_public_identity`) | `mlir_applied_type` resolves ``__mlir_type[`!lit.ref.pack<:param_list<`, Trait, `> `, Ts.values, `, `, origin._mlir_origin, `>`]`` through `mlir_ref_pack_type`, whose elements `mlir_type_list_elements` reads as `mlir_param_pack_struct`'s do (`checker/type_resolution.rs`); `infer_kgen_struct_extract_op` (`checker/method_calls/mlir_op.rs`) types `lit.ref.pack.extract` as the element's `!lit.ref` under the pack's origin, recording `MlirOpKind::StructExtract`, which MIR lowers to `MirInstr::StructExtract` (`struct.extract`, upstream's `kgen.struct.extract`, `lower_kgen_struct_extract`), whose element types `types::literal_struct_elements` names and `verify_struct_extract` (`verify/instr.rs`) checks; `LayoutCx::layout_of` (`mojito-native-core/layout.rs`) lays it out as one pointer per element. A call builds one for a `read` collector (`MirInstr::MakeRefPack`, `lit.ref.pack.create`, verified by `verify_ref_pack_create`), which `lower-lit` makes the `struct.create` of its references (`lower_lit.rs::lower_ref_packs`, verified by `verify_literal_struct_creation`) and `canonicalize` folds an element `struct.extract` of; `VariadicPack` declares upstream's `get_as_kgen_pack` (the `rebind` of the pack to the `!kgen.struct` of `!kgen.pointer`s it lowers to, `types::ref_pack_pointers`, which `verify::types_agree` holds when the elaborator's `discharge_rebinds` judges it, `mem-2-reg`'s `slot_typed` reads a pack's slot at, and `canonicalize`'s literal-struct extract fold and dead-copy erasure see through) and `get_loaded_kgen_pack`, typed through the `variadic_ptr_map` and `variadic_ptrremove_map` parameter expressions (`ParamContext::{list_pointer_map, list_pointer_remove}`, `mojito-types/param_expr.rs`, read by `mlir_bracket_attribute`'s arms, `checker/constraints.rs`) and the `!kgen.struct<:param_list<type> L>` of their list (`mlir_param_list_struct` and `Checker::param_list_tuple`, `checker/type_resolution.rs`); its ``__mlir_op.`kgen.struct.load_indirect` `` (`infer_kgen_load_indirect_op`, `checker/method_calls/mlir_op.rs`, recording `MlirOpKind::StructLoadIndirect`) lowers to `MirInstr::LoadIndirect` (`lower_kgen_load_indirect`, `verify_load_indirect` over `types::pointer_struct_pointees`), which the elaborator's `transforms::pack_spreads::expand_pack_spreads` expands per element (`native/elaborate/spreads.rs`), and `sub_spread_types` (`mono/substitute.rs`) and `types::list_spread_elements` close the tuple storage spreading the open pointer list, which a member read on a receiver over a caller's open pack names through `forwarded_pack_lists` (`checker/generics.rs`, `substitute_at`) and the elaborator's `unify` binds a pack from; the VM holds the pack as a C struct of one address per element, Pliron (`lower_literal_struct_create`, `lower_struct_extract`, `places.rs`) as storage of one pointer per element. |
| `IntLiteral[value]`/`FloatLiteral[value]` as a literal's type | the declared struct's `TyKind::Struct` application, `Ty::{int_literal_of, float_literal_of, int_literal_at, float_literal_at, of_literal_value}`, `TyKind::{int_literal_slot, float_literal_slot, numeric_literal_slot, int_literal_value, float_literal_value}`, `LangItem::{IntLiteral, FloatLiteral}` and `Ty::new`'s fold of a closed slot (`canonical_numeric_literal_application`), `MirDeclarations::struct_instance` and `StructReads::layout` (`mojito-mir`), `FloatLiteral::pop_attribute_spelling` (`mojito-common`), `types::int_literal_as_float`, `ParamContext::literal_node_meta` (`param_expr.rs`), MIR text's `upgrade_bare_literals` (`parse/instrs.rs`) | A literal `4` is typed `Struct("IntLiteral", [Val(PopIntLiteral(4))])` (`infer_impl`, MIR's constant types); every literal type carries its value, a constant or a symbolic `!pop.int_literal`/`!pop.float_literal` residual. An `IntLiteral` reaches a `FloatLiteral` through the declared `@implicit FloatLiteral.__init__(IntLiteral[_])`, whose result the parser reads as its `out self` (`parse_method`), so `IntLiteral`'s `FloatLiteral`-taking `+ - *` and `/` are declared dunders typed `type_of(FloatLiteral(self) OP rhs)`, and deduction binds a `FloatLiteral` binder from an `IntLiteral` argument as `#pop<int_to_float_literal>` of its slot, folded when closed (`int_literal_as_float`); a literal-domain polynomial node's meta is the `IntLiteral` of its `#pop` image (`literal_node_meta`). An operator over two value-carrying literals is the declared dunder of `stdlib/std/builtin/{int,float}_literal.mojo` (`Checker::infer_literal_operator`, `operators.rs`), whose `#pop<int_literal_bin>`/`float_literal_bin`/`…_cmp` attribute the checker reads (`literal_binary_attribute_op`, `constraints.rs`) as the arithmetic or comparison `ParamOp` over `!pop.int_literal`/`!pop.float_literal` operands (`ParamContext::build_pop_literal`, folded by `param_expr::fold::fold_infix`). `nominal_parts` answers the struct, so `declared_receiver_member` resolves the struct's members, and the elaborator declares the field-less struct under its template name (`as_non_simd_struct`), which `MirDeclarations::struct_instance` reads at the application's value: `IntLiteral[v]()`, `Self()`, `{}`, and a `T()` bound to a literal call the declared `__init__(out self)`, a `copy=` construction and `.copy()` the declared copy, and a `struct.create` of it is the VM's zero-sized register and Pliron's empty struct (`kgen_to_llvm/lower_kgen_to_llvm/aggregates.rs`). `as_non_simd_struct` answers the application as the struct it is, so its conformances are the declared struct's (the struct arms of `Checker::conformance` and the elaborator's `type_conforms`); a compile-time literal value still folds its operators through the shared folder (`folds_as_struct`, `constraints.rs`), a literal owns no droppable storage (`owns_droppable_storage`, `may_alias_owned_storage`), and a read its use materializes is never a borrowed place (`lower_borrowed_name_read`). Mono's `declared_operator_receiver` dispatches its operators to the declared dunders, a pair no dunder takes materializes its left operand (`infer_infix`), and `StructReads::layout` counts its `value` read wherever the type is. `struct_origin_mismatch` words a value mismatch as the pin does. The checker (`solve_value_args`) and the elaborator (`unify`, `substitute_ty`) bind and close a symbolic value; mangling keys a carried value as its application (`ty_raw_in`), MIR text writes it as the `struct_type` it is (a bare atom older than 1.172 takes its defining `const`'s value), and the verifier holds a literal register to its own type (`types_compatible`) and rejects an operator with a literal beside a non-literal operand (`verify_value_instruction`). Below the MIR waist a literal register carries no value: the VM holds it in no bytes, its `literal.materialize` imaging the literal `crossing::literal_vm_to_ct` reads off the closed type. An implicit conversion of a literal into a `SIMD` is admitted by `SIMD`'s declared `@implicit` `IntLiteral` and `FloatLiteral` initializers, which `implicit_conversion_constructor` selects as any struct's when `types::splats_to`, now only the closed-lane `MaterializeLiteral` fold, does not admit it; `record_literal_materializations` selects the `FloatLiteral` one for every `FloatLiteral[v]` it converts into a `SIMD`, since that initializer is no builtin body, so the instance's assert decides. |
| `StringLiteral[value]` and `pop.string.size`/`pop.string.address` | `stdlib/std/builtin/string_literal.mojo` (the struct, exported by the prelude through `implicit_public_identity` and its import, `mojito-module`), `param_expr::ParamOp::StringSize`/`StringAddress` with `fold::fold_string_size`/`fold_string_address` (`mojito-types`), `types::static_string_address_ty`; the literal's type: the struct's `TyKind::Struct` application, read through `TyKind::{string_literal_value, is_string_literal}`, built by `Ty::string_literal_of`, and canonicalized by `Ty::new` (`canonical_string_literal_application`), `LangItem::StringLiteral`, `types::nominal_parts`, `Checker::{declared_receiver_member, struct_origin_mismatch}`, `generics::solve_value_args`, `StructDeclaration::self_type` (crate `mojito-checked`), the elaborator's `substitute_ty` and `unify` (`mono/substitute.rs`, `mono/unify.rs`) | The parser reads `StringLiteral`, bare or applied, as a `Type::Named` (`parser/types.rs`); as a run-time parameter annotation the bare name auto-parameterizes (`auto_parameterize.rs`), and mono's `is_symbolic` and `unify` solve its binder from the argument's literal type. `infer_mlir_op` sends both ops to `infer_string_op` (`checker/method_calls/mlir_op.rs`), which builds a compile-time `!kgen.string` operand and records the folded op as a `DecidedOp::ParamConstant`, or records a run-time operand's op as `MlirOpKind::Pop` (`MlirOp::PopStringSize`/`PopStringAddress`), which MIR lowers to `pop` (`PopOp::StringSize`/`StringAddress`, checked by `verify_pop`), the VM reads as the `MjStrDesc`'s `len`/`data` words or a literal type's interned text (`machine/constants.rs`), and Pliron reads from the `MjStrDesc` descriptor (`kgen_to_llvm/lower_pop_to_llvm.rs`); `pop.string.address` is admitted only in the bundled `string_literal.mojo` and `string.mojo` (`overload_support::is_bundled_kgen_string_source`). A run-time `!kgen.string` is an `MjStrDesc` on the VM and natively (`layout.rs`, `lower_ty`, a constant through `lower-global-pop-to-llvm`'s `store_image`, a closed list of them through its `intern_image`); a literal's run-time `.value` records its parameter constant (`infer_member`, `checker/indexing.rs`), and a call returning one lifts as a compile-time application (`lifted_application`, `ListedCallable::applicable`). MIR reads that value as a parameter constant; `Const::of_parameter_value` (`mir/ir.rs`) keeps a frozen pointer read at a pointer type, which `CtValue::is_materialized_constant` admits. Both backends take its image from the shared materializer, its bytes interned text (`machine/constants.rs`; `kgen_to_llvm/constants.rs`). A literal `"ab"` is typed `Struct("StringLiteral", [Val(KgenString("ab"))])` (`inference.rs`, MIR's `constant_at`), and `Ty::new` folds a closed slot of an application `StringLiteral[v]` to its text, as it does `SIMD`'s; an application with a known or `!kgen.string`-typed symbolic argument is a literal type (`string_literal_value`), whose run-time value is the empty struct its type carries the text of: the VM's zero-sized register (frozen by `crossing::literal_vm_to_ct`) and Pliron's empty struct; its copy, its register passability, and mono's `declared_operator_receiver` are the declared struct's, and `as_non_simd_struct` answers its application as any struct's (`member_table_name` answers a known text's instance ahead of it), but `MirDeclarations::field_types` (R1971) still leaves it out; a builtin body's `return {}` folds as the declared result type's `__init__()` (`initializer_call`, `builtin_fold.rs`), a field-less value at a known literal type is the text constant (`ParamContext::struct_value`), and a signature's result reads its receiver and runtime parameters as typed names (its registered signature), so `StringLiteral.__add__` folds in the parameter domain; a materialization records its constructor's own solved arguments (`materialize_at`, `conversion_instantiation`); the elaborator keeps a literal's type under its template name, closing its text ahead of the struct arm (`substitute_ty`), so a literal receiver carries its instance in its slots rather than a `self_instance` (`carries_instance_in_slots`, `mono/infer.rs`; R2065); `nominal_parts` answers it as `StringLiteral[value]`, so a member the struct declares resolves there first (`declared_receiver_member`, `infer_intrinsic_receiver_call`), `Bool(x)` and `not x` reach `__bool__` (`Specializer`'s conversion rewrite, `prefix_op`), and `type_member_value` reads `type_of(x).value`. `StringLiteral[v]()`, `Self()`, and `Self(copy=x)` are the declared struct's `__init__` and copy, as any struct's construction is, and a brace `{}` at a literal type reaches `infer_instance_construction`'s struct arm (`instance_construction`); MIR's `default_construction` (`type_construction.rs`) calls the declared `__init__` of the closed instance the elaborator declares (`declare_string_literal_instance`). A literal's comparisons and `+` are the struct's dunders (`infer_infix`, `checker/operators.rs`, keeping literal-pair rules only for an unlinked program); a reflected operator is the `NodeFacts::reflected_operator` flag, so its result may also be a materialized borrow source. A literal's text solves a `StringLiteral[v]` binder in the checker (`solve_value_args`, `ct_value_ty` against a literal slot) and the elaborator (`unify`), and `substitute_ty` closes a symbolic text. Every string literal type carries its text (R1861); the MIR verifier holds a literal to its own type, two texts being two types (`types_compatible`), and MIR text reads a pre-1.174 bare `StringLiteral` register row from its defining `string` `const` (`upgrade_bare_literals`, `text/parse/instrs.rs`). Mangling spells a value-carrying literal as its application (`ty_raw_in`), and MIR text writes it as the `struct_type` it is (`text/write.rs`). `#kgen.param.identical<a, b> : !kgen.scalar<bool>` is `ParamContext::identical` (`mlir_bracket_attribute`). A typed ``#lit.struct<{field = v}> : T`` is `Checker::lit_struct_attribute` (`checker/constraints.rs`), a frozen `CtValue::Struct` whose fields `lit_struct_field` parses at their types, read from `StructInfo::declared_field_types` when a module alias (the bundled `Scalar`'s length) reads it before the typed fields register. |
| `Origin`, `ImmOrigin`, `MutOrigin`, and the named origins | `stdlib/std/origin/__init__.mojo` (the `Origin[mut: Bool, _mlir_origin: _LitOriginTypeOfMut[mut], //]` struct, with upstream's builtin `__init__`, its `@implicit` immutable conversion, `unsafe_mut_cast`, and the `comptime` members `_get_element[index]`, `_get_owned_interior[name]`, and `_subtree`, the two `comptime` aliases, upstream's named origins as `Origin[_mlir_origin=__mlir_attr[…]]()` values (`ImmStaticOrigin`, `UntrackedOrigin`, `AnyOrigin`, `UnsafeAnyOrigin`, and their `Imm`/`Mut` aliases), `OriginSet` as `!lit.origin.set` (`TyKind::LitOriginSet`, MIR type `lit_origin_set`), and upstream's `_LitOriginTypeOfMut[mut]`, whose `!lit.origin<mut>` is `TyKind::LitOrigin` over a `LitOriginMut` slot (`mojito-types/types.rs`, MIR type `lit_origin`), resolved by `mlir_applied_type`'s `mlir_bool_operand`; exported by the prelude through `implicit_public_identity` and its import, `mojito-module`, whose `BUILTIN_MODULE_EXPORTS` no longer names an origin) | A module `comptime` whose value is an origin is recorded before any declaration reads one (`Checker::declare_origin_values` into the `origin_values` table, `OriginValueDecl`, exported as `InterfaceTable::OriginValues`), and every origin slot reads a named origin through its declaration (`Checker::named_origin_value`, `origins/binders.rs`; a removed alias such as `StaticConstantOrigin` names none), `Origin` itself is tested through `LangItem::Origin` and its declaration (`Checker::{is_library_origin, library_origin}`, `declarations.rs`), and the aliases the checker prints or synthesizes are `comptime` lang-item rows (`LangItem::{ImmOrigin, MutOrigin, ImmStaticOrigin, ImmUntrackedOrigin, MutUntrackedOrigin, OriginSet}`), the raw attribute through `Checker::lit_origin_attribute` and `Origin::{from_lit_attribute, lit_attribute}` (`mojito-types/origin.rs`). The signature lowerings that hold no checker read the declarations through the `origins/sig.rs::OriginDecls` trait the checker implements (`lower_ref_sig`, `lower_sig_origin_expression`, `validate_origin_expr`, `view_return_interior_tags`, `ref_binding_is_writable`): a named origin's value, a conversion's operand and mutability, and a projection (`OriginDecls::projection`, an `OriginProjection`'s base and `ProjectionKind` operand). `Checker::origin_projection` (`origins/binders.rs`) reads `base._get_owned_interior[tag]`, `base._get_element[index]`, and `base._subtree` through `Origin`'s declared members (an `OriginProjection`'s `ProjectionKind`), whose checked values' origins are `Origin::Projected` over the struct's own `_mlir_origin` (an interior's tag the member's `StringLiteral` binder, an element's index its `Int` binder); `lit_origin_attribute`'s `origin_projection_in` reads their `#lit.interior.origin`, `#lit.origin.element`, and `#lit.origin.subtree` attributes in the declaration, and `member_subject` (`constraints.rs`) types an `Origin` binder (`origin` of `comptime E[origin: Origin] = origin._subtree`) as its `Origin`, whose members a compile-time read folds. An origin argument applying such an alias or member (`E[origin_of(x)]`, `List._InteriorOrigin[o]`) binds each `Origin` binder's implicit `_mlir_origin` from its operand (`declared_partial_arguments`, `declarations.rs`) and the origin into the folded value's type (`apply_parametric_value`'s `declared_origin_bindings`, `constraints.rs`), and `Checker::applied_origin_value` (`origins/binders.rs`) reads it there; a signature naming a place it cannot resolve leaves the slot to the call, and the call's contract lowers the application as its declared path below the operand (`Checker::applied_origin_projection`, `OriginApplication`, through `OriginDecls::application` in `lower_ref_sig`, `lower_sig_origin_expression`, `origin_roots`, `validate_origin_expr`, and `view_return_interior_tags`). A generic one is `AliasBody::OriginValue`, whose application `value_alias_application` builds as the construction `origin_construction` spells. The parser records an origin binder's bound as spelled, `Origin[mut=e]` as its value type like any other application, and preparation leaves an alias-typed bound as spelled. The check classifies a binder by its annotation's resolved type (`Checker::{binder_annotation_type, origin_binder_decl}`, `declarations.rs`): an `Origin`, or a raw `!lit.origin<m>`, which sets `ParamDecl::Origin`'s `lit` (`mojito-types/types.rs`, MIR text's optional `lit` field), and an `Origin` whose `_mlir_origin` argument names a raw sibling (`o: Origin[mut=m, _mlir_origin=r]`, an origin binder's implicit `$_mlir_origin_o`), which sets its `mlir_origin` (`Checker::origin_struct_slot`; MIR text's optional `mlir_origin` field, schema 1.239; `verify/scope.rs::misnamed_raw_origins` rejects a link to a binder not declared raw); `origins/sig.rs::raw_origin_argument` reads `X._mlir_origin` as `X`'s origin for `resolve_origin_param_arg`, `explicit_origin_argument`, and `mlir_origin_operand`, and `check_origin_argument_representation` (`type_resolution.rs`, run by `bound_bracket_origins` for calls and types alike) rejects a raw origin in an `Origin` slot and the reverse. Type-member reads of a parameter (`value_type_argument`, `struct_parameter_at`, `member_value_type`, `constraints.rs`; `is_parameter_member`, `indexing.rs`) look the name up in the whole declared list, so an origin's `mut=` binder reads back. A binder's origin sites still read `bounds == ["Origin"]` (R2340, R2341). A conversion `X(o)` is read through `Origin`'s declared `@implicit __init__` by `Checker::origin_conversion` (`origins/binders.rs`), which resolves the callee `X` as a type (an alias or the bare struct included), instantiates the declared result's origin with the operand's, and rejects a callee whose `mut` the result does not have (`declarations.rs::no_constructor_match`); `origins/sig.rs::conversion_operand` gives the operand, and `removed_origin_cast_from` keeps the `cast_from` migration diagnostic. Before the check, the checker's own classify any one-argument call over an origin as an origin argument, naming no callee. `resolve_comptime_alias`'s `alias_infer_only_application` (`type_resolution.rs`) takes an alias's keyword argument for an infer-only parameter its struct application leaves unbound, `check_origin_argument_representation`'s `origin_argument_is_raw` reads a raw binder's rawness from its declaration, and `Checker::origin_typed_value` reads `v._mlir_origin` from a value's type; `generics.rs::substitute_values` binds a `TyKind::LitOrigin`'s mutability operand, so an applied `_LitOriginTypeOfMut[m]` names `m`. Upstream's `#lit.origin.mutcast` is `Origin::MutCast(base, LitOriginMut)`, built only through `Origin::mut_cast` (`mojito-types/origin.rs`), which `ImmOrigin(o)` (`Origin::immutable`) is at `False`; MIR text spells it `origin_immutable` at `False`, else `origin_mut_cast`. `Checker::origin_method_cast` (`origins/binders.rs`) reads `o.unsafe_mut_cast[m]()` from the bundled method's checked result type, `lit_origin_attribute`'s `origin_mut_cast_in` reads the attribute in the declaration itself, `Checker::fold_origin_mut_cast` (`generics.rs`) folds a cast to its base's own mutability, and the checker-less signature lowerings recognize the call by spelling (`origins/sig.rs::origin_mut_cast_syntax`, `cast_sig_mutability`). |
| `std.utils.StaticTuple` | `stdlib/std/utils/static_tuple.mojo` (upstream's file, exported by `std/utils/__init__.mojo`), over the `pop.array` ops' row; its `lit.ownership.mark_initialized` is admitted by `overload_support::is_bundled_ownership_marker_source`, and the VM holds the `uninitmem` its inlined default initializer leaves as bytes holding no value (`Op::Uninit`). `index` is `stdlib/std/builtin/int.mojo`'s, which the prelude imports; `std.reflection`'s root re-exports the builtin `reflect` from the docstring-only `std/reflection/reflect.mojo` (`BUILTIN_MODULE_EXPORTS`). A compile-time parameter's name shadows an imported one through the linker's `without_parameter_names` (`mojito-module/module.rs`), and MIR's `identifier_read` reads a recorded parameter value before a same-named function. |
| `std.collections.Array` | `stdlib/std/collections/array.mojo` (upstream's storage, `_array: !pop.array<length, T>`, over the `pop.array` ops' row): `Array(uninitialized=)`'s `lit.ownership.mark_initialized` is admitted by `overload_support::is_bundled_ownership_marker_source`; copy, move, and `_ArrayIterOwned` run over upstream's `unsafe_uninit_copy_n`, `unsafe_uninit_move_n`, and `unsafe_destroy_n` (`stdlib/std/memory/memory.mojo`, re-exported by `std.memory`), and `__deinit__` over `Span.unsafe_deinit_elements` (`stdlib/std/span.mojo`, a `@__allow_legacy_custom_self_type` member over the bundled `MutSpan`). The elaborator's `ty_equivalent` (`mono/equiv.rs`) compares a `!pop.array` field's element types as it compares struct arguments, origins erased, so two substitutions of one instance agree. |
| `std.utils.IndexList`, `Index`, `product` | `stdlib/std/utils/index.mojo` (upstream's file, exported by `std/utils/__init__.mojo`, its departures listed in its header), over `std.utils.StaticTuple`'s row; `_int_type_of_width` is `stdlib/std/builtin/dtype.mojo`'s. A leading-dot value-parameter default (`element_type: DType = .int64`) is rooted at the parameter's type by `Checker::value_param_decl` (`checker/declarations.rs`) over `inference::contextual_parameter_base`, which the bracket path in `checker/type_resolution.rs` shares. |
| `SIMD`'s declaration and its declared members | `stdlib/std/simd.mojo`, `LangItem::Simd`, `types::nominal_parts` and `Ty::new`'s canonicalization of the application (`canonical_simd_application`, crate `mojito-types`), `Checker::{nominal_struct, declared_receiver_member}`, `StructDeclaration::self_type` (crate `mojito-checked`), `Specializer::declares_witness` (`mono/instances.rs`), `symbol::member_table_name` (crate `mojito-symbol`), `Specializer::{declare_simd_instance, instance_declaration, table_owner, slot_instance_ty}` (`mono/specializer.rs`) | A closed `SIMD` type's instance has a concrete struct declaration (`SIMD$mono$VDType$int32$VSIMDLength$4$`) whose member table names the members a backend reaches from the type: `declare_simd_instance` declares it when the first such member is demanded (display today), `table_owner` files the `SIMD` members the elaborator instantiates under it, `member_table_name` is the one name every consumer reads from the type, and `SymbolTable::type_uses` keeps it live for every register of the type. A `SIMD[dtype, length]` application is the declared struct's `TyKind::Struct`, its arguments a `DType` and a `SIMDLength` value (or expression); `Ty::new` folds closed slots so `Int`, `Scalar[DType.int]`, and `SIMD[DType.int, SIMDLength(1)]` are one type, and `TyKind::{as_simd, known_simd, is_simd}` decode it. The elaborator keeps a closed `SIMD`'s name and arguments (`substitute_ty`), as upstream names the application, so `Ty::int()` stays one type below it; its instance's table stays under `member_table_name`. A rule written for a declared struct other than `SIMD` reads `TyKind::as_non_simd_struct` (or `is_non_simd_struct`) rather than matching `TyKind::Struct`, since `SIMD`'s operators, copies, and lanes are still the compiler's rules. The checker reads a member `std.simd` declares from the declaration first (`resolve_receiver_method`, `struct_dunder_signature_for`, `len_result_for_type`), and a `SIMD` construction takes a declared `__init__` where its arguments select one (see the `SIMD` construction row), and a construction no declared initializer selects is rejected. Conformance of a `SIMD` to a trait the declaration lists, or one such a trait refines, is the declaration's: `Checker::conformance`'s `SIMD` arm answers it through `struct_conformance`, and the elaborator's `Specializer::decide_type_conforms` (`mono/availability.rs`) through the `SIMD` template; `conformance::modeled_conformance` keeps only the traits `std.simd` does not declare yet. `std/sys/info.mojo` bundles `bit_width_of` and is `size_of`'s home in `BUILTIN_MODULE_EXPORTS` (`mojito-module`), and `std/builtin/dtype.mojo` bundles `_uint_type_of_width`, `_integral_type_of`, and `_unsigned_integral_type_of`. `std/utils/numerics.mojo` bundles `FPUtils`, `nan`, `isnan`, `inf`, `neg_inf`, `max_finite`, `min_finite`, `max_or_inf`, `min_or_neg_inf`, `isinf`, and `isfinite`; `inf` through `min_or_neg_inf` are behind the declaration's `comptime` members `MAX`, `MIN`, `MAX_FINITE`, and `MIN_FINITE`. `std/math/` is upstream's package (`__init__.mojo`, `math.mojo`, `constants.mojo`); the compiler names its traits by the declaring module `std.math.math` (`implicit_public_identity` in `mojito-module`, and `conformance::modeled_conformance`'s linked-name prefix). A `SIMD` dtype slot spelled as the enclosing struct's `comptime` member (`Scalar[Self.integral_type]`) folds as the expression `Self.integral_type` does (`Checker::dtype_from_arg`, `checker/annotations.rs`). A `SIMD` method's `self` is that type at the struct's binders (`StructDeclaration::self_type`). The elaborator binds a `SIMD` receiver's `dtype` and `length` (`infer_call`), names the method's instance by them before its own arguments, owned by no struct instance (the instance's declaration only tables it), and selects `SIMD`'s witness for a trait-dispatched call (`declares_witness`). The VM runs the `call` of a declared member as any call, and Pliron calls the compiled instance, passing a by-reference `mut` receiver by address (`kgen_to_llvm/lower_kgen_to_llvm/calls.rs`). The reductions `reduce`, `reduce_add`, `reduce_mul`, `reduce_min`, and `reduce_max` are upstream's declared `reduce` tree: its closure overload's `FuncType` bound is closed over the call's value arguments (`Checker::validate_callable_parameter_bounds`) and the receiver's (`Checker::method_decls_at_receiver`), and the MIR verifier reads a `SIMD` receiver's parameters through `nominal_parts` (`owner_arguments`, `verify/calls.rs`). Infix `+`, `-`, `*`, `&`, `|`, `^`, `<<`, and `>>` beside a `SIMD` operand and prefix `-` and `~` over one are the declared dunders' calls (`Checker::{infer_infix, infer_prefix}` through `infer_operator_call`, `checker/operators.rs`), and an augmented assignment over a `SIMD` target whose in-place dunder the declaration has is that dunder's call (`check_augmented_assign`'s `inplace_operand` and `select_inplace_operator`, through `declared_receiver_member`, `checker/statements.rs`); the comparisons beside a `SIMD` operand are the declared dunders' calls in a compile-time position too, folded there (`record_folded_simd_operator`). `x.copy()` on a `SIMD` value is the nominal resolver's builtin-copy rule (`builtin_copy_is_value_read`), the value read itself. A compile-time `~x` is `__invert__`'s body folded (`Checker::inverted_value`, `checker/constraints.rs`): a closed operand folds through `fold_invert`, a symbolic one is `x ^ -1`. The elaborator gives a `value.rebind`'s operand that only the rebind reads the rebind's type (`discharge_rebinds`, `mono/rebind.rs`), so a `SIMD` its body builds from storage is held at the `SIMD`'s type. `Self(mlir_value=v)` in `SIMD`'s own body, like a bracketless `SIMD(mlir_value=v)`, selects the declared `mlir_value=` initializer, whose `!kgen.simd` parameter pattern binds `dtype` and `length` only from slots a binder spells (`solve_value_args`, `checker/generics.rs`). A register-passable receiver a `read self` method reads, `SIMD` among them, is passed by value, retaining no place, as the checker judges it `RegisterPassableRead` (`read_place_receiver`, `checker/places.rs`; `lower_receiver_value`, `mir/calls.rs`). `inline-parametric` reads a callee's owner through `nominal_parts`, so a `SIMD` method splices, and splices a callee's `comptime.assert`s with its body; a `mut` parameter's whole `ref.make` the next instruction alone writes or reads through is a store to, or load of, the caller's place (`access_bound_parameters_in_place`), so an inlined `self = self + rhs` stores where the caller's `+=` names. A `pop` op's lane rule over a symbolic dtype is an instance assertion at the op (`record_symbolic_lane_rule`, `method_calls/pop_ops.rs`, through `Checker::record_instance_constraint`). |
| `Bool`'s declaration and its declared members | `stdlib/std/builtin/bool.mojo`, `LangItem::Bool`, `types::nominal_parts`, `Ty::bool`, `TyKind::is_bool`, and `Ty::new`'s `shared_bool` (crate `mojito-types`), `symbol::member_table_name` (crate `mojito-symbol`), `Checker::{conformance, infer_type_receiver_instance_call}` (crate `mojito-checker`) | `Bool` is the declared struct, `TyKind::Struct("Bool", [])`, one shared node (`shared_bool`), which code asks `is_bool()` of; it answers struct lookups, conformance (`struct_trait_conformance`), and member resolution as any declared struct does, and below the waist it is held as its `!kgen.scalar<bool>` field (`MirDeclarations::register_field`). The checker reads `MIN`, `MAX`, the `__bool__`, `__mlir_bool__`, `__mlir_i1__`, `__int__`, `__float__`, and `__hash__` bodies, and the comparison and bitwise dunders from the declaration, which `infer_infix`, `infer_prefix`, and `select_inplace_operator` call for an operator beside a `Bool`; `implicit_conversion_constructor` selects its `@implicit` `i1`, `!kgen.scalar<bool>`, and `Scalar[.bool]` initializers; `infer_type_receiver_instance_call` reads the receiver's identity through `nominal_parts`. `Bool(...)` is `infer_construction` over the declared initializers, `Bool(copy=b)` included, and an initializer's `self._mlir_value = …` is an ordinary field store. Its declared `write_to` and `write_repr_to` display it everywhere a `SIMD` value's do, through the `Bool` declaration's member table: `symbol::member_table_name` names it, the elaborator's `enqueue_format_ty_instance` (`mono/instances.rs`, over its private `struct_receiver`) demands the instance, and `mir::symbols`' `member_table_uses` keeps it live. Its `SumType` members answer through `nominal_parts` in `Checker::{subject_value_member, sum_type_list, enum_constructors}` and the elaborator's `struct_instance` (`mono/substitute.rs`). `not` (not a dunder upstream) stays a rule. |
| `@__allow_legacy_custom_self_type` receivers | `mojito_ast::ast::allows_custom_self_type`, `Checker::{custom_receiver, signature_receiver}` (`checker/declarations.rs`), `MethodSig::custom_self` (`checker.rs`), `parameterize_with_receiver` (`mojito-comptime/src/comptime/auto_parameterize.rs`), the `"self"` pattern and `check_custom_receiver` in `instantiate_method_generics` (`checker/generics.rs`), `AnnotationSite::MethodReceiver` and `CheckedSignature::receiver` (crate `mojito-checked`), `SignatureKey::with_custom_receiver` (crate `mojito-symbol`) | The receiver is argument 0 at its annotated application of the struct: its holes are infer-only binders (`$origin_self`), a call deduces the method's binders from it and requires an exact match up to origins, the body binds `self` at it, and MIR types the receiver parameter by it. Overloads may differ by receiver type alone. A refined `out self` (`MethodSig::refined_self`) is recorded at the same site by `record_method_sites` (`checker/traits.rs`), so MIR types its receiver by the declared type too. |
| `Pointer` as a type: its construction and decoding | `Ty::{pointer, pointer_element, is_pointer}`, `Ty::pointer_lit_ref`, `TyKind::{pointer_layout, is_pointer_layout, as_non_pointer_struct, address_parts, pointer_element, pointer_or_lit_ref, pointer_lit_ref, as_lit_ref, matching_pointer_parts, pointer_address_space, is_pointer}`, `Ty::pointer_from_lit_ref`, `LangItem::Pointer`, `types::nominal_parts`, `Ty::new`'s `canonical_pointer_application`, `Mutability::{param, mut_argument, of_mut_argument, replaced, binder}`, `ParamDecl::origin_mutability`, and `Origin::{static_at, canonical_pointer_parts, holdable_by_pointer, binder_projection, without_projection}` (crate `mojito-types`) | A pointer type is the application `TyKind::Struct("Pointer", [mut, T, origin, address_space])` of upstream's `struct Pointer`, which the bundled `std/memory/pointer.mojo` declares, in the canonical form `Ty::pointer` builds from its `origin` and `mut` arguments, an `Origin` and a `Mutability` (`Origin::static_at` the static storage's pair), the `mut` one a `Bool` or the read of the `Bool` binder that decides it, `m` in `o: Origin[mut=m]` (`Mutability::Param` holds that binder's `ParamRef`, `Mutability::mut_argument` spells its read and `of_mut_argument` decodes one, as upstream's `!lit.origin<m>` holds `#kgen.param.decl.ref<"m">`; `ParamDecl::origin_mutability` gives an origin binder's declared one). `Ty::new` folds an application whose `mut` is a `Bool` or a binder's read to the pointer, except the declaration's own undecided `mut` beside an origin no binder roots and a binder's read over a symbolic cast, which stay nominal. `pointer_lit_ref` reads those arguments back as the `RefTy` the pointer is built from (`pointer_or_lit_ref` for a pointer or a `!lit.ref`, `matching_pointer_parts` for a pair), which provenance readers read; `Origin::canonical_pointer_parts` is the one rule for the origin and `mut` a pointer holding them is spelled with (a union only over concrete members), so a binder's origin at another binder's mutability reads back exactly; an application no pointer holds (`Origin::holdable_by_pointer`: the bare template, an unbound origin) is the nominal struct alone and not `is_pointer`. `TyKind::as_non_simd_struct` answers a pointer, so below the MIR waist it is the declared one-field struct, held as its `!kgen.pointer` field (`MirDeclarations::translated_type`, which reads the application's own address space, as one elaborated `Pointer` declaration stands for every instance), its elaborated instance erasing a `mut` its layout does not read, which `TyKind::{pointer_layout, is_pointer_layout}` read without decoding provenance; above the waist the checker, symbol, and comptime crates read the staging `TyKind::as_non_pointer_struct`, which excludes a decoded pointer, whose copies, loans, and origin binding are still the compiler's own rules there (R2501); reflection (`eval_reflection`, `mono/symbolic.rs::reflection_answer`) reads the declared struct, so `field_count()` is `1`. `named_type` routes the name to `pointer_type` before its `structs` lookup, and `infer_unbound_call` sends every `Pointer(...)` construction to the declared initializers (`infer_construction`), `to=` included; `pointer_type` binds through `Checker::pointer_bracket`/`PointerBracket` (`checker/type_resolution.rs`), which runs `match_parameter_slots` over `POINTER_PARAMS` and applies a `mut=` literal (`generics::origin_mutability_literal`) to the origin; and a construction through an instance (`Self(_mlir_value=…)`, `{_mlir_value = …}`, the synthesized `Self(copy=self)`) reaches the rules through `instance_construction` (`initializer_list.rs`) and `infer_instance_construction`'s pointer arm (`call_inference.rs`, `pointer_from_mlir_value` in `operators.rs`). `POINTER_RULE_MEMBERS`/`pointer_rule_member` (`method_calls/builtin_types.rs`) name the members a rule answers ahead of the declaration (the construction rules); `write` is the declared custom-self method. A `ref` argument a `Pointer` construction binds lends its own capability (`ConstructorOriginBindings::references`, filled by `bind_constructor_origins` through `reference_argument`, `checker/origins/construct.rs`): a pointer dereference lends the pointer's, and a place reached through a bare `ref` lends immutably, as the fold carries no symbolic `mut` over a place; a construction's solve reads a `ref[_, a]` argument, or a `ref[o]` one over the initializer's own `o`, as the reference it lends (`reference_solve_pairs`, `checker/declarations.rs`), binding `address_space`, or `o` and its `mut=` binder. MIR loans the bound place exactly (`aggregate_borrows`'s declared-initializer arm, `mir/facts.rs`); the register-loan dataflow keeps the argument's storage live through a tracked pointer a call constructs (`origin_operands`, `check_lifetimes/register_loans.rs`); and inline-parametric binds a pointer parameter's `mut` from the pointer the call passes or constructs, through `!lit.ref` types too (`pointer_mutabilities`, `BoundMutabilities`, `crates/mojito-dialect/src/transforms/inline_parametric.rs`). `declared_receiver_member` (`method_calls/resolution.rs`) admits a pointer receiver for a declared member off the list, and `infer_unbound_call` and `infer_instance_construction`'s pointer arm send every keyword construction to the declared initializers (`infer_construction`/`infer_construction_of`, whose instance binding reads `nominal_parts`). `Checker::member_struct` (`method_calls/resolution.rs`) is `nominal_struct` with them excluded, which the subscript getter and setter sites read (`indexing.rs`). A store to a pointer's `_mlir_value` is a whole-pointer store (`Flatten::lower_pointer_field_store`, `mir/lower_stmt.rs`). `Ty::new` folds any other spelling of an application into the canonical one (a closed `mut` is the pointer's mutability, a symbolic one the mutability of the binder its origin is rooted in, as `origin: Origin[mut=mut]` ties them; a symbolic `mut` over a symbolic cast `o.unsafe_mut_cast[m]()`, which `types::symbolic_cast_pointer` builds when `bind_origin_params` binds a parametric binder's pointer to such a cast, and the checker's `substitute_struct_origins` reaches by refolding when it binds the binder and its `mut` to the cast and its `m`, stays the struct until `m` folds, and `Checker::settle_symbolic_cast_pointer` (`checker/generics.rs`, a method call's result) and `types::settle_symbolic_cast_pointers` (an inlined body's registers) give one whose `m` stays symbolic its origin's mutability (R2435); any other shape stays the struct). Code outside `mojito-types` builds one only through `Ty::pointer` or `Ty::pointer_from_lit_ref` (which folds through `Ty::new` to the canonical form) and reads one only through the accessors; every reader, the checker's and `mojito-types`' own rewrites included, reads `pointer_lit_ref` and asks its `Origin` and `Mutability` (`Origin::binder_projection` for the binder a pointer origin is rooted in, `Origin::without_projection` to drop a binder pattern's projection from an actual): `address_parts` the pointee and space of a pointer, `!kgen.pointer`, or `!lit.ref` alike, `pointer_or_lit_ref` reads a `Pointer` or the `!lit.ref` it is built from (the latter's provenance decoded from its `RefTy`), `pointer_lit_ref` gives a pointer's `_mlir_lit_ref` record straight off its arguments and `Ty::pointer_from_lit_ref` the pointer a `!lit.ref` builds, and `matching_pointer_parts` reads two of one kind. Above the waist, a guard arm reading an accessor sits above a match's struct arm, and a raw `TyKind::Struct` match that would treat a pointer as a declared struct excludes it with `is_pointer`. MIR text keeps the compact `pointer` record and mangling keeps `Pointer$…`. |
| A struct's parameters read through a value, and `Pointer`'s as its declaration's | `Checker::{struct_parameter_at, struct_type_parameter_at, struct_origin_argument, member_subject}` (`checker/constraints.rs`), `Checker::{explicit_origin_argument}` (`checker/origins/binders.rs`), `Checker::{value_base_type, associated_type_from_base}` (`checker/type_resolution.rs`), `Checker::conformance` (`checker/traits.rs`), `conformance::modeled_conformance` (crate `mojito-types`), `Specializer::decide_type_conforms` (`native/mono/availability.rs`) | Upstream reads a value's parameter through its type (`type_of(s).T`). `type_member_value`'s declared-struct arm answers a value or origin binder through `struct_parameter_at` (an origin binder's value typed at the instance through `substitute_at_instance`) and a type binder through `struct_type_parameter_at`; `explicit_origin_argument` reads `other.origin` in an origin-argument position through `struct_origin_argument`; and `value_base_type` types a type-position member read's runtime base (`var z: s.T`) through `member_subject`. A pointer is the declared struct for these reads, so `associated_type_from_base`'s declared-member arm also answers a pointer's type parameter. A `SIMD`'s or a `Pointer`'s conformance is its declaration's in both `conformance` and `decide_type_conforms` (`modeled_conformance` answers no `Intable` or `Writable` for a pointer). A pointer receiver's call runs the declared body the elaborator resolved (`__int__`, `write_to` through a `Writable` witness), as every method call in concrete MIR is the `call` of its program function: the VM enters it as any `call`, and Pliron lowers it as any `kgen.call`. |
| The `None` type and the `NoneType` struct | `stdlib/std/builtin/none.mojo`, `LangItem::NoneType`, `LangMethod::NoneFromNone`, `Ty::none_type`, `TyKind::is_none_type`, `TyKind::None`, `conformance::reflects_no_conformance` (crate `mojito-types`), `CheckedSliceLiteral::marker` (crate `mojito-checked`) | The `None` expression and a function without a result are `TyKind::None`, upstream's `!kgen.none`, which conforms to no trait. `NoneType` is the declared struct, `TyKind::Struct("NoneType", [])`, an implicit public identity of the prelude (`mojito_module::module::implicit_public_identity`), which code asks `is_none_type()` of; `None` reaches it through its `@implicit` initializer like any converting construction. MIR lowering converts a display's literal marker through `LangMethod::NoneFromNone` (`literal_marker`, `mir/lower_expr/expr.rs`, and the elaborator's `array_literal_construction`), and a slice literal's marker through the checked `marker` conversion. A rebind between `NoneType` and `None` agrees as LLVM translation sees them (`MirDeclarations::translated_type`, in the MIR verifier and `mono/rebind.rs`). |
| `SIMDLength` into a vector | `LangItem::SimdLength`, `types::{simd_length_ty, is_simd_length, simd_length_image, simd_length_of_image, simd_length_value, simd_length_converted}`, `SimdWidth::{of_length, lanes}` (crate `mojito-types`), `LangMethod::SimdLengthFromInt` (crate `mojito-ast`), `stdlib/std/builtin/simd_length.mojo` | Upstream's struct is bundled verbatim; a vector's symbolic width slot holds the `SIMDLength` itself, an `Int` width its implicit `__init__(Int)` conversion (`Checker::simd_width`, `simd_length_of_lanes`, `SimdWidth::of_length`, which closes a slot whose lane count is known), whose lane count `SimdWidth::lanes` reads and the slot displays, and `v.length` is the slot's length (`Checker::simd_length_parameter`, `MlirOpKind::SimdLength`, lowered by `Flatten::mlir_expr`). `Int(m)` of a length in a parameter position is its lane count (`build_ct`'s scalar-conversion arm, `constraints.rs`), and so is a length bound to an `Int` value parameter, as an argument or a parameter default (`Checker::simd_length_lanes`, `comptime_validation.rs`, the one rule `resolve_param_arg` and `converted_parameter_value` call). The checker's `implicit_conversion_constructor` selects upstream's declared `@implicit SIMD.__init__(SIMDLength)` by ordinary overload resolution, an `ImplicitOp::Construct` MIR lowers as its call; `Int(w)` and `SIMD[dt, n](w)` call it by name, and a right operand beside a vector or a literal takes it (`simd_length_operand`, `operators.rs`; `infix_value`, `constraints.rs`, folded). MIR's `value_binder_operand` (`mir.rs`) reads a `SIMDLength` operand converted to a vector (`2 * w`) as its lane count. |
| Pointer address spaces | `LangItem::AddressSpace`, `types::{AddressSpaceSlot, ADDRESS_SPACE_VALUE_FIELD, address_space_ty, is_address_space, address_space_value, address_space_of_value, address_space_index}`, `TyKind::{pointer_address_space, kgen_pointee}`, `Ty::{pointer, kgen_pointer, lit_ref}` (crate `mojito-types`), `stdlib/std/memory/address_space.mojo` | A pointer's `address_space` argument, `TyKind::KgenPointer`, and `TyKind::Ref` carry upstream's `address_space: AddressSpace` parameter, read as an `AddressSpaceSlot` (`TyKind::{pointer_address_space, address_parts}`): `Known(index)` once it folds, else the `AddressSpace`-valued `Expr` (a binder), which `AddressSpaceSlot::of` closes by reading the value's `_value` index (`address_space_index`). The bundled struct keeps its unqualified identity (`implicit_public_identity`, and the prelude's import, `mojito-module`). The checker reads `Pointer[..., address_space=a]` and `unsafe_address_space_cast[a]` through `Checker::address_space_arg` and the raw spellings' `as._value._mlir_value` or literal index through `mlir_address_space_operand` (`checker/type_resolution.rs`); `_mlir_type`/`_mlir_lit_ref`/`_mlir_value` keep the pointer's slot, `solve_value_args` (`generics.rs`) and `mono/unify.rs` bind an `AddressSpace` binder from an argument's space, and `substitute_values`, `types::{substitute, rewrite_ty}`, `mojito_ir::callable_contract`'s `instantiate_address_space`, and `mono/substitute.rs::substitute_address_space` close a symbolic slot. `coerces`, `mono/equiv.rs`, and `verify::types::types_compatible` keep two spaces distinct; only `pointer.bitcast` (`unsafe_address_space_cast`'s `MirInstr::PointerBitcast`) moves an address between them. Mangling appends `$as<N>` for a non-generic space (`symbol.rs::address_space_raw`), MIR text writes an optional `address_space` field (schema 1.216), the VM erases the space, and `LayoutCx::pointer_in` (`mojito-native-core/layout.rs`, through `Triple::{pointer_size_in, pointer_align_in}`) lays a pointer out by its space's data-layout entry. Pliron's `lower_ty` gives a pointer or reference `ScalarTy::Ptr(space)`, `ptr addrspace(N)` (`lower/types.rs::{address_space_slot, pointer_scalar, value_address_space}`); `kgen_to_llvm/lower_pop_to_llvm/memory.rs` lowers a cross-space `pointer.bitcast` to `llvm.addrspacecast` and refuses storage outside the generic address space, the `llvm.memcpy`/`llvm.memset` overloads take their operands' spaces (`release.rs`), and `lower_global_pop_to_llvm/externs.rs` refuses an `external_call` pointer outside the generic space (R2432). A reference carries one too: `RefTy::address_space` and `RefSig::address_space` (`mojito-types/origin.rs`, MIR text's optional field from schema 1.217). A `ref[...]` specifier's `AddressSpace` operand is told from its origins by `origins/sig.rs::{is_address_space_operand, clause_origins, split_ref_clause}` (the value read through `OriginDecls::address_space`, i.e. `address_space_arg`), which every clause consumer goes through (`lower_ref_sig`, `lower_ref_sig_resolved`, `lower_callable_ref_sig`, `validate_origin_signature`, `register_reference_binder`, `reference_parameter_struct_binder`, `reference_parameter_clause_binder`, `ref_binding_is_writable`). `Checker::place_address_space` (`origins/actuals.rs`) reads the space a place lives in, `reference_actual` carries it, `call_inference.rs::reference_solve_pair` solves an `AddressSpace` binder, and a callee's own `ref[o]` origin binder with its `mut=` binder (the lent capability, `ConstructorOriginBindings::references`), from a `ref` argument or receiver (a temporary as its materialized slot, `origins/actuals.rs::solving_reference_actual`), `infer_generic_call` and `method_calls/resolution.rs::close_ref_space` close a contract's space at the call's binders, `solve_call_origins_with_bool_bindings` rejects a `ref` argument in another space (`TypeError::RefAddressSpaceMismatch`, through `origins/solve.rs::check_ref_actual`), a method's receiver clause is its `ref` contract (`MethodSig::self_ref`, lowered by `origins/sig.rs::lower_ref_convention_sig`, solved by the receiver pair `instantiate_method_generics` adds before the slots', checked by `Checker::check_receiver_ref`, with `TypeError::RefMutabilityMismatch` for a read-only receiver of a mutable clause, and compared with a witness's by binder position in `traits_support.rs::canonicalize_ref_sigs`, an own origin binder's `mut=` binder by its place in the own list), and the `return` check rejects a returned place in another (`TypeError::ReturnAddressSpaceIncompatible`). |
| Scalar splat into a vector | `stdlib/std/simd.mojo`'s `@implicit __init__(Scalar[Self.dtype])`; `Checker::implicit_conversion_constructor` (`checker.rs`), `Checker::selected_application` (`comptime_validation.rs`) | The checker selects the declared initializer by ordinary overload resolution and records it as any `@implicit` conversion (`ImplicitOp::Construct`); MIR lowers the conversion as its call. A compile-time call (`comptime MAX = Self(...)`) applies the overload its call check resolves; a tie the run-time typing does not resolve selects nothing, and `run_time_call_rejection` reports the check's error. A literal's implicit conversion at a vector is no splat: `Flatten::materialize_literal` (`lower_expr/calls.rs`) and `call_defaults::materialize` emit one `literal.materialize` at the whole `!kgen.simd` storage at any width. |
| Host call allowlist (`external_call`) | `mojito_types::ffi::{CType, FfiCallee, CALLEES, callee, accepts_arg, accepts_ret}` | The checker's `infer_external_call` (rejects any other callee, checks arguments and the declared return type), the VM's `machine/host.rs` (`Callee`, `Host`; std-only execution: descriptor table, `errno` slot, environment overlay, glibc `dirent` byte images, `_CStat` filled at glibc's layout), and Pliron's `kgen_to_llvm/lower_global_pop_to_llvm/externs.rs` (on-demand `llvm.func` declarations, `open` variadic, real C calls, over `lower/externs.rs`'s C types). The checker records the call as `MlirOpKind::ExternalCall { symbol }`; MIR lowering (`lower_expr/mlir_op.rs::lower_external_call`) emits the core op `MirInstr::ExternalCall { dest, symbol, args }`, its `dest` absent for a `void` callee, which the VM's `Loader::decode_external` and pliron's `lower_external_call` read the callee from, verified by `verify/instr.rs::verify_external_call` (table, arity, and a destination exactly when the callee returns a value) and `verify/concrete.rs::concrete_external_call` (operand and result types); the result type is the destination register's checked type. |
| `SIMD`'s power | `stdlib/std/simd.mojo` (`SIMD.__pow__` ×3, `__rpow__`, `__ipow__`, `_pow`, `_powf_scalar`, `_powf`, `_powi`), `Checker::{infer_infix, infer_operator_call}` (`checker/operators.rs`) | `**` and `**=` call the declared dunders, as every routed operator does; a literal left operand tries its default type's dunder before the reflected one. Only an `IntLiteral` pair's `**` and `ParamOp::Pow` (`param_expr/fold.rs`, folding as `_powi`) stay compiler arithmetic. |
| `SIMD`'s text members | `stdlib/std/simd.mojo` (`SIMD.write_to`, `SIMD.write_repr_to`, `_scalar_repr_alias`, `_write_scalar`), `stdlib/std/builtin/format_int.mojo` (`_write_int`), `stdlib/std/builtin/_format_float.mojo` (`_write_float`, over an `external_call` of the runtime's `mjrt_fmt_f64`) | Upstream's members and helpers; a direct `x.write_to(w)` on a `SIMD` value calls them (`intrinsic_receivers.rs` leaves its inverted write to `DType`). `_write_float` is a staged leaf: the runtime's `mjrt_fmt_f64` writes the float's display text into its byte buffer until R159 ports upstream's Dragonbox body. `print`, `String`, `repr`, and `Writer.write` of a `SIMD` value call them too, through the instance its dtype and width name, which the elaborator's `enqueue_simd_format_instance` (`mono/instances.rs`) demands at the `String` writer, a literal's at the type it materializes to. |
| Generated string tables | `stdlib/std/_string_tables.mojo` (written by `scripts/gen-string-tables` from the pinned upstream `_unicode_lookups.mojo` and `_parsing_numbers/constants.mojo`) | Fixed-width hex records in string literals: the Unicode 16 case-mapping tables behind `StringSpan.upper`/`lower`/`isupper`/`islower` and the Eisel-Lemire power-of-five table behind `atof`; `string.mojo`'s `_hex_at`/`_hex_u64_at`/`_table_find` decode and binary-search them. Regenerate at every re-pin; never edit by hand. |
| String formatting | `stdlib/std/string.mojo` (`_FormatUtils`, `_FormatCurlyEntry`, `_PrecompiledEntriesRuntime`, and the `format` methods of `String` and `StringSpan`), and `StringLiteral.format` in `stdlib/std/builtin/string_literal.mojo` | Upstream's `collections/string/format.mojo`, kept beside `String` because `format` builds a `String`. A string literal's `format` is upstream's body over `_FormatUtils.format_to_comptime`, which parses its template at run time (R425); nothing in the VM or the native backend formats a template. |
| Native compile (`backend-pliron`) | `backend::pliron::{compile_staged, StagedProgram, compile_mir, CompileOptions, NativeModule, EmitKind, OptLevel, NativeTarget, JitValue, TrapCategory, PlironError, runtime_declarations}` | CLI `compile`/`run --backend pliron` and the capability-manifest differential harness. `compile_staged` takes a `StagedProgram`, the elaborator's module over the dialects (`native::elaborate`), through the dialects' final passes (`kgen_to_llvm::finish_staged`) and the lowering in `kgen_to_llvm/`, the only native lowering; `compile_mir` elaborates drop-elaborated MIR from the entries a caller names and compiles the result as `compile_staged` does. Region ops lower as upstream's `LowerControlFlow` lowers `hlcf` and `lit.try`, in `kgen_to_llvm/lower_control_flow.rs` (each node's block split at the node, its regions inlined before an `after` block whose arguments are its results, each branching terminator an `llvm.br` to the target its `ControlFlowTree` resolves); a call's raise edge in `lower_kgen_to_llvm/calls.rs` (the flag is the outcome's tag compared with the error tag, and an `hlcf.if` on it copies the outcome's error into the call's error slot on the raise path; a call the callee cannot raise from raises a false flag); a variant construction moves an aggregate payload in by the `__moveinit__` it names (`lower_kgen_to_llvm/variants.rs`); concrete bodies hold no drop, since the elaborator writes each as its value's destructor calls, so `lower_kgen_to_llvm/drops.rs` destroys only an `MjError` a raise edge releases. |
| Shared native ABI | `native::target::{Triple, TargetCpu, NativeTarget, BuildConfig, OptLevel, EmitKind}` (the CPU table `target/x86_cpus.rs` is written by `scripts/gen-x86-cpu-table` from the pin; regenerate at every re-pin, never edit by hand), `native::target::host_cpu_name` and `TargetCpu::host` (the default CPU; `target/x86_host.rs` is a hand port of the x86 arm of LLVM's `sys::getHostCPUName`, re-diffed against `llvm/lib/TargetParser/Host.cpp` when the pin's LLVM moves), `native::layout::{LayoutCx, StructFieldIndex, LayoutError, compose}`, `native::mangle::mangle`, `native::rt_abi` | Every native backend, the elaborator's answer to a layout query (`native::mono`, under the compilation's target; `LayoutError::Symbolic` is the one refusal of a type that still names a parameter), the CLI, `crates/mojito-runtime` agreement tests, and the LLVM cross checks. |
| The elaborator's shared core | `native::mono::{ElaborationCounts, GeneratorCount, MonoError, MonoErrorKind, on_elaborator_stack}` (counts in instructions and blocks, a generator's by `dialect::header::body_size` and an instance's by `MirFunction::{instruction_count, block_count}`) (an instance's bindings and key share one origin erasure, `mojito_types::types::erase_origins`, applied by `Bindings::erase_origins` in `Specializer::enqueue`, whose `Bindings::name_owner_origins` gives a method instance's bare `Self` its owner's own origin binders; `inline-parametric`'s splice reads it to give a value an inlined instance returns the call's own type) (`MonoErrorKind::Decode`: `native::elaborate::elaborate` refuses an elaboration whose lookups reached a package declaration that does not decode, `ImportedDeclarations::failures`; a package body whose `PackageBodies::findings` are non-empty is refused as the elaborator imports it, `import::GeneratorModule::materialize`), `mono/headers.rs`: `Headers` (each generator's `dialect::header::GeneratorHeader`, `crates/mojito-dialect/src/header.rs`: the module's own by `GeneratorHeader::of`, listed by `import::GeneratorModule::headers`, and an imported package's by `GeneratorHeader::of_package_body` on first use; a by-name table answering a name, a name prefix, and a base's overload family, as upstream's symbol table finds an overload set, and the package functions a lookup reached), `mono/catalog.rs`: `Catalog` (declarations by name; `prefixed` for functions), `mir::ConcreteMir`, `mono/specializer.rs`: `Specializer::{demand_application, materialize_closure, resolve_applications, demand_layout, verified_output}`, `LayoutOracle`; `mono/rebind.rs`: `Specializer::{rebind_types_agree, rebind_mismatch}`; `mono/gather.rs`: the shuffle and array-index checks `Specializer::{check_shuffle, check_array_index}` (`mono/seam.rs`) run | What the elaborator over generators (next row) shares: the worklist, instance keys and names, bindings, the compile-time evaluator (`demand_application`), struct discovery, and the per-site decisions it asks for. `Specializer::new` takes the generator module and its declarations, and it reads no body: the elaborator clones the ops. `mir::entry_roots` is the one definition of a whole program's roots (`main`, `__toplevel__`), below the waist so the pre-elaboration pipeline shares it. The elaborator's exported program is admitted as a `ConcreteMir` (`Specializer::verified_output`), whose only constructor runs `mir::verify::verify_concrete`, which owns the concreteness rules. An instance's signature is its template's at the bindings: a callable parameter binds a function or a capture-free closure, folded by name, and a capturing closure reaches a callee as its storage struct value (`mir::verify::instruction_places_mut` is the shared place inventory, and `mir::for_each_instruction_slot_mut` the slot inventory, a pass rewriting places walks). `mono/availability.rs` owns the verdict of a member's `where` clause (`MirFunctionDeclaration.availability`) under an instance's bindings, read from `MirStructDeclaration::{declared, conformances}` (a struct's declared conformances and synthesized lifecycle rows) and `MirDeclarations::{declares_trait, trait_refines}` when a clause asks it; the checker states those facts in `Checker::conformance_facts` (`checker/traits.rs`), handed over as `CheckedProgram::conformances`, for the program's own structs and traits only, and answers no struct for a trait ahead of use. `mojito_types::conformance::{struct_trait_rule, refines, compiler_trait_parents}` is the rule the checker and the elaborator share for a struct's conformance and trait refinement, `compiler_trait_parents` answering the parents upstream's `std.traits` declares for a compiler-known lifecycle trait (`Copyable(Movable)`, `ImplicitlyCopyable(Copyable)`), which a declared trait may refine (`TrivialRegisterPassable`). `mojito_types::conformance::leaf_conforms` is the one rule for a compiler-known type's conformance to a built-in trait, shared by the checker's `conforms_to` and the elaborator, and `mojito_types::conformance::modeled_declares` its conformance to a library-declared trait (`Sized`), as the upstream struct it models declares. `INSTANCE_BUDGET` (`mono.rs`) is the one elaboration bound, checked in `Specializer::enqueue`; `native::elaborate::elaborate` runs on its own deep-stack thread (`on_elaborator_stack`), so its pass statistics (`ElaborationCounts`, built by `mono/specializer.rs::elaboration_counts` from the instance list and the concrete output) travel back in `Elaborated::counts`, and `CompiledProgram::concrete_mir` reports them on the driver thread, whose timing log is the one reported, after the export recounts them. `mono/substitute.rs` substitutes an instance's bindings through declarations and types (`substitute_declaration`, `substitute_ty`). |
| The elaborator over generators | `native::elaborate::{elaborate, elaborate_module, ElaboratorOptions, Elaborated, Elaborated::whole, Refusal, Construct, generator_constructs, concrete_program}` (`crates/mojito-native/src/native/elaborate.rs`): upstream's `ElaborateGenerators` over an `import::GeneratorModule`, each instance a `kgen.func` whose body is its generator's region cloned (`clone_region_into`), each bound direct call renamed by `kgen::call::CallOp::set_callee` (upstream's `concretizeCallee`) and retyped by its callee's instance once the module is rebuilt; every other construct is a `Refusal` naming the plan slice that owns it (`Construct::owner`), and an instance refused drops its callers (`callee-refused`). A parametric instance is cloned like any other and each parameter use on its ops closed in place by upstream's `processOp` dispatch: every value type (`Value::set_type`), a `kgen.param_constant` (`kgen::constant::ParamConstantOp::set_constant`, its result retyped by the value), a `kgen.param_assert` (erased when it holds, else the instance's `constraint failed`), a call's facts, a `pop.simd_shuffle`'s mask, a `mojito.pointer_convert` re-picked by `import::pointer_conversion`, and every other attribute (orderings, scopes, fast-math flags, field indexes, `pop::memory::GlobalConstantOp::{import_value, set_constant}`), and the properties an array index, a variant index, or a source location's inline count hold (`pop::array::{ArrayGetOp, ArrayReplaceOp}::set_index`, `kgen::constant::SourceLocOp::set_inline_count`). Each accepted instance's value types seed `mono`'s struct discovery (`Specializer::discover_instance_structs`, over `discover_struct_stack`), and the module declares `mono`'s struct instances in place of its templates (`import::GeneratorModule::declare_structs`); the lifecycle members a body demands are demanded from the summary `mono` takes (`Specializer::demand_lifecycle_members`, over `enqueue_lifecycle_demands`, `mojito_mir::mir::close_over_fields`), and each lifecycle op becomes its member's call, a forward, or an erasure through `mojito_dialect::transforms::lifecycle_calls::{lower_drop, lower_move, lower_copy, copy_source, spill_copied_value, forward}` by `mono`'s answers (`Specializer::{lifecycle_member, copy_runs_no_code, drop_runs_no_code, register_passable, owned_register, member_declaration}`, `mojito_ir::lifecycle_rules::constructs_from_one_value`), a `mojito.drop_reg` whose type names no destructor yet runs code (no corpus program reaches one) refused as `drop-by-parts`; a parameter constant `mono` builds at run time, a reflected name list read at an `Array`, is `mono`'s construction of it (`Specializer::construct_constant`, over `array_display_construction` and `bind_direct_call`, `mono::Construction`), its ops imported in the constant's place once the walk ends (`import::GeneratorModule::import_ops`, `import::ImportedOps`) over registers from `mojito_dialect::named_register_bound`; once the module is rebuilt, each call of an instance passing its result in a slot passes one (`lower_arg_conventions::pass_result_slot`). It shares `native::mono`'s worklist, binding, and closing through `mono/seam.rs` (`Specializer::{begin, settle, bind_direct_call, discover_instance_structs, close_type, close_constant, close_declaration, close_attribute, close_index, close_variant_index, close_mask, decide_assertion, decide_comptime_if, close_call_facts, reads_value_parameter, output_structs}`, `Closed`, `CallFacts`, `DirectBinding`, `calls_operator_method`, `InstanceKey::template`), each closer running `mono`'s own rule (`substitute_ty` with `answer_type_conformances`, `param_constant`, `decide_comptime_test`, `close_property`, `close_field_index`, `close_lane_mask`, `erase_valueless_call_arguments`, `function_instance_declaration`) and each compile-time application they meet runs on `mono`'s evaluator (`demand_application`) over instances the elaborator builds: a fragment member not yet built, or a fragment whose members are all built but not yet loaded (`Blocker::Fragment`, a `mono::FragmentRequest` from `Specializer::{fragment_closure, fragment_declarations}`), raises a `mono::Blocker` (`Specializer::{closure_blocker, block_on}`, recorded as `Specializer::blocked` so no swallowed failure makes a value), which the elaborator answers (`Instantiation::{answered, answer}`): it builds the pending member between `Specializer::{suspend, resume}` under the application's demand (`enter_demand`, `leave_demand`), loads a fragment from clones of the accepted members (`native/elaborate/fragments.rs`: `Instantiation::{answer_fragment, compile_fragment}`, upstream's `compileIfNecessary`), each typed by its callees' instances as `rebuild_module` types them (`type_by_instances`), verified, run through `INTERPRETER_PASSES` at `-O0` alone (`ElaboratorOptions::optimize_interpreter`), refused when it reaches `input` (`effectful_member`), loaded by `Specializer::load_fragment` and recorded by `Specializer::record_fragment`, which the closing runs once closed again; the lifecycle members a fragment holds come from the types `discover_instance_structs` lists (the specializer's `instance_types`), or refuses the use as `application-refused` when the member is refused, and closes again. A closer answers the applications its substitution leaves pending under the instance's bindings (`substituting`), or leaves them for a later step to demand (`closing`); a struct discovery a blocker interrupts resumes where it stopped (`discover_instance_structs`, over `discover_struct_stack`), and `Specializer::compile_time_output` carries what the runs printed. A `pop.call_llvm_intrinsic`'s closed name and flag are set back by `pop::call::CallLlvmIntrinsicOp::{set_intrinsic, set_side_effect}` and checked by `Specializer::decide_llvm_intrinsic` (over `check_llvm_intrinsic`); and `Specializer::{new, reduces, demand_entry, next_pending, direct_receiver, instance_name, body_bindings}`, `mono::infer::{infer_call, CallReceiver}`, and `mono::DirectReceiver`. `elaborate` imports the program's generators, and `elaborate_module` takes a module that holds them already, as `exec` read it (`import::GeneratorModule::of_module`). An instance of a generator that removed arguments clones its `_REMOVED_ARG` clone when a direct call names it (`Specializer::reduces`), made by `import::GeneratorModule::without_removed_arguments` over `remove_unused_params::clone_without_removed_arguments`. `examples/elaborate_census.rs` runs it over a corpus and counts each refusal and, through `generator_constructs`, what the generators it reached hold. A `comptime if` is decided by `Specializer::decide_comptime_if` (over `mono`'s `decide_comptime_test`), its taken arm walked and then spliced by `mojito_dialect::replace_with_region`, a leaving arm's dead tail's assertions decided first (`dead_tail_asserts`); a `comptime for` is unrolled by `native/elaborate/unroll.rs` (`Instantiation::process_comptime_for`, upstream's `processComptimeForOp`): its iterators stepped by `Specializer::comptime_for_iterators` (over `trip_elements`, giving back the unroll fuel of a trip a blocker stopped), each iteration bound by `Specializer::iteration_bindings`, each clone of the body inside a `param_for_outer` loop deciding its `has_next` test and answering the suite's element (`Specializer::answer_comptime_for_element`), naming its values in MIR's `defined_registers` order (`mojito_dialect::export::defined_values`) and its `lit.try` error slots with them, turning its exits into breaks (`makeCompletion`), and walked with a type cache and constructions of its own; `simplify_param_for_loop` folds the loops as upstream's `simplifyParamForLoop`. A construction (`Specializer::constructs_constant`) is minted once the walk of its body or clone ends (`Instantiation::mint_constructions`), and a `kgen.struct_extract`'s index is a property `mono` closes (`kgen::aggregate::StructExtractOp::set_index`). Once an instance's walk ends, before its own constructions are minted, its `kgen.rebind`s are judged and erased by `mojito_dialect::transforms::rebinds::{discharge_rebinds, Undischarged}` (upstream's `processRebindOp`), its fresh values named by `PatternRewriter::numbered_from` past the instance's registers, each pair of types judged by `Specializer::rebind_types_agree` and a mismatch reported by `Specializer::rebind_mismatch` (`mono/rebind.rs`); a retyped entry argument retypes the function (`kgen::ops::FuncOp::retype_arguments`). A `kgen.call_param` with a receiver, a `mojito.call_method`, and an operator on a struct are bound where the walk reaches them by `native/elaborate/method_calls.rs` (`Instantiation::process_method_call`, upstream's `processCallOp`): each is read off its op (`mojito_dialect::export::{binary_operator, prefix_operator}`), its facts closed by `Specializer::close_method_facts` and bound by `Specializer::bind_method_call` (`mono/seam.rs`) through the resolver in `mono/method_call.rs` (`Specializer::resolve_method_call`, `MethodCallSite`, `ResolvedMethod`, and the questions an operator and a builtin copy ask, `copies_builtin_receiver`, `Specializer::{compares_as_builtin, answers_requirement_itself, keeps_operator_dispatch, operator_calls_method, prefix_calls_dunder}`), and made the `kgen.call` of its member's instance by `mojito_dialect::transforms::method_calls::concretize_callee` (upstream's `CallParamOp::concretizeCallee`); a builtin receiver's `copy()` becomes `transforms::method_calls::builtin_copy`, and a `def(...)` bound's `__call__` the direct call of its callee. A result adapter keeping the member's reference is read and copied after the instance's constructions (`Instantiation::mint_postludes`, `transforms::method_calls::{read_reference_result, postlude_placement}`), in MIR's op order (`export::mir_ordered_ops`). A destroy through `Deinitable.__deinit__`'s witness (`Site::Destroy`, `mojito_ir::consumes::is_destroy_requirement`) mints its index constant before the walk (`Instantiation::fold_destroy_witnesses`, `transforms::lifecycle_calls::fold_destroy_witness`), closes its witness type (`Instantiation::process_destroy`, `kgen::call::CallParamOp::set_callee_type`), and lowers before the drops (`Instantiation::lower_destroy_site`, `transforms::lifecycle_calls::{lower_destroy, Destroy, LoweredDestroy}`) by the decision `mojito_mir::mir::lower_pointer_consumes` matches on (`Specializer::destroy_lowering`, over `with_instance_consume_judge` and `mojito_mir::mir::{destroy_lowering, DestroyLowering}`); one `mono` destroys by its parts (`DestroyLowering::Stays`, `Variant` storage) is written after every destroy and before the drops by `native/elaborate/by_parts.rs` (`Instantiation::destroy_by_parts`) as `mono`'s own ops for it: `Specializer::destroy_storage_by_parts` (`mono/seam.rs`, `StorageDestroy`, `ByParts`) runs `Specializer::expand_storage_destroys`, which expands each site by `mojito_mir::mir::destroy_storage_by_parts` and then lowers each fragment's part destroys by `lower_instance_consumes`, its registers continuing from the rewriter's (`PatternRewriter::resume_numbering_at`) and each destructor call naming its template (`Specializer::instance_template`) until `kgen::call::CallOp::set_callee` names the instance. A function value is named at its instance where the walk reaches it, by `native/elaborate/function_values.rs` (`Instantiation::{set_function_value, name_global_value, process_global_constant, process_closure}`, upstream's `processParamConstantOp` and `concretizeSymbolsWithin`): a `kgen.param_constant` naming a function, a `pop.global_constant`'s symbols, and a `mojito.closure_make`'s callee (`mojito::aggregate::ClosureMakeOp::set_callee`) are each built as the MIR instruction they stand for and named by `Specializer::name_value` (`mono/seam.rs`), which runs its per-site steps in order: `Specializer::region_reference` (`mono/unroll.rs`), then `name_nested_value`, `name_function_value`, and `name_reached_value` (`mono/specializer.rs`); each instance named joins the instance's references, so a referrer of a refused instance is refused as a caller is. A direct call of a nested body binds under the instance, or under its `comptime for` clone's iteration (`Specializer::bind_region_call`), and a generic nested body's generator binds as its template under that scope (`Specializer::bind_direct_call`'s `nested_generators` lookup); a `def(...)` bound's `__call__` of a nested callee applies its generator first (`Specializer::bind_nested_bound_call`, over `apply_nested_generator`). A `kgen.call_indirect` is bound by `native/elaborate/indirect_calls.rs` (`Instantiation::{process_call_indirect, erase_unread_generic_callees}`): `Specializer::name_value` answers a `mono::NamedValue` whose `callable` is the body the value names, recorded per value (`Instantiation::callables`), and a call through a recorded value is bound by `mono/indirect.rs` ( `Specializer::{bind_known_callee, spills_deinit_receiver}`, `mono::KnownCallee`; `Specializer::{close_indirect_facts, bind_indirect_call, names_instance}` in the seam) and made the instance's `kgen.call` (`kgen::call::CallIndirectOp::replace_with_call`); any other stays indirect, rewritten by `mono::kept_indirect_call` (`kgen::call::CallIndirectOp::set_gap`). A memory-only `deinit` receiver is spilled among the method-call postludes (`elaborate::method_calls::Postlude::DeinitReceiver`, `transforms::lifecycle_calls::spill_deinit_receiver`), and each unread `!kgen.generator` constant or closure is erased after them; a call through a value reached through a copy or a generic allocation, and a kept call binding a non-origin parameter, are refused as `call-indirect` (owner `none`). An initializer witness call with no receiver (`Site::Initializer`) is folded by `native/elaborate/initializers.rs` (`Instantiation::{fold_initializers, fold_clone_initializers, construct_at, reject_unconstructed}`) into its construction: `Specializer::construct_initializer` (`mono/seam.rs`, `InitializerSite`) runs `mojito_mir::mir::construct_initializer` (`mir/type_construction.rs`, which `construct_type_parameters` also calls) under the instance's bindings, the fragment's ops are imported in the call's place by `import::GeneratorModule::import_ops` with the call's operands as the values it reads but does not define and located by `location::locate_imported`, the call read by `transforms::initializers::{initializer_witness, fold_site, called_witness}` (which the dialects' `inline-parametric` shares), and the witness is read by `kgen::call::GetWitnessAttr::export`, which the MIR export also uses; one left unfolded fails the run with `Specializer::unconstructed` (`mono/substitute.rs` `unconstructed_error`). A call passing a pack whole is bound like any other, and a witness or method call keeps its spread past its receiver (`concretize_callee`'s `spread`); once the walk ends, before the rebinds, `Instantiation::expand_pack_spreads` (`native/elaborate/spreads.rs`) expands each `kgen.struct_concat`, `kgen.struct_load_indirect`, and intrinsic pack spread by `mojito_dialect::transforms::pack_spreads::{expand_pack_spreads, Unexpanded}` (upstream's `LowerCallingConventions` rewrites and `getCallLikeOperands`, by the decision `mojito_mir::mir::{spread_expansion, concat_operand_elements}`), splicing an intrinsic's elements with `pop::call::CallLlvmIntrinsicOp::expand_pack_operand` and checking it once expanded; after the rebinds, `Instantiation::check_lane_gathers` runs `mono/gather.rs`'s shuffle and array-index checks through `Specializer::{check_shuffle, check_array_index}` (`mono/seam.rs`). An instance of a generator without its unused arguments is built from the generator `Specializer::reduced_generator` (`mono/seam.rs`, over `mojito_mir::mir::without_removed_arguments`) answers, imported by `import::GeneratorModule::import_generator` under `mojito_symbol::symbol::removed_argument_symbol`, and a call bound to one (`DirectBinding::Bound`'s `reduced`, `KnownCallee::Bound`'s) drops the operands `Specializer::{drop_removed_call_arguments, drop_removed_arguments, removes_receiver}` (`mono/specializer.rs`, generic over `mojito_mir::mir::CallOperands`) position, through `kgen::call::CallOp::drop_arguments` (`Instantiation::drop_removed_call_operands`); a copy of `Variant` storage naming no constructor is written by `Instantiation::copy_by_parts` (`native/elaborate/by_parts.rs`) as `Specializer::copy_storage_by_parts` (`StorageCopy`, over `expand_storage_copies` and `mojito_mir::mir::copy_storage_by_parts`) writes it. Each built instance is checked on its body exported by `Specializer::check_instance` (`mono/seam.rs`: `atomic_failure`, `ensure_concrete_function`), and a run refusing no instance is exported whole (`concrete_program`) and admitted by `Specializer::verified_output` (`mir::ConcreteMir::verified`). `tests/dialect_test.rs`'s `elaborat*` tests pin it, and the driver runs it for every backend (`CompiledProgram::elaborate_generators`, `artifact::run_artifact`, `mojito_pliron::compile_mir`). |

## Source Versus Checked Naming

Names crossing a phase boundary must say which representation they contain:

- Annotation `Expr`s, `source_annotation`, and `param_annotations` preserve syntax
  written in the source program. They are not proof that a type is valid.
- `Ty`, `checked_type`, and `param_types` are checker-produced semantic facts.
- `AnnotationSite` identifies a source annotation; `CheckedProgram::checked_type_at`
  retrieves the semantic `Ty` resolved for that site.

Do not use an unqualified `type` field for source syntax in HIR or MIR. Compiler
invariant failures—such as checked metadata missing at a required annotation
site—must be returned as diagnostics, never encoded with `expect`, `unwrap`, or
`unreachable!` at a phase boundary.

## Internal Responsibility Boundaries

### Checker

- `checker::Checker` is one type whose ~250 methods are split across
  `impl Checker` blocks in the `checker/` submodules below; `checker.rs` retains
  the struct, constructors, `check_program` glue, the shared prelude types
  (`StructInfo`, `MethodSig` with its `SignatureDefault` attribute — `Constant` or `Evaluated` — overload helpers), and the
  call-effect/coercion helpers; the free overload/signature and trait-support
  helpers live in `checker/overload_support.rs` (`selected_method_symbol`
  spells the method or constructor a call or `@implicit` conversion
  selected from its registered `MethodSig::overload`, never from how many
  signatures its name registered, and
  `ArgumentBinding` adds a candidate's copies into `var`, its `ref`
  bindings (`REF_RANK` on a fixed-arity candidate, a low-word term below
  the by-value one on a variadic one), and its variadic terms to the rank,
  `inferred_origin_count` ranks a candidate whose parameter leaves an origin
  to inference as generic, for method and function overloads alike) and
  `checker/traits_support.rs`. Submodules extract by responsibility, not by
  line count; a moved method is `pub(super)` so siblings and the parent can call
  it.
- An initializer's refined `out self` (`out self: W[2]`) is
  `MethodSig::refined_self`, resolved and checked against the pin's receiver
  rules by `Checker::refined_receiver` (`checker/declarations.rs`, errors as
  `TypeError::InvalidReceiver`) and kept across module interfaces in
  `MethodResidue`. `Checker::solve_refined_construction` solves a
  construction selecting one in `infer_construction_of`'s generic loop: the
  refinement defines the struct parameters it spells, the spelled instance
  or the arguments solve the initializer's own, and a disagreeing bracket
  makes it no candidate; it compares the bracket and the refinement as the
  instance each spells (`canonical_arguments`, through
  `types::nominal_parts`, which answers a `SIMD` and a pointer as their
  structs' applications), so `Ty::new`'s `SIMD` canonicalization folds a
  bracket's `SIMDLength(1)` as the refinement holds it. `refinement_admits` filters `@implicit` conversions
  (`implicit_conversion_constructor`) and `empty_constructor` by it.
  The refinement's origin and `mut=` slots, outside the argument view, are
  bound by `Checker::bind_refined_origins` (`checker/origins/construct.rs`):
  an origin slot takes the origin the refinement spells, an initializer's
  own binder substituted from its solution, and a known `mut=` slot casts it
  to that mutability, so `ImmOrigin(MutUntrackedOrigin)` is
  `Origin[False, …]`; an explicit `mut=` or origin argument disagreeing with
  it makes the initializer no candidate. Its `StructApplication` carries the
  application's explicit origins and `mut=` keywords
  (`StructBracket::application`) and the initializer's own solved
  origins, which `infer_construction_of`'s empty-view branch takes from its
  `MethodInstantiation` and its generic loop from the explicit own list
  `solve_refined_construction` bound. That solve reads the refinement and a
  spelled instance against the struct's argument binders, the instance's
  origins included in the pattern that solves the initializer's own
  binders.
- `checker/statements.rs` owns `check_program`, block scoping, and the
  `check_stmt` statement dispatcher, including generic comptime alias lowering
  (`check_generic_comptime_alias` fills the `Checker.comptime_aliases`
  registry of `ComptimeAlias` entries — classified `ParamDecl`s plus an
  `AliasBody`: a symbolic type template or, for a Bool-bodied predicate
  alias, a symbolic `GenericConstraint`; `check_program` pre-registers
  module-level aliases like struct shells, `register_module_alias` keeping
  a parameter-free body only when it evaluates to a type, hoisting a
  partially bound or unapplied parametric struct as a generic alias over
  its unbound parameters; an alias registers in the shells phase at its
  statement, a module constant its body reads that is still to settle
  settling first on demand, and a registration that fails
  reports its error there, no alias waiting for the struct types, each
  registration a declaration item that registers what it reads on demand
  (`register_alias_demanded`, `Checker::serve_alias`); the
  statement registers a trait-annotated
  one the pre-pass left, rejecting a value body
  (`value_initializer_mismatch`); each struct shell is a declaration item
  that registers the shells, aliases, traits, members, and `def`s it reads
  on demand (`check_struct_shell_demanded`, `Checker::serve_shell`,
  `Demand::Shell`), and its registration's error is the error, in the shells phase as on
  demand; a trait whose signature reads a
  same-module struct's member registers that member on demand, and a
  member the struct inherits as a trait default registers the trait first,
  `Checker::serve_struct_member`, its name pending from the shell on,
  `inherited_member_names`). A local `comptime` binding whose
  value names a compile-time value in scope (`comptime lane = dt`,
  `Checker::names_value_binder`) is no generic alias: it binds as an alias
  of that parameter expression (`local_comptime_parameters`, and the
  block-scoped `Checker.comptime_dtypes` read through
  `Checker::comptime_dtype` for a `DType`). `check_def` checks one function declaration — the
  `StmtKind::Def` arm delegates to it, resolving the signature
  (`def_signature`) and binding the name (`bind_def`) before the body;
  `Checker::declare_module_functions`, `check_program`'s
  `declarations.functions` phase, binds every module function's signature
  ahead of any body (`predeclared_functions`), and its statement re-resolves
  the signature without binding again, and lambda mode (`lambda = true`)
  applies the lambda-specific capture-default/thinness/diagnostic deltas.
  A parameter named `self` is writable by its own convention.
- `checker/destructure.rs` owns destructuring assignment (`check_destructure`)
  and destructuring loop targets (`check_loop_target`: the store of the
  loop's hidden `$for<id>` binder into the target, a bare name being an
  immutable leaf — a reference `Declare` in a tuple plan, `bind_read` in a
  sequence store).
  A sequence target is `check_sequence_destructure`'s desugar (anchor,
  raising `check_list_length`, per-element `__getitem__(i)` reads stored by
  `store_sequence_element`; a star's slice subscript and a suffix read at
  `$suffix<id> + k`, its start read once; a subscript leaf gated by
  `require_mutable_subscript`), recorded in `statement_desugars`. A tuple
  target is the recursive walk of a `DestructureTarget` against the value's tuple type
  (a tuple display typed against the leaves' types, `display_target_ty`),
  declaring `var`/`ref` leaves (their bindings and storage types recorded
  on the statement in its target's pre-order, `declared_leaves`, which the
  checked target carries), writing name and
  place leaves — a nominal subscript leaf with a setter through
  `destructure_into_subscript`, which selects `__setitem__` over a synthetic
  element-typed value as a plain subscript store does — and attaching the
  extraction plan — a tree of
  `CheckedTupleUnpackElement`s built by `tuple_unpack_plan` per level — to
  the value node (`NodeFacts::tuple_unpack_plan`), which the seal makes the
  statement's own field (`CheckedStmtOp::Destructure::elements`, and a
  comprehension clause's `CheckedComprehensionUnpack::elements`); MIR's
  `lower_destructure` (`mir/lower_stmt.rs`) consumes it, lowering a setter
  leaf's receiver and indices before the value (`lower_subscript_setter`,
  shared with `lower_subscript_set`) and its `MultiSet` after
  (`emit_subscript_set`), and writing a name leaf that binds another place
  through it (`write_through_binding`, shared with `lower_bind`). The
  leaves' slots are HIR's (`HirStmt::declared`, from
  `CheckedTarget::declared_bindings`; a comprehension clause's binder and
  leaves are declared by `hir.rs`'s `Lower::comprehension_names` and read
  from `Cfg::bindings`), and the emitter's counterpart is
  `Emitter::destructure` (`crates/mojito-emit/src/destructuring.rs`). A
  shadowing slot's name carries `hir::SHADOW_SLOT_TAG`, which
  `mojito_ir::slots::binding_slot_spelling` strips for a diagnostic.
- A walrus (`CheckedOp::Named { target, value, yields_value }`) takes any expression as
  its target, as an assignment does. The checker's `register_named_bindings`
  (`checker/inference.rs`) updates a name in scope or checks a place target
  through `check_set_place`, caching the destination's or the store's type
  at the walrus (`Checker::record_walrus`), with whether it `yields_value`,
  the stored value a register-passable type's walrus is, read where it is
  written (`Flatten::walrus_stored_place`); any other yields its destination.
  A walrus over a memory lvalue — a name, a field, a
  subscript through its getter's reference, a pointer dereference, or a
  call's reference result — yields its destination borrowed, as upstream's
  `emitWalrus` does: the checker's `places::walrus_destination` makes it a
  place (`is_place_expr`, `place_path`) and `Checker::walrus_place`
  (`reference_actual`, `transfer_root`) its destination, which consumers
  copy or borrow, and MIR's `Flatten::walrus_destination`
  (`mir/lower_stmt.rs`) lowers the store once per statement and returns the
  destination to every place query (`place`, `try_place`, `simple_place`,
  `pure_field_place`), while `walrus_read` loads it. The destination is the
  place `lower_set_place` reports (`StoredDestination`); a getter's or
  pointer's handle is materialized in a `$call_ref` slot
  (`materialize_stored_reference`). A subscript its `__setitem__` stores
  (`Checker::walrus_stores_through_setter`, MIR's `stores_through_setter`)
  is no memory lvalue: it lowers through `lower_walrus_store`, yielding a
  copy of the stored value that `yield_stored_value` takes once the store
  lowers it, which the checker requires to be `ImplicitlyCopyable`.
- `mir/write_back.rs` owns subscript write-back: `materialize_write_back_place`
  lowers a subscript whose op carries `CheckedSubscriptLValue::WriteBack` to a place
  (from `place`, `try_place`, `lower_projected_reference_place`,
  `lower_call_receiver`, and a `mut` argument in `lower_call_operand`): the
  receiver and indices once (a temporary index either accessor takes by
  address held in one slot, `hold_shared_temporary` in `mir/calls.rs`,
  beside `address_index_operand`, which the augmented stores share), then
  the getter into a call-result temporary,
  deferred to the enclosing call's setup (`begin_awaited_setup_read`) when
  the node is one of its operands, and a `PendingWriteBack`.
  `with_write_backs` brackets each expression op (`expr_op`), HIR
  instruction, and statement, emitting the pending setters (`MultiSet`)
  innermost first once the operation returns. The emitter's counterpart is
  `crates/mojito-emit/src/write_backs.rs`: `write_back` (a subscript's
  recorded accessors), `Emitter::write_back_place`, `Emitter::written_back`
  (an operand whose getter its call's setup awaits), and
  `Emitter::with_write_backs` (around `located_value`, `reference_handle`,
  and each instruction), over the lvalue `stores.rs` shares with an augmented
  store: `SubscriptDLValue`, `subscript_dlvalue`, `load_subscript`, and
  `store_subscript`.
- `checker/patterns.rs` owns the `match` statement (`check_match`): it
  synthesizes the hidden `$match<id>` anchor over the subject (`Synth`;
  `anchor_subject`, which sequence destructuring shares with
  `make_reference_immutable` and the `require_sized` gate) — `ref $match<id> = place` for a place, `var $match<id> =
  value` for a temporary — checks every case in its own scope through
  `compile_pattern` — a literal or `== expr` pattern becomes a synthesized
  `subject == value` test, a binding (`bind_subject`) a synthesized
  `ref name = subject` declaration, recorded immutable for a bare name and
  rejected for a register-passable temporary subject under `ref`, or
  `var name = subject` for `var`; `as` binds after its pattern's commands;
  a tuple pattern (`compile_tuple_pattern`) checks the arity and compiles
  each element over `subject[i]`; a struct pattern
  (`compile_struct_pattern`) checks the head's nominal type and, with a
  contextual `{field=p}` (`compile_field_patterns`), compiles each field
  over `subject.field`; a sequence pattern (`compile_sequence_pattern`)
  gates the subject on its declared `Sized` conformance, pushes one
  `CheckedCommand::ListLength` test (the call to
  `std.builtin._stubs.list_length_matches`, named by its `LangItem::ListLengthMatches` row), and
  compiles each element's pattern but `_` and `*_` over an unread element
  subject (`sequence_path`) — a `Step::SequenceElement`, `SequenceFromEnd`,
  or the star's `SequenceSlice`, spelled by `spell`, typed by speculatively
  evaluating its subscript and marked `MatchSubject::valued`, upstream's
  subject `CValue`, which gates the qualified-owner check and makes an `as`
  over an owned read an immutable binding — which
  `materialize` declares at the first command that needs it as a hidden
  `$elem<id>` (a `CheckedPathRead` in `Commands::reads`, its path numbered by
  the statement's `PathTable`: `ref` over a reference result, keeping the
  subject's capability when some case binds by reference
  (`MatchSubject::mutable_reads`), `var` over an owned one, moved into a
  lone `var` binding), remembered per path in `Commands::cached` (an
  alternative starts from a clone, so it re-reads what the commands before
  the `|` did not), and returns the chain of read indices each command
  carries, recording in `Commands::reached` (`reach_read`) the step each
  owned register-passable tuple element read is first reached by, to
  reject a second, as the pin's consuming tuple-element projection does;
  over a subject declaring the bundled `SumType`
  (`is_sum_type`, by `LangItem::SumType`'s linked identity) a
  case (a bare `MatchPatternKind::Head`, or `compile_enum_case` over a
  `UnionLike` subject, `is_union_like`; over a `union` declaration,
  `is_union_declaration` by `LangItem::Union`, every case takes
  parentheses, and over any other conformer the free
  `enum_case_subpattern` applies upstream's enum rule)
  resolves its case (`enum_case`, with the root-only nominal
  `check_enum_owner`) through `enum_case_index` / `enum_case_payload`
  over the conformer's folded `_sum_case_names` / `_union_case_types`
  (`sum_type_list`, through `constraints.rs`'s `struct_value_member`),
  pushes a `CheckedCommand::EnumTag` (`enum_tag_test`: the discriminant
  `var $tag<id> = subject._get_sum_discriminant()` and its test `$tag<id>
  == case`), and compiles its payload pattern over a
  `Step::EnumPayload` read (`subject._unsafe_get_union_payload[case]()`), which `materialize` reads along the path like
  an element; over any other subject a bare head is an `equality_test`;
  a `|` pattern (`compile_or_pattern`) compiles each
  alternative as a program of its own under a `Join` (the first alternative
  declares its `var` bindings, the later ones assign them, names and types
  compared); a case over an owned rvalue tuple (`Anchored::Owned`)
  that `compile_case_pattern` finds consuming (unguarded, a tuple pattern,
  `var_bindings_only`) defers its bindings (`DeferredBind`) until
  `consume_subject` has checked the destructure `var ($own<id>_i, _, ...)
  = $match<id>^` (a `CheckedCommand::Consume`, upstream's
  `getConsumedBindingValues`) and rebinds each over its element's owner
  (`Step::Taken`, through `bind_declaration`) — keeps each case's commands
  in pattern order, one per
  coverage command (`Commands::program`), checks the guard once the
  bindings exist, and attaches the `MatchPlan` (anchor statement, per-case
  `CheckedCommand`s and `CheckedPathRead`s, `Alternatives` nested, and the
  `MatchEmission`) at the statement's facts, each operand the node the
  check entered for it: a synthesized statement's from its check
  (`emitted_statement`), a runtime test's once `push_test` types it and a
  `comptime match` condition's when the plan is recorded
  (`emitted_expression`), as upstream's `PatternCommand`s hold values; `MatchSubject` is the projected subject (the hidden
  name, a path of `Step`s, the projection's type, whether the whole
  subject is a temporary and whether its projections are of one, whether
  it is the root, whether it is an owned path read, and the path's
  pending reads) and `value()` spells it; `Binding` is a name's
  mode, `as` included; `irrefutable` (re-exported as `irrefutable_pattern`)
  decides whether a pattern is irrefutable. Each compile step also
  records its command's shape at its path (`Commands::cover`, a
  `coverage::CoverCommand`: `Equal` with the literal's spelling from
  `MatchPatternKind::Literal`/`Equal`, `EnumTag`, `ListLength`, `Bind`,
  `Or`), and `check_match_cases` hands the cases (`CoverCase`) to
  `checker/coverage.rs`'s `Checker::match_coverage`, the port of upstream's
  `checkCaseExhaustivityAndUnreachability`: `covering_space` builds the
  subject's `Space` (a `SumType`'s constructors through
  `enum_constructors`, `Bool`'s modeled there; a product of closed leaves
  through `finite_dims`, capped by `product_cells`; the open literal set;
  opaque; too complex) and credits each case in order, returning a
  `CoverageVerdict` — the unreachable cases, the concluding case, and the
  warnings in emission order (`NodeFacts::statement_warnings`, a
  statement's nonfatal diagnostics, which `OccurrenceIndex::recorded`
  gathers per statement in source order into `CheckedProgram::warnings`). `checker/clusters.rs`'s
  `Checker::plan_match_emission` then ports upstream's `emitCases` /
  `emitCaseCluster` decisions over the same commands: `find_cluster_size`
  cuts the cases into runs, `Entry::key` is `SpellingOrEnumCase`,
  `Entry::residual_entry` is `internResidualCommandList`, and
  `mark_residual_concluding` calls `coverage.rs`'s `residual_concluding`
  (`markResidualConcludingCase`) on each group's residuals, giving the
  `MatchEmission` tree (`EmittedArm::Case`/`Cluster`, `CaseCluster`,
  `ClusterGroup`, `ResidualCase`, `CommandRef` in `checked.rs`). The plan
  records `MatchPlan::concluded` (the emission seals the fall-through) and
  `MatchPlan::unreachable`; `Checker::stmt_reach` answers
  both as a `StmtReach` to the return and initialization analyses
  (`declarations.rs`'s `match_reach`, which adds the irrefutable-case
  fallback), with a `comptime assert`'s `failing_assertion` fact (its
  condition folded to `False`, `check_comptime_assert`) as `fails`, `explicit_destroy` reads them from the fact, and the checked
  program carries each case's `CheckedMatchCase::unreachable`. The checked
  program carries the commands as `CheckedCommand`s
  (`crates/mojito-checked/src/checked.rs`: `Equal`, `ListLength`,
  `EnumTag`, `Bind`, `Alternatives`, each test or binding with its read
  chain), the reads as `CheckedMatchCase::reads` (`CheckedPathRead`), and
  the emission as `CheckedStmtOp::Match::emission`; `statements()` lists
  the reads, discriminants, and bindings. `check_comptime_match` runs the same builder in
  compile-time mode (`MatchSubject::comptime`): `anchor_comptime_subject`
  reads a type or compile-time name in place (`MatchSubject::base`) or
  binds `comptime $match<id> = subject`, `push_test` checks each test with
  `check_comptime_condition` under `ComptimeTest::MatchSubject` and keeps it
  in `Commands::conditions`, `materialize` reads no `$elem<id>`, a binding
  is a `ComptimeBinding` (`comptime_binding`; `var`/`ref` rejected),
  `compile_comptime_or_pattern` disjoins the alternatives and merges each
  name into a conditional expression, and `check_comptime_case` declares
  the bindings, reads the guard through `substitute_bindings`, conjoins the
  case's condition (`conjoin`), checks the body under `assume_arm` (its own condition and every earlier
  case's failure),
  and `check_comptime_cases` records `MatchPlan::conditions` (the
  concluding case's dropped); `CheckedMatchCase::condition` carries it, and
  HIR's `comptime_match` emits `HirInstr::ComptimeIf`. HIR's `case_commands` is upstream's `emitCommands` then
  `materializeBindings`: each command first makes its read chain through a
  `PatternState` (`path_reads`, upstream's `getPathValue` memo: a path the
  state holds names its slot by `alias_declaration`, recorded in
  `Cfg::aliases`, which seeds MIR's `owner_vars` and the emitter's
  `owner_slots`), a test
  (`Equal`, `ListLength`, `EnumTag` after its discriminant) lowers to a
  conditional whose else advances, `Alternatives` to an inner `hlcf.match`
  whose alternatives start from copies of the state and whose else region
  advances the enclosing case, and every binding's declaration follows the
  commands. `check_case_condition` checks an
  `if`/`elif`/`while` `case pattern = value` branch the same way (the
  anchor by `anchor_subject`, the plan recorded at the pattern, the body in
  the bindings' scope); `CheckedCondition::Case` carries the anchor and
  commands, and HIR's `conditional_chain` and `while_loop` lower them as a
  one-case `hlcf.match` in the chain's else region or the loop's header.
  A runtime `guard` (`StmtKind::Guard`, `parser/stmts.rs`'s `parse_guard`)
  is `check_guard` in `checker/patterns.rs`: a `case` condition goes
  through the same `check_case_test` as `check_case_condition`, in the
  current scope, its `else` block checked before the bindings exist; the
  `else` ends in the parser's `StmtKind::Unreachable` marker, which
  `check_block` rejects with its fallthrough error unless
  `declarations.rs`'s `definitely_exits` holds for the statements before
  it. `CheckedStmtOp::Guard` lowers in HIR's `guard` to one `hlcf.match`
  whose case region tests the condition and whose else region is the
  `else` block, sealed unreachable, its bindings left in the enclosing name
  scope. `parse_block_body`'s `fold_comptime_guards` nests a `comptime
  guard`'s continuation into the `comptime_if_chain` it builds, so no
  later phase sees one.
  `main.rs`'s `format_warning` prints `CompiledProgram::warnings()` after a
  successful compile. HIR's `match_statement` walks the
  `MatchEmission`: `emit_cases` emits one case whose commands all bind
  inline, one cluster through `emit_case_cluster` (the tested path's read
  and discriminant once, then an `HirInstr::If` with an elif per further
  key, each arm a `cluster_arm` over the group's residuals from a copy of
  the state, the else arm the complement), and any other list as an
  `HirInstr::Match` region op whose else region yields, advances the
  enclosing case, or is `Terminator::Unreachable` when the list concludes;
  `emit_case` seals an unreachable case's region and runs a case's
  commands, guard, and body. The VM runs its exits by `RegionFrame`, and
  Pliron's `kgen_to_llvm/lower_control_flow.rs` lowers them.
- `checker/try_stmt.rs` owns the `try` statement's raise routing, as
  upstream's `parseTryStmt` routes through its `RaiseContext`:
  `Checker::check_try` opens a raise-site frame for a handling `try` or a
  handler-less one in a raising context; `check_except_clauses` walks the
  `except` clauses (`ast::ExceptClause`, `ast::ExceptHead`) in source
  order, `except_filter` reading a clause's type (a bare `except NAME:`
  only when `NAME` names one struct), `route_typed_handler` splitting the
  pending sites as `finalizeErrorSlotsForHandler` does, a catch-all
  unifying the rest (`Checker::unify_try_errors`, `convert_raise_site`),
  and records `TryHandling` (`HandlerFacts` per clause, `CheckedRaiseRoute`s)
  and the `unreachable 'except' clause` warnings; a type no clause takes is
  `TypeError::UnhandledTryErrors`. `reraise_try_errors` re-raises a
  handler-less `try`'s unified error as a `RaiseSiteKind::Reraise` site.
  The seal installs the facts as `CheckedStmtOp::Try`'s `handlers`
  (`CheckedExcept`), `routes`, and `reraise_conversion`, and
  `CheckedStmtOp::Raise::raised`; MIR lowering's `TryTarget::handler`
  reads the routes.
- `checker/with_stmt.rs` owns the `with` statement: `check_with` classifies
  the manager into a `WithForm` (`context_manager_form`: consuming
  `__enter__`, plain and error-taking `__exit__` overloads, upstream's
  rejections), synthesizes the desugar (hidden `$with<id>_*` names) and
  checks it in a block scope, recording a `StatementDesugar`;
  `KEEP_ALIVE_BUILTIN` names the
  `_mojito_keep_alive` liveness anchor the call inference accepts and MIR's
  `lower_stmt.rs` lowers to `KeepAlive`.
- `checker/desugar.rs` owns the statements the checker desugars: the
  `Synth` node factory (node identities `SyntaxId::derived` from the
  statement's, used by `with`, sequence destructuring, and `match`'s
  commands; `Synth::for_target` for a loop target's), `StatementDesugar`
  (a statement's replacement, kept in `Checker::statement_desugars`; a loop
  target's names its `binder`), and `splice_desugars`, which replaces
  every checked `with` and sequence `Destructure` in the final tree (through
  every nested block, `match` case bodies and lambda bodies included),
  rewrites a desugared `for` target to its binder leaf with the store
  prepended to the body, and a comprehension clause's to its binder with
  the store as `ComprehensionClause::For::unpack`, before
  `explicit_destroy`.
- A call through a trait bound (`resolve_bound_method` in
  `method_calls/resolution.rs`, which selects through
  `Checker::refined_bound` and records it on the call as
  `CheckedCallContract::refined_bound` where it differs from the receiver
  type's bound) leaves a requirement default it omits to the call's MIR
  fill; `reject_renamed_bound_keywords` beside it rejects binding by name a
  parameter some conformer's witness renames (`witness_renames`).
  `record_method_call_instantiation` records a call through a bound's
  solved requirement arguments (`bound_instantiation`, the call op's
  `CheckedCallee::instantiated_args`). `requirement_default` in `checker/traits.rs`
  makes a requirement default its signature's attribute;
  `check_requirement_defaults` types a bodiless requirement's defaults in
  its trait's scope (`enter_trait_scope`, `Self` its `_Self`) (called from
  `check_trait_members` in `checker/trait_defaults.rs`), so their nodes hold
  their types and conversions for MIR to lower.
- `checker/inference.rs` owns expression inference (`infer`/`infer_impl`)
  and list/tuple/variant construction. `checker/template_string.rs` owns
  t-string typing: `infer_template_string` spells a `t"…"` as the call of
  `LangItem::MakeTString` (`std.format.tstring`'s `__make_tstring`, by
  its row's linked name) under identities derived from
  the literal's, with the snapshot capture policy (a place that is not
  `ImplicitlyCopyable` wrapped in `String(...)`), and records
  the literal's `NodeFacts::spelled_construction`. `infer_variant_storage_method`
  is the `__VariantStorage` primitive's operation dispatch (`isa`,
  `unsafe_get`, the unchecked `unwrap` of upstream's `_VariantStorage`, and
  an `enum`'s `get_discriminant`), each recorded as the `VariantOp` the call is
  (`Checker::record_variant_op`), reachable only
  on a `TyKind::Variant` receiver (the bundled `Variant`'s `_storage` field)
  through `infer_method_call`, which the parameterized `Invoke(Member)`
  spelling and the ordinary method call both dispatch to after the static
  receiver arms (a type-name receiver is never inferred as a value); the
  public API is
  `stdlib/std/utils/variant.mojo`, whose type-keyed methods `native::mono`
  instantiates at each call's type argument (`set(init_with=)` and
  `deinit_with` call their callable in the body, as upstream's do, so a
  closure's `__call__` is an ordinary call), and `type_keyed_projection`
  routes a `v[T]` subscript to the struct's type-keyed
  `__getitem_param__[T]` accessor in value and place positions: the
  checked builder's `subscript_key` makes `T` the `CheckedOp::Index` key
  as the accessor's attribute, and MIR's `Node::type_keyed_accessor_call`
  decides by that op (`type_keyed_accessor_read` lowers the read). `check_lambda` runs a lambda
  expression's hidden definition through `check_def` during statement-root
  registration and caches the finalized function-value type under the
  expression span (the comprehension pattern); `ast::lambdas_in_expr`/
  `lambdas_in_stmt` are the shared lambda-discovery walkers used by the
  checker, `checked.rs`, and `mir/nested.rs`.
- `checker/indexing.rs` owns place validation, subscript/index inference and
  assignment (including keyword slices and the `view_result` fact marking
  view-typed subscript results), the subscript lvalue (`SubscriptLValue`,
  formed by `subscript_lvalue` as upstream's `emitGetterSetterAccess` forms
  its `SubscriptDLValue`: a setter requires a getter
  (`TypeError::SetterWithoutGetter`), the getter is resolved over the indices
  inside a probe with `Checker::resolving_accessor_only` set, so its `raises`
  is no effect, and its result is the element type; the value name is the
  first declared setter's last argument, `setter_value_name`), the one store
  through it (`store_through_subscript`, the setter call taking the indices
  and `<value name>=value`, which `check_nominal_subscript_assignment` (from
  `check_set_place`, the store of a `SetPlace` statement and of a walrus over
  a place, `checker/statements.rs`), the `AugAssign` arm, and
  `record_subscript_write_back` call; a right-hand
  side not already of the element type is converted to it and the setter is
  selected over a `synthetic_store_value`, whose facts
  `release_synthetic_store_value` forgets, keying the setter's value
  argument at the store's site, where MIR's `converted_store_value` applies
  the setter's own adaptations, a by-address `read` one passing its
  conversion's call-result slot by `ref.make`), the getter-reference place
  (`subscript_reference_place`), the write-back of a value getter's result
  used as a mutable place (`record_subscript_write_back`, which selects both
  accessors over the shared index operands, `subscript_argument_sources`,
  and records them as a
  `mojito_checked::checked::CheckedSubscriptWriteBack`, which the seal
  makes the subscript op's `CheckedSubscriptLValue::WriteBack`
  (`CheckedOp::subscript_lvalue`), upstream's `SubscriptDLValue`
  loaded, modified, and stored; a `mut` argument reaches it through
  `bind_mutable_subscript_arguments`, `checker/places.rs`, beside
  `reject_transfer_into_mutable`), slice-literal binding (a literal is one
  `ExprKind::SliceLiteral` operand of its subscript, typed at its default
  type while its subscript's overload is selected, `slice_literal_type`;
  `slice_literal_binding` binds it to a
  parameter type through that type's `__slice_literal__` constructor, each
  viable type at one cost (`slice_literal_constructs`), and
  `bind_selected_slice_literals` spells the literal as the construction
  upstream's emitter makes, `T(lower, upper, stride,
  __slice_literal__=None)` (`slice_literal_construction`, through
  `initializer_list_construction`), checks it at the bound type, and
  records it as the literal's `NodeFacts::spelled_construction`, whose node
  the seal hands over in the literal's place; at a compile-time position
  `selected_application` applies that construction as the receiver's
  `__getitem__` argument; a store
  through `__setitem__` records `NodeFacts::setter_value_keyword`, the
  subscript op's `CheckedSubscriptLValue::Set`), the
  getter a struct subscript reads through (`Checker::subscript_getter`, a
  `SubscriptGetter`: `__getitem_param__[i]()` when the struct declares
  it, else `__getitem__(i)`), which `infer_index` types and
  `selected_application_at` applies at a compile-time position, one
  policy for both (an `Array` receiver is declined until R511 gives it
  `__getitem_param__`, R2043; a pointer receiver's subscript is a call of
  its declared `__getitem__`s too, whose bodies end in
  `__get_litref_as_mvalue(r)`, the call `infer_spelled_address_builtin`
  records as `AddressOp::LitRefAsMvalue` with the reference result
  `litref_reference` builds from `r`'s `!lit.ref`, at an origin binder's
  interior when `r`'s origin projects one), the subscript receiver
  chain's write check over the getters' reference results
  (`require_writable_reference`, which rejects an `Origin[mut=m]` binder's
  in the generic body), the pointer-write
  capability (`pointer_write_capability`, the per-binding resolution of a
  symbolic origin binder — through a call result's recorded
  `call_result_origins` and a holder type's `ImmOrigin` slot
  (`holder_slot_is_immutable_cast`) too — also the
  source of a dereference place's mutability in `origins/actuals.rs`, where
  `record_call_result_origins` resolves a callee's `ViewReturnOrigin`
  contract, `materialize_borrow_place` gives a borrowed non-place its owner (a field
  chain over an owned temporary, `temporary_field_chain`, materializes the
  chain's root and lends the field's projection inside it; every borrow
  site that materializes a non-place goes through it),
  `record_place_address` records `__get_mvalue_as_litref(place)` as
  `AddressOp::MvalueAsLitRef`, keeping its `materialized` owner mutable, and `returned_pointer_dereference_origin` names a returned
  pointer dereference's own origin), the positional
  String-slice rejection hint, and member access.
- `checker/method_calls.rs` (split across `method_calls/`) owns method-call
  inference. `mc_infer.rs` keeps `infer_method_call` as a sequence of stages
  over one `MethodCallSite`: `type_receivers.rs` types a receiver that
  spells a type (one arm over `Expr::bracket_application` for a bracket
  over a struct name, whatever shape the bracket parsed as), `intrinsic_receivers.rs` the
  receivers that answer without a declared signature, `resolution.rs`
  selects a signature per receiver family (struct, bound, builtin),
  `receiver_effects.rs` checks the receiver
  and argument conventions and builds the reference result, recorded by
  `record_reference_result`, the one place a call's `ref` result is
  recorded (a
  `ref[Self.o]` result over `o: Origin[mut=m]` takes the receiver
  instance's `mut`, `receiver_bool_argument`, else the resolved origin's
  `decided_origin_mutability`, `origins/construct.rs`), and
  `call_contract.rs` records the `CheckedCallContract`. `selection.rs`,
  `statics.rs`, and `builtin_types.rs` hold the scoring, static, and
  pointer/List helpers, `mlir_op.rs` the ownership-marker `__mlir_op`
  statements the bundled modules spell, `pop_ops.rs` the `pop` and
  `index` op expressions, `pointer_ops.rs` the pointer ops over a
  `!kgen.pointer` or `!lit.ref` (`infer_pointer_op`), `atomic_ops.rs` the
  atomic ops (`infer_atomic_op`), and `llvm_intrinsic.rs` the
  `pop.call_llvm_intrinsic` call. `mc_infer.rs:infer_selected_method_call` is the
  tail every selected signature takes (overload target, effects, receiver
  and argument contracts, result). A member of `Tuple` or `TString` is an
  ordinary struct method of its declaration in `std/builtin/tuple.mojo` or
  `std/format/tstring.mojo`; no Rust surface types one. A method's named `out` result is read off
  `mojito-ast`'s `named_result` / `FnParam::is_named_result` by
  `declarations.rs:method_sig`, `check_method_inner`, and MIR's method
  lowering alike. How a body's `return` meets its result is
  `checker::BodyResult` (`named_result_context`): an `out self`
  initializer's `return value` is typed at the receiver, and MIR's
  `initialize_receiver_returns` (`mir/nested.rs`, under
  `FunctionLowering::receiver_result`) stores it into the receiver slot. `checker/initializer_list.rs` owns the
  initializer list: `display_construction` spells `{}` / `{a, b}` (a
  `BraceLit`) or `{a, kw=b}` (the parser's `ExprKind::InitializerList`) at
  the contextual type as that type's construction under an identity derived
  from the brace's, a list display at a `List` or an `Array`, contextual
  or not (`infer`'s `ListLit` arm, after the element merge), as `List[T](a,
  b, __list_literal__=None)` or `Array[T, n](a, b, __list_literal__=None)`
  bound to the instance (`instance_construction`; a spelled construction
  drops any `spelled_instances` entry an earlier typing of the sugar left
  at its span, `initializer_list_construction`), and one at any other type whose struct declares a
  `__list_literal__` initializer (`inference.rs:list_literal_constructs`)
  as `T(a, b, __list_literal__=None)`, and a set display, contextual or not
  (`infer`'s `BraceLit` arm), at a type whose struct declares a
  `__set_literal__` initializer (`inference.rs:set_literal_constructs`) as
  `T(a, b, __set_literal__=None)` bound to the instance
  (`instance_construction`), or `T()` for an empty `{}` whose
  set-literal `where` clause fails, and a tuple display in a storage
  context of matching arity (`infer_with_expected`'s tuple arm, after each
  element is checked against its element type) as `Tuple(a, b)` bound to
  the contextual tuple (`instance_construction`, `pub(super)` for it), a
  natural one (`infer`'s `TupleLit` arm) as the bare `Tuple(a, b)`, typed
  by ordinary overload resolution; `forget_respelled` clears what an
  earlier spelling under the sugar's identity left; `infer_initializer_list` checks it,
  marks a display's construction `NodeFacts::display_construction`
  (`CheckedCallee::display`, MIR's `Node::display_construction`), a parameter
  argument resolves it in the display's place (`resolve_param_arg`), and it
  records
  `NodeFacts::spelled_construction`, naming the construction's
  node (`record_spelled_construction`,
  shared with t-strings and with `infer_initializer_call`, which spells an
  explicit `T[ps].__init__[ks](…)` over a type-spelling receiver as the
  construction `T[ps](…)`, its bracket the type's, and keeps `[ks]` in the
  checker-only `spelled_initializer_args` by the spelled call; a re-spelled
  construction (`infer_spelled`: `Self(…)` as the struct's, an alias's)
  takes the entry over, `infer_construction_of` binds it to the selected
  initializer's own parameters and marks it bound, and an unbound list (a
  type parameter's construction) is rejected as unsupported, and with the
  leading-dot chain, which `infer_with_expected` checks as
  `inference.rs:with_contextual_root`'s resolution, rooted at the base type
  with every spine node under an identity derived from the written one),
  which `mojito-checked`'s seal answers at the sugar's location
  (`spelled_construction`, `apply_spelled`); the sugar's node operand is that construction, so
  HIR lowers it in the sugar's place, and the construction carries the
  sugar's `binding_ty`, initializing the binding the sugar initializes. A contextual type with no closed
  spelling (over a type parameter, a symbolic `SIMD`, a raw list, an origin
  argument, or a reflected field type) is constructed as itself:
  `instance_construction` spells a bare call of the struct and records the
  instance in the checker-only `spelled_instances`, and
  `call_inference.rs:infer_instance_construction` checks that call against
  it — `declarations.rs:infer_construction_of`'s `constructed` instance,
  unified ahead of the arguments (`constructed_unification`) and typing
  them (`instance_argument_subst`: `{[1, 2], [3]}` at `Set[List[Int]]`
  builds each inner display as `List[Int]`), a `SIMD`'s
  declared initializers or rule, or `reflection.rs:construct_dependent`.
  The same file owns a body's local type
  alias: `bind_local_type_alias` records its type and parameter expression,
  and `infer_type_alias_read` spells an expression a local or module type
  alias heads (`type_alias_read`; a module alias's parameter expression is
  `ComptimeAlias::value`) (a
  call, a static call, a member read) over that parameter expression, a
  call as the type's construction, and records the spelling the same way;
  a generic alias's application (`generic_type_alias`) is the type it
  resolves to, a call of it that type's construction (`type_construction`;
  a `SIMD` instance, `simd_instance_construction`, is `SIMD`'s own call
  bound to it, as a closed `SIMD` alias's call is) and a receiver through it
  the type's spelling (`alias_application_spelling`), and
  `infer_type_member_construction` constructs `Self._T[w](v)` the same way;
  `infer_type_of_read` spells a call of `type_of(value)` as the
  construction of the type it denotes, and a receiver over a type
  parameter as its binder (`binder_spelling`; `over_receiver` is the read
  both rebuild around the spelled receiver); any other `type_of` receiver
  is the type itself (`type_of_receiver`), which
  `indexing.rs:member_type_operand_resolution` reads members on and
  `method_calls/type_receivers.rs:infer_instance_receiver_call` calls
  statics on (`infer_struct_static_method`'s receiver instance solves the
  struct's parameters through `constructed_unification`; MIR's
  `type_receiver_name` names the static by the instance recorded on the
  `type_of` node);
  `Self(...)` in a struct's body is the construction of the instance
  `self_ty` `Self` is bound to, with no bracket spelled
  (`instance_construction`), and a static call through `Self` takes that
  instance as its receiver (`self_struct_owner` names the struct); the
  instance solves the struct's parameters through
  `constructed_unification`, its own pack binder forwarded whole; a
  type member's receiver is respelled by `type_member_spelling` (as the
  expression `mojito_types::ct::source_expr` spells a closed type, with
  `source_operand` for a bracket operand and `source_call_head` for a
  construction's head; an infer-only argument by keyword,
  `keyword_spelling`; a member over an
  application with no source spelling, `T[n=f()]`, by its own spelling
  when it reads nothing of `Self`), and `type_member_construction` hands
  `comptime_validation::called_application` the construction a call of
  a type member spells (`g[T.four()]()`). Together they own method-call inference (a struct's, a `SIMD`
  value's, a literal's, or a `Writable`-bounded parameter's
  `x.write_to(writer)` calls its member or the requirement's witness; a
  plain `writer.write(...)` resolves to the bundled `Writer` trait's
  declared `write` like any method; an instance method called through its type with
  the receiver as the first argument — `infer_type_receiver_instance_call`
  in `statics.rs` — records `NodeFacts::receiver_from_first_argument`, and
  the seal installs the method call on the first argument in its place
  (`Seal::respelled`, `emitted/seal.rs`); a receiver spelled as a generic alias's
  application, `Scalar[DType.int]` for `Int`, is the type
  `type_receivers.rs:alias_application_instance` resolves, and a first
  argument that converts implicitly checks as the construction
  `initializer_list.rs:converted_receiver` spells over it), overload scoring
  (score ties on receiver-overloaded methods break by the call's explicit `^`
  transfer), and static/pointer/uninit-storage/List/Tuple method inference
  (`infer_struct_static_method` dispatches statics on parameterized structs —
  explicit bracket receivers, whose bracket binds over the struct's whole
  declared list once through `struct_bracket` as construction does,
  and bare receivers with struct parameters inferred from argument types via
  `resolve_use_params`, or filled from their defaults — `infer_struct_static_call`
  returns the arguments the selected static was solved at, which
  `infer_struct_name_call` records as the bare name's instance for lowering; `finish_static_call` completes every static, on both
  the parametric and the bare non-parametric path — binding `ref [Self.o]`
  slots and explicit origins through the constructor's
  `bind_constructor_origins`/`record_constructor_reference_borrows`, retaining
  `mut`/`ref` argument places and solving a reference result's origin over
  the argument slots via `solve_call_origins_with_bool_bindings`, as a free
  call does, and alias-checking;
  both method paths and the constructor paths record a generic method's
  solved arguments as the call's `NodeFacts::method_instantiation`
  (`method_calls/resolution.rs:record_method_call_instantiation`), which
  the seal turns into its op's `CheckedCallee::instantiated_args`, and
  `call_inference.rs::existing_def_clone` retargets an inferred bound-generic
  call to an already-declared def clone; `unify_through_callable_bounds`
  solves an infer-only type parameter through a callable-bounded sibling).
- `checker/call_inference.rs` owns free-function and callable-value call
  inference (`infer_call`, generic-call instantiation); a `ref`-result
  callee's call records its result through `record_reference_result` in
  the tails of `infer_callable_ty` and `infer_generic_call`. A call whose callee
  is a struct value declaring `__call__`, or a value of a type parameter
  whose bounds declare it, is spelled as its `__call__` method call and
  recorded as a spelled construction (`infer_call_method`, reached by
  name through `infer_value_method_call`, through a field by
  `infer_field_call_method`, on an element by `infer_element_call_method`,
  and with a bracket binding `__call__`'s parameters by
  `infer_bracketed_call_method`), as upstream's `CallNode` and
  `SubscriptNode` resolve it. An element call over any other callable
  element (`fns[0](5)`, `infer_element_call`) is spelled as the invocation
  of the subscript read, `(fns[0])(5)`, recorded the same way. A call `Self.f(...)` or `S[g].f(...)` of a
  struct's callable-value parameter (`is_struct_callable_parameter`) is
  spelled as the call of the value `Self.f`
  (`infer_struct_callable_parameter_call`).
- `checker/indexing.rs` `getattr_param_spelling` owns upstream's attribute
  fallback: a member name the receiver's struct does not declare
  (`StructInfo::declares_member`, which `undeclared_struct_member` shares),
  or a type parameter's bounds do not require, is spelled
  `object.__getattr_param__["name"]()` when the struct or a bound declares
  the hook. `infer`'s `Member` arm records it as a spelled construction
  once `infer_member` fails, `build_ct` builds it in parameter expressions,
  and `check_place_impl` rejects it as an assignment target.
- `checker/type_resolution.rs` resolves source annotations into checked `Ty`
  (builtin type-argument forms, dependent/associated projection, and generic
  comptime alias expansion via `resolve_comptime_alias`), binds a struct
  application's whole bracket over the struct's checked
  `StructInfo::params` in one solve, as calls do (`struct_bracket`, the
  funnel shared by annotations, statics, and `infer_construction`:
  `explicit_bracket_args` at `BracketUse::Type`, whose
  `bound_bracket_origins` (`generics.rs`) binds and converts each origin
  and `mut=` argument in its binder's declared slot, and
  `check_struct_application`, a type expression's completeness rule for
  an omitted or `_` origin binder; `resolve_explicit_use_params` then reads
  them back — never its parameter syntax; `resolve_storage_annotation_with_origins` reports the
  explicit origins a local's annotation demands), and resolves a
  `Pointer[T, _]` placeholder that auto-parameterization leaves in place
  (one nested in another struct's bound argument, R1817) as the immutable
  unsafe-any origin (`pointer_bracket_origin`). A pointer's
  origin argument (`pointer_origin_arg`) resolves as any struct's does,
  through `resolve_origin_param_arg` (`origins/binders.rs`: origin
  parameters, `origin_of(place)` with `origin_of(self)` the receiver's one
  symbolic origin, member reads such as `other.origin`, casts,
  `._get_owned_interior["tag"]` projections — the multi-element pointer
  marker — and the terminal conservative `._subtree` projection, both read
  through `Origin`'s declared members by `Checker::origin_projection`), and
  `Origin::canonical_pointer_parts` gives the `origin` and `mut` arguments
  it is spelled with; a body place rooted at
  the receiver compares against `origin_of(self)` at the receiver's place
  (`origins/construct.rs::SuppliedOrigins`, `origins/subst.rs::{rebase_self_origin, origin_converts_to}`, the latter converting a field to its holder's origin but keeping an owner's interior distinct from the owner's origin and reading a `ref` binding's subtree as its base; `Checker::clause_binders_in_body` reads each parameter's clause binder at its place). Upstream's `Pointer` aliases (`MutPointer`,
  `ImmPointer`, `OpaquePointer`, …) and `StringSlice` (`comptime
  StringSlice = StringSpan`) are declared `comptime` aliases of the bundled
  library (`std/memory/pointer.mojo`, `std.string`).
  `resolve_comptime_alias` binds an alias's origin arguments into its
  template through `bind_struct_origins` (pointer origins included)
  and a `_` one through `bind_alias_origin_placeholders` (a struct slot
  unbound, then a pointer's origin unsafe-any at the alias parameter's
  mutability, R2441), and pairs the
  bracket's arguments with the declared list by `ParamDecl::aligned_pairs`,
  since the solved arguments omit origin binders. `declared_associated_type`
  substitutes a struct's associated type at the instance
  (`substitute_at_instance`), so its origin binders bind too. `constraints::mlir_bracket_attribute`
  reads `std.sys.info`'s `#kgen.param.expr<rebind>` (the type operand's own
  shape, through `bracket_type_operand`) and `<get_sizeof>`/`<get_alignof>`
  (`ParamContext::layout_query` over that type and `bracket_target`'s
  target), and `types::substitute` replaces type binders inside the slots.
  The elaborator answers a layout application wherever it stands in a
  parameter expression (`native/mono/symbolic.rs`: `eval_ct_at` through
  `layout_answer`), so a comparison over one folds in a condition and in a
  bracket argument alike.
- `checker/trait_defaults.rs` owns trait defaults as upstream's
  `StructEmitter` emits them: each default is its trait's member
  `Trait.m` (`member_symbol`), a method of its trait (`member_method`:
  the default's signature and body as spelled, its receiver `self: _Self`
  over the trait's binder `TraitDeclaration::self_binder`).
  `Checker::check_trait_members` checks every member after the module walk
  (`check_trait_member`): in its trait's scope (`Checker::enter_trait_scope`,
  which encloses it in the trait's `_Self` as `enter_struct_scope` encloses
  a struct's methods in its binders, `Self` that binder)
  `register_trait_member` types its signature as a struct method's
  (`compiled_method_signature`) and records it at its trait's method sites
  (`Checker::record_method_sites`) and on its trait's
  `DefaultShape::signature`, and `Checker::check_member` checks its body as
  `check_method` checks a struct's. No module name binds it:
  `Checker::trait_member_signature` resolves a wrapper's forwarding method
  call through its trait's record (`resolve_receiver_method`,
  `resolve_struct_candidates`), own or imported, and
  `checked_trait_members` hands it over as `checked::CheckedTraitMember`
  (`CheckedProgram::trait_members`), its trait's op holding its signature
  and body (`checked::CheckedTraitDefault`). A trait's
  check records its defaults in its `TraitInfo` (a `DefaultShape` from
  `default_shapes`, naming its requirement row in `TraitInfo::methods` by
  overload index, its forwarded binders and its origin-binder
  unforwardability read off that requirement's classified list by
  `DefaultShape::at_requirement`), which a package exports. The check gives
  each conformer one stub per inherited default (`inherited_defaults`,
  `default_wrappers`, `DefaultWrapper`), as upstream's struct declares them:
  `Checker::plan_default_wrappers` counts every stub in the overload
  prescan, so a name a stub shares is overloaded and its members' symbols
  spell their signatures. After the struct's spelled methods,
  `register_default_wrappers` resolves each stub's signature at the
  conformer and drops it when an own member satisfies it
  (`Checker::default_is_provided`, by `method_satisfies_requirement_under`
  against the default's requirement at the conformer); a surviving stub
  beside an own member of its symbol is marked `MethodSig::generated`, which
  `SignatureKey::with_generated` spells `$gen`. It records a dropped stub in
  `StructInfo::provided_defaults`, which MIR carries to the struct's
  `StructDeclaration::provided_defaults` (`CheckedProgram::provided_defaults`)
  so `declared_overloads` counts it as the check's sets do; it rejects a
  second surviving stub of the same signature
  (`TypeError::ConflictingTraitDefaults`), and a surviving stub's binder
  named as a struct parameter. A surviving stub is the wrapper: its
  signature registers from the default's, its binders reowned
  (`types::reown_generic_signature`), its member position following the
  struct's spelled methods, and it lists it under `Type.method` in `applicable_functions` with that
  signature (`Checker::list_default_wrapper`), so a compile-time call
  (a `where` comparison's operator method) applies it,
  `check_default_wrappers` checks its one statement after every trait
  member, which calls the trait's member with `Self` bound first and every argument forwarded, and
  `checked_default_wrappers` hands it over as
  `checked::CheckedDefaultWrapper` (`CheckedProgram::default_wrappers`),
  whose `CheckedDefaultWrapper::INLINE` (`nodebug`) MIR's `lower_unit`
  gives every wrapper's declaration.
  A wrapper declares no default of its own: the declaration pass's
  `adopt_member_defaults` (`mojito-ir/src/declare.rs`)
  gives its declaration its member's, an evaluated one applied to the
  wrapper's instantiation of the member (`CheckedConst::Evaluate`'s
  `arguments`), which `native::mono`'s `default_function_bindings`
  substitutes.
  A surviving `deinit`-receiver wrapper joins the struct's named
  destructors when it registers. It reports the pin's conflicting default and
  struct-parameter name-conflict rejections. A method body's check binds
  and walks a spelled method and a wrapper alike
  (`declarations::{MethodBody, BodyParam}`, `Checker::{bind_receiver,
  bind_parameter, check_method_body}`).
- The operator special method declaration rule: `mojito-ast::ast::operator_method_operands`
  gives the operand counts an operator dunder may declare (from
  `PrefixOp::dunder` and `InfixOp`'s ordinary, reflected, and in-place
  dunders, plus `__contains__` and `__del__`), and
  `declarations::check_operator_method` holds a struct method
  (`Checker::check_method_inner`) and a trait requirement
  (`traits.rs`) to it and to taking `self`, while
  `declarations::check_operator_function` rejects a global or nested
  `def` of that name (`Checker::check_def`), each with the pin's
  `TypeError::InvalidSpecialMethod` message.
- `checker/decorators.rs` owns decorator validation:
  `Checker::check_decorators` checks one declaration's decorators against
  its `DecoratorSite` (struct, `def`, method, trait method), as the pin
  resolves a decorator by name for each declaration kind, and returns the
  `DecoratorFacts` a declaration's state (a struct's `@explicit_destroy`
  message, a `def`'s `@unavailable` mark). `nonmaterializable_target`
  reads a struct's `@__nonmaterializable(T)` argument, which
  `Checker::resolve_materialization_targets` (`traits.rs`) resolves into
  `StructInfo::materializes_to` once the shells and module aliases have
  registered. `call_inference.rs` reads it: `materialization_target`,
  `deduced_ty` (what `generics::unify` binds a type parameter to), and
  `materialize_at` (an inferred binding's or display element's implicit
  constructor). The inline level itself stays
  `mojito_checked::declaration::InlineLevel::of`. An unavailable `def`'s
  message rides on its `CallableOriginSignature` (`unavailable`), which
  `call_inference.rs` rejects when overload selection picks it or a value
  reference names it (`reject_unavailable`,
  `Checker::reject_unavailable_reference`); `CheckedDef::unavailable`
  (`mojito-ast::ast::is_unavailable`) keeps its body out of
  `CheckedProgram::lowering_units`. A struct's `@__transparent_wrapper`
  needs one field there and an unconditional `RegisterPassable`
  conformance once its traits resolve
  (`Checker::check_struct_completion`, `traits.rs`); the emitter reads it
  (`mojito-ast::ast::is_transparent_wrapper`) into
  `CheckedStruct::transparent_wrapper`, which MIR lowering carries to
  `MirStructDeclaration::transparent_wrapper`, and `inline_cost` prices
  such a struct's creation and field read as nothing
  (`MirDeclarations::transparent_wrapper`, `flattened_singleton` in
  `inline_parametric/splice.rs`).
- `checker/traits.rs` owns trait/struct declaration checking, conformance
  (nominal and built-in), and type-capability queries. `Checker::conformance`
  is the one query, upstream's `doesConformTo`: it answers a
  `mojito_types::conformance::Conformance` (proven, refuted, or unknown),
  a struct through `struct_trait_conformance`/`struct_conformance` (a
  conditional declaration's condition through `conformance_condition`, a
  residual the scope's assumptions do not prove being unknown), an
  archetype — a type parameter or an associated projection — through
  `archetype_conformance` (what its `refined_bound` provides, else
  unknown), a `SIMD` through its declaration for the traits `std.simd`
  lists, a numeric literal through its declared `IntLiteral`/`FloatLiteral`
  struct (`struct_trait_conformance`, as the elaborator's `type_conforms`
  filter admits it), and any other leaf through `conformance::leaf_conformance` and
  `modeled_conformance` (an `!pop.array` holds every lifecycle trait
  whatever its element, as an MLIR type does at the pin). `Checker::refined_bound` is upstream's
  `maybeRefineParamType`: a type parameter's declared bounds merged with
  the traits the scope's assumptions prove of it (`assumed_bounds`,
  upstream's `getTraitBoundFromAssumptions`), or an associated
  projection's bound as its base's refined bound declares it. Every member
  lookup over an archetype asks it (methods, associated types and values,
  generators, in-place operators, iteration, `__mlir_index__`, the effects
  dispatch set, default construction), and `recorded_refined_bound` is the
  part a call records, always for a pack element's bounded view
  (`comptime_validation::is_pack_element_view`), which no later phase sees. `conforms_to`, `is_copyable`,
  `is_implicitly_copyable`, `is_movable`, and `is_deinitable` are its
  `is_proven()` projections, as upstream's `provenConformsTo`; the
  three-valued `register_passability`, which `conforms_to(_,
  RegisterPassable)` and a result origin read, stays its own query. A type
  parameter is destructible only where its bounds prove it
  (`bounds_prove_deinitable`), and `Checker::trait_implies` is the one
  answer of which trait proves which, for an assumed conformance and for a
  `where` premise alike: the declared and lifecycle refinements, and
  `overload_support::builtin_trait_implies` for an `IsTrivially*`
  predicate. The pin's deprecated `__del__`
  spelling normalizes to `__deinit__` via `ast::canonical_destructor_name`,
  applied by the parser to method names; trait names are kept as spelled.
- `checker/origins.rs` (split across `origins/{actuals,binders,construct,
  exclusivity,transfer,solve,sig,subst,interior,ref_params,result_alias}.rs`)
  owns origin/reference-handle derivation, constructor origin binding
  (`origins/construct.rs`:
  `bind_constructor_origins` and `bind_fieldwise_origins` bind a struct's
  origin binders, read off its checked `ParamDecl::Origin`s
  (`StructInfo::origin_decls`), from a `Pointer[Self.T, Self.origin]` argument, a
  `ref [Self.origin]` argument, or a struct-typed argument carrying the binder
  among its arguments (a source converting implicitly to that struct as
  the view its conversion builds, or the instance a refined `out self`
  names, `call_inference.rs::view_conversion_actual` over
  `Checker::converted_instance`, which a local binding's annotation hole
  reads too (`var v: StringSpan = "abc"`), and
  which `reference_solve_pair` and `reference_solve_pairs` read too, so a
  call's or construction's one solve binds the binder and its `mut=` binder
  from the converted type, the reference the argument lends read under a
  probe so a candidate the call does not select materializes nothing; a
  temporary's hidden slot is minted once per source span across probes,
  `origins/actuals.rs::Checker::temporary_owner`), check an explicitly applied origin, and return
  `ConstructorOriginBindings`, whose `substitute` rewrites the parameter types
  and whose `bind_origins` fills the constructed value's origin arguments,
  each at its binder's position (`constructed_type`, over
  `StructInfo::place_origins`); `bind_callee_origins` does the same for a callee's
  own binders: a generic call and a method or static call bind their
  declared list's open origin binders in their one solve,
  `resolve_call_params` (`call_inference.rs`, `CalleeBinders::Declared`
  over `declared_origin_binders`; methods through
  `instantiate_method_generics`, whose declared origin binders
  `classify_param_list_after` numbers past the struct's parameters, as the
  signature names them), beside their type and value binders, rejecting an
  immutable argument origin for a binder whose `mut=` binder the bracket
  fixed to `True` (`check_bracket_fixed_mutability`, over
  `bracket_mutable_binders`, which `bind_constructor_origins` reads for a
  construction's bracket too), and rejecting an origin binder no bracket,
  argument place, or parameter type binds (`reject_uninferred_origins`),
  named as upstream names it by `uninferred_origin_parameter`
  (`origins/construct.rs`: `mut`, a `mut=` binder's name, `origin_of(r)`,
  or `origin_of(_mlir_origin)`), which `constructed_type` and a bare-name
  static call (`reject_uninferred_struct_origins`, `statics.rs`) share for
  a parent struct's, a function
  value whose open parameters are only origins included, since its type is
  the generator over them, and
  `ConstructorOriginBindings::substitute_ref_sig` carries the bindings, and
  a mut-parametric binder's mutability, into the `ref` result), the argument exclusivity rule
  (`origins/exclusivity.rs`: `check_argument_origin_exclusivity` judges every
  pair of arguments — receiver included — by their own places and the origins
  their types carry, both the declared parameter type's and the bound one's,
  which alone shows an origin received through a type argument; an
  `ExclusivityCallee` names the callee and its `NestedOrigins`:
  `ReadOnly` for `@__unsafe_nested_origins_read_only`, and `ReadNone` for
  `@__unsafe_nested_origins_read_none`, whose callee reaches none of the
  origins its argument types carry, so only the arguments' own places are
  judged (`MethodSig::nested_origins`, or
  `Checker::{nested_origins_read_only_functions,
  nested_origins_read_none_functions}` for a free function, each exported
  as its own `InterfaceTable`), an
  `ExclusivityReceiver` the receiver; reporting upstream's
  `AliasingArguments`; the syntactic place rule beside it,
  `Checker::{check_call_aliasing, check_receiver_aliasing,
  borrowable_read_arguments}` in `checker/places.rs`, compares each
  argument's `Checker::argument_place`, whose subscript is the element its
  checked accessor returns (`Checker::subscript_element`,
  `PlaceSeg::Element`) when that is an element of its object's own origin,
  as `Checker::origin_place`'s is), the return-origin check
  (`origins/solve.rs`: `reconcile_return_origins` judges a returned
  struct's origin arguments against the body's `return_annotations` entry resolved
  over the body's own places, so `origin_of(self.items)` stays a field, which
  fits a bound naming its holder (each parameter's clause binder read at
  its place, `Checker::clause_binders_in_body`), judges a returned
  `Pointer`'s provenance by `origin::provenance_coerces`, and rewrites a
  fitting origin to the signature origin the declared return names),
  the call-result origins (`origins/actuals.rs`:
  `bind_call_result_origins` writes the `call_result_origins` a view-returning
  call resolved into the result's origin arguments, and `call_slot_origins`
  reads the origin each argument slot supplies a contract; a contract's
  `ViewReturnSlot` (`checker.rs`) is a struct's origin binder at its
  `ResultOriginSlot` path of type-parameter positions below the result
  (empty for the returned struct's own, `-> List[RefBox[origin_of(xs)]]`
  nested), which `bind_call_result_origins` follows, or an
  associated result's explicit argument, which
  `bind_member_result_origins` (`call_inference.rs`) binds in a free call's
  result before the member resolves, at the whole-list index of the
  position the signature spells, settling the member's `mut=` argument
  beside it (`type_resolution.rs:settle_member_mutabilities`, which a
  receiver's `rebase_self_origins` and a loop's iterator origin settle
  through too), and `check_member_view_return`
  (`origins/sig.rs`) rejects the member shapes no call binds; a call's
  `substitute_struct_origins` (`origins/subst.rs`) reaches an associated
  application's arguments through `OriginBindings::bind_member_origin`
  (an `ImmOrigin` binder binds as the `ImmOrigin(...)` value upstream
  passes), and `ConstructorOriginBindings::fix_declared_mutabilities`
  (`origins/construct.rs`) binds an `ImmOrigin` binder at `mut=False`),
  the annotation-demand verdict for locals (`check_storage_origin_demands`,
  replayed on reassignment from the per-binding
  `storage_origin_demand_scopes` table),
  interior and
  aggregate-origin tracking, capture-origin collection, origin-signature
  lowering (including the shared `SigOrigin` instantiation helpers
  `instantiate_sig_origin`/`instantiate_bound_origin` used by the iteration
  protocol and delegated-call expression-origin resolution,
  the projection rule a struct origin argument and a pointer's origin share:
  `Origin::{owned_interior, element, subtree, project_path, reprojected}`
  (`mojito-types/src/origin.rs`, upstream's `_get_owned_interior`,
  `_get_element` (`OriginSeg::Element`, `#lit.origin.element`, an
  `ElementIndex` read and bound as an interior's tag is, both a
  `ProjectionOperand`), and `_subtree`, an interior's tag an
  `InteriorTag`: a closed string, a
  `StringLiteral` parameter expression that
  `Origin::{any_symbolic_expr, try_map_symbolic_exprs}` rewrite beside a
  cast's mutability, or, in a contract, the binder's index
  `origins/sig.rs::lower_sig_interior_tag` lowers and a call binds through
  `origins/subst.rs::{bind_ref_sig_operands, declared_projection_operand}` and
  `MethodInstantiation::bound_ref_tags`, and a body's return check reads
  as the body reads the binder (`Checker::body_interior_tags`,
  `origins/sig.rs`); a call result left at a parametric
  tag, `Origin::has_parametric_interior`, is rejected by
  `call_inference.rs::reject_parametric_interior`), read by
  `explicit_origin_argument` and, over a pointer's
  `Origin` and `mut` arguments as they are, by `substitute_origin_params`, which the
  one origin substitution `origins/subst.rs::substitute_struct_origins`
  applies to every struct origin argument, a pointer's included, over an
  `OriginBindings` (each binder's origin and the `mut` its implicit value
  binder takes with it, `OriginBindings::inferred` deciding it from the
  bound origin as upstream infers `m`); a pointer's provenance readers
  ask its `!lit.ref` record's `Origin` and `Mutability`:
  `Origin::{pointer_loan_origin, places, single_place, multi_element,
  ends_in_subtree, is_specialized_within}` (the last upstream's
  `isSpecializedOriginWithin`: a field or element projection is within
  its base), `Mutability::known`, and `origin::provenance_coerces`
  (`RefTy::provenance_coerces_to`); a union origin argument over concrete members is
  the `Origin::Union` value, whose loans
  `mojito_ir::origin_loans::pointer_origin_loans` answers for a method's
  pointer result and `Flatten::construction_origin_loans`
  (`mojito-mir/src/mir/facts.rs`, and the emitter's
  `Emitter::call_loans`) for any construction, from the origins its result
  type names (`named_origins`, `origin_loans::construction_origin_places`);
  `Origin::single_place` is the one
  representation predicate for a pointer to one known place, which the
  MIR's `origin_bearing_pointer` reads,
  `lower_ref_sig_resolved`; `origins/sig.rs`'s `check_result_origins` is the
  one rule for which parameter or receiver a result may name the origin
  of, called once per struct method, trait requirement, and `def`
  signature), and cross-call transfer effects (`abstract_body_origin`,
  `record_transfer_effect`, which a symbolic outward store reaches as a
  latent effect the frame keeps unpublished (`TransferFrame::record`), the
  `apply_transfer_effects` callable-keyed wrapper
  over the `replay_transfer_effects` core, value-position effect baking
  (`bake_value_transfer_effects`), the higher-order call-through channel
  (`record_call_through`, `apply_call_through_effects`,
  `translate_call_through`), and the span-keyed `CheckedCallTransfer`
  handoff to MIR, destination interior paths included), and the call-result
  aliasing rule (`origins/result_alias.rs`:
  `check_result_aliases_destination`, called from the `Assign` and `SetPlace`
  arms, rejects `D = f(args)` when a direct
  argument of the outermost call borrows an owned interior of `D`;
  `check_result_carries_container_interior` judges a nominal `__setitem__`
  store by the argument values' carried origins only; a
  view-returning method call projects its carried origins through the tags
  `MethodSig::view_return_interior` lowers from its return annotation, kept
  per call in the checker's `view_result_interiors` table and handed to MIR
  on `CheckedCallee::view_result`, where
  `aggregate_borrows` names them in an element receiver's loan, and
  `call_parameters` names each argument), plus its `mut self` twin
  (`check_mutable_receiver_carried_aliases`, called from
  `infer_method_call`: a read argument whose value borrows the receiver's
  storage, `s += s.rstrip()`, is rejected).
- `checker/scopes.rs` owns lexical scope, binding declaration/mutability, and
  nested-def capture-access checks (a compile-time binding of a validated
  body — a `comptime for` variable or a value parameter — captures nothing).
  A `ref` binding is its declaration's fact, `Checker::ref_bindings` by
  owner: `declare_reference` (a `ref` local or destructuring leaf) and
  `declare_loop_binder` (a `BorrowReference` target) record it, and
  `declare_loop_binder` sorts a target into `reference_binders` (no
  transfer root) or `owned_value_binders` (an immutable owner `^` moves
  out of), and
  `lookup_ref_binding` / `owner_binds_reference` are how every reader asks
  whether a name reads through, never by its `TyKind::Ref` type;
  `indexing.rs` `place_reference_storage` asks it of a place. No struct
  field is a reference by declaration, as upstream has no `ref` field: a
  field typed `!lit.ref`, such as a closure storage's by-reference
  capture, holds a reference value.
  `in_signature_scope` is a signature's value scope: the receiver and each
  parameter (`param_tys`, `statements.rs`) are declared, without storage,
  as their annotations resolve, so a later annotation or the result reads
  them (`y: type_of(x)`); `outside_bodies` discounts it. Each signature
  records the mutability its arguments' conventions give an origin rooted
  at them (`declare_signature_arguments`, over
  `signature_argument_mutabilities`), which `argument_mutability` reads in
  a signature and a body's owner gives otherwise. Its `SignatureArguments`
  also records the binder each `ref[o]` argument's clause names, which
  `signature_argument_binder` returns to `clause_bound_place`
  (`origins/ref_params.rs`), so the signature's `origin_of(x)` is `o` as
  the body's is, except as an abstract associated application's argument
  (`type_resolution.rs` `signature_argument_origin_of`), where it is
  upstream's `origin_of(o)`, `mojito_types::origin::Origin::Of`
  (`Checker::origin_of_reference`; a bare `ref`'s implicit binder is
  already its argument's `origin_of(x)`). That term converts as `o`
  (`Origin::reduced`, `coerces_to`, `canonical_pointer_parts`) but an
  abstract application compares it apart from `o`. A call reads a
  callee's bare-`ref` binder in an associated result as `origin_of` of
  what it binds (`origins/subst.rs` `mark_implicit_origin_of`, from
  `MethodInstantiation::bound_result` and `bound_generic_callee`), and
  the caller reads its own implicit binder's `origin_of(j)` back as `j`
  (`method_calls/selection.rs` `Checker::settle_implicit_origin_of`, over
  every call's type in `infer`). A trait requirement's
  result reads its receiver's through `with_signature_arguments`
  (`traits.rs` `requirement_at`). A method call rebases a struct result's
  `origin_of(self)` instances and the `mut=` slots they govern onto the
  receiver (`method_calls/selection.rs`
  `Checker::rebase_self_struct_result`, `Checker::rebase_self_origins`),
  and a pointer result's origin likewise
  (`Checker::rebase_self_place_pointer`), keeping a `mut` the receiver's
  convention fixed and rebinding only a bare `ref self`'s reference
  binder. The struct rebase and a trait-bound call's associated-type result
  (`resolve_bound_method`), bind `origin_of(self)` to the origin
  `Checker::receiver_self_origin` gives (an associated application's
  argument its `origin_of_reference`): a `ref[o]` binding's clause
  binder `o`, a lent receiver's own `origin_of(self)`
  (`origins/ref_params.rs` `Checker::lent_receiver`, which
  `Pointer(to=self)`, a `ref[o]` argument's solve, and the receiver check
  read too), else the receiver's reference origin. An instance's
  closed or caller-read `mut=` slot binds its governed origin
  binder's `mut` (`checker.rs` `StructInfo::instance_substitution`),
  and a view-returning call's recorded origins fill their governed `mut=`
  slots (`origins/actuals.rs` `bind_call_result_origins`). It also owns
  binding-identity allocation: `reserve_owners` hands out
  identities from the cursor, or from the fresh region above every range a
  previous pass recorded once a body inferred again would cross the ceiling
  of the range it had (`owner_range_split`, which `body_carry.rs` reads).
- `checker/body_carry.rs` owns carrying a body's facts from one checker pass
  to the next. `PassCarry` is what each stale pass leaves the next
  (`Checker::into_carry`: its `HandoffStores`, the checker-internal
  stores, one `BodyRecord` per site, the identity watermark), and
  `checker.rs:check_program_carrying` returns the final pass's
  `HandoffStores` (`Checker::into_handoff`: the emitter, the
  declaration-keyed stores, and the check's
  `statement_desugars`); `carried_stores!`
  lists every logged store a site is measured and copied over, and is also
  the store list `checker/probe.rs` rolls back, the emitter beside them by
  hand (`StoreMarks` holds its `EmitMark`, and `copy_recorded_facts` calls
  `Emitter::copy_window`); `Checker::carry_body`
  serves a site whose record is clean and whose effect reads (recorded by
  `note_body_effect_read` beside each `effect_observations` write) are still
  current, and `enter_body_site`/`leave_body_site` bracket an inferred one
  (from `statements.rs:check_def` at module level and
  `declarations.rs:check_method_inner`); the carry is private to the
  passes of one check (`checker.rs:check_program_carrying`).
- `checker/emit.rs` owns `Emitter` (`Checker::emitter`), where the check
  keeps its nodes and facts, as upstream's emitters create each op when
  they emit it and set each decided fact on it: `enter_statement` (from the
  top of `Checker::check_stmt` and `check_block`'s `comptime assert` arm)
  allocates a statement node for each statement and an expression node for
  each expression of a statement's subtree the first time the check enters
  it, `enter_expression` a synthesized match test's or condition's
  (`checker/patterns.rs`), and `enter_construction` a spelled
  construction's (`Checker::record_spelled_construction`), keeping its
  syntax in `constructions` by node for the check's own reads
  (`construction`, behind `Checker::spelled_construction`); a respelling
  under the same identity (overload ranking spells a display at each
  candidate's parameter) re-emits the construction's ops, journaled so a
  probe's roll-back restores them, and `respelled` tells
  `Checker::infer_initializer_list` to clear the stale record; each returns
  the root's node, which the fact naming it holds, each node given its op once its subtree is allocated
  (the `Operations` walk over `checker/emit/ops.rs`'s `Ops`, which maps
  syntax to `CheckedOp`/`CheckedStmtOp`, the fields the check decides
  later left empty for the seal) and never changed; the index finds an
  occurrence's node, and an occurrence no node holds yet keeps a pending
  record, which moves onto the node allocated for it; a destructuring
  statement holds its declared leaves' bindings (`NodeFacts::declared_leaves`,
  `DeclaredLeaf`s in its target's pre-order, which `Seal::target` takes in
  turn) and a `case` condition's plan sits on its value. `record` is the write path,
  `get`/`get_mut`/`remove`/`insert`/`iter` mirror a map's; it logs node
  writes by slot and journals them under a probe (`open_probe`/`roll_back`,
  which also truncate the arenas, ops and all, and their index entries),
  `mark`/`written`/`copy_window` measure and copy a body site's window
  (allocating the window's nodes again, each op relocated onto this
  emitter's nodes by `Relocation`, a `NodeMap`, which also relocates the
  nodes a copied record names, `NodeFacts::map_operands`, and carries a
  construction's syntax), `roll_back` drops the constructions a probe
  entered, and `into_nodes` moves
  the nodes, each holding its facts (`EmittedExpr::facts`,
  `EmittedStmt::facts`), into `EmittedNodes`, less any record a cleared
  fact left empty, asserting nothing is pending, and drops the
  constructions' syntax (`--timings` counts `emit.node_records` and
  `emit.opless_nodes`). `Ops` also gives each
  `for` statement its written target's occurrence (`EmittedStmt::loop_target`)
  and each comprehension its clauses' (`EmittedExpr::loop_targets`) at
  allocation, which `Relocation` copies. An evaluation
  (`open_evaluation`/`close_evaluation`, opened by
  `checker/node_facts.rs`'s `Checker::evaluating`, or by its
  `Checker::open_evaluation`/`close_evaluation` pair and its `Evaluation`
  marks for a site holding the checker mutably, either of which also
  rolls the typing memos back) erases every pending record it created on syntax no
  node holds (`holds`), as upstream erases the ops its parameter evaluator
  emitted speculatively; `discard_unheld` erases them after the fact, for
  a `comptime match` condition the plan dropped or replaced by refreshed
  copies, so `into_nodes` finds nothing pending.
- `checker/body_carry.rs`'s `HandoffStores::into_program` is the check's
  end, as upstream's parser finishes its module: it converts the check's
  `statement_desugars` to emitted slots (`emitted_desugars`; a statement
  no node holds keeps the no-node slot, which the seal rejects), seals the
  emitted nodes (`emitted::seal`), and builds the `CheckedProgram`
  (`CheckedProgram::new`) from the sealed tables, the `DeclarationSites`,
  the `OccurrenceIndex` (`OccurrenceIndex::recorded`), and the
  `DeclarationTables`. `check_program_in` returns it.
- `mojito-checked/src/emitted.rs` owns the emitted nodes as the handoff
  carries them (`EmittedNodes`, `EmittedExpr`, `EmittedStmt`,
  `EmittedSlot`, the desugar table `EmittedNodes::desugars` of
  `EmittedDesugar`s; `EmittedNodes::records` yields every node's record,
  and no record sits on no node), which
  `HandoffStores::into_program` hands `emitted/seal.rs`'s public `seal`:
  it composes the checked tables from the nodes, each node's facts read
  off the node (`CheckedTables::new`), and sets each default wrapper's
  signature, or answers `Unsealed`, the count and first
  location of the occurrences no emitted node or op holds, which
  `into_program` reports as an `InvariantViolation`. The seal's composition helpers live in
  `checked.rs`: `expression_node`, `statement_node`, `spelled_construction`,
  `apply_spelled`, `implicit_ops` and `implicit_node` (each implicit
  operation the facts at a node record, `checked::ImplicitOp`, sealed as
  a `CheckedOp::Implicit` node wrapping the node, innermost first, by
  `Seal::wrap`, an `@implicit` conversion as `ImplicitOp::Construct` over
  the `checked::ImplicitConstruct` the check records whole as
  `NodeFacts::implicit_conversion`, an index normalization from
  `NodeFacts::index_normalization`, a borrowed temporary's hidden slot as
  `ImplicitOp::MaterializeTemporary` over the `checked::MaterializedTemporary`
  `Checker::materialize_borrow_owner` records as
  `NodeFacts::materialized_temporary`, which `CheckedTables::{held,
  materialized_temporary}` and MIR's `Node::materialized` read, and a
  compile-time load, a copy, and a borrow as `ImplicitOp::{LoadNoCopy,
  Copy, Borrow}` from `NodeFacts::{compile_time_load,
  copy_place_value_use, implicitly_copied_consuming_receiver,
  reference_value_use}`, which `ImplicitOp::is_use` keeps at their
  operand's place and MIR's handle folds onto its operand (`Node::uses`,
  read by `Node::{borrow_mutability, copies_place, loads_without_copy}`),
  and an argument's passing as `ImplicitOp::{Retain, Read { in_place,
  by_address }, Consume { by_address }}` from `NodeFacts::{call_place_use,
  borrowed_read_call_place, register_passable_read, consumed_receiver,
  register_passable_consume}` (`argument_ops`), read by
  `Node::{retains_place, reads_in_place, reads_by_value,
  consumes_by_value}`, and a reference result's read, innermost, as
  `ImplicitOp::ReadReference { reference }` from
  `NodeFacts::reference_result` (`Checker::record_reference_result`),
  folded onto its call too and read by `Node::{read_reference,
  reference_result}`; `Seal::shape_expression` replaces a
  `reflect[T].field_ref[idx](s)` call by `CheckedOp::FieldRef { base,
  step }` from `NodeFacts::reflected_field`, and installs the op the check
  decided an occurrence is, `NodeFacts::operation` (a `DecidedOp`,
  recorded by `Checker::{record_mlir_op, record_address_op,
  record_variant_op}`,
  `checker/node_facts.rs`), over the syntax op's operands
  (`DecidedOp::{operands, install}`: a call's arguments, a member read's
  object, a storage method's receiver and arguments):
  `CheckedOp::Mlir { op: MlirOpKind, operands, result }`, a builtin MLIR
  op whose `MlirOpKind::attributes` the capture and binder analyses read
  (`closure_uses.rs`, MIR's `named_by`) and MIR's `Flatten::mlir_expr`
  (`lower_expr/mlir_op.rs`) lowers, and `CheckedOp::Address { op:
  AddressOp, operands, result }`, an address builtin
  (`__get_mvalue_as_litref`, `__get_litref_as_mvalue`,
  `__get_address_as_owned_value` and its discard,
  `__get_address_as_uninit_lvalue`), which MIR's `Flatten::address_expr` (`lower_expr/address_op.rs`) lowers
  and `Flatten::write_uninit_lvalue` stores through, and `CheckedOp::Variant
  { op: VariantOp, operands, result }`, a `__VariantStorage` or
  `__EnumStorage` construction, method, or projection (`VariantOp::operands`
  takes an invocation's receiver from its callee's member read), whose
  `VariantOp::attributes` the capture and binder analyses read, which MIR's
  `Flatten::variant_expr` (`lower_expr/variant_op.rs`) lowers, and whose
  projection is a place (`Node::{variant_projection,
  variant_payload_place}`, `hir.rs`'s `checked_place`), and
  `CheckedOp::Reflected`, an operator its right operand's reflected dunder
  answers, a comparison's being its mirrored one
  (`InfixOp::right_operand_dunder`; `Checker::record_reflected_operator`,
  read back by `Checker::is_reflected_operator`; per chain link
  `CheckedCompareLink::reflected`), which MIR's `Flatten::infix_op` and
  `Flatten::compare_chain` lower with the left operand first (the receiver
  and argument of the dunder call any operator is are
  `CheckedOp::operator_call`, which `CheckedOp::call_arguments`,
  `CheckedTables::method_receiver`, and MIR's `Node::call_receiver` answer
  through), and `CheckedOp::ParamConstant {
  value, literal_target, applications }`, upstream's
  `kgen.param.constant`: a compile-time value read at run time
  (`Checker::record_param_read`, `origins/actuals.rs`, read back through
  `NodeFacts::{param_constant, param_constant_mut}` and cleared as the
  occurrence's one operation record by
  `NodeFacts::clear_operation_record`), installed over no value operand
  but the outermost lifted applications under the syntax it replaces
  (`Seal::lifted_under`), which MIR's `Flatten::literal_or_name` lowers
  as `Const::Param` (`param_value_register`), its place only the slot a
  borrow holds it in (`Flatten::param_constant_place`), a field off it
  read from its materialized temporary and a view borrowing that slot
  (`Node::{is_param_constant, names_place}`, `mir/facts.rs`); before that, `Seal::respelled`
  re-spells a type-receiver instance call
  (`NodeFacts::receiver_from_first_argument`) as the call on its first
  argument and a callable field's method-call spelling
  (`NodeFacts::field_invocation`) as an `Invoke` of the field's read,
  allocating a member read no syntax spells by a placeholder slot
  (`Seal::{synthesize, synthesized_member}`, `SynthesizedMember`), which
  MIR's `Flatten::field_invocation` (`lower_expr/expr_call.rs`) calls
  through, from the field's own place (`Flatten::read_callee_place`) when
  its object has one, and the emitter's `Emitter::invocation`
  (`callables.rs`); it sets `CheckedOp::Compare::links` from
  `NodeFacts::compare_links`, which `Flatten::compare_chain` reads; `expression_node` sets a fresh-value op's
  `result` field, a `ResultConvention`, from `NodeFacts::{indirect_result,
  register_passable_result}` (`result_convention`), which
  `CheckedOp::{result, with_result}` and MIR's
  `Node::{result_convention, register_passable_result,
  unconverted_indirect_result}` read, and a call-shaped op's `selected`
  field, the `checked::CheckedCallee` it applies, from
  `NodeFacts::{overload_target, selected_call, generic_instantiation,
  method_instantiation, bound_instantiation, parameterized_method_call,
  instantiated_callable_contract, call_conventions, call_capture_accesses,
  raise_conversion, borrowed_arguments, view_result, interior_reference}`
  (`node_callee`), which `CheckedOp::{callee, callee_slot, with_callee}`,
  `CheckedProgram::retarget_call`, and MIR's `Node::{selected_callee,
  call_contract, resolved_callable, instantiated_args,
  instantiated_callable_contract, argument_binding, raise_conversion,
  view_result, borrows_view_result, call_anchors_arguments,
  reference_places}` and `Flatten::call_capture_accesses` read (`mir.rs`'s
  `selected_call`, `callable_target`, and `resolved_callable` over an
  op); a variant projection's interior goes on its op
  (`CheckedOp::with_projected_interior`, `VariantOp::Project::interior`),
  and a node's `NodeFacts::interior_invalidations` become its
  `EffectFacts::invalidations`, which MIR's
  `Node::interior_invalidations` reads;
  `Seal::core` finds the node a spelled
  construction's facts go on under its wrappers), `parameter_layout`,
  `subscript_attribute`, `lifted` and
  `Outermost`, `map_params`, and `Signatures`' `function`, `method`,
  `function_symbol`, `method_symbol`, and `fields`. `NodeMap`,
  `CheckedOp::map_operands`, `CheckedStmtOp::map_operands`,
  `MatchPlan::map_operands`, and `NodeFacts::map_operands` (`checked.rs`)
  are public for the emitter's relocation. A sugar's
  `NodeFacts::spelled_construction` names its construction's node, which
  the seal seals in the sugar's place (`checked::spelled_construction`,
  unless an operation record the check made of the sugar later replaced
  it), and a spelled sugar the seal does not
  replace (`emitted::substituted`) is `Unsealed`; a `MatchPlan`'s anchor,
  commands, reads, and conditions are emitted slots the seal takes as
  they are (`Seal::case_program`). The module's roots are
  `EmittedNodes::roots`, which `statements.rs:check_module_block` records
  through `Emitter::enter_root` as it enters each root statement, and each
  default wrapper's body is `EmittedNodes::wrapper_bodies`, recorded by
  `Emitter::enter_wrapper_body` from `check_default_wrappers` by the
  wrapper's position, as upstream's module op holds its body ops: the seal
  finds no node by span, and a root no statement node holds
  (`EmittedNodes::MISSING`) or a wrapper whose body was never entered is
  `Unsealed`.
- `checker/node_facts.rs` owns the checker's access to its per-occurrence
  records through the emitter: `record_at` is the write path (the record,
  created if absent), `fact`/`has_fact` read one fact, and
  `clear_fact`/`clear_flag` take one out without creating a record. A
  guard on the emitter is never held across a call that writes a fact.
- `checker/probe.rs` owns `Checker::probe`: it opens a `ProbeMark` on every
  carried store, the deletability sets, and `call_bindings`, and an
  `EmitProbe` on the emitter (`ProbeMarks`),
  runs a speculative check, and rolls every store back. Its callers are
  `call_inference.rs`'s `TyKind::Overload` loop and `generics.rs`'s
  overloaded callable-value branch; each re-runs the selected candidate
  outside the probe.
- `checker/argument_memo.rs` owns `Checker::with_argument_memo`: while a
  construction's `__init__` overloads are ranked
  (`declarations.rs`'s `infer_construction_of`), `Checker::infer` types
  each expression once per compile-time, lifting, and literal-probe
  position (`memoized_infer`), as upstream emits each argument once. A
  probe forgets the entries typed under it (`roll_back_argument_memo`),
  since it undid their facts. A construction spelled for a sugar (a call
  under a derived identity) is keyed by the callee it names too, since
  each candidate spells it at its own parameter, and a respelling forgets
  the span's entries (`forget_memoized`).
- `checker/member_object_memo.rs` owns `Checker::with_member_object`:
  while `constraints.rs`'s `build_ct` builds a member read, the first
  silent build of its object, per compile-time, lifting, literal-probe,
  and application-strictness position, is kept (`keep_member_object`)
  and read by every later reader (`built_member_object`), as upstream
  emits the object once. A probe forgets the objects built under it
  (`roll_back_member_objects`).
- `checker/comptime_validation.rs` owns the check of compile-time control
  flow in the one check (and which callables a compile-time call applies:
  `ListedCallable::applicable` admits `read`, `var`, and `ref` parameters
  of any type, and a call applies the contract its check bound, which
  marks the slot `contract_selection` wraps in `store_to_mem`), over every function body with its declaration's
  parameters symbolic: `check_comptime_condition` types a `comptime if`
  condition (a generic constraint, a concrete `conforms_to`, or a `Bool`
  value; `fold_closed_constraint` folds a closed one to its verdict and
  `reject_dynamic_condition` is the pin's rejection of a runtime local,
  `expect_evaluated_bool` of a raising call in a leaf the elaborator runs;
  `ComptimeTest` words each for `comptime if`, `comptime assert`, and a
  `comptime match` subject),
  `check_comptime_for` checks a loop body under its element type,
  `bind_template_comptime` binds a local `comptime` binding over the
  body's binders (at module scope, a constant's lifted initializer as
  `$comptime$<name>$module`, `binderless_comptime_expression` over
  `module_lifted_application`, which `statements.rs:check_module_block`
  also runs ahead of the first body after which the initializer types,
  through `predeclare_lifted_constant`), `check_comptime_assert` types a
  `comptime assert` (its condition through `check_comptime_condition` under
  `ComptimeTest::Assert`, which words the diagnostics, and its message
  through `check_assert_message`), and
  `conformance_arm_assumptions` collects what a condition's `conforms_to`
  atoms prove when it holds, or when it fails (under `not`, through `or`).
  `constraints.rs:assume_condition` opens the one assumption level a
  condition's knowledge occupies — its `Bool` parameter value (the
  `CompiledCondition` the condition check returns, `x and y` read as
  `x & y` by `branch_assumption`, upstream's `deShortCircuitCond`), those
  atoms, and the conjuncts of its residual proposition over the binders in
  scope (`condition_residual`) — for the rest of a `comptime assert`'s block, which
  `statements.rs:check_block` pops at the block's end; `assume_arm` opens it
  for an arm of a chain (`statements.rs:check_conditional`, a
  parameter-valued `IfExpr`, a `comptime match` case), adding what each
  earlier condition's failure proves (its negated `conforms_to` atoms and
  its residual's negation), as upstream's
  `buildBranchAssumption`. A `DType`- or width-keyed body is
  validated with its lane symbolic: `annotations::dtype_from_arg` and
  `type_resolution::simd_width` resolve a binder in scope (bare, or `Self.x`
  through `constraints::self_param_value`) to a `SimdDtype::Expr`/
  `SimdWidth::Expr` slot, `annotations::simd_of` builds the type through
  `types::simd_ty_from_slots`, and the SIMD sites in `operators.rs`,
  `indexing.rs`, and `builtins.rs` gate on
  `SimdDtype::licenses` and record each lane fact as its slots, known or
  symbolic (a slice's mask in the method's form until an instance closes
  it). The same page
  owns a pack that is still a parameter:
  `pack_reference`/`type_pack_named` resolve it (scopes in
  `Checker::pack_params`, `annotations::pack_scope`; a struct's `comptime`
  member reads its own `Self.Ts.length`, `len(Self.Ts)`, and `Self.Ts[i]`
  in `constraints::fold_ct_expr`, and an application binds the pack's
  element list by binder in `bind_declared` and by name in
  `generics::solved_value_bindings`). A type pack is the bundled `TypeList`
  (`stdlib/std/builtin/variadics.mojo`): `type_pack_type_list` is its
  visible binder's declared `TypeList[Tr, Ts.values]`
  (`comptime_validation::type_pack_declared`), whose `Trait` argument
  `type_pack_trait` reads as an instance binds it,
  `constraints.rs:type_list_member`
  reads its `length` and `values` through `struct_value_member` (from
  `type_member_value`, so `Ts.length` in any position), and
  `type_pack_element` applies its `__getitem_param__` through
  `associated_type_from_base`, which `pack_element_type` and
  `fold_ct_expr`'s `Self.Ts[i]` arm call. The member is a type
  template (`MemberTemplate::Type`), upstream's bracketed
  `#kgen.param_list.get` over a `SIMDLength` index
  (`mlir_bracket_attribute`), which `lower_parameterized_member` evaluates
  through `body_template` once `applied_type` names the `__mlir_attr` head
  no type, and `resolve_parameterized_member` binds an `Int` argument at
  the `SIMDLength` binder as `simd_length_argument` converts it
  (`simd_length_of_lanes`); its value is the dependent element
  (`ParamContext::list_get`, which reads a `SIMDLength` index at its
  lane count, and `DependentType::pack_element` in `mojito-types`). A subscript of a construction in type position
  (`TypeList[Ts.values]()[i]`) is `Type::Value` (`mojito-ast`, built by
  `parse_type`'s construction arm in `parser/types.rs`) under an
  `IndexedProjection`, which the builder's `compile_time_struct_value`
  subscript arm (`build_ct_rest`) reads through
  `parameterized_assoc_application`, the explicit
  `.__getitem_param__[i]` spelling's own path; as a member body it
  reaches that arm through the type attempt every parameterized body takes
  (`constraints.rs:lower_parameterized_member`, `body_type`), and as a
  bracket argument the builder reads it (`denoted_type`). A selection from
  a list whose `Trait` is closed is typed `MetaTy::Trait` (`mojito-types`
  `param_expr.rs`: `MetaTy::Trait`, `MetaTy::trait_typed`, `is_type`,
  `erased`, `type_traits`; built by `ParamContext::select_as`,
  `list_get_as`, `type_shape_as`): the `#kgen.param_list.get` arm of
  `mlir_bracket_attribute`, `type_list_read` over
  `Checker::typed_typelist_receiver` (its `Trait` argument,
  `type_list_trait`), and `infer_enum_payload_projection` produce it, MIR
  text spells it `meta_trait`, and the dialect imports it as `lit.trait`.
  A list of types is typed by its trait too: `MetaTy::type_pack_of` is a
  type pack's list meta-type (built by `ParamDecl::binder_meta` and, from a
  use's `TyKind::Param`, by `Checker::type_pack_reference`
  (`constraints.rs`) and `types.rs:type_bindings`), `MetaTy::is_type_list`
  asks for any list of types, `ParamContext::list_at` types an open list of
  plain types by the slot it binds, and `TyArg::type_list_as` rebuilds an
  argument's list keeping its trait (`map_tyargs`,
  `rewrite_value_argument`). `Checker::param_list_argument_error`
  (`type_resolution.rs`) words a raw-list argument a closed slot rejects.
  `denoted_typed_type` / `typed_denotation` keep it for
  `resolve_param_arg`, which judges such an argument by
  `check_trait_typed_argument` (`type_resolution.rs`). `opaque_element` is the element's
  bounded `TyKind::Param` view (a `MetaTy::Trait` selection's bounds are
  its trait) and `restore_pack_elements` the way back,
  `infer_pack_element_construction` types an element's `Ts[i]()` and, over
  a symbolic pack, records `CheckedConstruction::Initializer` on the call's
  callee (`Checker::record_default_construction`, whose
  `default_initializer_witness` picks the first bound with a nullary
  `__init__` requirement, else `Defaultable`; `T(copy=x)` records
  `CheckedInitializer::copy`, `Copyable`'s
  `TraitDeclaration::copy_initializer` requirement), which
  `lower_expr/expr_call.rs:initializer_witness_call` lowers as a
  receiverless `call.param` over the witness (`mir::initializer_witness_call`;
  a reflected field type's `types[i]()` or `FT()`, typed by
  `checker/reflection.rs:construct_dependent`, records the same over the
  type expression; the text reader upgrades a pre-1.278 `type.construct`
  through `mir::upgrade_initializer_witnesses`) and
  `mir::construct_type_parameters` (`mojito-mir/src/mir/type_construction.rs`,
  over a `ConstructionTypes` closing the witness's type and the
  `MirDeclarations` whose `witness` names a struct's (a
  `SIMD`'s among them) member for the requirement and `copy_initializer` its `__copyinit__`, the copy
  `mir::struct_copy` writes, which `name_constructors` also writes for a
  struct-named `S(copy=x)`, the call naming the struct over the one
  operand of its own type the fill passes positionally; which
  the elaborator's `Specializer::construct_initializer` folds and `inline_parametric::instantiated` runs on an
  inlined body) writes as the element's default construction
  (`Tuple.__init__(out self)`
  builds through upstream's `init_with` initializer, whose
  `Pointer(to=self[i]).unsafe_write(init_with[i]())` follows the `lit.ownership.mark_initialized` statement
  `method_calls/mlir_op.rs:infer_mlir_op` records as
  `MlirOpKind::MarkInitialized`, which `lower_expr/mlir_op.rs`
  lowers as `MirInstr::MarkInitialized` and `check_lifetimes/moves.rs`
  defines in the place-tree flow `destructors/stores.rs` replays; the consuming members
  (`reverse`, `concat`, `consume_elements`) move each element out with
  `Pointer(to=self[i]).unsafe_take_pointee()` and end the storage with
  `lit.ownership.mark_destroyed`, `MlirOpKind::MarkDestroyed`
  lowered as `MirInstr::MarkDestroyed`, which `check_lifetimes/moves.rs`
  moves, drop liveness counts as the part's end, and `lower-lit` erases,
  so no backend sees it),
  `forwarded_pack`/`forwarded_pack_argument` recognize a spread of it as one
  call argument (its placement through `call.rs:bind_spreads`, a
  `SpreadBinding::Whole` or `Concatenated`, and `bind_spread`;
  `comptime_validation.rs`'s `forwarded_pack_arguments`, `unpacked_at`, and
  `bind_unpacked_pack`, which sends a concatenated unpack to
  `bind_unpacked_segment`, both checking through `check_unpacked_pack` and
  recording the spread's type and the binding its name reads through
  `record_unpacked`, and
  `concatenation_into_bound_pack` for an explicitly bound pack;
  `declarations.rs`'s `concatenated_packs` binds the pack to the
  `param_list.concat` of the segments, an unpack's list from
  `constraints.rs`'s `pack_list_reference`; MIR records the unpacked
  operands in `LoweredCall::unpacked`, `mir/calls.rs`'s `record_unpacked`,
  and `call_defaults.rs`'s `concatenated_collector` builds the pack through
  `variadics::build_concatenated_pack` over `PackSegment`s, the segments
  `mojito_ir::collectors::Concatenation` reads off the bound pack type,
  each unpack's `_value` from `unpacked_pack_value`, typed by
  `types::spread_variadic_pack_type`; `MirInstr::ConcatRefPack`, verified by
  `verify_ref_pack_concat`, which `lower_ref_packs` makes a
  `MirInstr::StructConcat`, verified by `verify_struct_concat` and expanded by
  the elaborator's `transforms::pack_spreads::expand_pack_spreads`) and `bind_forwarded_pack` binds it whole to a callee's pack
  collector (bounds, ownership, and the recorded `owned_packs`), at the overflow loops of
  `call_inference.rs:infer_generic_call`, `generics.rs:instantiate_method_generics`,
  and `method_calls/selection.rs:score_method_call`,
  `close_pack_elements` and `positional_pack_binding` bind a callee's pack at
  a use (`types::expand_pack_spread` for a spread such as `other: Self`),
  `infer_unbound_pack_construction` types the private `__RuntimeTuple`
  over a spread of an unbound pack and
  `infer_validated_variadic_construction` a public `Tuple` (every other
  variadic struct, and every construction spreading a forwarded pack, is
  matched against its declared constructor by
  `declarations.rs:infer_construction`),
  `reject_mixed_spread` refuses `Tuple[Int, *Self.Ts]`, and `symbolic_verdict`
  turns a `TypeError::SymbolicBoundary` into that one body's no-verdict.
  `types::pack_spread` owns the spread convention.
- `checker/reflection.rs` owns `reflect[T]` under the checker, the one
  answerer above `native::mono`: no reflection is evaluated above the check.
  `eval_reflection` answers a query from the struct table for a registered
  struct whose fields have resolved (`StructInfo::fields_resolved`), a
  `SIMD` application included (its `_mlir_value`, as `reflected_fields`
  reads it for `field_ref`),
  through `ReflectQuery::answer` (`mojito-types`, `param_expr.rs`, the one
  closed-subject policy the elaborator shares), and as a
  `ParamKind::Reflect` node (`ParamContext::reflect_query`) for a subject
  still a parameter or a struct whose own member reads it while its fields
  resolve (any other read of such a struct fails, so a module constant
  binds in the declaration pass); `spells_reflection_handle` keeps a module
  handle (`comptime R = reflect[P]`) out of the type-alias path
  (`register_module_alias`) and binds a handle
  with a bad selection lazily (`bind_compile_time_only_value`); `infer_reflection` types a query read as a value
  (hooked at the top of `inference.rs:infer_impl`) and records its answer
  as `CheckedOp::ParamConstant` (`record_reflection_value`), which MIR
  lowers as `Const::Param`; a type-name query (`name()`,
  `name[qualified_builtins=…]()`, `base_name()`, `ReflectQuery::TypeName`)
  answers upstream's `#kgen.get_type_name` `!kgen.string`, spelled by
  `mojito_symbol::symbol::reflected_type_name` over each struct's declaring
  module path (`StructInfo::module`, from
  `mojito_module::module::declaring_module_path`; MIR's
  `StructDeclaration::module` through `CheckedProgram::struct_modules`, which
  mono's `StructCatalog::declaration` reads), and `static_string_of` wraps it in the
  application of `StringSpan`'s `_kgen` initializer the elaborator applies,
  as upstream's method constructs its `StaticString`. `reflected_static_name`
  answers `_unqualified_type_name[T]()` (`call_inference.rs`) the same way,
  over `TypeNameForm::Unqualified`, and a `field_names()` element read is the
  same application over the element's `!kgen.string`; `eval_reflection_expr` serves
  `constraints.rs:fold_ct_expr` and `compile_dependent_ct_expr`, and
  `reflected_type_operand` (and `reflected_type_element`, the builder's
  `type_application_value` arm) resolve `types[i]`,
  `r.field_at[i].T`, and `r.field["x"].T` behind `comptime_type_operand`,
  `type_resolution.rs:emit_expr_type`, a type binder's bracket argument
  (`resolve_param_arg`, where the operand is an `AnyType` value a bound
  asking more rejects), `type_param_argument`, and a local alias of one
  (`bind_template_comptime`) to the dependent element (a `ListGet`
  over the `field_types()` node, viewed through `opaque_element`).
  `infer_reflected_field_ref` types `field_ref[idx](s)` as upstream's
  static method returning `ref[s]` the field: the argument binds through
  `argument_reference_actual` (an rvalue lent immutably), the result is a reference result with
  the argument's origin and mutability, and beside it
  `NodeFacts::reflected_field` (`ReflectedFieldStep`) records the field's
  name once `reflected_fields` gives the subject's fields and the index
  is closed, else the index; the seal replaces the call by
  `CheckedOp::FieldRef { base, step }` (`Seal::shape_expression`). MIR's
  `Node::field_ref` reads it, and `mir/calls.rs:reflected_field_place`
  projects the argument's place by
  `Proj::Field` or the symbolic `Proj::FieldAt`, which
  the elaborator closes per instance (`Specializer::close_property`, over
  `mono/substitute.rs:close_field_index`).
  Type-level pack algebra lives beside it: `constraints.rs:typelist_receiver`
  reads the compiler-known `TypeList` vocabulary (roadmap R1182) over a
  pack, a `TypeList` construction (bound through `applied_type` as the
  bundled struct, or through a member alias such as `TypeList.of` with
  `member_type`, read at its `values` slot by `type_list_construction`), a
  `.reverse()`, and a
  `TypeList._concat[A.values, B.values]()` as a `TypeListReceiver`
  (`Derived` for a list computed from packs still open),
  `type_list_operand` gives the `ParamExpr` a spread's operand denotes, and
  `comptime_validation.rs:type_list_element` its `[i]`. The lists are
  `mojito-types`' `ParamKind::ListTabulate` and `ParamKind::ListConcat`
  (`ParamContext::list_tabulate`, `list_concat`, `list_reverse`,
  `list_length`, `list_elements`, `type_list`), and a value pack's list
  holding a residual is `ParamKind::ListLiteral` (`ParamContext::value_list`); a spread of one is the sole
  argument of its struct type (`types.rs:list_spread_argument`,
  `spread_arguments`, `expand_pack_spread`), which
  `type_resolution.rs:tuple_element_types` and
  `declarations.rs:spread_pack_values` build,
  `generics.rs:expand_solved_packs` closes at a call, and
  `native::mono`'s `substitute_ty` closes per instance.
- A `def` body and a struct method's body are each checked once, with
  their binders symbolic, by `check_block` (`checker/statements.rs`; a
  method's from `declarations.rs:bind_and_check_method`, under
  `Checker::method_site`); `count_body_inference` (`checker.rs`) keeps the
  `body_inference.plain`/`body_inference.template` timing counters, and
  `remove_occurrence_facts` (`checker/statements.rs`) clears an
  occurrence's facts before an augmented store re-infers it. What an
  instance still owes below the waist is `docs/notes/generator-contract.md`.
- `operators.rs:infer_operator_call` checks an
  operator over a struct, a type parameter, an associated projection, or
  a `SIMD` whose declaration has the dunder as its dunder's method call (a bound's requirement for the latter two,
  `resolve_bound_method` selecting through `Checker::refined_bound`),
  forward then reflected,
  through `method_calls::infer_operator_method_call` (`mc_infer.rs`), the
  speculative selection that answers `None` when no candidate takes the
  operands; `operators.rs:borrow_operator_operand` marks a place operand
  a chain link's receiver or a bound's requirement reads (a named struct
  or a by-reference element) `BorrowReadArgument`.
- `checked.rs`'s `CheckedProgram::new` takes the module the check sealed
  (`check_program_in`, the driver's entry, in the compilation's
  `CheckContext`): the sealed, declared `CheckedTables`; the
  `DeclarationSites` they were sealed with (annotation types, generic
  parameters, declaration effects, declaration symbols, which the program
  does not keep); an `OccurrenceIndex`, the warnings
  (`OccurrenceIndex::recorded` reads them from the emitted records; a
  package unit records none); and the `DeclarationTables`, the
  program-level tables. Every other per-occurrence fact (a call's resolved
  callable, its instantiated arguments, an implicit conversion and its
  type) is its node's adjustment, as upstream's op holds its attributes,
  and nothing keeps a copy by span. It infers and composes nothing; it runs
  `collect_closure_uses`. The seal reads each node's facts off the node
  (a record encodes as the list of the facts it holds), and reaches the
  module's and each wrapper's root nodes as the nodes the check entered
  for them (`EmittedNodes::{roots, wrapper_bodies}`). A declaration is its
  statement node, holding its binding and that binding's type, with a
  `def`'s function type its site's (`CheckedProgram::function_type`); a
  `def`'s explicit captures are its op's (`CheckedDef::captures`). The seal runs once per
  program: a package unit's
  tables are the program's subtree (`CheckedTables::extract`, with
  `StructShell` for a member's struct and the `NodeMap` that
  `CheckedOp::map_operands`/`CheckedStmtOp::map_operands` renumber
  operands through, in build order).
- `fact_store.rs` owns `FactMap` and `FactSet`: a `HashMap` or
  `HashSet` that logs every key written, read through `Deref`,
  with `mark`/`logged` for a range of the log, and `ProbeMark` with
  `open_probe`/`roll_back`, which journal every write while a probe is open
  and undo it. Every checker fact store is one, and the emitter
  (`checker/emit.rs`), which holds the occurrence records on nodes, logs and
  journals the same way (its pending records are a `FactMap`), so
  `checker/body_carry.rs` can copy exactly what a body wrote and
  `checker/probe.rs` can undo what an overload candidate wrote.
- `explicit_destroy.rs` owns the explicit-destruction analysis, run from
  `checker.rs`'s `run_explicit_destroy` once over the elaborated program,
  where `check_comptime_if` joins the arms of a condition naming a parameter as
  branches (`join_parametric`) and the arms of any other condition as
  alternatives (`join_comptime`). Whether a value owes explicit destruction
  is the checker's one `traits.rs` query, `destruction_verdict` (upstream's
  `getDestructorForType`; `archetype_verdict` for an archetype, whose
  message `linear_trait_message` picks by `trait_symbol_path`), recorded as
  an `explicit_destroy::Linear` per parameter and binding
  (`CheckedDeletability`, through `places.rs`'s `record_binding_verdict`/
  `record_declaration_verdict`) and per temporary (`linear_temporaries`);
  the walk reads the recorded message, and `Linear::destroy_type` keys the
  struct's `ExplicitDestroyInfo` for its destructors and linear fields.
  Only a `var` parameter owes whole-value destruction (`check_function`): a
  `deinit` parameter is torn down by parts, as a `deinit self` receiver is.
  `SpanFacts::linear_temporaries` carries the call results the checker recorded as
  owned-but-unconsumed (`places.rs`'s `record_linear_temporary` and
  `record_unconsumed_temporary`, intersected in `run_explicit_destroy`),
  reported as `'(expression temporary)'`, and `SpanFacts::abandoned_defaults`
  the calls whose omitted argument a borrowing parameter takes at a type
  the body cannot destroy (`places.rs`'s `record_abandoned_defaults`, from
  `record_call_conventions` or a method call's `check_method_arguments`), reported the same way at the call.
  `SpanFacts::owned_temporaries`
  (the rest of the recorded linear temporaries) and `SpanFacts::raise_points`
  (raising call effects, an implicit conversion's `raises`, and the checker's
  `raising_iterations`) give the walk its raise edges: `check_expr` consumes
  an operation's in-flight operands and pending transfers
  (`consume_operands`) before `raise_edge` checks what is still owned and
  records the state on the innermost `RaiseFrame`, and `check_try` starts an
  `except` arm or `finally` body from their join (`join_parametric`), then
  `join_try` joins the arm with the normal exits. A write through a reference (a
  `ref` binding, a reference-returning call) owns no obligation of its own,
  so the checker rejects one over a non-`Deinitable` referent at the store
  (`places.rs`'s `check_overwritten_referent`)). A `^` source is judged where the
  transfer is inferred by upstream's ordered `emitTransfer` rule
  (`places.rs`'s `transfer_verdict`, returning `mojito-checked`'s
  `TransferVerdict`; its rejections are `TypeError::ParameterTransfer`,
  `UntrackedTransfer`, `ImmutableTransfer`, and `IndirectTransfer`, the last
  naming a capture `scopes.rs`'s `capture_kind` reports held by reference).
  The verdict is the transfer node's `transfer_verdict` fact, which the seal
  makes the `verdict` field of `CheckedOp::Transfer` (`None` for a `^` bound
  to a read parameter, `TransferVerdict::Destroy` for an explicit
  destructor's receiver, the `destroyed_transfer` fact, whose place MIR's
  `Node::destroyed_receiver` hands the call); MIR's `Node::transfer_verdict` reads it, so
  `transfer` (`lower_expr/expr.rs`) and `discard_result` (`calls.rs`) copy a
  `TrivialCopy` source rather than move it.
- `mojito-types`' `types::is_symbolic`/`ct_value_is_symbolic` answer whether a
  type still mentions something only an instantiation can resolve.
  `mojito-vm`'s abstract-call adapters use it
  where `vm_type_is_symbolic` used to. Its neighbor `types::has_free_parameters`
  answers the different *closedness* question `ParamContext::type_shape` turns
  on: a generic callable value binds the parameters its own signature
  mentions, so `def[T](T) -> T` folds to a compile-time type constant instead
  of staying an open shape. `types::has_free_binders` is the binder-identity
  form `is_symbolic`'s `GenericFunc` arm, `native::mono`'s `is_symbolic`,
  and the concrete MIR verifier read: a parametric function type closed over
  its own `def[...]` binders is a concrete type argument (`OptionalReg[G]`),
  though `verify/concrete.rs`'s `require_concrete_value` still rejects a
  bare one as a parameter's, result's, slot's, or register's type.
- `rebind[Dest](value)` is the pin's two library overloads in
  `stdlib/std/builtin/rebind.mojo` (a name `stdlib/std/prelude.mojo`
  imports): an `@always_inline("builtin")` by-value one over
  `TrivialRegisterPassable` types, returning
  ``__mlir_op.`kgen.rebind`[_type=DestType](src)``, and an
  `@inline(.nodebug)` `ref[src]` one over `AnyType`, which rebinds the
  `!lit.ref` (`__get_mvalue_as_litref`). Ordinary overload resolution
  picks one, and the first `inline-parametric` run splices it. Its result
  is an assignment target only through the `ref` overload: a by-value
  call result is "expression must be mutable" (`TypeError::ImmutableExpression`,
  from `check_place_impl` in `checker/indexing.rs`; the in-place form is
  `ImmutableInPlaceExpression`, and a `mut self` call on it is the pin's
  "invalid use of mutating method on rvalue", `check_mutated_receiver`).
  The by-value body is `infer_kgen_rebind_op`
  (`checker/method_calls/mlir_op.rs`), recorded as `MlirOpKind::Rebind`
  and lowered by `Flatten::lower_kgen_rebind` to `MirInstr::Rebind`; as a
  compile-time expression it folds to `ParamOp::Rebind`
  (`builtin_fold.rs`'s `kgen_rebind_op`). A list it retypes
  (`VariadicPack._kgen_element_types`) is its operand's types:
  `ParamExpr::rebound_list` is the rule `list_length`, `list_elements`,
  `list_get_as`, list concatenation, and `Checker::param_list_tuple` read
  it by.
- `checker/rebind.rs` owns the refinement rebinds
  (`maybeEmitRefinementRebind`): `use_ty` (from `infer` for a name, field,
  call, method call, invoke, or subscript) retypes a use of a conditional
  type to the arm the scope's assumptions select (`refined_use`), recording
  a `RebindAssertion` (`record_rebind`), and a conversion to a conditional
  type through its selected arm (`checker.rs`'s
  `record_refined_conversion`, from `record_implicit_conversion` and
  `record_constructor_conversion`, with `value_coerces`'s
  `refined_conversion` the predicate, upstream's `canZeroCostConvertImpl`)
  records the rebind from the arm back (`record_conversion_rebind`,
  upstream's `emitZeroCostConvert`). The seal makes each assertion an
  `ImplicitOp::Rebind` node wrapping the use. MIR lowering reads a rebound
  operand through `Flatten::rebind_value` (`MirInstr::Rebind`) or
  `Flatten::rebound_place` (a `Proj::Rebind` step, which a rebound
  reference result's materialized place takes too,
  `materialize_reference_result_place`), both in
  `lower_expr/entry.rs`; every pass above the elaborator reads a place
  through `MirPlace::storage`, `steps`, or `is_whole_root` (`mir/ir.rs`),
  which see through the step.
- The elaborator's `mojito_dialect::transforms::rebinds::discharge_rebinds`
  judges and erases every `kgen.rebind` per instance, each pair of types
  judged by `Specializer::rebind_types_agree` (`mono/rebind.rs`), as LLVM
  translation sees both types. `lower-memory` lowers a place step before
  the elaborator to a `MirInstr::Rebind` of its `!kgen.pointer`
  (`lower_memory.rs`'s `rebind_address`), judged by the pointees
  (`rebound_types`), as is a value rebind of two references, by their
  referents, which the pass bitcasts where `LowerLIT` types them apart. A
  chain's root takes the type its rebinds read it at when rebinds alone
  read it, all at one type (`cse` may merge two packs' identical
  `struct.create`s), and a root a `kgen.struct_create` defines then passes
  each element reference as its `!kgen.pointer`, as `LowerLIT` lowers
  `lit.ref.pack.create`. No verifier rule judges a rebind above the
  elaborator, so a closed mismatch an `@always_inline` splice brings into a
  concrete caller fails that instance, as at the pin. The parser admits the
  call as an assignment and augmented-assignment target
  (`parser/stmts.rs`).
- A reflected field type selected from a generic struct's own field list
  (`reflection_list_get`, `checker/reflection.rs`) is typed `AnyType`, as
  the pin's `_field_types_of[T]` is a `!kgen.param_list<AnyType>`, so a
  `rebind` of `field_ref[i]` binds the `ref` overload.
- Upstream's library `rebind_var` lives in `stdlib/std/builtin/rebind.mojo`
  (a name `stdlib/std/prelude.mojo` imports), declared
  `@__unsafe_nested_origins_read_none` as upstream's is, over the
  library `rebind` above and `forget_deinit` (`stdlib/std/memory/memory.mojo`,
  re-exported by `std.memory`). `forget_deinit`'s `mark_destroyed` is
  admitted by `is_bundled_ownership_marker_source`
  (`checker/overload_support.rs`), `rebind_var`'s pointer take is the
  declared `unsafe_take_pointee` body, which needs no admission, and `explicit_destroy.rs`'s
  `is_mark_destroyed` arm discharges the marked place's whole obligation.
  An owned argument is `ConsumeKind::Forward` (`checker/traits.rs`): a
  transfer into it runs no move and needs no `Movable`.
- `checker/constraints.rs` owns compile-time evaluation and generic-constraint
  compilation/evaluation. `compile_where_clause` compiles a clause,
  binding an operand that names a binder of an open scope;
  `in_param_scope` opens a declaration's binders, under which a struct's
  header conditions (`compile_condition`, once at its shell, stored
  compiled on `StructInfo` as a `HeaderCondition`, a condition naming a
  later trait or alias retried by `compile_pending_header_conditions`)
  and a predicate alias's body compile;
  `member_clauses` compiles a parameterized `comptime` member's clauses
  with its own binders open (`rebind_slots`, `checker/traits_support.rs`,
  restating a trait requirement's over a witness's);
  a pack receiver is its binder, read where the condition is emitted
  (`typelist_receiver` through `binder_in_scope`,
  `compile_declaration_proposition` through the declaration's pack list),
  and a bare enclosing-struct parameter is the builder's `UnqualifiedStructParam`;
  `Checker::conformance_availability` (`checker/traits.rs`) reads a stored
  header condition as the availability of a default wrapper
  (`DefaultWrapper::gate`) or a synthesized member
  (`MethodProvenance::SynthesizedDefault`, `Checker::method_gate`), and
  `method_clauses` compiles a method's own clauses once, at its signature; and
  `ConstraintEnvironment` is the identity-keyed argument environment every
  verdict reads. Its evaluators resolve names and delegate operator
  semantics to `param_expr::fold`; `compile_dependent_ct_expr` is the one
  builder of a compile-time expression (`build_ct`, its names through
  `build_ct_name` and `module_constant_entry`), and `fold_ct_expr` hands
  out its folded `ParamExpr`, as upstream's sema hands out the attribute:
  build, then `ParamContext::fold`, recording member reads and type
  applications at their spans (`Recording`). A caller reads a closed value
  through `ParamExpr::as_constant` and a type through `ParamExpr::as_type`;
  a `TyArg::Val` holds the expression itself. A tuple or list display is its literal constructor's
  application (`display_application`, `checker/comptime_validation.rs`,
  at its contextual type or its natural one, then the slot's `@implicit`
  conversion; `aggregate_application` rebuilds a module display
  constant's raw list the same way), both through `literal_application`,
  which selects the literal constructor
  (`literal_constructor`, `collector_constructor`) and binds a refined
  literal initializer's own parameters (`Array`'s `__literal_size__`)
  where its `out self` meets the display's type
  (`Checker::refined_self_binding`, `checker/inference.rs`). A run-time
  list display is its literal constructor's spelled call, whose
  `__list_literal__` marker binds that `__literal_size__` to the element
  count in `solve_refined_construction` (`checker/declarations.rs`). A module display
  constant is its lifted application at the initializer's own type
  (`module_lifted_application`), the `Array` its literal constructor
  builds, and each element, a construction included, is its own
  application: the checker freezes no construction to `CtValue::Struct`.
  A type operand has
  that one reader too: `type_operand_expression` is the builder filtered
  to a type (`None` for a value), `denoted_type` the same filter with
  upstream's `emitType` rejection ("expected a type"), which reads a type
  parameter's value-spelled bracket argument (`resolve_param_arg`), a
  collection's type argument, and a `Named` annotation whose head names a
  compile-time value (`value_headed_type`, `type_resolution.rs`), and
  `type_of_operand` is the magic function `type_of` that both the builder
  and `Type::TypeOf` reach, typing its operand inside a probe; a
  compile-time struct value's subscript is its `__getitem_param__`
  (`build_ct_rest`, through `compile_time_struct_value`), `comptime_type_operand` (`comptime_validation.rs`) and
  `constraint_operand` adapt it (a bare name is the builder's reading or
  its error, which `check_ct_bool` routes to an evaluated leaf when it is
  `NotComptime`), and `infer_type_comparison` (hooked at the top of
  `inference.rs:infer_impl`) types a type comparison read as a value as a
  `Bool` and records its parameter expression as
  `CheckedOp::ParamConstant`, which MIR's `literal_or_name` lowers as
  `Const::Param`; `reject_type_parameter_comparison` is its one
  diagnostic for ordering a type or comparing one with a value. A type
  comparison decides by `types::same_type` (`template_spelled`: a
  monomorphized instance is its template's spelling), in
  `param_expr::fold::fold_infix` and in mono's `constraint_holds`. It builds a
  `ParamExpr` through the compilation's `ParamContext`
  (`Checker::param_context`, the compilation's `CheckContext::param_context`),
  and `value_parameter_in_scope`/`push_param_scope` resolve a bare value
  parameter to its owned reference (the open scopes are the interior
  `Checker::param_scopes`, a `ParamScopes` of type, value, and pack levels
  that `push_param_scope`/`pop_param_scope` move together, so an annotation
  resolved through `&self` opens a list it spells) (`annotations.rs`: `binder_owner`,
  `Checker::method_binder_owner`, which reads the symbol the check
  recorded for an overloaded method,
  `value_parameter`, `params_as_args` over `ParamDecl::own_argument`).
  A registered `MethodSig::overload` is that symbol's qualifier, the one a
  method-call record selects.
  `constraint_verdict`/`constraint_proposition` are the three-valued
  evaluator (an unknown conformance stays its `ParamKind::Conforms` atom
  over `conformance_subject`, an archetype's unknown triviality its
  `ParamKind::Trivial`), `Checker::assumptions` the one per-scope store of
  what enclosing scopes know (`push_assumptions`/`pop_assumptions`, filled
  by `declared_propositions`/`method_propositions` and the conformance
  atoms `guaranteed_facts` reads off a `where` clause), `assumptions_prove`
  its canonical-identity proof, `implied` its three-valued reading
  (upstream's `isPropositionImplied`, a disproof proving the negation),
  `select_conditional_arm` the arm it selects of a conditional type
  (upstream's `selectCondTypeArm`, through nested conditionals), and `eval_generic_constraint` its
  `is_proven()` projection. `compile_where_clause` retains an optional source
  diagnostic around the semantic constraint compiled by
  `compile_generic_constraint`, which rejects a type compared with a value
  (`reject_type_parameter_comparison`) and leaves a comparison of struct
  values (`struct_valued_operand`) to its operator method; declarations
  compile one constraint per trailing `where` clause. `lower_parameterized_member` lowers the symbolic
  type template shared by parameterized associated members and generic
  comptime aliases, evaluating every body under its binders and keeping a
  type result, as upstream does; a value result is
  `MemberBodyError::NotAType`, and `check_struct_member` and
  `check_generic_comptime_alias` then lower the body as a value, reporting
  the type attempt's failure when the body evaluated to neither
  (`MemberTemplate::Type`, keeping the member's classified argument
  binders, which `type_resolution.rs:resolve_parameterized_member` binds by
  identity through `generics::AssocBindings::ids`, and its whole declared
  list, `declared`, open while the body lowers, so an origin's `mut=` reads
  the member's own binder, which `resolve_parameterized_member` binds from
  the origin it supplies; `ParameterizedMember::checked_fact` lists every
  parameter, those binders included, and keeps their reads). An abstract
  base's application (`C.IteratorType[o]`) is the whole list
  `type_resolution.rs:member_application_arguments` builds, each `mut=`
  argument its governed origin's `origin_mutability_slot`, and
  `resolve_parameterized_member` takes no other arity. A member application
  read through a type (`S[Int].Of[Bool]`) is a bracket over a member in
  type position (the bracket node `parser/suffix.rs:parse_bracket_suffix`
  builds), which
  `type_resolution.rs:member_application` binds through
  `resolve_use_params`, and a subscript of the member in an expression
  (the ordinary bracket node `parser/suffix.rs:parse_bracket_suffix`
  builds, whose base `constraints.rs:spells_member_root` reads as a
  member read's base); the
  builder's member-type arm (`constraints.rs:spells_member_base`) reads that
  member through `member_type` on its base expression, and
  `ast::subscript_param_args` reads a type-valued index as a type argument. A
  bare parameterized struct as a member's base (`S.n`, `S.Of[Bool]`) is
  its generator, `type_resolution.rs:unbound_generator` (the struct at its
  own binders, no default filled), read by `member_base` and
  `constraints.rs:member_subject`; `reject_unbound_dependence` rejects a
  read naming one of those binders with the pin's "cannot access comptime
  member ... with unbound parameter" (`TypeError::UnboundParameterMember`).
  `lower_parametric_value` lowers a value body to its
  template (`MemberTemplate::Value`, `AliasBody::Value` in `checker.rs`), and
  `apply_parametric_value` binds an application through
  `resolve_partial_use_params` (`declarations.rs`, over `call::bracket_unbound_slots`
  and the shared `bind_bracket_params`): a list leaving slots unbound
  (`Add[10, _]`) binds the template's generator partially through
  `bind_generator`, as `generator_application_of` and
  `generator_application` do.
  `parametric_value_application` recognizes every application shape
  (`subscript_param_args` reads the brackets) and dispatches to
  `value_alias_application` or `parameterized_member_application` (a
  value-bodied member, whose `where` clauses
  `validate_member_availability` checks, or a type-bodied one applied
  through `member_application`, the annotation path's reader, so
  `Self.Get[0]` in a later member or a method reads as `var x:
  Self.Get[0]` does), else to
  `generator_application_of`, which binds the brackets against a generator
  value's type (`g[4]` over `comptime g = T.get`, `G[3]` over a
  `__generator_type` parameter, `f[4]` over a generic callable parameter
  `f: def[n: Int]() thin -> Int`, whose type `Ty::generator_params` reads
  as a generator over its own whole declared list) into
  `ParamContext::bind_params`, which folds a bound function's symbol to its
  specialization's `FuncSymbolRef` once the instance binds the parameter.
  `resolve_partial_use_params` returns its arguments over the whole
  declared list (`declared_partial_arguments`): an origin argument binds
  its binder's slot as a `ParamKind::Origin` node
  (`ParamContext::{origin, argument_expr}`, typed by
  `ParamDecl::origin_argument_ty`), its `mut=` binder takes the
  mutability that origin decides, and `bind_params` substitutes the bound
  origins into a function generator's result (`types::bind_origin_params`)
  and a constant generator's type body (`ParamContext::bind_shape_origins`),
  a struct member's value read at an instance takes the instance's origin
  arguments in place of the struct's own binders
  (`ParamContext::bind_value_origins` over `constraints.rs::
  struct_origin_bindings`, in `struct_member_at`, `struct_member_generator`,
  and `parameterized_member_application`), so `base_origin.
  _get_owned_interior[name]` names `base_origin`, which `member_subject`
  types at the binder as the body numbers it (`origin_binder_subject`),
  and binds a type pack's list binder as the `RuntimePack` a spread of it
  (`Tuple[*Ts]`) expands to (`generator_bindings`);
  the elaborator answers a member application's origin argument as an
  erased `TyArg::Origin` (`native/mono/symbolic.rs`). A generic alias, a
  struct's value member, and a trait's value requirement classify the
  whole list (`classify_param_list`). A generic function value's symbol
  binds its callee's whole list too (`Checker::declared_symbol_arguments`,
  `generics.rs`), which `Specializer::function_value_instance` binds,
  keying the instance by its `mut=` binders as a call's is. A
  parameterized declaration read unapplied is the generator it declares:
  `alias_generator` (a value or predicate alias, the latter's `Bool` body
  `ComptimeAlias::predicate_value`), `struct_generator_member` (a struct's
  member, type- or value-bodied, through `struct_member_generator` and
  `ParameterizedMember::generator_view`, over the member's whole declared
  list; the builder's type-member-read arm leaves such an unapplied read
  to it, `reads_type_member_generator`), and `type_member_value` (a bound's requirement, a `TypeMember`
  typed by `Ty::generator`); `bind_template_comptime` binds a local or
  module `comptime` of one as a compile-time-only value. A
  `__generator_type` annotation resolves in `type_resolution.rs:
  generator_type` (`TyKind::Generator`, `mojito-types`), its list
  classified by `classify_param_list` and opened over its result; a
  function type with its own `def[...]` list spelled inline resolves in
  `inline_callable_type`, which opens the list through
  `declarations.rs: lower_anonymous_callable_type` under an owner keyed by
  `Checker::inline_callable_depth`, and every signature lowers through
  `function_signature_type`; a parameter
  typed by one (or by an alias of one, `declarations.rs:
  generator_type_alias`) takes its argument through
  `resolve_generator_param_arg`, which checks `types::generator_converts`
  and converts a literal body (`converted_generator`); `compile_dependent_ct_expr`,
  `fold_ct_expr`, and `indexing.rs`'s `read_parametric_value` (a runtime
  read, recorded as `CheckedOp::ParamConstant`) all consult it. Predicate aliases live here too: `compile_predicate_alias_body`
  lowers a Bool body, and `predicate_alias_application`/`apply_predicate_alias`
  recognize and inline an application (shared by constraint compilation and
  `traits.rs`'s raw conformance-condition evaluator); a generic alias and
  a struct's parameterized value member are the check's alone, a runtime
  position read through `read_parametric_value`. The `TypeList` vocabulary
  is the check's too: `compile_typelist_proposition`/`typelist_receiver`
  lower the constraint forms (`PackPredicate`/`PackContains`/`PackLength`
  in `types.rs`). A run-time `len` of a type pack or of a `TypeList`
  binding is the library `len` over the spelled `TypeList` value. A
  construction through a struct's
  parameterized type member (`ParameterList.of[4, 5]()`, `S[Int].Of[Bool](3,
  4)`, or a local alias of one) is the construction of the type the member
  names (`Checker::infer_type_member_construction`,
  `checker/initializer_list.rs`), a struct over a raw list spelling each
  parameter by keyword as a read off the applied member
  (`raw_list_spelling`), since a closed raw list has no source spelling.
  A construction through a type alias of the enclosing struct
  (`Self._Mask(mlir_value=v)`) calls the alias's recorded spelling
  (`Checker::infer_self_alias_construction`, `StructInfo::associated_spellings`),
  and a `SIMD`'s member alias resolves through
  `Checker::declared_associated_type` (`checker/type_resolution.rs`), as a
  struct's does.
- `checker/operators.rs` and `checker/iteration.rs` own operator/SIMD inference
  and iterator-protocol selection respectively. `iteration.rs` accepts only a
  `StopIteration`-raising `__next__` (upstream's `__has_next__` rejection for a
  nonraising one) and records the protocol at the iterable
  (`NodeFacts::iteration_protocol`), which the seal makes the loop's own
  field (`CheckedStmtOp::For::protocol`, a comprehension clause's
  `CheckedComprehensionClause::For::protocol`), as upstream's `emitForStmt`
  calls what it selected. It records `IterationProtocol::source_retained`, which HIR
  (`hir.rs` loop lowering) and MIR (`lower_stmt.rs` `normalize_iterator`,
  `lower_expr/ctrl.rs` comprehensions) read to decide whether a loop keeps its
  source alive and loaned, and `IterationProtocol::prepare`, the one
  `__iter__` the loop calls (an `__iter__` whose result is no iterator is
  rejected, as at the pin), and `prepare_raises`, the error type of a raising
  one, which MIR's `Flatten::call_iter` (`lower_stmt.rs`) emits as an
  ordinary `MethodCall`, with its error region when it raises, as upstream's
  `emitForStmt` calls `__iter__`; every protocol names one. A transfer
  (`for var v in xs^`) of a type declaring no `__iter__(var self)` is
  iterated through its borrowed one (`loop_site_protocol`), and a checker
  without the linked library rejects iterating an abstract collection
  (`iteration_protocol`). Each trip's raising `__next__` is
  `Flatten::call_raising_next` (`lower_stmt.rs`, HIR's `HirInstr::CallNext`):
  a raising `MethodCall` on the iterator slot and its error region, inside
  the `try` whose handler leaves the loop, which HIR's `for_loop` builds and
  `lower_expr/ctrl.rs`'s `raising_next_try` builds for a comprehension. It also records `IterationProtocol::iterator_ty`,
  the `__iter__` result those two sites type a split iterator slot with
  (every iterable with an `__iter__` step splits; an owned one's source is
  moved into the call's owned receiver): a conformer's from `struct_iteration_protocol`,
  which instantiates `__iter__` and `__next__` as ordinary calls are
  (`substitute_at_instance`) and binds `__iter__`'s `origin_of(self)` to
  the named source (`rebase_self_struct_result`) before `__next__` is
  instantiated on it, so `attach_borrowed_iteration_origin` loans the
  place the yielded reference names; a bounded parameter's from its
  bound's own `__iter__` (`generic_iterator_ty`), its `origin_of(self)`
  resolved to the named source by `resolve_iterator_origin`. A homogeneous collector is the bundled
  `VariadicList` (`mojito_types::types::variadic_collector_type`, which the
  checker's body bindings and MIR's `body_parameter_ty` share, and which
  types a heterogeneous `read` collector as a `VariadicPack` whose origin is
  `mojito_types::origin::OriginParamId::pack_binder()`; its field is
  upstream's `Span` of element pointers, which the list's `@implicit`
  constructor builds from the array every call builds through
  `mojito_mir::mir::variadics::build_variadic_list`), so
  a loop over one, a transfer of one included, is a nominal loop. Both
  MIR loop sites normalize through
  `Flatten::normalize_iterator` (`lower_stmt.rs`).
- `checker/calls.rs` adapts neutral call matching to `TypeError` and validates
  checker-only signature rules.
- `checker/places.rs` owns call-site place classification and alias rejection,
  and how a selected call's read
  parameters bind their arguments (`record_argument_borrows`: the borrowable
  place reads and the owned temporaries the caller destroys after the call,
  `read_temporary_arguments`; the arguments a read `*args` collector gathers
  bind the same way, a collector's positions and convention spelled
  `Gathered` by `Gathered::of_convention` over the callee type's
  `FuncTy::variadic_convention`,
  `MethodCallResolution::gathered_arguments`, and
  `ConstructorBinding::of_signature`; a call that records no contract
  records the conventions it binds its arguments by,
  `CheckedCallee::conventions`, through `record_call_conventions`
  (`argument_conventions`), each bound slot's `by_address` verdict spelled
  `DeclaredSlots` by `Checker::declared_slots`, as
  `record_operand_convention` records a `not`'s operand, a copy
  construction's `copy` source, and a read builtin's argument; a construction binds through it from
  `Checker::record_constructor_call` in `checker/declarations.rs`, which
  also makes a raising `__init__` a raising call and alias-checks the
  arguments as an initializer call through `check_free_call_aliasing`).
  `Checker::designates_place` is the semantic place test: a syntactic place
  other than a subscript whose selected getter returns by value.
- `checker/generics.rs` owns unification, substitution, and callable/method
  specialization. `bracket_callable` answers a bracket over a name that
  denotes a declared function or a compile-time callable parameter
  (upstream's overload set), never a runtime local holding a function
  value, which `infer`'s
  `Index`/`MultiIndex` arms and `infer_with_expected` bind in place
  (`bind_bracket_callable`, recording the specialization at the bracket
  itself, as upstream binds a `SubscriptNode` over an overload set;
  `infer_with_expected` and `callable_value_symbol` leave a compile-time
  binder's bracket to `generator_application_of`) and
  its `Invoke` arm spells as the `Call` it checks, all through
  `infer_specialized_callable_value`, over a `CallableValueSource`: a
  binding, or a method read through its struct (an initializer's value
  returns its `out self` struct, a `@fieldwise_init` struct's is
  `fieldwise_initializer_sig`, and an instance method's takes its receiver
  first, `method_value_ty`'s `with_receiver_parameter`), which
  `type_receivers.rs`'s `infer_static_method_value` routes there from
  `infer_member`, `infer`'s bracket arm (`static_method_bracket`, over
  `Expr::bracket_operands`), and `infer_with_expected`, and which MIR's
  `access_family` lowers to the same function constant through
  `callable_constant`; a generic function's value records
  its bound arguments as `GenericInstantiation`, which MIR lowers to
  `Const::FunctionInstance` and `native::mono`'s
  `Specializer::function_value_instance` names as the instance. A
  parametric struct's static is read at the instance its receiver spells
  (`static_value_receiver`, over `statics.rs`'s
  `static_receiver_arguments`, `Self`'s own binders, or a generic alias
  application's instance, a `SIMD` one included), which the check
  records as the receiver's type and `callable_constant` carries as
  `Const::FunctionInstance::receiver` for `function_value_instance` to bind
  through `bind_static_receiver`; a bare parametric struct's static is
  rejected as an unbound parametric function, as at the pin. A call
  through an initializer's value constructs: the elaborator's
  devirtualized call binds its destination as the receiver, the VM's
  `CallIndirect` (`VmBackend::indirect`) binds fresh `out self` storage,
  and Pliron's `invoke` thunk passes its out-pointer or scalar slot
  (`ThunkReceiver`, `lower/support.rs`). A call through an instance
  method's value passes the receiver as its first argument: the elaborator
  keeps it indirect, `call_defaults.rs`'s `Site` binds the rest of the
  declaration's slots past it, and the VM's `VmBackend::indirect` binds
  it as the first operand;
  `solve_value_args` solves value binders from argument
  types, a vector's width slot as a struct value argument: a `SIMDLength`
  binder binds to the actual's length (`simd_length_value` of a known
  width), and an `Int` binder is solved by `solve_applied_args` from the
  `SIMDLength.__init__(Int)` construction that spelled the actual's width,
  never from a known width or an unspelled length (the elaborator binds
  both from the call's record alone, `mono/infer.rs`), and a `!kgen.simd`
  storage pattern solves a slot
  only where the actual's slot is still a binder, as the pin's unifier
  does (`solve_simd_slot_values`);
  `substitute_variadic_at` types a member's struct-pack collector
  (`*b: *Self.Ts`) at a receiver as the runtime pack of its elements, a
  forwarded caller pack retyped with the struct pack's bounds.
  `solving_argument_ty` types an argument before its callee's binders are
  solved: a display, initializer list, or leading-dot chain against a
  parameter type naming none of the callee's binders is checked against
  it; a display against `List[K]`/`Set[T]`/`Dict[K, V]` takes its open
  element binder from its own elements, the bracket bindings
  (`declarations.rs:explicit_type_args`) substituted first, each resolved
  argument kept for the call's binder (`resolve_explicit_use_params`),
  which reads it back rather than resolving it again; every generic
  call path then checks each argument against its solved parameter with
  `infer_with_expected`, last, so a display records that collection.
- `checker/declarations.rs` owns parameter classification and method/function
  signature and body checking.
- `checker/annotations.rs` converts AST annotations into checked `Ty` values.
- `checker/builtins.rs` owns built-in typing/coercion rules and the
  dtype-inferred scalar `range` family (`infer_scalar_range`). `len`,
  `range`, `abs`, `min`, `max`, and `input` are library functions only:
  with no binding the name is undefined, as at the pin.

### MIR

- `mir/ir.rs` defines `MirInstr`, `MirTerm`, `MirPlace`, `MirFunction`, and
  `MirProgram`, and the region records `MirElif`, `MirCase`, and
  `MirHandler` (one of a `try`'s `except` regions, `lit.try`'s
  `exceptRegions`, with `MirHandler::unreachable`, the stub a `try`
  nothing raises to holds).
- `mir/text.rs` owns the public disassembler, the verified artifact-loading
  entry points (`verify_artifact`/`load_artifact`, including the mapping of
  canonical `mir::verify` finding prefixes to artifact spans), textual-schema
  version constants, reserved words, canonical escaping, and exhaustive
  instruction/terminator/type spellings (with the canonical
  `INSTRUCTION_MNEMONICS`/`TYPE_SPELLINGS` inventories the native capability
  matrix pins against); `mir/text/write.rs` owns structural
  serialization and ordering.
- `mir/text/parse.rs` (split across
  `parse/{reader,decls,instrs,operands,types,origins,packs,prims}.rs`;
  `packs.rs` reads an older artifact's one-binder pack as two) owns UTF-8
  validation, the recoverable spanned schema
  parser, full-schema typed reconstruction (every instruction, terminator,
  type, origin, and declaration-metadata form, including nested try-region
  block namespaces), structural diagnostics, and artifact source mapping. It
  does not own semantic MIR verification.
- `mir.rs` owns the `Flatten` ANF-lowering driver, core emission primitives, and
  the `lower_cfg`/`lower_program` entry points, whose bodies keep their
  structured region ops. `Flatten`'s methods are split by
  responsibility across `impl<'a> Flatten<'a>` blocks in the submodules below.
  It owns MIR's reference-storage rule, `place_holds_reference` (MIR's
  `place_reference_storage`: a whole `ref` binding's slot, and no member
  or element), which `mir_place_handle_ty` (given whether the root
  binds), `call_addresses.rs` `stored_handle` (`StoredHandle`), register
  closure (`close_register_types`), and lowering's
  `Flatten::{place_holds_reference, hir_place_holds_reference}` ask, never
  a place's `TyKind::Ref` type; `place_crosses_pointer` says whether a
  non-final step lands on a pointer;
  `place_value_ty` (and `Flatten::place_value_ty`) gives the value an
  operand at a place passes, the referent where the place holds a
  reference. A capture reads through only a `ref` binding
  (`CheckedCapture::binds_reference`, set by the checker's
  `checked_capture` from `owner_binds_reference`).
- `mir/node.rs` owns `Node`, the handle MIR lowering reads a checked
  expression through (HIR's tree with its checked node), and its operand
  accessors (`operands`, `operand`, `operand_of`, `object`, `index`, `args`,
  `kwargs`, `param_args`, `param_value`, `location`).
  `mir/facts.rs` owns the node's attribute readers (`Node::{ty, place_ty,
  owner, raises, adjustments, call_contract, instantiated_args,
  reference_places, interior_references, element_interiors, reference_result,
  conversion, unconverted, converted, index_normalization, recorded_value,
  intrinsic_index_dispatch, uninit_lvalue, rebound_place,
  is_fresh_temporary, …}`; a fresh temporary is a call's, a dispatched
  operator's, a by-value subscript's, or a display's or comprehension's
  result; each answers the node it is asked of, an implicit operation's
  handle its own op, and a caller that means the operand names it with
  `Node::{core, unconverted}`) and
  the `Flatten` readers that also need the function being lowered
  (`name_spelled`, `expression_var`, `nested_info`, `aggregate_borrows`,
  `storage_loans` and `container_place` for a borrowed place's loans, found
  from its checked origins with no op,
  `subscript_call_contract`, `call_capture_accesses`, `local_callee`).
  `Flatten::expr` and its adjustments (`lower_expr/entry.rs`), the place
  family (`place`, `try_place`, `simple_place`, `pure_field_place` in
  `lower_stmt.rs`, `name_place_root` in `mir.rs`), `reference_handle`, the
  compile-time argument slots (`param_arg_regs` over the op's declared
  `CheckedParameter`s, each `MirParamArg` named by its parameter's
  declaration; a `CallIndirect` through a generic callable carries the
  check's solution and the contract it instantiates,
  `Flatten::indirect_instantiation` in `lower_expr/calls.rs`), and `mir/calls.rs`'s argument, receiver, anchor, and
  invalidation lowering take a `Node`, and so do statement lowering
  (`lower_stmt`, the subscript-store and augmented-subscript family,
  `lower_bind`, `bind_comptime_value`) and `mir/calls.rs`'s
  augmented-subscript sources; `Flatten::with_statement_loans` brackets each
  statement and expression root. No syntax bridge remains.
- `mir/calls.rs` owns call-site lowering (arguments, keywords, receiver,
  reference results, checked-call boundaries, interior-origin invalidations)
  and call setup: `CallSetup` is one open call's frame of deferred by-value
  place reads and owned-operand transfers (`forwards`), opened by
  `open_call_setup` (or `lower_setup_receiver` /
  `lower_setup_receiver_with`, which lower the receiver into it, and
  `lower_open_setup_receiver`, which lowers a reflected operator's receiver
  into the frame its argument opened) and emitted
  in parameter order, reads before transfers, by `close_call_setup`; `lower_setup_operand` lowers one
  operator operand into the frame (its `bound` flag set for a call argument
  or display element, clear for a receiver or operator operand),
  a bound display that `setup_display` selects (a list or brace display,
  or the construction the check spelled for one) hands its element reads
  and construction to the enclosing frame through `direct_call`
  (`begin_awaited_setup_read`),
  `outside_call_setup` keeps non-operand lowering out of it, and
  `setup_read` decides which places defer. `mir/call_results.rs` owns
  call-result storage, upstream's `ByRefResult` argument: `CValue` (a
  register or a slot, upstream's `CValue`), `Flatten::expr_c` (the
  no-destination entry, `operand_expr_c` for a call operand),
  `Flatten::call_result`, which binds a result whose node answers
  `Node::indirect_result` (the checker's `IndirectResult` /
  `ImplicitConstruct::indirect_result`, recorded by
  `Checker::record_result_conventions` from `NodeFacts::declared_result`
  through `Checker::memory_only`, and for every raising callee's
  non-`None` result from `NodeFacts::effects`,
  which also marks a register-passable read argument
  `RegisterPassableRead`, `Node::register_passable_read`, so
  `lower_call_operand` retains the place of every other one)
  to its `$call_result_tmp_r` slot (`mir::CALL_RESULT_SLOT`,
  `Flatten::call_result_slot`) right after
  its producer, in place when a non-raising call made it — as a slice
  literal's construction returning by `ResultConvention::Slot` is, its
  subscript reading the slot's place — and the
  consumer readers `read_c`, `take_c`, `operand_c` (by the binding its
  call recorded for the operand: `OperandBinding`, `bind_call_operands`,
  `bind_subscript_operands`, and `bind_operand` read each operand's
  parameter convention off the call's contract or its callee's
  `conventions`,
  `Node::argument_binding`, and `operand_reads` reads a temporary,
  `Node::binds_temporary`, a recorded parameter value included, bound to
  a `read` parameter), and
  `read_operand` (a `BorrowReadArgument` place where it lies, as
  a register-passable truthiness operand and a `copy=` pointer write read
  their operand), `truthiness_operand` (`condition_value`'s and a
  `not`'s operand, the receiver of its `__bool__` call: a memory-only one
  bound `OperandBinding::Read { by_address: true }` and lowered as a
  by-address `read` call operand, a `mut self` one as its place's mutable
  address through `mutable_receiver_operand`, which a chain link's first
  `mut`/`ref` receiver uses too, a result slot an `and`/`or` or ternary
  forwards read in place),
  and
  `read_conversion_source`, the source of an implicit conversion the
  checker marked `ConversionSource::Read` (`read_in_place` for a named
  place, which an index normalization's `__mlir_index__` receiver uses
  too, else the source's own slot, or for a field of a temporary the
  place its load just read, `Flatten::loaded_place`). `Flatten::temporary_storage` is the
  storage every borrower of a temporary binds — the call-result slot of a
  memory-only one, else a hidden slot of the anchor's prefix — and
  `establish_storage_loans` puts the anchor's loans on it: the argument
  anchor (`anchor_borrowing_argument`, `$arg_loan_r`), the chained receiver
  anchor (`anchor_borrowing_temporary`, `$view_recv_r`), a view
  conversion's (`$conv_view_r`), and every materialized borrow source
  (`materialize_borrow_slot` and its kin in `mir.rs` and `lower_stmt.rs`,
  `$mat_r`) use it, and `loaned_call_result` binds a loan-carrying
  memory-only result no anchor took (`expr_c`, and `temporary_operand`
  after its anchor); a taken slot's `UseVar Forward` moves to its call's
  setup (`defer_to_setup`). `operand_c` answers the slot a read operand
  was read from beside its register, and `calls.rs`'s `temporary_operand`
  returns it as the operand's place when `read_by_address` holds (a
  memory-only temporary its call reads), so `lower_call_operand` passes
  its address; a view conversion's result is used in the slot that already
  holds it, lent or forwarded (`held_conversion_operand`). `calls.rs`'s `temporary_operand`,
  `lower_method_receiver` (with `materialize_receiver` for a `ref self`
  over a register result), `load_temporary_field` (a field read, a chain
  included, over the slot `temporary_root_place` lowers the temporary
  into; `Flatten::member_expr` projects a field of a reference result or
  of a materialized temporary through `lower_projected_reference_place`
  instead), `temporary_field_place`
  (a transfer's field chain over a temporary, `mk().s^`, which
  `Flatten::transfer` moves out of the slot, so the move analysis sees the
  hole), and `discard_result`
  consume it, and `mir.rs`'s `copy_consuming_receiver` binds an implicitly
  copied `deinit self` receiver's copy to one (`consumed_copy`), whose
  place the call consumes; `Flatten::transfer`
  (`lower_expr/expr.rs`) lowers a forwarded whole-slot `x^` to `UseVar
  Forward` (`UseMode::Forward`, `UseMode::moves`), and `Flatten::ternary`
  (`lower_expr/ctrl.rs`) forwards a memory-only conditional expression's
  result slot (`conditional_into_slot`, which `expr_c` returns as the
  value's storage where `Node::owns_result_slot` holds, `mir/facts.rs`) to a consumer with a destination the same way; a result the checker marked
  `ResultConvention::Direct` (`Node::register_passable_result`)
  is yielded by its `If` instead. `Flatten::short_circuit` lowers `and`/`or`
  the same way, as upstream's `emitAndOr`: a left operand under a
  truthiness test (`Checker::infer_short_circuit`, `checker/operators.rs`)
  is tested at its own type through `truthiness_test` and converted to the
  result's in its arm (`convert_tested`), held in a slot its `__bool__` call
  reads when it is not a scalar (`hold_tested_operand`, by the slot's address unless the
  check proved the operand register-passable; a `^` operand is forwarded
  into it, so it moves only in the arm yielding it), and a memory-only
  result goes through a result slot (`short_circuit_into_slot`), which
  `expr_c` returns as it does a conditional expression's. Each arm of either
  slot puts its operand's loans on the slot (`establish_storage_loans`),
  and `aggregate_borrows` answers a conditional or a value-returning
  `and`/`or` with the union of its operands' loans, as upstream keeps the
  origins the result type names live. A left operand that
  converts to the common type is tested unconverted (`tested_operand`) and
  converted in its arm (`convert_tested`, through
  `Flatten::apply_conversion`, `lower_expr/entry.rs`, the conversion tail
  `construct_value` shares, which lowers an `ImplicitOp::Construct`
  node). Both conditionals take
  their arms' common type from `Checker::coerce_to_each_other`, upstream's
  `coerceTypesToEachOther`, over `Checker::common_type` (`CommonType`,
  `checker/operators.rs`), upstream's `findCommonType`; a conditional
  expression a storage site emits through `Checker::infer_in_context`
  (`checker/inference.rs`, recorded in `Checker::storage_contexts`)
  passes its contextual type as the merge's fourth step
  (`Checker::infer_conditional`). A list or set display merges its
  elements through the same `common_type` (`Checker::infer_list_elem`),
  and a dictionary display binds `K`/`V` through its literal constructor
  call's two list displays instead (`Checker::display_construction`). The
  parameter-expression builder
  (`Checker::build_ct`'s `IfExpr` arm, `checker/constraints.rs`) merges a
  compile-time conditional's arms with `common_type` too, and a
  compile-time `and`/`or` folds through `Checker::short_circuit_value`. A conditional whose op carries a
  compile-time value (`CheckedOp::IfExpr::comptime`, sealed from the
  checker's `comptime_conditional` fact;
  `Checker::parameter_valued_condition`, `checker/comptime_validation.rs`,
  decides it as upstream's `getIfPValue`) builds a `ComptimeIf` on that
  value (`Flatten::arm_test`) instead, its arms
  ended by `ComptimeYield`. `Flatten::region` builds an expression
  region op's one-block region, and `Flatten::chain_link` nests a
  comparison chain's links as upstream's `emitNextCmp` does, holding each
  middle for the next link as a `ChainMiddle` (`Lent`: the place a link's
  `mut`/`ref` parameter lent or its by-address operand passed, read again
  by the next link; `chain_link_address` returns that place in its
  `LinkAddress`). Each link's sides and each operand's binding come from
  `mojito_ir::call_bindings::{chain_link_sides, chain_link_binding,
  chain_operand_binding}`, which the emitter's `Emitter::compare_chain`
  (`crates/mojito-emit/src/operators.rs`) reads too.
  `setup_reference` decides which reference-result operands defer their
  read: `defer_to_setup` marks the operand in `Flatten::setup_reference`
  (`SetupReference`), `materialize_reference_result_place` gives its handle
  slot setup loans (`MirLoan::setup`) and starts the read there, and
  `awaits_setup_read` routes `reference_result_value` to that slot. Both
  decisions walk the operand's accessor chain with `place_chain`, which
  stops at a static call's type receiver (`type_receiver_name`).
  `reference_binding_loans` (`lower_stmt.rs`) gives a `ref` binding's own
  slot setup loans at its `EstablishLoans`: the `RefDecl` arms of
  `lower_stmt_dispatch`, `bind_destructured_reference`, and
  `destructured_reference_place`. A borrowed iteration source
  (`borrow_iteration_source`) holds its loan through
  `establish_iteration_loans`.
  In `check_lifetimes`, `moves.rs` reads a setup slot's owners at each
  read through it, and `loans.rs` exempts setup loans from access and loan
  exclusivity.
- `mir/lower_expr.rs` (split across
  `lower_expr/{entry,ctrl,expr,expr_call,expr_method,expr_access,calls}.rs`)
  owns expression lowering (the `expr_op`
  dispatcher, collections/comprehensions, nested closures, the
  field-invocation indirect-call branch). `expr_op` in `expr.rs` lowers
  the node's own op, never an implicit operation (an explicit
  `Unsupported`; its consumer, `expr_with_adjustments`, lowers that), and
  first dispatches on the node's `CheckedOp` for literals, names, and
  parameter constants (`literal_or_name`), for calls, invocations, method calls, and callable
  type applications (`call_family`, `call_op`), and for member reads,
  subscripts, slices, multi-subscripts, and `Variant` projections
  (`access_family`), and for list, brace, and tuple displays and
  comprehensions (`display_family`, reading the construction through
  `ctrl.rs`'s `collection_plan`, a comprehension's only; a list, set, or dictionary display, an `Array` one included, is its literal constructor's spelled call, a dictionary display's over two spelled list displays, and a tuple display is `Tuple`'s collector call `Tuple(a, b)`, so `tuple_literal`, `list_literal`, and a brace display are unplanned boundaries (`display_without_plan`), while a comprehension is its empty constructor's call plus one insertion per element (`begin_nominal_collection`)), whose entry points take the node and read its
  attributes and adjustments, and for prefix and infix operators,
  comparison chains, ternaries, transfers, and lambdas (`operator_family`,
  reading the operator from the op; a spread, type value, or t-string
  reaching it is an explicit `Unsupported` boundary). Every family takes the
  `Node` and reads each operand off the handle by the id its op names
  (`Node::{object, index, args, param_value, operand_of}`); the call
  family reads the callee (`Node::callee`), receiver, arguments, keywords,
  and compile-time arguments off the handle too. An expression none of
  the five families takes is one explicit `Unsupported` boundary. `expr_call.rs` owns direct calls (`call_expr`,
  `checked_construction`, `direct_call`) and callable-value invocations (`invoke_expr`,
  `parameterized_method_call`); `variant_op.rs` owns the variant storage
  ops (`variant_expr`); `expr_method.rs` owns
  method calls (`method_call_expr`, its value and storage special forms,
  `ordinary_method_call`, which a lone struct operator also lowers
  through, `reflected_operator_call`, a reflected operator's call with its
  left operand lowered first, `type_receiver_name`); `expr_access.rs` owns
  member, subscript, and variant-projection reads (a slice literal reaches
  MIR as its construction's call node, an index like any other; both
  projection spellings share `variant_payload_read`). `checked_construction`
  (`expr_call.rs`) lowers `__get_litref_as_mvalue(r)` to the
  `pointer.convert` of `r` to its checked `ref`. The place builders
  (`lower_stmt.rs`) and `lower_projected_reference_place` decide by the
  op, and
  `Node::{member_object, index_operands, transfer_operand,
  spread_operand, named_value}` (`facts.rs`) bind a member, subscript,
  transfer, spread, or walrus node's operands for the predicates. The module
  installs merged caller-side
  `EstablishLoans` — domain-keyed for interior-precise destinations — for
  checked call-transfer records (`install_call_transfers`, reading the call
  node's `call_transfers`) after free, method, indirect, and nested calls,
  through the rules it shares with the emitter
  (`mojito_ir::origin_loans::{transfer_destination, transferred_loans,
  TransferDomains}`).
- `mir/lower_stmt.rs` owns statement, place, subscript-assignment, `try`-region,
  and terminator lowering, HIR regions lowered to MIR block lists
  (`Flatten::hir_region`, a `comptime for` by `lower_comptime_for` and
  `loop_body`), plus the
  borrowed-iteration source binding and loan re-establishment helpers shared
  with comprehension lowering.
- Pointer loans (`mir.rs`): a pointer's loans (`aggregate_loans`) are its
  origin and only keep owners alive; its dereferences are calls of the
  declared `Pointer.__getitem__`s.
- `mojito_ir::callable_contract` owns the contract a call of a generic
  callable value binds: `call_instantiation`, which MIR's lowering
  (`Flatten::indirect_instantiation`) and the emitter
  (`Emitter::value_target`) both read, `instantiate_generic_callable_contract`,
  which MIR's verifier derives again to check a call, and
  `validate_dependent_bindings_in`, the check that every binder and
  signature slot such a type names is bound.
- `mojito_ir::closures` owns the analysis of a body's closures (`NestedNode`,
  `NestedInfo`, `NestedCapture`, `ClosureStorage`, `analyze_root_children`,
  `scope_registry`, `capture_parameters`, `storage_parameter`,
  `shadowed_captures`, `CaptureSlots`, `CaptureStorage`, `CaptureField`,
  `nested_handle_binders`, `generic_callable_param_decls`,
  `nested_callable_ty`), which MIR's lowering and the emitter both read.
  `mojito_ir::storage_binders::StorageBinders` owns the move of a storage's
  enclosing binders to its own at each kind of site (`moved`,
  `moved_expr`, `move_decls`, `retype`, and the rest): the declaration
  pass applies it to what is declared under a storage
  (`declare::nested`'s `own_storage_binders`), MIR's
  `own_storage_binders` to the bodies through `MutTypeVisitor`, and the
  emitter's `Emitter::own_storage_binders` through the dialects'
  `attr_type_replacer::replace_generator`.
  `mir/nested.rs` owns nested-function lifting over it; each
  lifted declaration without storage names the declaration it is nested in
  (`MirFunctionDeclaration::enclosing`, set by `mojito_ir::declare::nested`'s
  `nested_declaration`), and the
  nested frame declares its enclosing callable and type binders' locals
  (`Enclosing`). A thunk lifted from a body (`mojito_ir::closures::thunk_callables`,
  `FunctionLowering::callables`) inherits the body's nested `def`s that
  have neither storage nor captures, so its call of one is the direct call
  of the generator over the binders the thunk declares, as the pin's
  compile-time expression names `outer::inner`. `scope_registry` gives every direct declaration
  the check declared a storage for (`CheckedDef::storage`, a
  `checked::CheckedClosureStorage` of `CheckedStorageField`s, a reference
  one's `StorageReference` naming the struct's origin parameter it refers
  through, the `origin_arguments` the closure's value applies them to,
  and a `StoragePassability`, that
  `Checker::closure_storage` derives at the closure's finalization, with
  its copyability, register passability, and triviality as the meet over
  the captures, which its checker struct's conformances read;
  `NestedNode::storage`) its storage struct (`NestedInfo::storage`, a
  `ClosureStorage` that `closure_storage` lowers from it, named as the
  check named it, `CheckedClosureStorage::name`, its reference fields
  `ref[o]` over its origin parameters, its `ty` the struct's own `Self`
  and its `instance_ty` the closure's value at those origin arguments,
  its parameters the enclosing binders the closure's fields, signature,
  and body name, which the check collected and declared as the struct's
  own, `CheckedClosureStorage::uses`),
  names its body the storage's method (`NestedInfo::mangled`,
  `symbol::closure_method_name`, `ClosureStorage::method`), reports a
  storage with no uses as an invariant failure, names each nested
  declaration by its checked symbol (`CheckedDef::symbol`), a lifted
  function's thunk lowering only the lambdas of its own expression
  (`CheckedTables::lifted_lambda_defs`),
  and slots one without storage a sibling captures (`NestedInfo::slotted`,
  `Flatten::lower_slotted_nested_def`). Before any body is lowered,
  `mojito_ir::declare::nested` declares everything a body nests
  (`declare_body`, `declare_nested`, `declare_thunk`, over
  `nested_binders` and `nested_defaults`, which the lowering reads too):
  the lifted body, each `$default$` and `$comptime$` function, and the
  struct's declaration, with its `RegisterPassable`/`TrivialRegisterPassable`
  rows, its `Copyable`/`ImplicitlyCopyable`/`IsTrivially*` conformances,
  and synthesized `__init__`, `__deinit__`, `__moveinit__`, and
  `__copyinit__` (`declare_storage`, which declares each through
  `declare::{fieldwise_declaration, synthesized_declaration}`
  and records the lifecycle members in the struct's member table; their
  bodies are `mir/nested.rs`'s `lower_storage_members`, over
  `mir.rs`'s `lower_fieldwise_members` and `lower_synthesized_member`, what
  they take read from `mojito_ir::closures`'
  `ClosureStorage::{initializer_parameters, lifecycle_members}`), and the
  storage's always-inline `__call__` witness forwarding to the method,
  a generic closure's taking the method's parameters as its own
  (`declare_call_witness`, recorded in the struct's member table, its body
  `lower_storage_call_witness`'s,
  each slot forwarded as `ClosureStorage::forwarded_argument` says),
  and the declaration statement calls the `__init__` with the captures
  (`Flatten::lower_closure_storage_value` over
  `Flatten::build_closure_storage`, `mir/lower_stmt.rs`); a lambda builds
  it where it stands into a hidden slot (`Flatten::lambda_storage_slot`),
  which an immediately invoked lambda passes to a direct call
  (`lower_direct_nested_call`, from `mir/lower_expr/expr_call.rs`); a
  lambda used as a value is that storage variable, as upstream's
  `emitClosure` returns it: a reading consumer lends the slot and an
  owning one takes it (`Flatten::lambda_storage_variable`,
  `mir/call_results.rs`, and `Flatten::lambda_storage_value`,
  `mir/lower_expr/calls.rs`), and the check rejects an owning use whose
  storage is not `ImplicitlyCopyable` (`Checker::check_consuming_as`),
  as upstream copies the storage there; the parser rejects the removed
  `capturing` effect (`REMOVED_CAPTURING_EFFECT`) and the removed closure
  decorators (`reject_removed_closure_decorators`, called by `parse_def`,
  `parse_method`, and `parse_trait_method`), both in
  `mojito-parser/src/parser.rs`, so the storage is the value's only
  form. A capture-list `def`'s
  name read as a value is its declaration's slot
  (`Flatten::closure_storage_read`). The check types such a value as its
  storage struct nested in the declaration
  (`symbol::nested_closure_storage_name`, `checker::is_closure_storage`),
  which `Checker::register_closure_storage` (`checker/statements.rs`)
  registers as a checker struct from the recorded storage, with an
  origin slot per reference field and its fields (which a user's member
  access does not reach, `Checker::infer_member`), so argument
  exclusivity (`record_carried_places`), a closure's loans
  (`capture_origins_in_type`, which binds any struct's origin arguments in its
  fields), and a call's capture accesses (`concrete_callable_captures`,
  over `Checker::is_callable_struct`) read its origin arguments, at the
  closure's finalization and again for each closure of a carried body
  (`Checker::carry_body`): it declares the `__call__` method its
  closure's signature spells (`closure_call_method`), which an explicit
  `f.__call__(x)` and a call `f(x)` (`infer_call_method`,
  `infer_bracketed_call_method`) resolve and whose capture accesses
  `record_selected_method_call` records, and which the loan check charges
  through the receiver's storage (`check_lifetimes/loans.rs`);
  its `callable_conformance` is the closure trait
  (`CheckedClosureStorage::contract`, which a call binds against and
  `unify_through_callable_bounds` solves a bound from), its conformances
  the storage's copyability and passability, and it prints as the trait
  (`mojito_types::closure_trait::{ClosureTraits, declare_closure_trait,
  closure_trait}`, installed by `check_program_in`); the interface export
  leaves it out. The check's last step replaces it throughout the checked
  program by the lifted storage struct applied to its uses
  (`CheckedProgram::type_closures_by_storage` in
  `closure_uses.rs`, over `ClosureStorageTypes`, a `TyRewrite` keeping
  each occurrence's origin arguments, and
  `CheckedProgram::rewrite_types`), pointing each call through a storage
  at its witness, a `__call__` method call on it, at explicit compile-time
  arguments or not, included (`CheckedTables::storage_calls`,
  `CheckedProgram::retarget_call`), so MIR lowers struct-typed closure
  values and reads a call's signature from `NestedInfo::contract`. The lifted body is
  the storage's method, its declaration's receiver the storage
  (`has_receiver`, `FunctionDeclaration::is_closure_method`), its body's
  slot 0 the storage (`storage_parameter`), its `__call__` witness's call
  writing that receiver (`recv_writes`) when it owns a moved capture; a body that is no method
  takes the storage as its one leading `read` parameter. Its
  captures are frame locals (`mojito_ir::closures`' `CaptureSlots` and
  `CaptureStorage`, which the emitter's `StorageReceiver` reads too) that `lower_cfg_nested` binds to references to their
  fields at the head of the body (`Flatten::capture_storage_prologue`, a
  `!lit.ref` field's reference read out of a borrow of its slot,
  `Flatten::load_field_handle`); a
  storage-less body's are leading reference parameters, whose closure
  `Flatten::emit_nested_closure` makes of reference captures (a path only
  the removed `@parameter` closure took, R1889).
  `Flatten::lower_nested_call` (`mir/lower_expr/calls.rs`) lowers a call by
  name to a `method_call` of the storage's method on the storage
  (`storage_place`, by address when it is memory-only), a direct `call` of
  a lifted body that is no method passing the storage, or the captured
  places as leading arguments (`calls_nested_directly`,
  `lower_direct_nested_call`), or through the closure value otherwise, and
  `load_nested_closure` makes a closure capturing the storage by reference
  at a converted first-class use, anchoring the storage to the
  statement's end, or a
  storage-less body's closure at each
  first-class use; the declaration statement passes the storage's
  parameters as its `__init__`'s compile-time arguments. `verify/instr.rs`
  (`capture_binds`) binds a closure's first capture to a method's
  receiver, and the VM's `VmBackend::indirect` binds the first
  environment address to it. `verify/scope.rs` (`Scope::of_function`)
  walks that chain for the binders a body may name; `mir::binder_scope`
  puts a closure method's struct parameters ahead of its chain, from the
  struct declarations it is given; the elaborator
  (`Specializer::{bind_region_call, name_nested_value}`, `nested_bindings`,
  `binder_scope`) instantiates a nested body under its enclosing instance,
  a direct call's `infer_call` binding the enclosing binders from the
  calling scope before the call's record, and a bracket's
  closure (`closure.make` with `arguments`, from MIR lowering's
  `nested_bracket_callable` through `emit_nested_instance_closure`)
  naming the full instance `Specializer::nested_value_instance` binds,
  its own parameters from the bracket; a call of a closure
  storage's method binds its struct's parameters from the receiver as
  any method call does. A
  declaration inside a kept `comptime for` also declares the loop indices
  (`MirFunctionDeclaration::region_binders`, from `CheckedTables::nested_defs`'s
  stack of loop statement ids and `CheckedTables::comptime_loop_index`,
  which reads the iterable through the statement's `CheckedStmtOp::ComptimeFor`); `mono/unroll.rs`
  (`Specializer::region_reference`, over
  `region_binders_up_to`, which reaches a body nested in a region body
  inlined into the template) points each region copy's closure at its
  instance, a generic one at the copy's
  generator (`Specializer::nested_generator`, recorded in
  `nested_generators`, which also names a generic body's value nested in an
  instance).

### VM and Comptime

- `native.rs` (un-gated; normative contract `docs/native-abi.md`) owns the
  shared native target, layout, and runtime ABI consumed by every native
  backend: `native/target.rs` (checked build configuration — `Triple` with
  the pinned data-layout string, `TargetCpu` over the generated pin CPU
  table `target/x86_cpus.rs`, `NativeTarget`,
  `BuildConfig`, `OptLevel`, `EmitKind`), `native/layout.rs` (the layout
  owner — `LayoutCx`, `StructFieldIndex`, `Layout`/`StructLayout`/
  `VariantLayout`, `compose`), `native/materialize.rs` (the one constant
  materializer, `mojito-native-core`: `materialize` turns a closed
  `CtValue` at a type into an `Image`,
  its bytes at the native layout with their init mask, plus
  `Relocation`s whose `Target` is interned text, a function's code,
  fresh memory written from a nested image, or compile-time memory;
  `lane_shape` and `lane_bits` encode lanes; the VM realizes images
  (`VmBackend::realize`), and Pliron adopts it in R2864),
  `native/mangle.rs` (injective C-safe `mj_`
  symbol escaping; `exit`/`mjrt_*`/`mjstr.*`/`main` sit outside the mangle
  image), and `native/rt_abi.rs` (the runtime C ABI contract table —
  `MJRT_ABI_VERSION`, the `MjString` form flags and inline constants, trap
  categories, `RT_SYMBOLS`/`RT_DATA_SYMBOLS`/
  `RT_TYPES`, `type_layout`).
- `crates/mojito-runtime` (workspace member, independently versioned,
  dependency-free) implements that contract as the linked `mjrt_*` C ABI:
  version symbols, `mjrt_alloc`/`mjrt_dealloc`, `mjrt_write_stdout`, the
  VM-display `mjrt_fmt_f64` formatter, and `mjrt_trap` (`mjrt_fmt_i64`,
  `mjrt_fmt_u64`, and `mjrt_repr_string` are dead rows awaiting the batched
  ABI bump: integer display and a String's `repr` are bundled Mojo now). It must never depend
  on the `mojito` crate (the VM emulates the ABI over its own address
  space rather than linking it);
  `tests/native_abi_test.rs` pins the Rust-side agreement.
- `backend/pliron.rs` (feature `backend-pliron`) owns the supported native
  backend: `compile_staged`/`compile_mir` orchestration (the dialects'
  final passes, the lowering, verify, mem2reg/DCE, canonical text),
  `NativeModule` emission/JIT entry points,
  `runtime_declarations` (the contract table's LLVM rendering), `JitValue`,
  and the `TrapCategory` exit-code/VM-message contract (`OptLevel`/
  `EmitKind`/`NativeTarget` re-export from `native::target`). Its
  submodules: `backend/pliron/kgen_to_llvm.rs` (the lowering of the
  elaborator's `kgen.func` ops to the LLVM dialect, one upstream pass per
  `kgen_to_llvm/` submodule), `backend/pliron/lower.rs` (what that lowering
  shares, split across the `backend/pliron/lower/` submodules: native
  signatures and the contract ABI, lowered types, callable-value thunks,
  string and static-image globals, atomic-ordering and foreign-call
  helpers, and the exe wrapper that references `mjrt_version` and consumes
  a raising entry's outcome),
  `lower/module_env.rs`'s `stamp_target_attributes` (`"target-cpu"`/
  `"target-features"` on every defined function), `lower/release.rs`'s
  nominal-String reader (`emit_nominal_string_parts`, the branch-free
  inline-aware `(data, size)` reader the exe wrapper's unhandled-error
  report uses),
  `backend/pliron/emit.rs` (target stamping onto every LLVM module, LLVM
  IR/bitcode/object/exe via clang `--target`, runtime-archive discovery and
  linking, plus the `opt`-subprocess release pipeline),
  `backend/pliron/pipeline.rs` (the profile-to-pipeline table owning
  optimization policy: the shared pliron cleanup stage, the private
  `PinPunnedSlots` that keeps a slot its loads and stores access at more
  than one type in memory before pliron-llvm 0.20.0's mem2reg would forward its
  stored value regardless, and types a slot only ever loaded and stored at
  one type by that type, since mem2reg types its joins by the allocated type,
  mem2reg, the private `EraseDeadBlockArgs` that clears dead block arguments before DCE
  around pliron 0.20.0's double erasure (R1265), and DCE, and each
  profile's LLVM pipeline selection, snapshot-pinned),
  `backend/pliron/toolchain.rs` (`ResolvedToolchain`: PATH-resolved
  absolute clang/`opt` paths version-checked against the LLVM 23.1 pin,
  ordered runtime-archive discovery — `--runtime-lib` via
  `set_runtime_override`, `MOJITO_RUNTIME_LIB`, installation bundle,
  development tree — with provenance/sha256/embedded-ABI-version
  validation, the `toolchain_report` behind `--print-toolchain`, and the
  fail-fast `check_toolchain` CLI front door),
  `backend/pliron/artifact.rs` (`write_atomic`: failure-atomic
  temp-and-rename artifact writes that preserve existing outputs),
  `backend/pliron/debug.rs` (`debug_options`: the pliron-llvm
  `DebugInfoOptions` the conversion emits line tables with, from op
  locations, `inlinedAt` frames included; `dwarf_file_label`, the
  `DIFile` name a source registers under;
  `inlined_location`, the call-site chain the lowering gives inlined
  code),
  `backend/pliron/inspect.rs` (pure-Rust `object`-crate ELF inspection:
  per-section digests and diffs for reproducibility failures, symbol
  surfaces, machine/PIE/exec-stack/DT_NEEDED facts, byte scans),
  `backend/pliron/jit.rs` (host-only ORC LLJIT execution typed by
  `RetKind`), and `backend/pliron/capability.rs` (the generated capability
  matrix behind `conformance/pliron-capability.tsv`, pinned against the
  textual-MIR schema vocabulary).
- `crates/mojito-dialect` (required, re-exported as `mojito::dialect`;
  LLVM-free) owns the Pliron dialects shaped like upstream's, which hold the
  concrete program the VM runs (`docs/notes/hlcf-dialect.md`): `register` adds the `hlcf`, `kgen`, `lit`,
  `pop`, `index`, `interp`, and `mojito` dialects (`DIALECTS`, one `&str` constant each) to a
  Pliron `Context`, and the crate re-exports `pliron`.
  `kgen::param::{ParamAttr, ParamPayload, ParamKey, PayloadNode,
  import_param, export_param}` is the uniqued `kgen.param_expr` attribute a
  `ParamExpr` imports into and exports from (raw, through
  `ParamContext::decode`), a `TypedAttrInterface` typed by its node's
  canonical `MetaTy` (`MetaTy::value`, `MetaTy::is_canonical`), with the
  constant payload in
  `kgen::param::value::{PayloadValue, import_value, export_value}`;
  `types::{import_type, export_type}` maps each `TyKind` to and from its
  upstream-named Pliron type, defined in `kgen::types` (`kgen.simd`,
  `kgen.pointer`, `kgen.param`, `kgen.struct`, …), `lit::types`
  (`lit.struct`, `lit.ref`, `lit.ref_pack`, `lit.meta`, …), `pop::types`
  (`pop.array` and the literal types), and the `mojito` module's gap types,
  with the shared leaves (`PayloadTyArg`, `PayloadDtype`,
  `PayloadAddressSpace`) beside the dispatch;
  `lit::origin::{OriginPayload, OriginKey, TypedOrigin, import_origin,
  export_origin}` is the uniqued payload of the `lit` origin attributes an
  `Origin` imports into and exports from, a reference's origin typed by
  `!lit.origin<m>` (`TypedOrigin`, which holds the reference's mutability);
  `kgen::func::{import_func, export_func, import_generator,
  export_generator}` maps a callable type to and from `kgen.func` and
  `kgen.generator`, over `kgen::pog` (`#kgen.pog_list`, its pogs, the
  uniqued constraint and callable-default payloads, and a declaration's
  `DeclExtra`) and `lit::signature` (`#lit.fn_origin_metadata`, with the
  uniqued contract origin `SigKey`). A program crosses as a
  `builtin.module`: `import::{import_program, MODULE_NAME, STD_PACKAGE,
  register_name}` (`register_name` interns each register's spelling) and `export::{export_program, value_register, Packages}`
  map a `MirProgram` to and from one, each trait declaration a
  `lit.trait_decl`, each struct declaration a `lit.struct_decl`, each body a `kgen.generator`, and each bodiless
  declaration a `kgen.extern_generator`
  (`kgen::ops::{GeneratorOp, ExternGeneratorOp, Signature,
  signature_func, function_type, body_function_type}`), the imported package named by
  `kgen::module::LinkDependenciesAttr`. `import::GeneratorModule` is that
  module as the elaboration builds it: `GeneratorModule::materialize`
  imports a package body (`PackageBodies::get`) at the module's end the
  first time it is reached, a `kgen.generator` carrying the package's
  declaration (`MirDeclarations::function`), `function` finds the op a
  symbol names, `declare_structs` replaces the module's
  `lit.struct_decl` ops with the elaboration's struct instances, and
  `import_ops` imports a fragment's ops before an op of the module
  (`ImportedOps`). `import::fragment_module` builds the module of a
  compile-time application's declarations that the elaborator clones a
  fragment's members into. `GeneratorModule::placed` builds it placing each
  function for a reader as it imports it
  (`lowering_detail::{Placement, PlacementFor}`): one location per op and
  each call's site, the register names kept for the elaborator's export,
  and for the VM (`PlacementFor::Interpreter`, `Placement::for_interpreter`)
  each named allocation's `NameLoc` too. `import::import_concrete_program`
  maps the lowered concrete program (`LoweredMir`) the same way, each body
  a `kgen.func` (`kgen::ops::{FuncOp, concrete_signature}`) carrying its
  source declaration's signature under `mojito::ATTR_KEY_MOJITO_DECLARATION`,
  which `export_program` reads back and `verify_symbol_uses` types its
  callers by; `GeneratorModule::instance_symbol` names an instance's
  `kgen.func` by its own legalized name.
  `lowering_detail::place_for_lowering` readies a concrete module for
  `mojito_pliron::kgen_to_llvm`: one location per op and no given name
  but the error slots' (`rewriter::error_slots`), which do not export.
  It skips each op already placed (`location::is_placed`) but to unname
  it, and a pass that replaces a call passes its site on
  (`mojito::constant::SourceSitesAttr::pass_call_site`).
  `lowering_detail::place_for_interpreter` readies one for the VM instead:
  what elaboration made placed, every name kept.
  `transforms`
  holds the passes over a module's `kgen.func` ops, upstream's
  `lib/Transforms`: `transforms::{pass_named, pass_names,
  RegisteredPass}` register them by name for `mojito opt` and the golden
  cases in dialect text under `tests/dialect_passes`
  (`tests/dialect_pass_test.rs`), which `print::{parse_module,
  named_text}` read and print,
  `transforms::on_each_function` nests one on each `kgen.generator` and
  `kgen.func`, `cse::CsePass` is MLIR's `CSE` on one of them,
  `trivial_types::TrivialTypes` is the analysis of which types' values it
  may merge (`MirDeclarations::copy_is_identity`),
  `unused_arguments::identify_unused_arguments` is upstream's
  `identifyUnusedArguments` over a `kgen.generator` or `kgen.func`: the
  candidates `mojito_mir::mir::argument_candidates` reads off the
  declaration, less each whose entry
  argument has a use other than its dead spill, with each callee's
  removals at hand (a `transforms::callees::Callees` declaration's): the
  operands a `kgen.call`, a resolved `mojito.call_method`, or a resolved
  `mojito.operator_call` passes for them and what only computed one are
  no use, and a self-recursive call's forwards are assumed removed until
  that holds, as `remove-unused-params` asks before elaboration,
  `unused_parameters::ReducedBody` is the body the census of upstream's
  `RemoveUnusedParams` reads, a `kgen.generator`'s or `kgen.func`'s ops
  without its own removed arguments and without each call's forwards to
  its callee's (`ReducedBody::of`): `ReducedBody::unread_parameters`
  answers `parameter_rules::ForwardedParameters` with each callee's
  removals at hand, each op read by the parts of its attributes
  (`attr_type_walker::attribute_parts`) and the types of its values
  through `mojito_ir::parameter_reads::ParameterReads`, whole where the op
  may run a member, the self-recursion assumption narrowed until it holds
  (`parameter_rules::RecursiveCall`), and
  `ReducedBody::{argument_callees, named_bodies}` the callees and the
  nested and lifted bodies it names,
  `callee_reads::{followed_callees, direct_callers, direct_callee,
  call_target, function_value, LifecycleRuns}` read off a body's ops the
  callees a call-graph pass follows, a call's callee, and the lifecycle
  members its drops, copies, and moves run,
  the private `forward_view::{Body, View}` are the view of a body both
  censuses read once each call passes nothing for its callee's removals,
  with MIR's `erase_forward_chains` erasures (a function's own error slot
  read only when a `lit.error_return` stands in its body, as MIR counts it
  once per error return), and `forward_view::erase_unread` applies those
  erasures to a whole function, keeping the destroy indexes
  `Body::destroy_indexes` names;
  `callees::ProgramGraph` is the call graph both call-graph passes over
  generators walk, MIR's `CallGraphWalk` (the module's function ops by row,
  the rows a pass follows, and `bottom_up`'s walk);
  `callees::{PackageSeam, PackageGenerators, PackageCycles,
  PackageCallee}` are the package seam both read a callee the module does
  not define across: `PackageGenerators` is what a pass asks of a package
  (whether it holds a callee, its cycles, its removals, and its generator
  added to the module), which the pipeline's private
  `pre_elaboration::StagedGenerators` answers from the package's staged
  bodies (`import::import_package_callee`), read by the private
  `callees::PackageCallees`, which answers a callee through `callees::Callees::insert`, names it apart from the
  module's symbols by `callees::unique_identifier`, as a clone is named,
  and erases it when the run ends; `export::body_removals` reads
  the arguments and parameters a function op's `mojito.body` records it
  removed,
  `remove_unused_params::{RemoveUnusedParamsPass, remove_unused_params}`
  is upstream's `RemoveUnusedParams` over a module of `kgen.generator`s:
  callees first (`mojito_ir::call_order::bottom_up`), it records both
  censuses' answers on each generator's `mojito.body`, adds the
  `_REMOVED_ARG` clone (`mojito_mir::mir::removed_argument_symbol`), and
  rewrites each direct call of the generator to call it, erasing what only
  computed a dropped operand, and before each generator's run rewrites its
  calls of a package callee whose own run removed an argument to the
  package's clone; it reads the declarations of the program and
  its package (`RemoveUnusedParamsPass::reading`), as no module analysis
  holds a function's, and `RegisteredPass::concrete` says it runs over no
  `kgen.func`,
  `inline_parametric::{InlineParametricPass, inline_parametric,
  InlineParametricRun, Unported}`
  is upstream's `InlineParametric` over a module of `kgen.generator`s for
  the calls that bind nothing or their callee's own compile-time
  parameters or its owner's: callees first along always-inline calls,
  reading a package callee across `callees::PackageSeam`, it
  walks each caller as MIR's `inline_in_block` does (regions first, a
  `comptime for`'s binder in scope over its body, a splice resuming at its
  scope), admits a callee by the generator's price with the records of
  the splices the run made into it (`InlineParametricRun::fresh`, a
  `mojito_ir::inline_cost::FreshSplice<Value>` per splice, built by
  `inline_cost::fresh_splice` from `inlining_utils::FreshContext`, the
  callee's records and the caller's pointer conversions as the walk
  found them, and returned in `inlining_utils::InlinedScope::fresh`; an
  instance's records are the generator's read through
  `instantiation::Instanced::Bound`'s clone mapping), decides what a call
  binds by `mojito_ir::instantiation::{call_owner, owner_instance,
  binding_of, Arguments, Owner, OwnerInstance}` and its scope by
  `mojito_ir::splice::scoped_declaration`, tries a resolved
  `mojito.call_method` of a member taking its receiver as the member's
  `kgen.call` (`method_calls::method_as_call`, restored when the call
  stays) and never a `kgen.call_indirect`, splices with
  `inlining_utils::inline_region` in `Splicing::Generator` mode, numbered
  past MIR's count of each callee's registers, a call binding its callee's
  own parameters from the callee's instance
  (`instantiation::{instance, Instanced}`: the generator cloned and the
  binding, `mojito_ir::instantiation::Instantiation`, replaced
  through every value type and attribute of the clone by
  `attr_type_replacer::{replace_regions, Replacement}`, upstream's
  `AttrTypeReplacer`, which the emitter's move of a storage's binders
  shares, a `kgen.param_constant`'s value retyped by its
  replaced result, a `kgen.struct_gep`'s index closed as MIR's field
  index visit closes it, each `mojito.pointer_convert` whose types closed
  to a reference and its own pointer picked again by
  `import::repick_pointer_conversion`, which the elaborator calls too,
  then the binding's reads in MIR's `instantiated`
  order as op rewrites: `witness_folds::record_selecting_bounds`;
  each initializer witness call constructed
  (`transforms::initializers::construct_initializers`, by
  `mojito_ir::construction::initializer_construction`); each closed destroy witness call
  (`lifecycle_calls::destroy_witness`) given its index constant
  (`lifecycle_calls::fold_destroy_witness`; the sweep keeps those the run
  minted, picked by `lifecycle_calls::is_destroy_index`, as MIR's
  transient destroy reads them); `parameter_constant`, `fold_closed_value`,
  and `closed_comptime_condition`; each witness lookup folded by
  `witness_folds::fold_witnesses`, and each folded call's contract by
  `witness_folds::settle_contracts`; `Instanced::Bound` hands the splice MIR's
  register count past the folds, and `inlining_utils::Instance` the
  template and the instance's declaration), and then sweeps the caller
  (`forward_view::erase_unread`, a dropped `hlcf` result, even one no
  exit carries, removed after the ops reading it, `forward_view::{apply_exits, erase_dead,
  drop_results}`), records its callees
  (`inlining_utils::record_lowered_callees`), makes each resolved method
  call direct in MIR's order (a call through a bound its witness's
  `kgen.call_param` by `method_calls::call_witness`; any other its method's `kgen.call` by
  `method_calls::call_resolved_method`, binding its compile-time
  arguments, a `ref self` receiver it does not write through lent by
  `method_calls::lend_immutably`, and a result adapter's reference read
  and copied by `method_calls::read_reference_result`), names and lowers
  each lifecycle site a splice made concrete
  (`spliced_lifecycles::name_spliced_lifecycles`, in the steps and order
  of MIR's former pass: a variant
  payload's and a result adapter's constructor named, each `drop_reg`
  naming a destructor `lifecycle_calls::lower_drop`, each closed destroy
  witness call `lifecycle_calls::lower_destroy` as
  `mojito_mir::mir::destroy_lowering` decides it outside an instance,
  each copy or move
  naming a constructor `lifecycle_calls::{copy_source, lower_copy,
  lower_move}` with the struct arguments
  `mojito_mir::mir::constructor_call_arguments` restates, each
  `kgen.call`'s slot `lower_arg_conventions::pass_result_slot`, and each
  trivial site `lifecycle_calls::forward` by
  `mojito_mir::mir::forwards_trivially`; a member typed by
  `callees::declared_signature`), and folds each
  single-exit scope (`simplify_cf::fold_inlined_scopes`); each call it
  keeps that MIR's copy might splice is recorded as an `Unported` reason
  (`RemovedArguments`),
  `dead_argument_elimination::DeadArgumentEliminationPass` is upstream's
  `DeadArgumentElimination`, reducing an op in place through
  `kgen::ops::FuncOp::drop_parameters` and
  `kgen::call::CallOp::drop_arguments`,
  `eliminate_dead_symbols::EliminateDeadSymbolsPass` is upstream's
  `EliminateDeadSymbols` after elaboration, and over a module of
  `kgen.generator`s before it by the
  walk of the private `generator_liveness::live_symbols` (the package it
  links given by `EliminateDeadSymbolsPass::linking`), and
  `eliminate_dead_symbols::erase_dead_functions` the erase upstream's
  `AutomaticInline` ends its walk with, both reading what each op names
  through the private `symbol_uses::{ModuleSymbols, SymbolUses}`,
  `eliminate_duplicate_functions::EliminateDuplicateFunctionsPass` is
  upstream's `EliminateDuplicateFunctions`, comparing bodies by Pliron's
  `region_eq` and merging through the private
  `symbol_uses::replace_symbol_uses` (the references MIR's
  `replace_symbol_uses` reaches, which `SymbolUses::referenced` reads),
  and
  `canonicalize::CanonicalizePass` is MLIR's `Canonicalizer`, over
  `callees::Callees`, the analysis of the functions a module declares.
  `sccp::SccpPass` is upstream's `SCCP`, and
  `fold_utils::OperationFolder` (MLIR's `FoldUtils`) leaves the constants
  both fold to once each. `mem_2_reg::Mem2RegPass` is upstream's
  `Mem2Reg`, over `pointer_uses::{pointer_uses, PointerUse}` (how each user
  uses an address, the use lists `SROA`, `Mem2Reg`, and `StackReuse` walk)
  and `control_flow_utils::user_crosses_function_cfg` (upstream's
  `TransformUtils/ControlFlowUtils`). `sroa::SroaPass` is upstream's
  `SROA`, which splits by `mojito_ir::aggregate_parts`, as MIR's
  copy does, and makes each part's op through
  `rewriter::PatternRewriter::define_unspanned`, which names a value in
  MIR's register order before the pass places its op.
  `lower_arg_conventions::LowerArgConventionsPass` is the caller half of
  upstream's `LowerArgConventions` at each `kgen.call` and
  `kgen.call_indirect`, picking the arguments it loads and spills by MIR's
  rule (`mojito_mir::mir::{loaded_call_operands, spilled_call_operands}`
  by a direct callee's declaration,
  `mojito_mir::mir::{loaded_indirect_call_operands,
  spilled_indirect_call_operands}` by a callee value's function type) and
  making each op through `rewriter::PatternRewriter::{define_like,
  locate_at}`, which give a value the whole span of the argument it stands
  in for and an op the call's location.
  `lower_arg_conventions::pass_result_slot` is its rewrite of one call by
  the concrete callee's declaration, as MIR's `pass_result_slots` rewrites
  it: a callee passing its result in a slot is given one, a stack
  allocation the call writes and the caller loads, and a callee returning
  its value takes the slot's store back; the elaborator runs it on each
  call it binds. `lifecycle_calls` lowers a lifecycle op to its member's
  call as drop elaboration and the specializer's
  `address_copied_values` do, naming each value through
  `rewriter::PatternRewriter::define_standing` (`PatternRewriter` is
  re-exported at the crate's root for the elaborator's use). `rebinds`
  judges and erases an instance's `kgen.rebind`s as `mono`'s
  `discharge_rebinds` does, for the elaborator only: an alias, a retyped
  chain root, and a bitcast address or reference.
  `simplify_cf::SimplifyCfPass` is upstream's `SimplifyCF` and
  `hoist_trivial_invariants::HoistTrivialInvariantsPass` its
  `HoistTrivialInvariants`, the two passes of `AutomaticInline`'s nested
  pipeline that only it runs. In a module for the lowering, a `lit.try`
  `simplify-cf` removes takes its slot's name with it
  (`rewriter::forget_removed_slots`, when
  `rewriter::PatternRewriter::names_values` says the function names no
  value), so the passes after it still read the function as one that names
  its error slots alone. `stack_reuse::StackReusePass` is upstream's
  `StackReuse`, the third, which clones a view chain onto the allocation
  it reuses with Pliron's `irbuild::cloning::clone_operation` and asks
  `mojito_ir::read_only_memory::promotable`
  which constant to make a global. `inline_cost::inline_cost` is the
  inliners' price of a `kgen.func`, once elaborated, and of a
  `kgen.generator`, before elaboration, upstream's `getNumOperations` as
  calibrated against the pin for each form;
  both ask `mojito_ir::inline_cost` (the price constants,
  `AUTOMATIC_INLINE_SIZE_BOUND`, `INLINE_SIZE_BOUND`, `constant_key`,
  `struct_create_cost`, `owned_temporary_cost`, `exits_cost`,
  `returns_value`, the `comptime assert` predicates `open_condition`,
  `closed_condition`, and `verifier_assert`, the type predicates, and a
  fresh splice's record and price: `fresh_surcharge`,
  `fresh_splice` over `SpliceFacts`, and `SymbolicReads::rebinds`,
  beside `FreshSplice::filter_map_registers`,
  which reads a callee's records in its caller) and
  read a call's owned operands by position through
  `mojito_ir::call_bindings::{owned_operand_positions,
  owned_signature_operand_positions, owned_method_operand_positions,
  owned_witness_operand_positions}`, a package callee's by the
  declarations beside the program's own, and a generator's call through a
  witness or a method by the last two. A generator
  is priced with its fresh splices' records (`inline_cost::fresh_splice`,
  `SplicedCallee`), whose op walks (`pointer_traffic`, `result_uses`,
  `terminator_reads`, `untouched_slots`, `register_results`, and the
  binder walk `Pricing::symbolic_reads`) restate MIR's over blocks.
  `automatic_inline::{AutomaticInlinePass, AUTOMATIC_INLINE_PIPELINE}` is
  upstream's `AutomaticInline` over the module's `kgen.func` ops, at an
  optimization level (`AutomaticInlinePass::at_level`), keeping the
  exports its registration passes it (`AutomaticInlinePass::exporting`)
  when it erases each function its walk left dead: registered as
  `automatic-inline` at the optimizing level and as `always-inline` at 0,
  where its threshold admits always-inline callees alone, its graph follows
  only their calls, and it nests no pipeline; its
  private `CallGraph` is `CallGraphBase` (a `kgen.call`, a function
  constant, and a `mojito.closure_make` are edges), walked bottom-up by
  `mojito_ir::call_order::bottom_up` as MIR's call-graph passes walk
  theirs, and each admitted callsite is spliced by
  `inlining_utils::{inline_region, fold_trivial_loop, InlinedScope}`,
  upstream's `inlineRegion` and `foldTrivialLoop` over any callee, nested
  regions, early returns, and raises included (MIR's raise rule: the
  call's error region taken in place, else the flag carried; the error
  region a splice erases is `InlinedScope::erased`, which the walk skips),
  in `inlining_utils::Splicing::Elaborated` mode, where `inline-parametric`
  splices in `Splicing::Generator` mode (an initializer's `out self`
  passed by value bound to a fresh allocation loaded past the scope, and
  the clones numbered past MIR's register count), and
  `inlining_utils::record_lowered_callees` records what both leave a caller
  calling,
  which bind a callee's entry through
  `mojito_ir::splice::{entry_bindings, caller_instances,
  CallerInstances, stored_ty}`, the rules MIR's splice reads, name each
  clone from `rewriter::named_register_bound` (a cloned `lit.try`'s slots in
  a module for the lowering from `rewriter::any_register_bound`, read
  once per caller and moved past each splice's clones), relocate
  it by `location::inlined_location`, and convert a pointer by
  `import::pointer_conversion`, the import's choice. The canonicalizer's
  patterns over region ops are lists a private `canonicalize::regions` walks:
  `hlcf::canonicalizers` (upstream's `HLCFOpsCanonicalizers.cpp`),
  `lit::canonicalizers` (`lit.try`'s), and `canonicalize::patterns` (the ones
  upstream's `Canonicalizer.cpp` adds), each a `rewriter::Pattern` over the
  private `rewriter::PatternRewriter`. `fold::{FoldInterface, Canonicalize,
  FoldResult, FoldAdaptor, fold, materialize_constant}` is an op's own fold
  and rewrite, over the rules MIR's instructions also ask
  (`mojito_ir::fold`), and `kgen::constant::resolve_source_loc` the
  constants a `kgen.source_loc` no fold resolved converts to.
  `hlcf::interfaces::is_branch_input` answers whether a control-flow edge
  carries a value, and `hlcf::interfaces::alike_along_edge` whether two
  types are one along an edge (identity once origins are erased, upstream's
  `verifyTypesAlongEdge` over the types `LowerLIT` leaves), which both the
  verifier and `canonicalize`'s held folds ask. `hlcf::ops::enclosing_function` finds the generator or
  `kgen.func` a return sits in, and `inventory::{Shadow,
  shadow_refusal}` words a refusal for the shadow it is in. A body's structured regions are
  `hlcf::ops` (`IfOp`, `LoopOp`, `MatchOp`, `ComptimeIfOp`,
  `ComptimeForOp` with its `ComptimeForSequence`, and the terminators
  `YieldOp`, `IfElifCondYieldOp`, `BreakOp`, `ContinueOp`, `MatchNextOp`,
  `MatchCompleteOp`, `ComptimeYieldOp`, `ComptimeForBreakOp`,
  `ComptimeForContinueOp`, `ReturnOp`, `UnreachableOp`; `loop_label`,
  `loop_label_name`, `is_condition`) and `lit::ops` (`TryOp`,
  `TryYieldOp`, `TryRaiseOp`, `ErrorReturnOp`; `try_label`,
  `try_label_name`), checked by
  `hlcf::interfaces::{ControlFlowNode, ControlFlowTerminator,
  ReturnLikeInterface, ControlFlowTarget, verify_control_flow,
  alike_along_edge, parent_node}` (upstream's `HLCFInterfaces`; `entry_targets` and
  `branch_targets` take the constants the operands hold, and
  `insert_variants` and `insert_argument_to_region` add what `mem-2-reg`
  carries along an edge), whose edges `hlcf::cfg::CfgAnalysis` (upstream's
  `CFGAnalysis`) lists, and resolved per root by
  `hlcf::control_flow_tree::ControlFlowTree` (upstream's
  `ControlFlowTree` analysis), which
  `kgen::ops::FunctionLikeInterface` (upstream's `KGEN::FunctionLike`)
  runs on each generator. `kgen::constant::{import_const, export_const,
  constant_bool}` maps a compile-time test's `Const` to and from its
  `kgen.param_expr`; a body's constants are
  `kgen::constant::{ParamConstantOp, IsRunInComptimeInterpreterOp,
  SourceLocOp}` (`kgen.param_constant`,
  `kgen.is_run_in_comptime_interpreter`, `kgen.source_loc`), whose
  `Constant`/`ConstantAttr` value `import_constant` and `export_constant`
  map to and from a `Const` (a `kgen.param_expr` or
  `interp::UninitMemAttr`, `#interp.uninitmem`), and
  `mojito::constant::{StoreToMemOp, LiteralMaterializeOp, ConstFormAttr,
  SourceSitesAttr}` hold the `store_to_mem` and `literal.materialize`
  gaps, the form a constant's value alone does not say (with a
  compile-time string list's meta-type where its value is typed at the
  `Array` it materializes as, `PayloadConstForm::NameList`), and a source
  location's call sites (`ATTR_KEY_MOJITO_SOURCE_SITES`), and, in a module
  imported for the lowering, a `kgen.call`'s own site, which its splice
  gives a `kgen.source_loc` of the callee (`ATTR_KEY_MOJITO_CALL_SITE`); and `kgen::param::ParamDeclAttr` is
  `#kgen.param.decl`. `kgen::decl::{import_declaration,
  export_declaration}` maps a `FunctionDeclaration` to and from its
  generator's signature (`funcTypeGenerator`, `inlineLevel`) and the
  `mojito.fn_decl` gap; `kgen::pog::{ArgDefaultPayload,
  import_arg_default, export_arg_default}` holds an argument default and
  `ConstraintOwner` a function-level `where` clause.
  `lit::structs::{StructDeclOp, StructFieldOp, AliasDeclOp,
  TypeConventionAttr, import_struct, export_struct, export_struct_type}`
  maps a `StructDeclaration` to and from its `lit.struct_decl`
  (`export_struct_type` the part a value of it needs), whose
  conformance tables are `kgen::conformance::{ConformanceOp, WitnessOp}`.
  `lit::traits::{TraitDeclOp, FnOp, import_trait, export_trait}` maps a
  `TraitDeclaration` to and from its `lit.trait_decl`, its parents a
  `kgen::conformance::TraitSymbolsAttr` and each requirement a bodiless
  `lit.fn` over the signature `kgen::decl` builds.
  A body's calls are `kgen::call::{CallOp, CallIndirectOp}` (`kgen.call`,
  `kgen.call_indirect`), the first naming its callee by
  `kgen::call::FuncSymbolAttr` (`kgen.func_symbol`, typed by the callee's
  declared `!kgen.generator`), `kgen::call::CallParamOp`
  (`kgen.call_param`), naming the requirement it calls by
  `kgen::call::GetWitnessAttr` (`kgen.get_witness`, typed by the
  requirement's `!kgen.generator`, which `lit::traits::requirement_declaration`
  signs), and `mojito::call::CallMethodOp` (`mojito.call_method`), any
  of the four carrying `mojito::call::CapturesAttr` (`mojito_captures`,
  `mojito::call::{captures, set_captures}`) when it records
  captured-owner accesses, each root slot a trailing operand
  (`CallOperands::captures`); `kgen::call::CallOpInterface` is upstream's
  `KGEN_CallOpInterface`, `kgen::call::RaiseEdgeInterface` splits a
  call's operands (`CallOperands`) and ports MIR's `verify_error_region`,
  and `kgen::call::verify_symbol_uses`, which `round_trip` runs after the
  op verifiers, checks each `kgen.call`'s callee against the module's
  generators or, for a symbol the module does not define, the declaration
  of the package `kgen::module::linked_package` resolves through the
  round trip's `Packages`, else through the packages the context has
  loaded (`kgen::module::{load_package, loaded_package}`, which
  `GeneratorModule`'s build calls for the package a program links, and
  through which `TrivialTypes` and `ProgramGraph` read a package's
  struct declarations). `mojito::call::{CallAttr, CallIndirectAttr, CallParamAttr, MethodCallAttr,
  PayloadParamArg, import_param_args, export_param_args}` hold what a call
  keeps beyond upstream's slots.
  A body's memory ops are `pop::memory::{StackAllocationOp,
  StackAllocLifetimeStartOp, StackAllocLifetimeEndOp, LoadOp, StoreOp,
  ArrayGepOp, PointerBitcastOp, GlobalConstantOp}` (`pop.stack_allocation`,
  whose variable name rides a `Location::Named`,
  `pop.stack_alloc_lifetime_start`, `pop.stack_alloc_lifetime_end`,
  `pop.load`, `pop.store`, `pop.array_gep`, `pop.pointer_bitcast`,
  `pop.global_constant`, its `value` a `kgen::constant::Constant` at the
  result's element, with the address helpers
  `address_element`, `pointer_struct`, and `accessible_as`),
  `kgen::memory::{StructGepOp, GepIndex}` (`kgen.struct_gep`, its index
  known or a `kgen.param_expr`, set and read through `set_gep_index` and
  `gep_index`), `lit::pointer::{RefToPointerOp,
  is_reference_pointer}` (`lit.ref_to_pointer`), and the
  `mojito::memory::PointerConvertOp` gap; each names its MIR core row and declares
  that row's effects through `effects::MemoryEffectsInterface`.
  A body's variant ops are `pop::variant::{VariantBitcastOp,
  VariantDiscrGepOp}` (`pop.variant_bitcast`, its index a `GepIndex`, and
  `pop.variant_discr_gep`), `kgen::variant::{VariantCreateOp,
  VariantIsOp, VariantGetOp}` (`kgen.variant_create`, `kgen.variant_is`,
  `kgen.variant_get`, checked by `verify_selected` and `selected`), and the
  `mojito::variant::{VariantTagOp, VariantTakeOp, VariantCopyOp}` gaps
  (`variant.tag`, R1408; `variant.take` and `variant.copy`, R3206), a
  construction's or a copy's member the `mojito_constructor` key
  (`mojito::variant::{constructor, set_constructor,
  constructor_effects}`), a symbol use `kgen::call::verify_symbol_uses`
  checks. Each declares its core row's effects, crossing through
  `import_variant_instruction` and `BodyExport::variant_instruction`.
  A body's array ops are `pop::array::{ArrayCreateOp, ArrayRepeatOp,
  ArrayGetOp, ArrayReplaceOp}` (`pop.array_create`, `pop.array_repeat`,
  `pop.array_get`, `pop.array_replace`), each declaring its core row's
  effects; a read's or a replace's index is checked as a
  `kgen.struct_extract`'s (`kgen::aggregate::index_value`).
  A body's SIMD ops are `pop::simd::{SplatOp, CastOp, BitcastOp,
  ShuffleOp, SimdSelectOp, ExtractElementOp, InsertElementOp, ReduceAndOp,
  ReduceOrOp}` (`pop.simd_splat`, `pop.cast`, `pop.bitcast`,
  `pop.simd_shuffle`, `pop.simd_select`, `pop.simd_extractelement`,
  `pop.simd_insertelement`, `pop.simd_reduce_and`, `pop.simd_reduce_or`),
  each declaring its core row's effects; a shuffle's mask crosses through
  `pop::simd::{import_mask, export_mask}`.
  A body's atomics are `pop::atomic::{AtomicRmwOp, AtomicCmpxchgOp,
  FenceOp}` (`pop.atomic_rmw`, `pop.atomic_cmpxchg`, `pop.fence`) and a
  `pop.load` or `pop.store` carrying an ordering
  (`pop::atomic::{is_atomic_access, verify_access_ordering}`), each
  ordering a `pop::atomic::Ordering` (a closed `AtomicOrderingAttr`,
  `#pop.atomic_ordering`, or a template's constant) and an rmw's
  combination an `AtomicBinOpAttr` (`#pop.bin_op`); its external and
  intrinsic calls are `pop::call::{ExternalCallOp, CallLlvmIntrinsicOp}`
  (`pop.external_call`, `pop.call_llvm_intrinsic`); one that yields
  nothing has no result, as MIR's instruction has no destination. The
  attribute constants' form gaps are `mojito::foreign`'s keys; each op
  declares its core row's effects (`effects::core_effects` answers an
  atomic load's or store's).
  A body's compile-time ops are `kgen::comptime::{RebindOp,
  ParamAssertOp, import_assertion}` (`kgen.rebind`, `kgen.param_assert`)
  and the `mojito::construct::{TypeConstructOp, TypeConstructExprOp,
  TypeConstructAttr}` gaps (`mojito.type_construct`,
  `mojito.type_construct_expr`).
  A body's aggregate ops are `kgen::aggregate::{StructCreateOp,
  StructExtractOp, StructConcatOp, StructLoadIndirectOp, LiteralStruct,
  literal_struct}` (`kgen.struct_create`, `kgen.struct_extract`,
  `kgen.struct_concat`, `kgen.struct_load_indirect`) and the
  `mojito::aggregate::{FieldGetOp, ClosureMakeOp}` gaps
  (`mojito.field_get`, `mojito.closure_make`); a closure's function is a
  symbol use `kgen::call::verify_symbol_uses` checks, and a nominal
  creation's fields are checked against its `lit.struct_decl`, or else
  its linked package's struct declaration, by
  `kgen::aggregate::verify_struct_creations`, which it runs, resolving
  the declaration through MIR's `struct_instance_in`.
  A body's scalar ops are `pop::scalar` (the lane ops `AddOp` through
  `TruncOp`, `CmpOp` with `CmpPredAttr`, `SelectOp`, `CastToBuiltinOp`,
  `CastFromBuiltinOp`, `StringSizeOp`, `StringAddressOp`,
  `DTypeToUi8Op`, `DTypeFromUi8Op`, `PointerToIndexOp`, `OffsetOp`; the
  `ScalarEffects` interface and the `fastmath`/`set_fastmath`,
  `simd_lanes`, `builtin_of`, and `index_scalar` helpers), MLIR's `index`
  dialect in `index` (`AddOp`, `SubOp`, `MulOp`, `DivSOp`, `AndOp`,
  `ShrSOp`, `CmpOp` with `CmpPredicateAttr`), and the
  `mojito::scalar::{NotOp, OperatorCallOp, OperatorCallAttr,
  ScalarTruthOp}` gaps (`mojito.not`, `mojito.operator_call`, and
  `mojito.scalar_truth`, a scalar's truthiness test before `lower-lit`).
  A body's copies, moves, and register drops are the
  `mojito::lifecycle::{ValueCopyOp, ValueMoveOp, DropRegOp}` gaps
  (`mojito.value_copy`, `mojito.value_move`, `mojito.drop_reg`). Before
  `lower-lit` each names the member MIR's site names, a copy's or move's
  as `mojito_constructor` and a death's as `mojito_destructor`
  (`mojito::lifecycle::destructor`), each a symbol use
  `kgen::call::verify_symbol_uses` checks (`kgen::call::callee_symbol`);
  one in a lowered body (`mojito::lifecycle::in_lowered_body`, MIR's
  `MirFunction::is_lowered_only`) names none (`verify_unnamed`), as drop
  elaboration calls each named site. A body holds no subscript: MIR
  lowering names each as its accessor's call
  (`mir::call_subscript_accessors`), and the import refuses one
  (`inventory::Family::Rewritten`).
  A generator body keeping its variable slots, before `lower-memory`,
  crosses only through `import::import_parametric_program` and
  `round_trip::round_trip_parametric` (`inventory::Shadow::Parametric`;
  `import::keeps_slots`, `declare_slots`), as
  `lit::var::{VarDeclOp, RefLoadOp, LoadConsumeOp, RefStoreOp,
  RefStructGerOp}` (`lit.var_decl`, `lit.ref_load`, `lit.load_consume`,
  `lit.ref_store`, `lit.ref_struct_ger`), which carry the form each is
  (`lit::var::Access`) and declare their form's core-row effects
  (`RefLoadOp::effects`, `LoadConsumeOp::effects`, `RefStoreOp::effects`,
  read by `effects::op_effects`; `VarDeclareOp` and `RefMakeOp` through
  `effects::MemoryEffectsInterface`; `mojito_mir::mir::core::var_use_effects`),
  and the `mojito::slot::{VarDeclareOp,
  RefProjectOp, StorageGetOp}` gaps (`mojito.var_declare`,
  `mojito.ref_project`, `mojito.storage_get`); its parameter slots are the
  generator's `mojito::slot::SlotsAttr`, a slot's type
  `mojito::slot::slot_type`, and `tuple.make` a `kgen.struct_create`
  carrying `mojito::slot::TupleMakeAttr`. Its references and loans
  (`import::import_reference_instruction`, `BodyExport::reference_instruction`)
  are `lit::var::{RefLoadOp, RefStoreOp}` carrying no access for
  `ref.read` and `ref.write`, `lit::ownership::OwnershipUseOp`
  (`lit.ownership_use`) for `lifetime.keep_alive`,
  `lit::pack::{RefPackCreateOp, RefPackConcatOp}` (`lit.ref_pack_create`,
  `lit.ref_pack_concat`), the `mojito::slot::RefMakeOp` gap
  (`mojito.ref_make`, over a place's reference,
  `mojito::slot::is_place_reference`), and the
  `mojito::loan::{LoansEstablishOp, InteriorsInvalidateOp}` gaps
  (`mojito.loans_establish`, `mojito.interiors_invalidate`, carrying
  `LoansAttr` and `InvalidateAttr`, each slot they name an operand). Its
  destructions and ownership markers, before and after drop elaboration
  (`import::import_ownership_instruction`,
  `BodyExport::ownership_instruction`), are
  `lit::ownership::{MarkInitializedOp, MarkDestroyedOp}`
  (`lit.ownership_mark_initialized`, `lit.ownership_mark_destroyed`, over
  a place's reference carrying its `mojito::slot::PlaceAttr`
  (`mojito::slot::carried_place`), the latter of a slot carrying none for
  `consume.var`), and the `mojito::lifecycle::{DestroyOp, PointerTakeOp,
  PointerDestroyOp}` gaps (`mojito.destroy` for `drop.var` and
  `drop.place`, `mojito.pointer_take`, `mojito.pointer_destroy`, carrying
  their element as `mojito_element`).
  The `mojito` module holds the body, declaration, struct, trait, and
  region gaps (`BodyAttr`, `FnDeclAttr`, `StructDeclAttr`, `ConditionsAttr`,
  `TraitFnAttr`,
  `SpanAttr`, `UniquedLocAttr`, `TryErrorSlotsAttr`,
  `ATTR_KEY_MOJITO_NEXT_VALUE`), `location::{span_location, location_span,
  arguments_location, argument_spans}` maps MIR spans to and from
  locations, `location::{LocationUniquer, uniqued, uniqued_copy}` holds
  each location of the lowering's import once in the context,
  `inventory::{instruction_family, terminator_family, Family,
  DIALECT_OPS, instruction_refusal, terminator_refusal}` is the closed
  registry, every form `lit_lowered_mir`'s own bodies hold registered and
  the rest refused by name, `inventory::registered_part` cuts a body to
  the forms with ops, `round_trip::{round_trip, round_trip_concrete,
  RoundTrip, RoundTripError}` is decision 6's driver, and `print::module_text`
  prints a program's verified module, its given names erased, behind
  `mojito emit-dialect` (`src/main.rs` `stage_emit_dialect`).
  `mojito::cast::UnrealizedConversionCastOp`
  (`mojito.unrealized_conversion_cast`) is MLIR's builtin cast, the gap
  step 3's split lowering passes need, and
  `reconcile_unrealized_casts::{ReconcileUnrealizedCastsPass,
  reconcile_unrealized_casts, PASS_NAME}` is MLIR's
  `reconcile-unrealized-casts`, a Pliron `Pass` that refuses a surviving
  cast by name (`docs/notes/dialect-lowering.md`, decision 5).
  `dialect_legality::{DialectLegality, AttrContainer, DialectLegalityErr,
  check_dialect_legality, LegalityCheckPass}` ports pliron#337's legality
  check until a release carries it (R3199), and
  `export::{export_type_declarations, export_function_declaration}` read a
  concrete module's struct and trait declarations, and one function's, for
  the lowering. Every export goes through a `types::ExportContext`: the
  `ParamContext` its expressions rebuild in, and each type and expression
  already exported from the one Pliron context it serves.
  `mojito-pliron`'s `kgen_to_llvm` is the lowering through
  the dialects, the only native lowering (`docs/notes/dialect-lowering.md`): `lower_to_llvm` runs the
  pipeline over a concrete module; `finish_staged` places the
  elaborator's module for the lowering
  (`lowering_detail::place_for_lowering`) and runs the final passes over
  its `kgen.func` ops through `mojito-dialect`'s
  `transforms::finish::{finish_concrete, FinishPlan, FinishError, Timed,
  timed, run_named}`, which the VM's `run` shares
  (`run_named` runs a fragment's interpreter passes), ending the
  optimizing pipeline with `mojito_dialect::transforms::translation_check::
  {TranslationCheckPass, PASS_NAME, Untranslatable}`, the
  `llvm_translation_findings` of the module, whose `Untranslatable` the
  lowering's `refusal` reads as `PlironErrorKind::Instantiation`;
  `lower_native` lowers the module `finish_staged` leaves. `mojito_pliron::lower_staged_to_llvm`,
  the half of `mojito_pliron::compile_staged` before the cleanup passes
  (`LoweredModule`), runs both, as its two
  steps `finish_staged_program` and `lower_finished_to_llvm`, exporting
  every entry but the `main` and `__toplevel__` the executable wrapper
  calls, and `tests/heavy/dialect_path.rs` runs the parity manifest's
  fixtures through it, under the `DIALECT_RUNS` ratchet, the
  `REFUSALS` causes, and the `DIVERGENCES` fixtures, each owned by an
  open entry; `lower_kgen_to_llvm::{LowerKgenToLlvmPass,
  PASS_NAME}` is upstream's `lower-kgen-to-llvm`,
  `lower_global_pop_to_llvm::{LowerGlobalPopToLlvmPass, PASS_NAME}` its
  `lower-global-pop-to-llvm`, which lowers `pop.global_constant` and the
  pointer and aggregate `kgen.param_constant` ops from interned globals
  (`lower::{string_global, image_global, StaticImage}`, `store_image`),
  over `constants::{ConstantData, lowers_to_data,
  is_constant, materialized, scalar_constant}`, which read a constant op's
  closed value and materialize it by `mojito_native_core::materialize`,
  and `pop.external_call` as a C call of its libc callee, over
  `lower::{c_function_type, c_result_signed}`
  (`lower_global_pop_to_llvm/externs.rs`), declaring each callee once in
  the module by `llvm_lowering_utils::declare_function`, with `mjrt_trap`
  when a check the next pass writes calls it (`lower_pop_to_llvm::traps`),
  and then, as one group `on_each_function` nests on each `llvm.func`,
  `lower_pop_to_llvm::{LowerPopToLlvmPass, PASS_NAME}` its
  `lower-pop-to-llvm`, which lowers the scalar and zero-sized constants,
  the scalar `pop` ops, the `index`
  ops, and `mojito.not` by the `lower::ScalarTy` of their operands
  (`lower_pop_to_llvm/arith.rs`), trapping a zero
  divisor by a `mojito.trap_if`, and the memory,
  address, and `pop.array` ops (`lower_pop_to_llvm/memory.rs`), and the
  `pop.simd` ops, `pop.bitcast`, and the lane ops over multi-lane lanes
  as LLVM vectors loaded from and stored to the
  values' storage (`lower_pop_to_llvm/simd.rs`, beside
  `pop.call_llvm_intrinsic`, by `lower_llvm_intrinsic`),
  the atomic ops as LLVM's atomics, over
  `lower::{closed_ordering, sync_scope, llvm_ordering, rmw_kind,
  scalar_bytes, atomic_element}` (`lower_pop_to_llvm/atomics.rs`); every
  pass loads and stores a value
  through an address by `llvm_lowering_utils::{load_value, store_value}`,
  which copy it by `llvm_lowering_utils::copy_value` (a multi-lane SIMD value by
  `lower::multi_lane_simd` one vector load and store), and
  `lower_control_flow::{LowerControlFlowPass, PASS_NAME}` its
  `lower-control-flow`, which lowers the structured region ops and
  `lit.try` to blocks and branches by `hlcf::control_flow_tree`, copying
  an aggregate along each edge, and
  then each `mojito.trap_if` (`mojito::trap::TrapIfOp`) to a branch into
  the function's one block for its category (`lower_traps`), and
  `reconcile-unrealized-casts`.
  `lowering_detail::place_for_lowering` gives each op its source
  location, and
  `debug_info_to_llvm::{DebugInfoToLlvmPass, PASS_NAME}`, upstream's
  `convert-debuginfo-to-llvm`, run last, turns it into the location the debug information comes
  from.
  `guard_pointer_offsets::{GuardPointerOffsetsPass, PASS_NAME}`, run
  first, checks each address a `pop.offset` derives by
  `mjrt_pointer_status` before its first access. They
  share one `type_converter::{TypeConverter, is_empty, is_llvm_type}`,
  which `lower_to_llvm` builds from the module's struct and trait
  declarations before the first pass, and the builders of `llvm_lowering_utils` (upstream's
  `LLVMLoweringUtils`: `insert`, `cast`, `pointer`, `integer`,
  `byte_offset`, `entry_storage`, `mem_copy`, `load_value`,
  `store_value`, `entry_block`, `yielding_block`, `enclosing_function`,
  `symbol_name`, `runtime_type`, `declare_runtime`), and one
  `thunks::Thunks`, the native signature `lower-kgen-to-llvm` records for
  each function and the `invoke` thunks the passes intern by
  `lower::thunk_function`;
  `lower::lane_suffix` names an intrinsic's lane;
  `legality::LlvmLegality` is the check of the finished module, and
  `legality::LeftoverOpFirst` has a refusing pass name the op no pass
  converted. Its signatures come from `lower::native_signature`,
  which `declare_function` shares, fed by
  `mir::{Signature::param_ty_with, parameter_bindings_of,
  address_parameters_of}`. Its calls (`lower_kgen_to_llvm/calls.rs`)
  convert `kgen.call` by the callee's signature and `kgen.call_indirect`
  by `lower::contract_abi`, the callable-value ABI; `tests/dialect_lowering_test.rs` pins
  it on whole programs. Its returns: an aggregate result
  copied into the sret pointer, a raising function's ok payload and tag
  written into its outcome, and `lit.error_return` copying the error
  slot, the value `mojito.body` names (found by
  `export::value_register`), into the outcome under the error tag. A
  fieldless typed error's slot (`StopIteration`) holds no `MjError`: its
  error return writes the static message `Name()` over a `mjstr_<n>`
  global (`lower::string_global`), and a raise edge into it releases the outcome's `MjError` by
  the drop glue of `lower_kgen_to_llvm/drops.rs`. Its struct ops and
  the `mojito.field_get` and `mojito.closure_make` gaps
  (`lower_kgen_to_llvm/aggregates.rs`) check a closure's target by
  `lower::contract_target_disagreement`. Its `kgen` variant ops
  and the `mojito.variant_tag`, `mojito.variant_take`, and
  `mojito.variant_copy` gaps (`lower_kgen_to_llvm/variants.rs`) move or copy a payload by the
  `__moveinit__` or `__copyinit__` it names when the module defines it;
  `pop.variant_bitcast` is the payload's address
  (`lower_pop_to_llvm/memory.rs`).
  `llvm_lowering_utils::trap_if` writes the `mojito.trap_if` each pass
  checks by;
  `llvm_lowering_utils::cast` finds the value an operand was cast from, as
  MLIR's `ConversionValueMapping` does, or its cast to the type, before it
  writes one where the value is defined;
  `llvm_lowering_utils::{replace_converted, replace_uses}` give a converted
  value to its readers, cast back only for those yet to convert that
  `operand_reads::reads_uncast` says need it, by how much of an operand's
  type each op's lowering reads, and
  `erase_converted` erases a converted op with each cast it read last; and
  `type_converter::TypeConverter` caches each type it converts, each MIR
  type it lowers (`lower_mir`), and each struct's fields
  (`struct_fields`, a `StructFields`).
  `measure::{shadow, ShadowRun, summarize, summary_tsv, Comparison, SHADOW,
  Sample, Spread, Row, Verdict, TIME_LIMIT, MEMORY_LIMIT}` times what the shadow adds per
  compile (import, verify, `operation_hash`, and `export::export_items`,
  which hands back one module item at a time, `export_program` collecting
  them) and applies the budgets steps 2 and 3 share to a `Comparison`:
  a compile with the shadow against one without.
  `examples/pliron_dialect.rs` and `scripts/bench-pliron-dialect`
  are its harness (`docs/notes/hlcf-dialect.md` and
  `docs/notes/dialect-lowering.md`, §Measurement).
  `CompiledProgram::source_point` places a span for the locations.
  The `dialect` track of `docs/roadmap.md` stages the corpus sweep;
  `examples/dialect_census.rs --params --types --decls --round-trip`
  round-trips the corpus's parameter expressions, types, declarations,
  body headers, and programs through them, `--concrete` round-trips
  each lowered concrete program, `--regions` checks every
  region edge's types by the edge rule
  (`hlcf::interfaces::alike_along_edge`), `--calls` round-trips every body's
  registered part, and `tests/dialect_test.rs` pins the whole-program
  round trip.
- `machine/` owns the register VM, `backend::VmBackend`
  (`docs/vm-memory-plan.md`): the elaborator's finished `kgen.func` ops
  over an emulated byte address space at the native layout, for programs and compile-time applications
  alike. `runtime.rs` holds its vocabulary (`RuntimeError`, the
  `UNINIT_READ` trap, `ExactNum`/`literal_of`, `integer_dtype_bits`, and
  the host text `strerror_text`/`float_display`), and `crossing.rs` what
  compile-time evaluation shares (`CTFE_FUEL`, `literal_vm_to_ct`,
  `is_nominal_tuple`). `machine/memory.rs`
  owns `AddressSpace`, the allocation table (an address is
  `allocation_id << 32 | byte_offset`, id 0 null, ids never reused; each
  allocation its bytes, a per-byte init mask, an `AllocationKind`
  (`Stack`, `Heap`, `Constant`, `Comptime`, `Code`; `Constant` and `Code`
  read-only, `AddressSpace::constant` writing a `Constant` once), and a
  liveness flag) and `Held`,
  a value's bytes with their init mask, which an aggregate load, a store,
  a call operand, a result, and a region transfer carry.
  `machine/registers.rs` owns `Block`, a frame's register block: its bytes
  and per-byte init mask, which only an op whose result may hold no value
  in some byte writes.
  `machine/load.rs` owns `LoadedProgram`/`LoadedFunction`, upstream's
  `FunctionIRBytecode`: each register's `Slot` in the frame's register
  block (by `LayoutCx`), each `pop.stack_allocation`'s and each
  by-address parameter's storage offset in the frame's one stack
  allocation (`FrameLayout`), each function's parameter `Binding`s
  (`mir::parameter_bindings`: by value, by address per
  `mir::address_parameters_of`, or an initializer's `out self`) and entry
  registers (`Param`), each call's
  callee index and `Operand`s, each field's, element's, and payload's
  byte offset (an aggregate op loading as `Op::Assemble`, `Replace`,
  `Extract`, or a `Variant*` op, and a constructor a `value.copy`,
  `variant.make`, or `variant.copy` names as a `Call` writing the
  `Variant`'s tag first), and each op decoded to an `Op`, in program
  order, with an op the engine does not run loading as
  `Op::Unsupported("vm: <op>…")`. The VM runs concrete `kgen.func` ops, which hold no slot or
  place. Each op kind has one decoder over registers
  (`Loader::decode_const`, `decode_call`, `decode_load`, `decode_pop`,
  `decode_make_variant`, …), which `machine/dialect.rs`'s `try_decode_op` dispatches to over a `kgen.func`'s op
  (`LoadedProgram::load_module`, upstream's `FunctionIRBytecode::compile`):
  a value is the register its name `r<N>` gives it, its type the MIR type
  its dialect type exports to, and the frame and bindings come from
  `Loader::frame` and `entry_parameter_bindings_of` over the declaration
  read at its op and its entry block: each parameter as the callee's entry block
  takes it, before `lower-arg-conventions` and after. `operand_form`
  (`machine/load.rs`) decides how `decode_call` and `VmBackend::indirect`
  bind each operand against that entry. The loader lays out the function's blocks
  (`LoadedFunction::{blocks, place_block}`, a `LoadedBlock` each: its first
  op, its length, and its `Term`, the VM's own terminator, a compile-time
  one loading as `Term::Unsupported`) and its region ops: a region op the
  cursor runs (`hlcf.if`, `hlcf.loop`, `hlcf.match`, `lit.try`) loads as
  `Op::Region(RegionOp)`, naming each region's block and arguments
  (`dialect.rs`'s `region_op`), its regions laid out after its block in MIR's order
  (`cursor_regions`, a `lit.try`'s stub `else` left out), and
  `dialect.rs`'s `decode_terminator` reads each terminator as `export`
  does. A `kgen.source_loc` loads as the point `SourceLocOp::reported`
  gives, as the lowering materializes it (`lower_kgen_to_llvm.rs`'s
  `convert_source_loc`). A SIMD op or an LLVM
  intrinsic call goes through `vector.rs`'s shared decoders
  (`decode_splat`, `decode_shuffle`, `decode_intrinsic`, …).
  `LoadedProgram` owns the program's declarations and each
  `LoadedFunction` its name and parameter count, so the engine, the
  compile-time evaluation, and the freezer read no MIR once a program is
  loaded.
  `VmBackend::load_fragment` (`Backend::load_fragment`) loads a
  fragment module's `kgen.func` ops into a `ConcreteProgram`, each
  `kgen.source_loc` the placeholder (`SourceLocations::Placeholder`).
  `VmBackend::run_module` (`Backend::run_module`) loads a finished
  concrete module's `kgen.func` ops and runs them through `run_loaded`, the entries found by the instances the
  elaborator mapped them to. `machine/access.rs` runs the memory ops
  (`pop.stack_allocation`, `pop.load`/`pop.store` as `Op::Load`/
  `Op::Store`, the GEPs `Loader::{decode_struct_gep,
  decode_variant_bitcast, gep}` decode to `Op::Gep`,
  `store_to_mem`, `pop.offset`/`array.gep`, `atomic`, and
  `mjrt_alloc`/`mjrt_free`) over the address space; each
  `pop.stack_allocation` op owns storage in its frame
  (`Loader::allocation_sites`, `FrameLayout`), reused each time it runs.
  `machine/lanes.rs` owns `Shape`, a lane register's bytes read into and
  written from the shared evaluators' `Lane`s. `machine/mod.rs` owns the
  frames, the driver (`VmBackend::drive`, stepping each frame's
  `RegionCursor`, a call a pushed frame bound by its operands), and
  `execute`, which runs `const`, `binary`, `unary`, `pop`, and `select`
  through `mojito_types::mlir`'s lane evaluators, and the aggregate ops
  over the register block, a tag's read trapping on a byte holding no
  value. `machine/vector.rs` decodes
  and runs (`vector::execute`) the lane ops:
  `simd.*` by lane through `splat_lane` and `cast_lane`, `simd.bitcast`
  as a copy of the operand's bits (a `bool` vector packing one bit per
  lane), `llvm.intrinsic` through `llvm_intrinsic::evaluate`, and
  `builtin.cast` as a byte copy.
  `machine/constants.rs` decodes a `const` the lane encoder does not
  cover through the materializer (`Op::Materialize`, an `Image` whose
  relocations `VmBackend::realize` resolves when it runs: a text
  interned once into a `Constant` allocation with a trailing NUL,
  `VmBackend::intern`; a function's `Code` address; fresh `Heap` or
  `Comptime` memory), `pop.string.size`/`pop.string.address` as the
  `MjStrDesc`'s `len`/`data` words, `pop.global_constant` as
  `Op::ConstantAddress` (`Loader::decode_global_constant`, a `Constant`
  allocation written on first run),
  and `closure.make` as `Op::MakeClosure` (`{invoke, env}`, `env` a
  per-frame `Stack` record of one address per captured place, freed with
  the frame). `call.indirect` is `Op::CallIndirect`, run by
  `VmBackend::indirect`: the callee is the function whose code
  `invoke` addresses, bound its `out self`, each `env` address, then each
  operand. `machine/host.rs` owns `Callee` and `Host`: `external_call`
  of the libc allowlist and of `mjrt_fmt_f64`/`mjrt_abort`
  (`Loader::decode_external`, checked against `rt_abi::RT_SYMBOLS` or
  `ffi::callee`), run over the address space by
  `VmBackend::external`, descriptors 1 and 2 appending to the
  captured output. `machine/mod.rs`'s `poisoned` is LLVM's poison rule:
  an op computing over a register byte that holds no value leaves its
  result holding none instead of running, while an integer division by
  one, an access through an undefined address, and an undefined heap or
  host operand trap; an extraction carries the mask. A call's raise edge
  loads as `load::Edge` and a raising function's error slot as
  `load::ErrorSlot`. On `lit.error_return`, `VmBackend::error_of`
  reads the slot. `VmBackend::raised` sets the caller's flag and
  writes its error slot, and `VmBackend::returned` clears the flag
  on a return. An error no call catches is `VmBackend::unhandled`'s
  `unhandled error:` report, an `Error`'s `String` read by
  `VmBackend::string_text` (`load::Report`). The `Error` message
  field's name is `runtime::ERROR_MESSAGE_FIELD`. `machine/comptime.rs` owns compile-time evaluation on the VM,
  upstream's `IREvaluator::evaluateApplyLike`: `VmBackend::evaluate`
  loads a `ConcreteProgram` fragment's MIR once
  (`ConcreteProgram::loaded`, a `LoadedFragment`), thaws each argument
  through the materializer (`thaw`; a by-address or `ref` argument into
  fresh `Comptime` memory), runs the call under fuel (`burn`, per frame,
  op, and transfer), and freezes the result from its typed bytes
  (`Freezer`, a struct named by its static type, a pointer walking the
  allocation it addresses, an erased pointee read at the type
  `record_held` recorded for its `mjrt_alloc` or `store_to_mem`).
  `gated` runs the ops whose meaning depends on evaluation
  (`is_run_in_comptime_interpreter`, and the atomics, intrinsics, and
  out-of-range float-to-integer casts the interpreter refuses). A
  register of a type with no native layout (`LoadedFunction::attributes`)
  holds its value in the frame's attribute table (`Op::Attribute`, a
  call's `attribute` destination), legal only under evaluation.
  `kgen.source_loc` loads as the materialized
  `unknown_source_location()`, and `literal.materialize` as the
  materialized literal. `Backend::compile_time` makes the elaborator's
  VM, and `Backend::evaluate` runs an application on it.
  A run keeps `__toplevel__`'s variables as the bytes its frame held when
  it returned (`VmBackend::capture`) and freezes them by name
  (`freeze_bindings`), the bindings the CLI's snippet dump and the
  evaluator tests read. `machine/load.rs`'s `Trace` marks each error slot
  holding an `Error` or `String`, the function's own and each `try`'s, so
  the test-only lifecycle log (`enable_lifecycle_log`/`lifecycle_log`)
  records a raise when a `var.store` writes one and a catch when a raise
  edge or a `try` slot takes one, the sequence Pliron's `mjrt_trace` lane
  compares against; `set_input_override` serves standard input from a
  buffer (`Host::set_input`).
- `machine/regions.rs` owns `RegionCursor`, a
  frame's position through the region ops it is inside, upstream's
  interpreter `pc`, each level holding its region's `BlockId` and the
  index of the instruction it is at: `enter` is each `RegionOp`'s
  `interpret`, `transfer` each `Term`'s (a region exit resolving
  by `RegionFrame::names`, `lit.try.yield` moving to
  `else` or past the `try`), and `catch` unwinds a `try.raise` naming a
  `mir::TryLabel` to that `try`'s handler the raise indexes
  (`RegionRef::TryHandler(index)`), the error already in its slot.
  It reads and binds registers through `RegisterFile` (whose `holds_true`
  fails on a condition holding no value), which the VM implements over its
  register block (`machine/mod.rs` `Registers`).
- The VM answers no call by name: a `call` names a program function, and
  concrete MIR holds no `call.method` and no subscript naming its
  accessor, which concrete verification enforces (`verify/concrete.rs`).
- A one-field struct declaring register-passability unconditionally is
  held as its field's value. On the VM that is the struct's native
  layout, one field at offset 0. Pliron's type translation holds it so
  too: `lower_ty` (`lower/types.rs`) classifies every type through
  `MirDeclarations::translated_type`, so every op of the dialect lowering
  that reads or builds one, and a closure-storage capture (`emit_thunk_body`,
  `lower/support.rs`), takes its field's value. An empty
  register-passable struct or tuple classifies as `LowerTy::ZeroSized`, and
  `LowerTy::has_slot` (`lower.rs`) is the one physical-slot rule every
  signature, thunk, entry binding, and call site applies: a by-value
  zero-sized parameter is none, a by-address one keeps its pointer.
- `comptime.rs` owns the staged entry points (`prepare` normalizes
  declarations without selecting or cloning, leaving each trait default in
  its trait, whose body the elaborator's trait arm elaborates as its
  trait's method's;
  `prepare_importing` prepares an importer's own statements beside the
  package's elaborated SIMD, `!kgen.type`, and `!kgen.string` aliases, reading no package declaration; `elaborate_prepared`
  (an importer's own statements, reading no package declaration) is the
  route the driver enters once per compilation, a package build's included; `elaborate` composes
  prepare → elaborate for the CLI's `check` and the phase tests). The
  elaborator evaluates nothing and resolves no type: it holds no evaluator,
  no compile-time environment, and no conformance oracle, as upstream
  evaluates parameter expressions only in its elaborator, after sema.
- `comptime/elab.rs` owns the walk (`block`, `elaborated_stmt`,
  `def_body`): every `comptime` declaration, `comptime if`, `comptime
  for`, and `comptime match` is kept as written for the check; a body's
  alias of an element of its own type pack (`comptime T = Ts[i]`,
  `pack_element_alias` over the packs `def_body` reads, `Self.`-qualified
  for a struct's) is spelled as that element in the statements after it
  and in kept conditions (`spell_aliases_in_conditions`), and a leading-dot
  `comptime` initializer is spelled at its annotated type
  (`contextual_comptime`). Nothing is cloned or specialized above the
  check.
- `comptime/pack_qualification.rs` owns upstream's spelling rule for a
  variadic struct's own pack (`qualify_struct_packs`, the first step of
  `prepare`): a member naming the pack bare reports
  `ComptimeError::UnqualifiedStructParam`, the header keeps the bare name,
  and the parser's qualified spread `Type::SelfParam("*Ts")` is folded onto
  the bare `Named("*Ts")` node every later fold expands. It walks members
  with `mojito_ast::visit` (`Visitor` + `walk_*`), the crate's read-only AST
  traversal with a scope hook for shadowing binders.
- `checker/comptime_requests.rs` owns the line every compile-time request
  is drawn by: `applies_callable`, over the `Checker` as its
  `CalleeOracle` (which answers a struct's unshadowed `Self` as a struct
  constructor, whose lifted function `binders_read` binds over the
  struct's binders), and
  `lifts_comptime_value`, which adds a collection display and a
  `Dict[...]`/`Set[...]` constructor call, module or local. A module
  constant's typing decides its lift through
  `Checker::lifts_module_constant` (`checker/comptime_validation.rs`),
  which both its declaration-phase binding (`bind_settled_constant`) and
  its statement (`requested_binding`) ask. The checker
  builds every other closed module constant with the one builder
  (`Checker::closed_module_constant`), folding it into `Checker.comptimes`
  or `Checker.module_values` (`Checker::module_constant_entry`, which reads `comptime_applied`,
  `comptimes`, `module_values`, then `comptime_literals`, and
  `Checker::module_constant_value`); a local
  binding of an application, or of a field chain of one, is read the same
  way (`Checker::local_comptime_application`). A closed local binding is
  bound to its parameter expression, a constant one through
  `Checker::closed_constant_expression`; `conforms_to(T, Tr)` is a `Bool`
  parameter value (`Checker::conformance_query`, closed for a closed
  type, a `Conforms` node `native::mono` decides per instance, with every
  other proposition of a parameter constant and the operators above it,
  through `ParamContext::answer_propositions` in
  `Specializer::param_constant`; a predicate alias read as a value binds
  every in-scope type binder, the enclosing struct's included, through
  `Checker::in_scope_type_binders`, and `Checker::constraint_proposition`
  states a type identity over an open binder as `ParamContext::identical`
  for the instance to decide); and a vector-annotated scalar is
  its splat (`Checker::splat_at_annotation` for a module constant, the
  materialized slot for a local, `lower_comptime_binding`). A crossing
  (`materialize[X]()`, `comptime(e)`) is the check's alone
  (`infer_template_materialize`, `infer_template_comptime`), which owns
  every crossing rejection (`Checker::reject_display_crossing`).
- No method or `def` is cloned, per call or per instance: a `comptime
  if`/`comptime for` over a method's own binders or its struct's stays in
  its template (`comptime/elab.rs:def_body`). Every generic `def` keeps its
  template at every call; a `DType`- or lane-keyed `def`, overloaded or
  not, is an ordinary generic `def`. An associated type its body names is
  solved below the waist, from `MirStructDeclaration.associated_types`, or
  for a parameterized member (`C.IteratorType[o]`) from
  `parameterized_associated_types` (`ParameterizedAssociatedType`,
  `AssociatedParameter` in `mojito-checked/src/declaration.rs`, a value
  parameter keyed by its binder, built by
  `ParameterizedMember::checked_fact`) (`declared_associated_type` over
  `struct_instance`, `native/mono/substitute.rs`, reading the row through
  `StructDeclaration::associated_member` / `AssociatedMember` /
  `AssociatedLookupError`, the one member lookup `associated_type` shares,
  which pairs the member's type and value parameters with the
  application's arguments; the template's origins, the struct's own
  included, bind through `mojito_types::types::substitute_origin_params`,
  and a deferred `mut=` argument stays its own reference).
  A struct's origin binders, in place in its `param_decls`
  (`ParamDecl::instance_origins`), key an instance's origin arguments, so
  `StructDeclaration::associated_type` binds a member template's
  `Self.o` with the member's own origins. A struct instance's layout is
  owned by `ParamDecl` (`types.rs`): an instance holds one argument per
  declared parameter, each origin and each origin's `mut=` value in place;
  `place_origins_with` is the one builder from an argument view and
  origins, writing each `mut=` slot through a callback (the checker's
  `Checker::origin_mutability_slot`, via `Checker::place_struct_origins`
  and `place_struct_bracket`, an explicit `mut=` keyword's value kept in
  `StructBracket::mutabilities`), and `place_origins` its
  below-the-checker form under `static_mutability_slot`;
  `governing_origin_position`/`governing_origin` find the origin binder
  a `mut=` binder's value follows, the first naming it that is no raw
  `_mlir_origin` binder (`is_raw_origin_binder`), for every phase (the
  checker's AST-level `Checker::governing_origin_at`, over
  `TypeParam::is_raw_origin_binder`, before classification);
  `aligned_pairs`/`aligned_argument` pair a list of
  binders with an instance's arguments by kind, a struct's whole declared
  list with an instance of any shape, an erased one or an argument view
  without its `mut=` slots included; `instance_binders`/`instance_view`
  (and `StructDeclaration::instance_view`) are the binders an elaborated
  instance holds by position, every one but an origin; `instance_argument_view` is an
  instance's arguments for its argument binders, which the checker reads
  through `StructInfo::view_arguments` and MIR and the elaborator through
  `StructDeclaration::view_arguments`. The checker's comparisons leave a
  `mut=` value both origins bind to them (`Checker::coerces_by_origins`,
  `types::defer_origin_decided_mutability`); a layout ignores every one
  (`types::defer_mutability_arguments`, over the declared list or an
  elaborated instance's binders, read by `MirDeclarations::translated_type`,
  so by `discharge_rebinds` and the verifier's rebound-place terminal type,
  and by the checker's rebind check); the
  elaborator keys an instance on each closed one
  (`StructCatalog::closed_mutability`, in `substitute_ty`, which reads a
  slot over a binder the instance binds before an erased origin), erasing one no
  binding decides to `_REMOVED_ARG`, spells a member's owner arguments with
  them (`unify::owner_argument`, `owner_instance_ty`,
  `Specializer::enqueue`, `bind_static_receiver`), and binds a member's read
  of one from its owner instance (`unify::bind_mutability_args`, an erased
  slot left removed), and `inline-parametric`
  binds a callee's (`Arguments::mutabilities`). MIR text 1.206's
  `nested::upgrade_struct_instance_arguments` moves an older artifact's
  origin tail into place, and 1.209's
  `nested::upgrade_struct_instance_mutability` gives its instances their
  `mut=` slots. A member's receiver and every own-type spelling in its
  body are upstream's `Self`, the struct at every declared parameter
  (`ParamDecl::self_arguments`, `mojito-types`, read by the checker's
  `StructInfo::self_arguments` and `StructDeclaration::self_type`, which
  MIR lowering and the emitter read);
  MIR text 1.213's `nested::upgrade_bare_owner_spellings` spells an older
  member's bare owner so. The MIR verifier checks a member call at the
  owner instance its `Self`-typed operand carries
  (`verify/calls.rs:owner_instance_param_types`, over
  `types::struct_instance_types`), and the elaborator lets an erased
  `_REMOVED_ARG` solution bind nothing (`unify::bind_value`).
  `checker/origins/transfer.rs` owns the
  carried source (`SigOrigin::Carried`, recorded by
  `record_transfer_effect` and closed by `replay_transfer_effects` with the
  receiver's arguments and the call's own bindings, `call_closed`).
- `comptime/rewrite.rs` owns type-binding substitution over the AST
  (`substitute_type_bindings_in_{block,type,expr}`).
- `comptime/synth.rs` owns the synthesized conformance members, run by
  `prepare_importing`: `synthesize_copyable_copy`,
  `synthesize_hashable_hash`, and `synthesize_equatable_eq`. It also owns
  the binder-bound folds `prepare_importing` runs: `fold_simd_alias_bounds`
  and `fold_kgen_type_parameters` rewrite vector and KGEN-typed binders.
  An origin binder's alias-typed bound is left as spelled for the check
  to classify. `Writable`'s
  reflective `write_to` and `write_repr_to` are the bundled trait's own
  default bodies (`std/format/__init__.mojo`), over `_reflection_write_to`
  and `std.builtin.constrained._field_conforms_to_error`. Neither backend
  formats a struct's fields itself: `String(x)` is overload resolution
  over the bundled `String` initializers, and `repr` is upstream's library
  function (`stdlib/std/format/repr.mojo`, re-exported by `std.format`
  and the prelude), so a struct's or a `SIMD`'s `write_to`/`write_repr_to`
  is a call, `Error`'s included (`stdlib/std/builtin/error.mojo`).
- `comptime/auto_parameterize.rs` owns upstream's automatic
  parameterization (`parameterize_unbound_arguments`, upstream's
  `addImplicitTypeParams`): an infer-only `$<param>_<argument>` binder
  (`mojito_ast::ast::auto_binder_name`; `auto_binder_owner` reads the
  argument back for the pin's `x.v` spelling) per
  parameter an argument's struct type leaves unbound (bare, `_`, `...`, a
  partially bound alias bare or applied to `_`, whose holes `fill_holes`
  fills), read off the program's own struct or alias as its source spells
  it, or the package's (`InstalledInterfaces::{struct_parameters,
  alias_application, parametric_alias_parameters}`), a package struct's
  or parametric alias's as its checked `ParamDecl`s, as upstream reads
  the resolved struct type: `auto_parameterize/
  parameters.rs`'s `Parameter::{of_source, of_checked}` give each
  parameter its role (`Role`: an origin binder, its `mut=` `Bool`, its raw
  `_mlir_origin` binder, from `ParamDecl::is_raw_origin_binder` and
  `OriginMutability` for a package struct), its keyword-only flag
  (`ParamDecl::is_keyword_only`), the siblings it reads, and a binder
  type spelled from the checked type
  (`type_spelling`; `_LitOriginTypeOfMut` is the lang item
  `LitOriginTypeOfMut`), on a `def`, a
  method, a trait requirement, and a struct-typed compile-time parameter
  of a `def`, a struct, a `comptime` alias, or a struct's or a trait's
  parameterized `comptime` member. Every origin binder typed by an
  `Origin` that leaves `_mlir_origin` unbound, recognized by its spelling
  (`Declared::origin_spelling`: `Origin`, `Origin[mut=e]`, or an alias of
  `Origin` unapplied or applied with no hole, `ImmOrigin`), is bound like
  a struct-typed parameter, its implicit `$mut_o` (a bare `Origin`'s) and
  `$_mlir_origin_o` sitting just ahead of it (`place_implicit_origins`);
  an argument's origin binder gains its own the same way
  (`with_implicit_origins`), a function type's `def[...]` list is
  parameterized as a declaration's (`Declared::visit_expr_mut`), and
  `Pointer`'s own list declares none (R2501). An
  omitted infer-only parameter an unbound one's type reads (`mut` of
  `_mlir_origin: _LitOriginTypeOfMut[mut]`) takes its binder first.
  The check rejects an infer-only binder whose type reads an explicit
  parameter (`inferred_dependency_error`, `checker/declarations.rs`), and
  a conformance compares a requirement whose own origin binders
  `own_origins_past` (`checker/traits_support.rs`) numbers past the
  conformer's parameters. A struct's unbound
  origin (`Span[T, _]`, a bare `StringSpan`), and a parametric alias's
  (`MutPointer[T, _]`), gains upstream's infer-only `$origin_<arg>:
  Origin[mut=$mut_<arg>]` binder, its `mut` binder first when the
  application leaves `mut` unbound (`mutability_sibling`, `binder_for`
  reading the declared `origin_mutability`); a partial alias's hole is
  passed as `_` (R2441). An infer-only parameter an application omits is
  unbound too unless a later parameter names it (`Slots::of`,
  `names_parameter`), so `VariadicPack[element_trait=Writable, False,
  *Ts]`'s origin gains the pair, and a pack struct's application binds its
  pack from the pack's first positional argument on (`Slot::Pack`). The
  rewritten application writes its infer-only arguments as leading
  keywords, the order `match_parameter_slots` binds them in. A call solves the pair from its argument's type,
  a compile-time argument's included
  (`Checker::bracket_origin_places`). An alias the pass cannot expand by
  name is not recognized before the check (R2396).
  A `ref` argument whose clause names no origin (`ref x`, `ref[_] x`, an
  address-space-only clause, `ref self`, read off `Method::self_origin` and
  `TraitMethod::self_origin` through `Receiver`) gains upstream's implicit
  ``$x_is_mut: __mlir_type.`!kgen.scalar<bool>` `` and ``$x_is_origin:
  __mlir_type[`!lit.origin<`, $x_is_mut, `>`]`` beside its type's binders
  (`implicit_ref_pair`, `mojito_ast::ast::ref_binder_names`;
  `is_ref_mutability_binder` tells the raw `$x_is_mut` apart, whose
  `Bool` read `ParamRef::mutability_read` builds and
  `ParamContext::bool_at` converts to and from;
  `ref_binder_display` gives the pin's `x_is_mut` spelling, which
  `ParamDecl::first_unbound` and the method overload rank read, and
  `ref_binder_owner` the argument a mismatch prints the origin of), and its
  clause names `$x_is_origin`; an address-space operand is recognized by
  `mojito_ast::ast::is_address_space_operand`, which the checker's
  `origins::is_address_space_operand` also calls.
  The check solves an infer-only value binder from a later bracket
  argument's type or its default's (`Checker::resolve_use_params`,
  `with_earlier_arguments`), reports a binder no argument solves as
  `TypeError::UnresolvedArgumentParameter` (`Checker::unsolved_binder`),
  and closes a method's own value parameter
  types, callable contracts included, over the receiver's arguments
  (`Checker::method_decls_at_receiver`); both bind through
  `ParamBindings::bind_value_arguments`.
- `comptime/synth.rs` also owns the vector-alias bound fold.
- `crates/mojito-symbol/src/symbol.rs` owns `member_table_name`, the one
  mapping from a type to the concrete declaration whose member table a
  backend or `SymbolTable::type_uses` reads: a struct's own name, a closed
  `SIMD` type's `SIMD` instance, a string literal of known text its
  `StringLiteral` instance (declared by
  `Specializer::declare_string_literal_instance`). An instance argument
  that is a string literal type spells its text byte-escaped
  (`ty_raw_in`'s instance mode), so `f[StringLiteral["a(b".value]]` and
  `f[StringLiteral["a)b".value]]` are two instances.
- `crates/mojito-symbol/src/symbol.rs` owns specialization keys. `mangle`
  returns `Result<String, NonConstantSpecialization>`: `mangle_parts`
  validates the whole key (`specialization_value_is_closed`: no residual or
  deferred value in an aggregate child, a struct field, or a type payload's
  value argument) before writing any of it, so no symbolic spelling enters a
  key. `SpecializationKeyPart::ErasedOrigin` is the owner-key marker an erased
  origin argument contributes. `specialized_method_values` refuses a residual
  value and skips only a deferred callable-value slot.
- A `DType`, a vector, and a `Bool` hash through their declared
  `__hash__` (`std.builtin.dtype`, `std.simd`, `std.builtin.bool`), and a
  `Variant` through its library `__hash__`, which calls each alternative's
  requirement.
- `crates/mojito-symbol/src/symbol.rs` owns the value-specialization demangler
  (`demangle_specialization`, which rebuilds every key but a type or
  reflected one, and `unqualified_instance_name`, which
  `reflected_type_name` answers `TypeNameForm::Unqualified` with) behind
  `_unqualified_type_name`'s spelling of a minted clone.
- `crates/mojito-symbol/src/symbol.rs` also owns the string identities
  (`is_stdlib_string_struct`/`is_stdlib_string_span_struct`, re-exported from
  `mojito-types`; `LangMethod::StringFromStringLiteral`, the literal→`String`
  wrap MIR emits), the list-literal initializer predicate
  `is_list_literal_constructor` (the checker's display construction and
  mono's `Array` parameter-value construction), its set counterpart
  `is_set_literal_constructor` (the checker's `set_literal_constructs` and
  `display_construction`, which spells a set display as that constructor's
  call; `record_comprehension_construction` records the empty constructor
  and the insertion method on a comprehension's `CollectionConstruction`),
  its dict counterpart `is_dict_literal_constructor` (the checker's
  `dict_literal_constructs` and `display_construction`, which spells a
  dictionary display at any struct type, and an empty `{}` whose
  initializer's `where` clause holds, as that constructor's call over two
  list displays), and
  `materialized_pack_element`, the spelling a type pack's inferred
  element takes, its origins kept (`Specializer::witness` reads the member a call or subscript through a
  bound names from the receiver template's witness table, failing where
  the struct records none, as upstream's `#kgen.get_witness` fold does;
  `mono/infer.rs:bind_static_receiver` binds a struct's parameters
  from the receiver type a static call records, which
  `checker/method_calls/statics.rs:record_static_receiver` types from the
  selected static's one binding of its struct application
  (`StaticReceiver`, which `infer_struct_static_call` returns) and MIR
  lowering copies into `MirInstr::Call::receiver` (a static method's
  `Self.n` is a parameter constant of the struct's binder, which the
  checker records as `CheckedOp::ParamConstant`), and `infer_call` binds a
  `def`'s own type parameters from the arguments the checker solved, which
  the call op's `CheckedCallee::instantiated_args` carries into
  `MirInstr::Call::instantiated_args`, and a method's own from the call's
  `NodeFacts::method_instantiation`, sealed into the same field, into
  `MirInstr::MethodCall::instantiated_args`,
  inferred value parameters included, which take no slot; a construction's
  record, `Checker::record_construction_instantiation`
  (`checker/declarations.rs`), holds the struct's arguments then the
  constructor's own, value binders included, which
  `Checker::solve_constructor_own_params` binds from an explicit
  `T.__init__[ks]` list and solves from the arguments against the
  parameter types, both at the struct's binders, its own origin binders
  in the same solve (`resolve_call_params`), as a method's are
  (`OwnParameters`, whose `declared` is the own whole list the record
  takes), and
  solves an `@implicit` conversion's own from the source type, and a
  `ref[o]` parameter's own origin binder and its `mut=` binder from the
  source expression's place, as the initializer's call on it
  (`Checker::conversion_constructor_parameter` under
  `source_conversion_constructor`, `lent_reference_solve_pair` in
  `checker/call_inference.rs`), which
  `record_selected_conversion` records after the struct's prefix in the
  conversion's instantiation, the prefix of the instance the constructor
  builds (`Checker::conversion_constructed`, a view source's place placed
  by `instance_with_origin`, `checker.rs`), and a converted default
  carries that record as `CheckedConst::Construct::instantiated_args`,
  which `mojito_ir::call_defaults`' private `omitted_argument` substitutes at each call — a
  construction's own bracket is the type's alone, so the own arguments
  reach MIR only in this record — and
  `infer_call` binds a construction's from its
  declaration's first parameter); the checker closes a method's own value
  binders, and its member reads on concrete subjects, in its result
  (`Checker::close_method_values`, through the bound-receiver path too) and types a spelled
  `DType` argument (`record_dtype_parameter_arguments`); `split_method_symbol` splits a lowered method
  symbol from its receiver at the last `.` outside brackets (an instance's
  baked `SIMD[DType.float32, 2]` keeps its `.`; the MIR verifier and the
  monomorphizer parse method symbols through it), and
  `lifecycle_constructor` recognizes a
  construction through an overload or an owner-less instance
  (`Box.__init__$mono`).
- A closed bracket argument is compile-time data on its call: the checker's
  `folded_parameter_attributes` (`checker/call_inference.rs`, over
  `bracket_argument_slots`, over `call::match_parameter_slots`) makes each
  value-shaped argument solved to a `TyArg::is_parameter_attribute` value
  (a string, a closed scalar, vector, or aggregate, or a
  `ParamExpr::is_function_valued` residual: a forwarded callable
  binder `g[f]()` or a `#kgen.bind_params` over one) the call's bracket
  attribute, keyed by declaration (`DeclaredAttributes`), merged into the
  recorded ones by `Checker::record_folded_bracket_attributes` (a generic
  call's, a method's, a static's, a construction's over the struct's
  whole declared list), so the checked call carries it
  as `CheckedParamArg::Attribute`; `Flatten::param_arg_regs` (`mir.rs`)
  lowers no code for any bracket argument of a call, that attribute or an
  argument over the caller's binders alike: each slot names its
  declaration and holds no register, the call's `instantiated_args`
  carrying the value (an indirect call through a generic callable always
  carries them), as `kgen.call`'s callee attribute does.
  `verify_call_instruction` (`verify/calls.rs`) rejects a call slot holding
  a register before any resolution, and `verify_param_arguments`
  (`verify/subscripts.rs`) accepts a value slot the call's
  `instantiated_args` hold, and checks a subscript's index register against
  its declared type closed under those arguments and the receiver
  struct's (`owner_arguments`, `verify/calls.rs`), bound by
  `ParamBindings::bind_value_arguments` (`mojito-types/src/param_expr.rs`).

## Change Routing

| If you change… | Start at… | Also inspect… |
|---|---|---|
| Syntax or AST shape | [`grammar.md`](grammar.md), `parser.rs`, `ast.rs` | Parser tests, `frontend.md`, feature matrix. |
| A `case` pattern, a destructuring target, or a `case` condition | `parser/patterns.rs` (`parse_match`, `parse_condition`, `parse_guard`, `parse_target_display`, `parse_loop_target` for `for` and comprehension targets, `expr_to_target`), `ast.rs` (`MatchPattern`, `DestructureTarget`, `Condition`, `MatchCase`) | `visit.rs` (`walk_pattern`, `walk_target`, `walk_condition`), `checked.rs` (`CheckedPattern`, `CheckedTarget`, `CheckedCondition`), every AST walker (`module.rs`, `comptime/rewrite.rs`, `explicit_destroy.rs`), `docs/notes/pattern-matching-evidence.md`. |
| Argument binding | `call.rs` | Checker adapters, the VM's parameter `Binding`s, and call-parity tests. |
| Whether a struct method constructs a vector at a lane its own parameters spell | `mojito-ast/simd_width.rs` (`method_constructs_at_own_lane`) | No caller in the workspace. |
| An AST walk (read-only `Visitor`, in-place `MutVisitor`; patterns and targets have their own hooks) | `mojito-ast/visit.rs` | `comptime/pack_qualification.rs`, `ast::stamp_source`, `checker/rebind.rs`. |
| Overload identity | `symbol.rs` | Checker selection, MIR declarations, symbol/rejection tests. |
| Type rules | `checker.rs` or focused checker child | `CheckedProgram`, negative checker tests. |
| Ownership/destruction | `crates/mojito-dialect/src/transforms/check_lifetimes.rs` and its `check_lifetimes/` submodules, with the shared rules in `mojito_mir::mir::{move_lattice, loan_lattice, interior_lattice, value_set, destructor_rules, register_loan_lattice}` | MIR place/use forms, the import's slot and place ops, ownership and drop tests. |
| Runtime behavior | `crates/mojito-vm/src/machine/` or `runtime.rs` | VM tests and file fixtures. |
| Pipeline ordering | `compiler.rs` | CLI, architecture doc, compiler tests. |
| Support status | `docs/features.md` | Roadmap/todo only if future work changes. |

## The compile-time loop (2026-10-03)

- `MirInstr::ComptimeFor` (`mir/ir.rs`) is the `comptime for` region op:
  HIR's
  `HirInstr::ComptimeFor { iter, iteration, var, binding, body }`
  (`hir.rs`, lowered in `Lower::comptime_for`, which declares no slot for
  the loop variable: it is an alias, as upstream's is), lowered by `Flatten::lower_comptime_for` (`mir/lower_stmt.rs`)
  from the op's `CheckedStmtOp::ComptimeFor::iteration` (recorded by
  `Checker::check_comptime_iterator_for`, which `check_comptime_for`,
  `checker/comptime_validation.rs`, calls for every iterable; a compile-time
  `Tuple` has no `__iter__`, and `comptime_iterator_protocol` spells its
  rejection through `iterable_spelling`). A local `comptime` binding of a collection
  display over the binders is typed by
  `Checker::evaluated_display_binding` (its element by
  `display_listed_element`, admitted by `evaluated_display`) from
  `bind_template_comptime`, which declares the name at the display's type,
  records on the statement the sequence the binding denotes, the alias
  op's attribute `CheckedStmtOp::Comptime::display` (`record_display_binding`,
  `display_sequence` over `binders_in_scope`), and keeps a `BoundDisplay` in
  `local_comptime_displays` (source validation notes one too,
  `note_validated_display`); an element or the length in a type or a
  parameter argument is a parameter expression over that sequence
  (`Checker::display_read`, `checker/constraints.rs`, from `fold_ct_expr` and
  `compile_dependent_ct_expr`; `BoundDisplay::element` and `length` over
  `ParamContext::list_get` and `list_length`, whose
  `LIST_LENGTH_FUNCTION` application `builtin_application_value` answers);
  a name bound to a compile-time application has no runtime form
  (`lower_comptime_binding`, over the statement's
  `CheckedStmtOp::Comptime::denotes`; a runtime read of a collection is
  rejected by `reject_display_crossing`), a condition naming an evaluated
  binding is the builder's `NotComptime`, evaluated as a leaf
  (`check_ct_bool`), and a runtime
  read is rejected (`reject_display_crossing`, from `inference.rs`). Every
  iterable — a collection display, a display binding, a module constant, an
  application, `range(...)`, a value pack, a reflected field-name list — is
  iterated by upstream's iterator protocol:
  `Checker::check_comptime_iterator_for` (`checker/comptime_iteration.rs`)
  types the spelled `iterable.__iter__()` call and the three stub calls
  (`comptime_iterator_protocol`, the stubs in a `Checker::probe` once per
  iterator type, `Checker::comptime_iterator_elements`, named by
  the `LangItem` stub rows (`mojito_ast::lang_items`) over `std.builtin._stubs`, the bundled
  `stdlib/std/builtin/_stubs.mojo` the linker loads beside the prelude by
  path (`Linker::ensure_prelude`),
  which also holds the list-pattern `list_length_matches` and
  `check_list_length`),
  admits an iterable that reads compile-time bindings alone
  (`reads_compile_time_alone`, where a collector's `args.__len__()` is its
  pack's length and a value's `dtype`/`length`, or a struct value's
  declared parameter (`a.size`), is its type's parameter,
  `type_only_receivers` over `Checker::is_parameter_member`, and a name
  under a `type_of` operand is no read, `value_names_read`), records the call as the
  iterable's spelled construction and a `ComptimeIteration` in the
  iterable's `comptime_iteration` fact
  (the seal installs it as the loop op's `iteration`),
  binds the iterator binder among the value binders in scope (so a function
  lifted in the body takes it), and binds the variable as a local alias of
  the `paramfor_next_value` application (`next_value`). `lower_comptime_for`
  makes the header's `ComptimeSequence`, its `initial` the check's
  `ComptimeIteration::initial` (the application of the function
  `Checker::named_application` names for the iterable, over the binders it
  reads, typed as the iterator), and records the
  variable's alias (`ComptimeThunks::bound_value`) for the thunks and
  bracket arguments that read it; `Specializer::trip_elements`
  (`native/mono/unroll.rs`) steps it, binding each copy to its iterator,
  and `Specializer::answer_element` runs each copy's element once.
  `Specializer::demand_application` runs every compile-time application in
  a fragment built and verified once per instance
  (`native/elaborate/fragments.rs`'s `Instantiation::compile_fragment`, loaded as a
  `mojito_vm::backend::ConcreteProgram` by `Specializer::load_fragment`), and once per set of function instances its run-time
  arguments name (`ap(inc, 4)` enqueues `inc` through
  `enqueue_function_value`, and `materialize_closure` walks it beside the
  callee); a generic struct's `__init__` takes its restated
  struct parameters from the instance (`owner_covered_prefix`), an
  origin-only generic struct's (`StringSpan[ImmStaticOrigin]`, the
  `StaticString` a literal converts to) leads with its instance too
  (`names_instance_of`), and `VmBackend::evaluate` runs an `__init__`
  on fresh `out self` storage, which its result freezes from.
  `Specializer::argument_value` is the
  one rule valuing an application's arguments, compile-time and runtime
  alike: an argument's own applications, a lifted `$comptime$…` thunk's
  included, are demanded first, and
  `Specializer::answer_type_argument_applications` answers those nested in
  a type argument (`bitcast[_unsigned_integral_type_of[dt](), 1]` inlined)
  before the instance is keyed, setting the caller's pending entries aside.
  `Flatten::lower_comptime_binding` (`mir/lower_stmt.rs`) emits nothing
  for a binding of a raw parameter list, which has no run-time form,
  or of a display, whose value's node and sequence
  `mojito_ir::comptime_thunks` holds (`DisplayBinding`,
  `ComptimeThunks::display`), lifting the
  display under the name and over the binders the check's sequence spells,
  and an alias of the binding is found by `Flatten::named_display`. A bracket argument that reads a
  display rides the call's instantiated arguments as its application;
  a subscript's index reads one through `display_read`. An `Int` or a `Bool` such an
  argument, or a local `comptime` value, computes some way the parameter
  domain does not express (`h(L[0])`, `n > 2`) is lifted by
  `Checker::lifted_application` (`checker/comptime_validation.rs`), reached
  from `fold_ct_expr` and `compile_dependent_ct_expr`
  (`positioned_application`) inside a `Checker::lifting_position`
  (`checker/scopes.rs`), which a value parameter argument, a SIMD width
  (`simd_width`), and a local `comptime` value
  (`comptime_value_expression`, which compiles a tuple display as its
  literal constructor's application through `display_application` and
  leaves only a list display to `record_display_binding`) open: it names the function, applies it to
  the binders the expression reads (`binders_read`; every binder in scope
  for a call of a nested `def` that captures nothing, which
  `Checker::compile_time_callee` finds among `Checker::nested_function_owners`,
  while `calls_run_time_callee` makes a call of any other local callee a
  dynamic value, rejected by a local `comptime`), shares it between
  equal occurrences (`LiftedApplication`), and keeps the application by the
  expression (`lifted_expressions`, a body-carried store) for
  `record_lifted_applications`, which `into_carry` runs to record
  `NodeFacts::lifted_application`; the seal makes it a
  `CheckedOp::ParamConstant` over the expression (`lifted_node`, its
  `lifted` operand) under its consumer's uses
  (`ImplicitOp::is_consumer_use`, `Seal::wrap`), which MIR's `Node::new`
  reads as any operand's, the constant read as its value wherever one is
  taken (`literal_or_name`, `Node::lifted_application`; a raw id resolves
  through `CheckedTables::core` and `CheckedTables::unlifted`). A speculative build at run
  time (`record_folded_builtin_call`, `record_folded_simd_operation`,
  `exact_literal_value`, `ct_expression_rejection`) runs in a
  `Checker::probe`, so a discarded one records no lift. The emitter lists such an expression inside an annotation or
  bracket among its candidates (`EmittedExpr::applications`,
  `EmittedStmt::applications`), and the seal keeps the outermost
  (`Outermost`, `checked.rs`). A call of a module
  `def`, a static method, or a struct's `__init__` (a construction, the
  synthesized fieldwise one included, listed under the struct's name with
  `ApplicableFunction::constructs`, its result the instance it constructs)
  over compile-time arguments of any type a parameter expression holds
  (`parameter_value_type`: a scalar, a `DType`, a `String` slot taken as the
  domain's `StringLiteral`, a struct, a SIMD value; a slot typed by the
  struct's own parameters typed at the instance; a generic construction
  spelled without brackets constructing the instance its run-time typing
  infers, `run_time_type`) is instead the application of the callable
  itself (`Checker::called_application`, tried
  first by `lifted_application` and alone in a signature or a field type):
  `applicable_functions` (`checker/comptime_validation.rs`, run by
  `check_program`) collects every
  overload under the name a call spells (`ApplicableFunction`, built by
  `ListedCallable::applicable`: the record of what an application reads
  beside the call's contract — its slot owner, its symbol, which its
  registration publishes once its signature names it
  (`Checker::{publish_def_symbol, publish_method_symbol}`), its defaults,
  its collector's position, and its folded builtin body) before any
  declaration is checked. A package callable's entry is built on first
  use from its lowered `FunctionDeclaration`
  (`ApplicableFunction::imported`, `Checker::{imported_applicable,
  listed_overloads}` over `InstalledInterfaces::{function_declaration,
  family_symbols}`), with its builtin body's packaged fold: the package
  keeps only `comptime_validation::FoldedBuiltin` records, by symbol
  (`ApplicableFunction::packaged`, the `FoldedBuiltins` interface table,
  attached as `Checker::folded_builtins`); and
  `Checker::list_nested_application` lists a nested `def` as it is bound
  (`nested_applications`, under the body symbol and binder scope its
  `NestedScope` tracks; its `enclosing` binders lead the application,
  bound by `mir::nested_application_scope` (with
  `mir::trait_owner_binders`; the specializer's methods of those names
  pass it its catalogs) over `mir::application_scope`, which adds each enclosing declaration's own
  origin `mut=` binders, `mir::application_binders`, to
  `binder_scope`'s; an application binds its callee's
  `FunctionDeclaration::application_view`, every binder but an origin,
  in declared order),
  and `selected_application` applies a method call's, a static call's
  through a type, a direct call's, a construction's, or a subscript's
  `CheckedCallContract` when the call check recorded one
  (`contract_selection`, its target, solved compile-time arguments,
  argument sources, and result, read off the call's run-time typing by
  `checked_contract`, a construction applied at the instance its
  contract constructs, its callee found by its symbol through
  `listed_callee`, a capture-free nested `def`'s included, and a
  collector over the callee's own type pack applying each argument at its
  element of the pack the call bound, and a result whose origin names a
  place of the call site naming compile-time memory's static origin
  instead (`names_place`), since the application's arguments live there;
  no `where` clause is checked again; a
  static call's, a direct call's, and a construction's are recorded only
  in a compile-time position, by `record_static_call_contract` and
  `record_direct_call_contract` in `checker/method_calls/call_contract.rs`
  over the `BoundCall` that `infer_callable_ty` and `infer_generic_call`
  stash in `bound_direct_calls` for `infer_call` to name, and by
  `record_construction_contract` in `checker/declarations.rs`, which
  `record_constructor_call` runs for every selected initializer, a
  fieldwise construction's keywords named by the call's own slots,
  `ConstructedInstance::call_slots`). A call its check bound no contract
  for applies nothing. `applied_owner` resolves a static call's struct and
  instance (`S.f(n)`, `G[n].f()`, `Self.f()`); a positional collector's run
  stands flat at its position, which `Specializer::demand_application`
  regroups into the one list the callee's collector slot takes, imaged at
  a `VariadicList` slot by the materializer
  (`mojito_native_core::materialize`) as
  `mir::variadics::build_variadic_list` builds it; an initializer called
  by name (`S[2].__init__[3, 0]()`) is
  applied as its contract, with `applied_default` for an omitted argument
  (an initializer-list argument compiled as the construction its run-time
  typing spelled), a SIMD instance's constructor that does not fold
  applying nothing, and a vector alias's construction (`U256(0)`,
  `Int32(n)`, `V(5, 6)`) in the builder is the application of the `SIMD`
  initializer its contract resolves (`Checker::names_vector_alias`,
  `checker/constraints.rs`); `calls_raising_application`
  backs the raising-callee rejection in `fold_ct_expr`,
  `solve_applied_args` (`checker/generics.rs`, from `solve_value_args`)
  solves a value parameter through one, and
  `mojito_ir::comptime_thunks` lifts nothing for it. A value
  parameter's argument (or default) not of its struct type is the
  application of the `@implicit` `__init__` the run-time conversion's
  `implicit_conversion_constructor` selects, read off the
  `SelectedConversion` it returns
  (`Checker::implicit_parameter_application`, called by
  `resolve_param_arg` and `Checker::converted_parameter_value`, which
  converts a parameter default and a `comptime` member's value, and,
  through `Checker::annotated_comptime_conversion`, an annotated
  `comptime` binding's: a module constant's in the declarations
  pre-pass, which withdraws its folded literal, and a local's in
  `bind_template_comptime`), which
  `resolve_param_arg` answers as the argument's attribute
  (`BoundArgument::bracket_attribute`). The
  constructor's own parameters the conversion solved lead its arguments
  (`Checker::own_parameter_arguments`, shared with `contract_selection`:
  `Span`'s `length` of `Array[Self.T, _]`), and a `ref` source is its
  `store_to_mem`. A call of an
  `@always_inline("builtin")` callable whose body folds is that body instead
  (`ApplicableFunction::folded_body`, a `FoldedBody`, replaced over the
  call's arguments, a type parameter's slot a type binder
  `registered_slots` declares and the call binds to its
  argument's type): an `__init__`'s is the field list its body stores
  (`FoldedBody::Fields`, from `folded_construction`, which binds `self` to
  the fields stored so far so a body reads one back through
  `struct_value_field`), which a call builds into the struct value
  `ParamContext::struct_value` spelled by the call's application (one
  built from a value's own fields is that value; a builtin body's
  struct-typed slot keeps its construction, `ParamContext::construction`),
  and `solve_applied_args` matches a struct value through that spelling.
  A local `comptime` binding of a struct value holds its fields under the
  binding's lifted application (`Checker::alias_value`,
  `comptime_validation.rs`), upstream's alias reference, so no binder is
  solved through the construction it hides;
  `Checker::open_builtin_folds` (`checker/builtin_fold.rs`, run by
  `check_program` before the module-constant folds)
  makes each builtin body of
  `applicable_declarations` pending (`builtin_fold::BuiltinFolds`), so a
  call applying one records `Demand::Fold` and `Checker::serve_fold`
  folds it, a fold demanded before the builtin-folds phase scanning its
  own body for ordinary calls first (`scan_demanded_fold`), callee first by demand, over `annotations::builtin_body_binder`
  slots built from its registered signature (`builtin_fold`'s
  `registered_slots`, over `GenericSite`'s `generic_parameters` and each
  parameter's `declaration_types` entry, through
  `comptime_validation::binder_slots`),
  which the fold, its judgment, and its scan demand, each attempt under
  `Checker::probe_mut`; a `return {…}` is typed against the declared
  result (`display_construction`, `infer_initializer_list`) and folds as
  that construction's contract;
  `Checker::fold_builtin_bodies` then folds what no call demanded,
  retrying a body that waits on a cycle; `Checker::prepare_builtin_folds`
  (run as `declarations.builtin_folds`, after the shells and before any
  signature) rejects builtin receivers, scans each body no demanded fold
  scanned, and marks each whose body, or a builtin it calls, holds a `comptime
  assert` (`ApplicableFunction::assertions`, through
  `spells_asserting_builtin`), so `Checker::record_folded_builtin_call`
  records a run-time call of one over compile-time arguments as its folded
  parameter value, as upstream's parser folds the call (one of a numeric
  literal type stays a call, R1970), and returns the pin's rejection of a body construct its fold
  refuses (`builtin_body_rejection`), deferring a body whose calls
  `body_operations` flags as non-builtin by name
  (`Checker::builtin_ordinary_calls`) to `Checker::builtin_call_rejection`,
  which `check_def` and `bind_and_check_method` run after the body check:
  it walks the body's calls in evaluation order and rejects one whose
  resolved callee's positional collector takes an argument
  (`passes_by_reference`, over `declared_collector`) with
  `lit.ref.immut`, then a flagged one. A static method's body is folded and
  judged in its struct's scope (`in_owner_scope`, over
  `ApplicableDeclaration::owner`), so `Self.k` is the struct's own binder,
  which `called_application` binds from the instance through
  `Checker::bind_declared` (a `Tuple`'s element-wise arguments regrouped by
  `types::declared_pack_arguments`), keeping the application when the fold
  still reads a rebound binder (`reads_rebound_binder`). A builtin method
  with `self` is listed with `ApplicableFunction::takes_self`, its `self`
  and `Self` parameter slots typed by its registered signature, the
  template in its struct's scope and the instance at a call; the fold
  binds each such
  slot to the struct value of its fields read off it
  (`Checker::bind_struct_slots`, over `declared_fields`), and
  `selected_application` selects a call on a compile-time struct value
  (`applied_receiver`, after `applied_owner`) and maps `Self(...)` to the
  construction of the instance `Self` is bound to. A folded struct result is respelled as the
  method's call (`respelled_struct_value`). `build_ct_rest` folds any call of a
  builtin with a folded body (`Checker::folded_builtin_application`), so a
  `where` clause's `l.small()` is its body, and `compile_generic_constraint`
  builds any other proposition in a lifting position, so an ordinary
  method's call is its kept application. `build_ct`'s operators
  (`Checker::infix_value`, `negated_value`, `checker/constraints.rs`) call
  an operand's builtin dunder through `struct_operator_value`; a
  symbolic `SIMD` operand's infix operator is its dunder's call too
  (`dunder_call`, `Checker::operator_application`,
  `comptime_validation.rs`), the shared folder's node standing for a
  builtin dunder whose body has not folded yet (R2052). The spelled call
  is the one the operator's check bound, forward or reflected
  (`Checker::bound_operator`, `comptime_validation.rs`, which types an
  unchecked occurrence in place), and keeps the occurrence's syntax id so
  its application reads that contract; a
  `where` comparison of struct values compiles through it
  `where` comparison of struct values compiles through it
  (`struct_comparison`); `param_expr::write_operator_application` shows
  such a call in operator form. `builtin_convention_rejection`
  (`checker/builtin_fold.rs`) rejects a builtin receiver the pin refuses,
  and `body_operations` a call of a non-builtin method of a `Self`
  operand or an operator whose `SIMD` dunder is not builtin (`//`, read
  through `simd_dunder_is_builtin`). `builtin_signature_rejection`,
  run by `check_def` and `bind_and_check_method` over the resolved
  parameter types (and by `applicable_signature_rejection` before an
  applicable body is judged), rejects a builtin argument or result the
  fold cannot take by value in a register. The elaborator's `Specializer::demand_application` passes a
  method's receiver as its first runtime argument. `build_ct` reads the body's
  ``__mlir_op`` arithmetic through `builtin_fold::mlir_op_operator` (over
  `MlirOp::lowering`), a vector's or scalar's `_mlir_value` (a
  `ParamKind::Field` at its `!kgen.simd` storage; a `Bool`'s through
  `ParamContext::field`), and `Int(mlir_value=)`
  (`ParamContext::int_of_index` over an `index`,
  `ParamContext::scalar_from_storage` over a storage); `Bool(mlir_value=)`
  is its initializer's application, which `ParamContext::struct_value`
  creates. A `Bool` and its `!kgen.scalar<bool>` storage share one
  canonical form (`param_expr::BoolDomain`): `ParamContext::op` builds
  `&`/`|` over either with `build_bool_lattice` and `^` (with `~` and
  `not`) with `build_xor`, and `build_bool_image` maps it node by node
  between them as `struct.extract` and `struct.create`. A symbolic `Bool`
  operand's operator applies its builtin dunder (`Checker::infix_value`,
  `Checker::inverted_value`), and `builtin_fold`'s `builtin_value`
  converts a body's returned storage through the result type's
  `@implicit` initializer. `constraint_operand`
  takes a folded call as a `where` operand. The typed
  ``__mlir_op.`pop.simd.splat` `` and ``__mlir_op.`pop.cast` ``
  (`builtin_fold::typed_lane_op`) build `ParamOp::SimdSplat` and
  `ParamOp::Cast` at the storage their `_type=` names
  (`Checker::lane_op_storage`), which `param_expr::fold::fold_lane_op`
  folds over `ct::CtLane::{of_scalar, cast}` at the vector the storage
  holds. ``__mlir_op.`kgen.rebind` `` (`builtin_fold::kgen_rebind_op`, read
  by `scalar_storage_expression`'s first arm) builds `ParamOp::Rebind` at
  the type its `_type=` names, upstream's `#kgen.param.expr<rebind, x>`:
  `ParamContext::op`'s `build_rebind` returns `x` once
  `MetaTy::is_value_of` the result type, and otherwise keeps the node,
  which `native::mono`'s `judge_param_rebinds` judges per instance beside
  `discharge_rebinds`. A local `comptime` binding of such a node is an
  attribute its reads materialize (`local_comptime_application`), and a
  struct `comptime` member bound to a call is typed by the call's result
  (`Checker::call_result_type` over `run_time_result_type`), a read of a
  parameter-list member by its declaration
  (`Checker::declared_member_value_ty`). A function-local `comptime`
  binding of a raw parameter list is typed likewise
  (`Checker::local_comptime_list_type` over the scoped
  `local_comptime_list_types`, filled by `bind_template_comptime` through
  `check_raw_list_annotation`), and `member_value_type` and the
  `raw_list_named` read in `infer` read it at that type. ``__mlir_op.`pop.cmp` `` and `pop.simd.reduce_and`/`reduce_or`
  (`builtin_fold::mask_op`, read by `scalar_storage_expression`'s first
  arm) build `ParamContext::simd_cmp` and `simd_reduce`, the
  `ParamOp::{SimdCmpEq, SimdCmpNe, SimdCmpLt, SimdCmpLe, SimdReduceAnd,
  SimdReduceOr}` nodes `SIMD`'s comparison members fold to: `gt`/`ge`
  swap to `lt`/`le` and `eq`/`ne` order their operands, a closed compare
  or reduction folds through `fold::{fold_lane_compare,
  fold_mask_reduction}`, and `build_simd_reduce`'s `reduced_comparison`
  reads `__eq__`'s `reduce_and(x.eq(y))` and `__lt__`'s
  `reduce_or(x.lt(y).ne(0))` as `Eq`/`Lt`/`Le` over the values whose
  storage they read (`storage_owner`), and over one lane either reduction
  of `x.eq(y)` as `Eq`, of any other `x.ne(y)` as `not Eq`, and of
  anything else as `reduce_and`. `builtin_fold::mlir_op_operator` reads a `pop`
  lane-arithmetic op over two storages as the infix operator, which
  `ParamOp::result_meta` admits over a `!kgen.simd` storage for the ops
  `ParamOp::is_lane_arithmetic` names, and `ParamContext::struct_value`
  turns `SIMD(mlir_value=)` of one over storages into the operator over
  the values owning them (`storage_owner`), so `SIMD`'s arithmetic
  dunders fold to the infix nodes; `ParamContext::op` builds an integer
  `Sub` as the sum `a + -1 * b` (`build_difference`), and `build_opaque`
  converts a literal beside a `SIMD` operand (`literal_at`). A builtin method returning a `comptime`
  member type of `Self` (`Self._Mask`) is applicable, the member
  registered on demand as the signature classifies (`Demand::Member`),
  as is a member a field or a method
  parameter is typed by (`Self._mlir_type`), so `DType`'s keyword
  initializer classifies and folds and a struct's own `comptime`
  constructions apply it; a construction through it is
  `type_member_construction`'s, whose spelled instance `called_application`
  passes to `selected_application_at`; a `!kgen.simd` storage is a
  `parameter_value_type`, so `SIMD(mlir_value=s)` applies; and
  `applied_receiver` applies a `SIMD` receiver's builtin members. A
  substituted `ParamKind::Field` takes its type at the bound base
  (`ParamContext::replace_at`). A builtin `SIMD` initializer folds to its `_mlir_value`:
  `folded_construction` reads `self = e` as every field of `e`,
  `builtin_value` takes a `!kgen.simd` field's value only at that storage,
  a refined initializer (`out self: Int`) folds at its instance's fields
  (`constructed_fields`), `folded_leading_statement` drops a call of a builtin function
  with no result (`Checker::builtin_procedures`), a non-`Self` struct
  argument's field read registers its struct's fields on demand
  (`Demand::Fields`), and a fold-time conversion is the `@implicit`
  initializer its conversion selects
  (`Checker::implicit_parameter_application`).
  `selected_call` binds a `SIMD` instance through `types::nominal_parts`,
  and a refined initializer's `out self` (`ApplicableFunction::refined_self`)
  is the instance its fold stores its fields in. Any other `SIMD` initializer is
  an application the elaborator runs (`Specializer` binds the instance
  through `nominal_parts`, and `VmBackend::evaluate` binds its
  `out self` to fresh storage), and
  `Checker::closed_module_constant` folds a module constant's builtin call. A
  callable's `where` clauses are compiled once, by its registered
  signature at its emission, and its call check judges them: a call
  applies the contract that check bound, so no application judges them
  again. Each entry is found by its declaration
  (`ApplicableFunction::site`, a `GenericSite`), not its key, which
  overloads may share. No call selects an application before its callee
  registers, so a
  struct shell whose parameter default calls a function (`_mlir_value:
  _TargetType = _current_target()`) registers without that default
  (`Checker::deferred_defaults` in `checker/traits.rs`,
  `Checker::shells_awaiting_defaults`), and
  `Checker::complete_shell_defaults` reclassifies its parameters after
  the builtin folds. A default reading a member another
  struct has not registered (`n: K = K.ONE`, or `.generic` against an
  `AddressSpace` parameter) defers the same way
  (`Checker::reads_unregistered_struct_member`). A module alias
  constructing a struct of the program whose `__init__` has yet to
  register (`comptime DefaultHasher = AHasher[SIMD[DType.uint64, 4](0)]`)
  demands the initializers where its body is typed, and a module value
  constant whose body neither builds nor types as a value reports its
  typing's rejection (`Checker::register_module_alias`,
  `Checker::value_typing` in `checker/statements.rs`); nothing waits for
  the method signatures. The signatures phase completes the shells whose
  default names an alias (`S: HasherBuilder =
  DefaultHashBuilder[DefaultHasher]`, deferred by
  `deferred_defaults` while `Checker::declared_aliases` holds it
  unregistered); a struct member reading another struct's member demands
  that struct's member types, so no struct waits for another's in the
  types phase (`Checker::check_struct_types_demanded`). `not` and a
  conditional are compiled by `build_ct`'s arms
  (`checker/constraints.rs`). A static call through `Self` in a body is
  typed by `infer_type_receiver_call`
  (`checker/method_calls/type_receivers.rs`) as the call on the enclosing
  struct applied to its own parameters. The parser spells `Self.w()` in
  `parse_param_arg` (`parser/types.rs`); every other bracket operand,
  `G[n].w()` and a capitalized `L[0] * 2` included, is the one expression
  the bracket suffix parses, which the checker classifies as a type or a
  value by what it denotes (`Checker::denoted_type`). An annotation
  other than a `*` pack parses as one whole expression at ternary level
  in `Parser::parse_annotation` (a `*` pack is the `ExprKind::Spread` of
  the pack), which every annotation slot stores. A result's leading
  `ref[...]` is the slot's convention, parsed by `Parser::parse_result` /
  `Parser::parse_reference_slot` into `ret_reference` (`StmtKind::Def`,
  `Method`, `TraitMethod`, `FunctionTypeExpr`), never a type, and the
  checker lowers it through `lower_ref_sig_resolved`; a field's is parsed
  only to reject it with the pin's words (`REF_FIELD`). The checker reads an annotation's shape
  off the expression, and `emit_expr_type` maps the `None` value to the
  none type in the type context.
  `Checker::emit_expr_type`, upstream's `emitExprType`, types an annotation
  with `Checker::annotation_type` (`denoted_type` over `build_ct`), so a
  conditional of types is a type and a value is "expected a type, found a
  value"; `build_ct` types an `ExprKind::FunctionType` (`FunctionTypeExpr`,
  built by `parse_function_type_tail`) and an `ExprKind::GeneratorType`
  through `Checker::callable_type` (`function_type`, `generator_type`).
  In the type context `denoted_type` reads a type alias applied with holes
  or a predicate alias through the alias application
  (`constraints.rs::holed_alias_type`) and reports a member read through a
  type that declares no type member of its name as that type's failure
  (`missing_type_member`); `build_ct` reads a type member through a type with
  `member_through_type` and through `Self` with `self_type_member`. `Expr::is_type_expression` asks
  whether an expression is a type spelled in expression position.
  `traits.rs:trait_value` reads an associated member's stored annotation
  as the trait value its `&` composition denotes
  (`constraints.rs:ct_member_req_from_anno`), as it reads a generator
  type's result (`type_resolution.rs:generator_type`). The parser never converts an
  annotation: it keeps the expression and rejects only a sentinel
  (`parser/types.rs:reject_sentinel`, and `reject_sentinel_member` for an
  `&` member of a generator result or a trait `comptime` member).
  `parse_type_params` reads a type-parameter bound as one expression and
  classifies it by its expression shape (`type_param_bound`: an identifier,
  an empty application `Name[]`, an `Origin[mut=e]` binder, a function
  type, or otherwise a value type) into bounds, a callable bound, an
  origin mutability, or a value type. `TypeParam::bounds` keeps every `&`
  member as its expression, read through `TypeParam::{bound_names,
  lone_bound, spelled_head}` (`ast.rs`; `spelled_head` is a value type's
  head, else the lone name); the linker's `module.rs::rewrite_type_param`
  rewrites the members and turns a lone value type it resolves to a
  declaration's identity (`T: m.Greet`) into that name bound, and the
  check's `Checker::composition_member_error` (`declarations.rs`) rejects
  a member that is no name with the pin's missing `__and__`. A struct's
  conformance list and a trait's refinement list keep each `&` member of
  an entry as its expression too (`Struct::{conforms,
  conformance_conditions}`, `Trait::refines`), parsed by
  `items.rs::parse_trait_composition` and read through
  `ast::trait_entry_names`; the linker rewrites each entry as an
  expression, and `Checker::trait_entries` (`traits.rs`) rejects an entry
  that is still no name. The elaborator matches expression
  shapes too (`comptime.rs:applied_name`, `Expr::{is_sentinel,
  spread_pack_name}`), never the `Type` view.
  A callable bound (`F: def[width: SIMDLength](...) -> ...`) keys as its
  checked contract displays (`write_callable`/`write_param_decls`), its own
  binders included; no overload key embeds a span or source path.
  `mojito-ir`'s `comptime_thunks.rs` owns what a body's compile-time
  expressions denote and lift, a rule MIR's lowering (`mir.rs`'s
  `body_thunks`) and the emitter both read once per body, before either
  builds an op: `ComptimeThunks::of`, over the body's statement ids
  `Cfg::body`, a module constant's included, binds each live statement's
  local `comptime` names in order, then walks the body's checked nodes
  (`CheckedTables::walk`, skipping a nested `def`'s, struct's, or trait's
  bodies and every statement `CheckedStmtOp::lowered_bodies` and a
  terminator leave unreached) and requests each named function (`ThunkRequest`), a loop's
  `ComptimeIteration::initial` among them (requested at the core of the
  loop op's iterable), over the
  narrowest recorded scope (`enter_scope`) that declares its binders. The
  lowering builds the requests by `lower_thunks`, skipping a name another owner
  already lifted, and the emitter by `emit_thunks`;
  `ComptimeThunks::application` reads the expression
  back as its application, and `denotation` a compile-time name as its value.
  `Flatten::display_read` (`mir.rs`)
  lowers an expression the check compiled to a parameter expression that
  applies a function (`Checker::record_compiled_expression`, from
  `resolve_param_arg`, `comptime_value_expression`, and
  `record_crossing_operand`, beside `lifted_application`'s own records) as
  the parameter constant of that expression, and a compile-time expression
  that reads a display (`ComptimeThunks::displays_read`) of any type but `Int` or `Bool` in
  place after `build_display`; an `Int` or `Bool` one with no record is the
  explicit `MirInstr::Unsupported`. A
  local `comptime` binding or a `comptime(e)` operand that applies a
  callable at a type no parameter expression spells (a `String`, a tuple, a
  struct) is lifted by name at its own type
  (`Checker::requested_binding`, `checker/comptime_validation.rs`), in any
  body, and each read of the binding materializes that application (a
  `CheckedOp::ParamConstant`, `Checker::local_comptime_application`) where no slot holds it, a reference result of a temporary it builds loaded
  as the thunk's `return` operand, upstream's `load_from_mem`
  (`Checker::load_compile_time_result`, `ImplicitOp::LoadNoCopy`,
  read by `reference_result_value` in `mir/lower_expr/entry.rs`);
  `Flatten::crossing_operand` (`mir/lower_expr/expr_access.rs`) is the
  operand of a kept `materialize[X]()` or `comptime(e)`
  (`Checker::infer_template_materialize`, `infer_template_comptime`, which
  rejects an operand that is not `ImplicitlyCopyable` as a crossing), a
  whole display through `crossing_display`. Every thunk begins with the
  local `comptime` bindings its expression reads that denote no parameter
  expression (`ThunkRequest::prologue`, their statement nodes in order,
  over `CheckedTables::walk_expression` from the request's
  node; lowered by `lower_expression_thunk`, which
  hands HIR the request's node as the returned value, under
  `EnclosingBinders::lifted`). The elaborator evaluates an application
  wherever it meets one: `Specializer::applied`
  (`mono/specializer.rs`, over `ParamContext::answer_applications`) serves
  `param_constant` (a parameter constant, and a bracket argument's
  expression), a condition operand in `resolve_application`, and a range
  bound in `trip_elements`. An application in a type or a parameter argument is
  answered where substitution evaluates it: `eval_ct` (`mono/symbolic.rs`)
  reads `Bindings::applications` (`Applications`, `mono.rs`), which records
  one it has no value for, and a closer demands those and closes again
  (`Specializer::substituting`, over `answer_pending`, `mono/seam.rs`). A thunk reads an enclosing local
  `comptime` value (`comptime k = n + 1`, or an application the statement
  op `denotes`) as its parameter expression:
  `mojito_ir::comptime_thunks` records it (`ComptimeThunks::bound_value`), each
  request carries the bindings so far (`EnclosingBinders::comptime_bindings`),
  and `Flatten::identifier_read` (`mir/lower_expr/expr.rs`) answers the read,
  which declares no slot and is no place for a call's setup to read.
  The same holds for such a binding as a method receiver
  (`lane.is_floating_point()` over `comptime lane = dt`):
  `Flatten::lower_call_receiver` (`mir/calls.rs`) reads it as a value, not
  a place, and `type_receiver_name` takes a receiver for a type only when
  its node is a name the check bound to nothing and typed as no value. The header's `source` is the
  `mojito_checked::checked::ComptimeSequence`
  `{ initial, has_next, next_iter, next_value }`, whose `binder_meta` (the
  iterator's type) types the binder; the header has no slot.
  `Flatten::loop_body` puts each loop's index among the
  `EnclosingBinders` of its body region, with its checked binding
  (`EnclosingBinders::with_loops`, `loop_bindings`), so a bracket argument
  built from it (`g[i]()`) resolves. A loop binder's owner starts
  `mojito_types::param_expr::COMPTIME_FOR_OWNER`
  (`ParamId::is_comptime_for_binder`), which the checker mints
  (`comptime_iterator_binder`). `verify/scope.rs` (`Scope::declare_loop_binders`)
  brings the binders into scope and checks the sequence; `verify/concrete.rs`
  rejects a survivor; the text form is `comptime_for.iterator` (schema
  1.57). The op's body opens with a `ComptimeIf` on the sequence's
  `has_next` value (`ComptimeSequence::has_next`, `checked.rs`), the arm the suite and the
  else arm HIR's stop region (`HirInstr::ComptimeFor::orelse`), which
  `verify/structure.rs` requires (schema 1.58). A
  `Bool` loop binder is a `comptime if` condition of its own
  (`is_bool_loop_binder`, `check_ct_bool`).
- Reflection in a served loop: `Checker::eval_reflection_expr`
  (`checker/reflection.rs`) answers a reflected list's length (`len(names)`,
  through `reflection_list_count`) for a loop bound;
  `bind_template_comptime` inlines a bound reflected list;
  `infer_template_materialize` (`checker/comptime_validation.rs`) types
  `materialize[X]()` over a binder, which `Flatten::expr`
  (`mir/lower_expr/expr.rs`) lowers as its operand, a whole field-name list
  (`materialize[names]()`) being the `Array` `materialized_reflection_list`
  (`checker/reflection.rs`) types and records as a parameter value that
  mono constructs per instance; `check_ct_bool` compiles
  `conforms_to` over a dependent element to `ParamKind::Conforms`
  propositions, which `Specializer::resolve_application`
  (`mono/specializer.rs`) decides through `type_conforms`; and
  `substitute_ty` (`mono/substitute.rs`) closes a reflected field type by
  evaluating its expression. A runtime read through a bound name list
  (`print(names[i])`) is `TypeError::ComptimeCrossing`
  (`reject_bound_list_crossing`), outside the compile-time positions
  `Checker::comptime_position` opens (`checker/scopes.rs`): a `comptime`
  binding's value, a `comptime if` condition, a `comptime for` iterable, a
  `materialize` operand. `substitute_identifiers`
  (`checker/comptime_validation.rs`) keeps each rebuilt node's syntax id, so
  a fact recorded on an inlined local `comptime` value is the original
  occurrence's.
- `mir/ir.rs` holds the private `instruction_regs_mut` and the public
  `terminator_regs_mut`, the register visitors a copied block is
  renumbered through.
- The elaborator's walk (`Instantiation::walk`, `native/elaborate.rs`)
  reaches an instance's compile-time ops in order as upstream's work list
  does: each `comptime if` is decided where the walk reaches it
  (`Instantiation::process_comptime_if`, over
  `Specializer::decide_comptime_if`) and so is each `comptime assert`
  (`Instantiation::process_assert`, over `Specializer::decide_assertion`,
  its message `mono/select.rs`'s `Specializer::assertion_message`), the
  taken arm spliced where its op stood by
  `mojito_dialect::replace_with_region` and walked where it lands, a
  leaving arm's dead tail's assertions decided first
  (`dead_tail_asserts`); each `comptime for` is unrolled as upstream's
  `processComptimeForOp` (`Instantiation::process_comptime_for`,
  `native/elaborate/unroll.rs`): `Specializer::comptime_for_iterators`
  evaluates the sequence with `trip_elements` (`mono/unroll.rs`), the
  exhausted iterator last, so the body is cloned N+1 times — a
  thunk's application through `Specializer::resolve_application`, whose
  result the VM's `Freezer` (`machine/comptime.rs`) freezes as
  nominal fields, `CtValue::Pointer` memory, and an inline `!pop.array` as
  `CtValue::PopArray` (a pointer to one of its elements, `Array.unsafe_ptr()`
  offset or not, as `CtValue::Pointer` memory over the array).
  `CtValue::comptime_iteration_elements` reads the frozen `Array`'s
  `_array` elements and the `List`, `Set`, or `Dict` storage; a nominal
  `Tuple` (`is_nominal_tuple`) freezes to its elements — and each clone,
  inside a loop labeled `param_for_outer`, decides its `has_next` test
  under its iterator's binding (`Specializer::iteration_bindings`;
  `Specializer::decide_comptime_test`, `mono/specializer.rs`, from the
  test's value, the sequence's `has_next`, through
  `decide_comptime_value`, which decides `and`/`or` left to right and
  stops once the left side decides), answers the suite's element
  (`Specializer::answer_comptime_for_element`), and makes each
  `comptime.for.continue` a break of the clone's unlabeled loop and each
  `comptime.for.break` one of the outer loop. `simplify_param_for_loop`
  folds each iteration loop and then the outer one (`Simplified`).
- Slot renumbering (`mojito-mir`'s `mir/ir.rs`): `mir::{renumber_slots,
  retire_parameters}`. A type parameter
  has no frame slot, as Mojo gives
  it no storage, and neither has a value binder, a callable one or a pack
  of them included
  (`EnclosingBinders::callable` for a call by name), whose read is
  the `Const::Param` of its declaration reference
  (`Checker::value_binder_read`, `checker/constraints.rs`;
  `Flatten::enclosing_value_binder_read`, `mir.rs`). The comptime
  elaborator keeps a `comptime for`'s index symbolic
  (`comptime/elab.rs:elaborated_stmt`), so a struct
  applied over it (`Lanes[i]`) reaches the check as a parameter expression.
- Every `comptime for` of every function body is kept to MIR
  (`comptime/elab.rs:elaborated_stmt`); no top-level
  `def` is keyed on one and nothing is unrolled above the check. A named
  collection in a kept header or condition is the check's, which reads it
  as its application, and so is every `comptime(e)`.
- Every type pack is template-served: a whole-pack spread is
  `MirInstr::Call::spread` or `MirInstr::MethodCall::spread`
  (`lower_pack_spread_argument`, `mir/calls.rs`; `verify_pack_spread`,
  `verify/calls.rs`), the position of the collector operand a call passes,
  and the elaborator (`Instantiation::expand_pack_spreads`,
  `native/elaborate/spreads.rs`, over
  `mojito_dialect::transforms::pack_spreads::expand_pack_spreads`; each
  site's case decided by `mojito_mir::mir::{spread_expansion, SpreadExpansion,
  SpreadRead, concat_operand_elements}`, `mojito-ir`'s `pack_spreads.rs`) checks
  the pack is bound and leaves the caller's pack the call's operand, an
  LLVM intrinsic call taking its element places as its arguments; the
  VM's `Loader::decode_call` (`machine/load.rs`) and Pliron's
  `lower_kgen_to_llvm/calls.rs` take the collector operand whole; `Checker::pack_length_binder`/`pack_length_query`
  (`checker/constraints.rs`) read a collector's `args.__len__()` as
  `PackQuery::Length` (a compile-time `len(Ts)` is the library `len`'s
  application over the visible binder, `Checker::pack_visible_binder`) for the loop bound and as a
  `ConstraintOperand::PackLength` in a `comptime if`, while `Ts.length` is
  the `TypeList` member `type_list_member` folds to the same query; a pack element's
  literal argument converts to the element the call solved
  (`call_inference.rs`); `verify_param_arguments` (`verify/subscripts.rs`)
  and `mir::matched_parameter_arguments` (`mir/ir.rs`) let a pack take every
  compile-time argument naming it (`MirParamArg::declaration_index`); `bind_pack` (`mono/unify.rs`) binds the
  pack from the call's `TyArg::Val(CtValue::Tuple)` or forwarded `RuntimePack`,
  `ct_bindings` (`mono/symbolic.rs`) carries the solution, value binders'
  constants and closed type binders' types, into `eval_ct` and
  `substitute_ty` (a `Dependent` element closes through
  `replace_parameters`; a `VariadicPack` over a bound pack is the elements'
  `Tuple`), and `ParamContext::replace` (`mojito-types`) answers a bound
  pack's length.

## Struct generators (P3d, 2026-10-05)

- No struct is cloned above the check: every struct — keyed on a
  `DType`, a lane width, a vector or struct value, or a type pack — is a
  generator `native::mono` instantiates.
- `Variant` is a generator (2026-10-06). Its storage operations carry
  upstream's `_get_type_index[T, *Ts]()` as `types::VariantIndex`
  (`mojito-types/src/types.rs`; `PackQuery::IndexOf` in `param_expr.rs`,
  text `pack_index_of`, schema 1.31): the checker records it
  (`inference.rs:variant_index`), `mojito-checked`'s Variant adjustments,
  `HirPlaceProjectionKind::Variant`, the MIR `Variant*` instructions, and
  `Proj::Variant` carry it, `mono/substitute.rs:close_variant_index` closes
  it per instance (failing a non-member), `verify/concrete.rs` rejects a
  symbolic one, the check of lifetimes keys it as `Key::Variant(None)`, and the
  lowering (`mir/lower_memory.rs`) and Pliron
  (`kgen_to_llvm/lower_kgen_to_llvm/variants.rs`) read only a known one.
- A field at a symbolic index (`reflect[T].field_ref[i](s)`) is the place
  step `Proj::FieldAt` (schema 1.156, text `field_at(ct_expr(…))`), upstream's
  index-form `lit.ref.struct.ger`: `MutTypeVisitor::visit_field_step` hands
  it to each visitor with its base type, `mir/instantiation.rs` substitutes
  its index, the elaborator names the field per instance (`Specializer::close_property`,
  over `mono/substitute.rs:close_field_index`) (failing an index past the struct's fields), `verify/places.rs`
  wants a struct or a parameter base, `verify/concrete.rs` rejects one left,
  the check of lifetimes keys it as `Key::FieldAt` (overlapping every
  field) and its loan check overlaps it with every field step, and the VM and
  Pliron never see one.
- `Tuple` and `TString` are generators (2026-10-06). The checker spells a
  tuple's type as the nominal application (`types::tuple_type`,
  `types::canonical_pack_arguments` in `struct_instance_type`), reads an
  unpacked element through `Tuple.__getitem_param__`
  (`statements.rs:tuple_unpack_plan`, `CheckedTupleUnpackElement::{param_decls,
  temporary}`), assumes a conformance's `where` clause for a pack field
  (`overload_support.rs:binder_conformance_assumed`), and binds an open
  computed index as its parameter expression (`type_resolution.rs:resolve_param_arg`).
  `mir/facts.rs:subscript_call_contract` records that expression on the
  subscript call (whose compile-time operand register it reads by bracket
  position, `CheckedCallParameterArgument::operand`), the elaborator folds it in
  each loop copy, binds the index before the receiver is inferred, and
  names the accessor's reduced generator when it removed an argument
  (`mono/infer.rs`'s `ReceiverCall::reduced`). `mono/unify.rs:owner_instance_ty` and
  `substitute_ty` name an instance element by element, the empty tuple
  included. The checker builds a `t"…"` occurrence's `__make_tstring` call
  itself (`checker/template_string.rs`); the driver derives no t-string
  request.
- `Const::UninitMem` (`mir/ir.rs`, text `uninitmem`, schema 1.86) is
  upstream's `#interp.uninitmem`: the value `mem-2-reg` carries where a
  promoted slot holds nothing, typed by its register. The VM loads it as
  `Op::Uninit`, its register's bytes holding no value, as an
  `!pop.array` element no store has written holds none (the
  allocation's init mask), which an op computing over them carries and a
  branch or an address use traps on (`poisoned`, `machine/mod.rs`), and
  Pliron's
  constant lowering (`kgen_to_llvm/constants.rs`) an `llvm.undef` scalar, an
  unwritten aggregate temporary, or nothing for a zero-sized type.
- A read of a closed vector, struct, or tuple binder folds to
  `Const::Value(CtValue)` (`mir/ir.rs`, text `value(...)`, schema 1.27):
  `Specializer::value_param_constant` (`mono/instances.rs`) and
  `Const::of_parameter_value` (`mir/ir.rs`, shared with
  `inline-parametric`) build it, a whole
  place read and the field-projection loads folding through the bound value,
  each typed by the read's register;
  `CtValue::is_materialized_constant` (`mojito-types/src/ct.rs`, called
  from `verify/instr.rs`) admits it, a bare string only at the nominal
  `String` (`types::is_nominal_string`). A value with a `String` leaf
  (`CtValue::is_constructed_parameter_value`, whose leaves include a
  `#pop.array`'s elements) is the same constant, read through no slot. A
  display constant is the frozen `Array` its CTFE built, its inline
  `#pop.array` holding the elements, materialized the same way. The VM
  images a folded one through the materializer
  (`mojito_native_core::materialize`, `machine/constants.rs`), a tuple at
  any depth as the nominal `Tuple` its checked type names and a
  `#pop.array` element at its element type, and Pliron stores the same
  image (`store_image`, `kgen_to_llvm/lower_global_pop_to_llvm.rs`). A `comptime for` element is the same constant at
  each read of its binder (`Specializer::answer_comptime_for_element`). A
  borrow of a compile-time value (a value parameter, a `comptime for`
  variable) is a temporary the checker materializes
  (`materialized_reference_actual`, and for a read of a tuple or struct
  that is not trivially register-passable, any place read,
  `materialize_parameter_read`, both `checker/origins/actuals.rs`), which
  MIR roots any place read at (`Flatten::materialized_parameter_place`,
  `mir/calls.rs`); a consumed read hands the value over instead
  (`consume_parameter_read`). A field chain off a compile-time binding
  (`Checker::is_parameter_read`, `checker/places.rs`) is a `CheckedOp::ParamConstant`
  that `Checker::infer_member` records, its root kept from materializing
  (`consumed_parameter_reads`, which an owned consumer's operand joins); a borrowed one materializes through
  its `materialized_temporary` fact, as a collection display's does.
  Only a pack's or a raw
  list's read takes a slot (`types::binder_read_takes_slot`, shared with
  `Checker::value_binder_read`).
- A type's compile-time value member (`T.K`, `Self.T.K`, `A.K`, `B[4].K`,
  `Self.K`) is `Checker::type_member_value` (`checker/constraints.rs`, over
  `member_subject` and `struct_member_at`): a `ParamKind::TypeMember`
  node (`ParamContext::type_member`, text `param_type_member`) through a
  type parameter, typed by the bound's requirement, and the struct's member
  at the application's arguments on a struct; a member no bound requires is
  `TypeError::NoTraitAttribute`. `infer_member` (`indexing.rs`) records a
  runtime read through `read_type_member` as `CheckedOp::ParamConstant`,
  and `fold_ct_expr` reads one in a compile-time position. Each
  struct's value members cross the waist as
  `ConformanceFacts::associated_values` → `MirStructDeclaration::associated_values`
  (`Checker::conformance_facts`, `traits.rs`), and `native::mono` answers
  the node per instance (`type_member_answer`, `mono/symbolic.rs`, over
  the declaration's `associated_values`); a member whose value is an
  application is expanded to it first (`type_member_application`, through
  `ParamContext::expand_type_members`, from `Specializer::applied`) and run
  like any compile-time application. A trait's parameterized value requirement is
  a value requirement of generator type,
  `CtMemberReq::Value(Ty::generator(..))` (`checker/overload_support.rs`,
  built by `Checker::generator_requirement` in `traits.rs`, merged by
  `same_generator_type` in `traits_support.rs`, witnessed by
  `generator_witnesses` in `traits.rs` or, for a generator-valued member,
  `generator_converts` in `ct_member_satisfies`); a read through a
  bound (`T.get[0]`) is `Checker::generator_application`
  (`constraints.rs`, from `parameterized_member_application` over
  `lookup_trait_generator`), a `TypeMember` node with the bound
  arguments. The conformer's member crosses the waist as
  `ParameterizedAssociatedValue` (`mojito-checked/src/declaration.rs`,
  built by `ParameterizedMember::checked_value_fact` from its
  `generator_view`, so every type member is listed too and the
  elaborator answers a symbolic `g[1]` of `comptime g = S[*Ts].B`) in
  `ConformanceFacts::parameterized_values` →
  `MirStructDeclaration::parameterized_associated_values`, and
  `type_member_answer` binds the arguments to its parameters by position
  (`member_body`, `mono/symbolic.rs`), or to the generator a
  generator-valued member (`comptime get = K.k`) evaluates to. A read's declared type is
  `Checker::member_value_type`: the bound's requirement, or on a struct
  the annotation `StructInfo::associated_value_types` keeps (or an
  unannotated raw-list body's own type), at the application's arguments.
  `check_struct_member` (`constraints.rs`) registers one member and
  installs it into the struct's shell, so a member reads it through
  `Self`; a member it reads that has not registered is registered on
  demand (`Demand::Member`), and the struct's own pass takes them in
  `read_order` (`struct_comptime_members`: each after the siblings it
  reads through `Self`, the pin's any-order reads). A body over a partially bound struct (`SIMD[Self.dtype,
  _]`, `Pair[1, ...]`), there or in `check_generic_comptime_alias`, is the
  generator `constraints.rs:partially_bound_generator` spells over the
  struct's open parameters, and a concrete struct's type member applied
  with one bracket argument binds it against its declared parameters
  (`type_resolution.rs:declared_type_member`), and
  `type_member_value`'s `TyKind::SelfType` arm reads a trait's own value
  requirement in its scope. A bracket operand `Self.n` or `Self.T.K` reaches
  the value-slot entries of `resolve_param_arg`, `param_arg_value_ty`,
  `simd_width`, and `lower_assoc_application_arg` as the expression it is,
  since every bracket operand is an expression. A requirement's signature reads its `Self` members at the
  conformer it is matched against (`requirement_at`) and at a bound
  receiver (`method_calls/resolution.rs`) through
  `Checker::substitute_self_members`. After a binder substitution,
  `Checker::resolve_assoc_ty` (`type_resolution.rs`) closes member reads on
  a concrete subject — in a call's closed signature, a method's parameters
  at its receiver (`method_calls/resolution.rs`, `statics.rs`), and
  `close_method_values` — a type member through `associated_type_from_base`, a
  value member (`Box[S.K]`, `S[Int, Bool]._types[0]`) through
  `Checker::answer_concrete_members`, which shares its rewrite with
  `substitute_self_members` (`constraints.rs:answer_member_reads`);
  `types::substitute` replaces the binders a struct's value argument names
  (`Box[T.K]`). Bracket binding (`resolve_param_arg`,
  `param_arg_value_ty`) types a member argument by it, so a raw-list
  member solves `TypeList`'s infer-only `Trait`, and
  `check_struct_member` checks a body against its value annotation
  (`declared_member_value`: a raw-list body through
  `check_raw_list_member`, any other converting or rejected as at the
  pin), and `check_trait` checks a requirement's default that evaluates
  at the trait the same way (`check_requirement_default`). A raw-list member read through a
  bound has a length (`ParamContext::list_length`), which
  `Specializer::resolve_application` answers per instance in a
  `comptime if`. A requirement's default (`comptime K: Int = 3`,
  `TraitComptime::default`) is kept in its `TraitInfo` as the member an
  omitting conformer declares (`traits::comptime_defaults`, a package
  exports it), a parameterized one keeping the requirement's parameters
  and `where` clauses; `Checker::collect_comptime_defaults` gathers a conformer's
  through its traits' refinements, `struct_comptime_members` takes them
  after the struct's own members with `Self` the conformer.
- `Self.e.rows` in a compile-time position is `ParamKind::Field { base, name }`
  (`mojito-types/src/param_expr.rs`, `ParamContext::field`, text
  `param_field`), built by `Checker::struct_value_field`
  (`checker/constraints.rs`) for `compile_dependent_ct_expr`,
  `fold_ct_expr`, and a `SIMD` width spelled `Self.e.rows`
  (`simd_width`, `type_resolution.rs`); `infer_member` (`indexing.rs`)
  types every `Self.x` value-parameter read at its declared type and records
  it as the binder's parameter constant, never a projection of `self`.
- `Checker::called_application` binds a struct-valued argument, a
  construction (`Extent(2, 3)`, `G[2](n)`) or a call (`Extent.square(4)`),
  as an application `native::mono` evaluates (`VmBackend::evaluate`), and a
  struct parameter's default as one (`default_argument`,
  `checker/declarations.rs`), and a display element's construction is
  one too: a `CtValue::Struct` is built only by an inline-builtin fold, a
  `#lit.struct` attribute, or the interpreter's result. A run-time read of
  a whole value parameter whose type is not `ImplicitlyCopyable` (a
  receiver, a subscript's base, an argument) is upstream's materialization
  error (`Checker::reject_display_crossing`). `param_expr`'s display spells an `__init__`
  application as its struct or instance (`symbol_ref::member_owner`, which
  `mojito_symbol::symbol::lifecycle_constructor` reads too).
- `bind_ty_args` (`mono/unify.rs`) binds a struct's pack element by element,
  whole (`CtValue::Tuple`), or forwarded (`TyKind::RuntimePack`) through
  `bind_pack`.

## The function instance constant (2026-10-27)

- `Const::FunctionInstance { function, arguments, receiver }`
  (`mir/ir.rs`, text `function_instance { ... }`, schema 1.116, `receiver`
  1.179) is a generic function's value at the compile-time arguments its
  bracket bound (`twice[4]`, `ident[Point]`), upstream's symbol reference
  to a specialization, and for a static of a parametric struct the struct
  instance it is read through (`P[Int].st`). MIR
  lowers it from a checked `Index`/`MultiIndex` bracket over the function
  whose callee records `instantiated_args` (`access_family`,
  `lower_expr/expr.rs`; a nested `def`'s loads its closure instead); `Specializer::function_value_instance`
  (`mono/specializer.rs`) closes the arguments under the instance being
  specialized, binds them through `bind_instantiated_arguments`
  (`mono/infer.rs`), and rewrites the constant to the instance's
  `Const::Function`, so concrete MIR holds none (`verify/concrete.rs`).
  The elaborator names every one where its walk reaches it
  (`Instantiation::set_function_value`, `native/elaborate/function_values.rs`),
  so a call through the value is the instance's direct call, as any known
  function value's is (R2831).

## The parameter constant (2026-10-04)

- `Const::Param(ParamExpr)` (`mir/ir.rs`) is a parameter expression read as a
  runtime value, the text form `param(...)` (schema 1.20). The checker
  records it as `CheckedOp::ParamConstant { value }`
  (`mojito-checked`, `checked.rs`) through `Checker::record_pack_query_value`
  (`checker/comptime_validation.rs`) from `infer_member` (`Ts.length`,
  `indexing.rs`), and through `record_pack_proposition_value` from the
  `Invoke` arm of `infer` (`Ts.contains[X]()`, `Ts.all_conforms_to[T]()`,
  `inference.rs`), whose value is the condition emitter's
  `pack_proposition_value` (`checker/constraints.rs`). A value pack that is still a
  parameter (`*values: Int`) declares two binders
  (`ParamDecl::push_value_pack`, `mojito-types`, `types.rs`): the implicit
  infer-only `values.values` typed with the raw list it binds,
  `TyKind::ParamList(Int)`, as a raw-list binder (`values:
  KGENParamList[T]`) is, after the leading infer-only binders, and the
  visible `*values` typed `ParameterList[Int, values.values]`
  (`LangItem::ParameterList`), always bound to
  `ParamDecl::parameter_list_value`. A callable pack whose contract is
  lowered after later binders were declared (`*fs: def() thin -> None,
  n: Int`) is declared at its source position by
  `ParamDecl::insert_value_pack` (`insert_pack`, which `push_pack` is the
  at-the-end case of). `ParamDecl::pack_list` and
  `list_pack` relate the two, `is_pack_list` tells the list binder,
  `source_argument` reads a pack's list from an argument list, and the
  checker's `bind_pack` (`declarations.rs`) and the elaborator's
  `bind_explicit_value_arguments`/`bind_instantiated_arguments` bind the
  list binder from the pack's arguments. A type pack (`*Ts: Tr`) declares
  the same two binders (`ParamDecl::push_type_pack`, sharing
  `push_pack`'s insertion and renumbering; the checker's `push_param`
  computes the `Tr` argument): its list binder is the `ParamDecl::Type {
  variadic: true }` renamed `Ts.values` and made infer-only, whose
  `ParamDecl::binder` and `list_reference` still spell `*Ts` and `Ts`
  (`ParamDecl::spelling`), and the visible `*Ts` is a `ParamDecl::Value`
  typed `TypeList[Tr, Ts]` (`LangItem::TypeList`), bound to
  `ParamDecl::type_list_value`. `is_type_pack`/`is_value_pack` tell the
  visible binders apart, `pack_value` answers either's `{}`
  (`is_pack_value` recognizes one in an argument list), `type_pack_list`
  finds a type pack's list binder by the pack's name, and
  `sole_type_pack` recognizes a struct keyed on its lone pack (`Tuple`,
  `Variant`). `declared_pack_arguments`/`canonical_pack_arguments` and
  `lone_pack_arguments` (`types.rs`) regroup an elementwise argument list
  into the list and its `{}`, and a rewrite expands a spread beside the
  `{}` (`spread_struct_arguments`). `MetaTy::value`
  canonicalizes that type and `MetaTy::value_ty` inverts it, so every
  binder's meta-type is its declared type's (`ParamDecl::binder_meta`,
  `mojito-types`, `types.rs`), read by `annotations::value_parameter_expr`
  and the MIR scope verifier. `ParamDecl::value_element_ty` reads the type
  each bound value has (a bracket argument is checked against it).
  `annotations::pack_scope` maps the pack's name to its list binder
  (`annotations::pack_list_expr`), and `value_scope` maps a value or type
  pack's to its visible binder, which `declare_value_parameters`
  (`scopes.rs`) declares at its `ParameterList[T, vs.values]` or
  `TypeList[Tr, Ts.values]` type (a struct's `Self.vs`/`Self.Ts` through
  `self_pack_visible`). `Checker::value_pack_named` and `type_pack_named`
  resolve a pack to its list — the bare name through
  `value_pack_in_scope` or `type_pack_in_scope` (`constraints.rs`), which
  read the list off the visible binder's type (`visible_pack_list`), a
  struct's own `Self.values` through `self_value_pack`.
  `type_pack_subscripted` is the subject of a type pack's element read in
  `build_ct`: the pack itself or its `TypeList` member spelled out
  (`Self.Ts.__getitem_param__[0]`, the read `Self.Ts[0]` is sugar for).
  Only a
  parameter position reads the list itself: `compile_dependent_ct_expr`'s
  `Index` arm makes `values[i]` a `ListGet` (upstream's
  `__getitem_param__`, roadmap R800), while a `comptime for` over it steps
  its `ParameterList` iterator. Its length is the bundled
  `ParameterList.size` member, read through the value (`values.size`) by
  the instance arm of `infer_member` (`indexing.rs`, any struct's value
  member) or, at run time, by `ParameterList.__len__`; a parameter-position
  `len(values)` is a lifted application of that call. `size` is upstream's
  bracketed `#kgen.param_list.size` body (`Checker::mlir_bracket_attribute`,
  below). A pack's `values.values` is its
  raw list, `ParameterList`'s own value parameter read through the
  application (`Checker::struct_value_member` / `struct_parameter_at`,
  `constraints.rs`, which also serve `S[7].n`); a compile-time position
  reads a raw list as `KGENParamList[T]`, a runtime one is rejected
  (`comptime_validation::raw_list_runtime_read`). Any other pack read
  (`for v in values`, any runtime index, a whole binding, `Self.values`)
  reads the visible binder, a value of the bundled
  `ParameterList[T, values.values]` (`stdlib/std/builtin/variadics.mojo`,
  over `_MLIR.KGENParamListType`, with `_ParameterListIter`), as any value
  parameter is read: a `CheckedOp::ParamConstant` the elaborator substitutes with the
  binder's `{}` constant (`infer_member`'s `Self.n` arm for
  `Self.values`, which `places::is_parameter_read` treats as a parameter
  read and MIR's `place_chain` ends at). A type
  pack read as a value (`var l = Ts`, `len(Ts)` at run time, `Self.Ts`)
  reads its visible `TypeList[Tr, Ts.values]` binder the same way, its
  `{}` bound by the elaborator wherever the list is
  (`mono::unify::bind_pack_values`), and a run-time read of a `comptime`
  binding of a `TypeList` value spells
  its initializer again under the read's derived identities
  (`Checker::infer_type_list_binding_read`, the `Identifier` fallback of
  `infer_impl`). The
  checked arena and HIR (the read's operand is that construction's node)
  lower it in the read's place,
  and `origin_place` / `materialize_borrow_owner` treat the read as that
  temporary. A spread construction binds a variadic value parameter to its
  raw list (`_ParameterListIter[*ParameterList[Self.values]()]`,
  `Checker::parameter_list_spread`, `resolve_use_params`). The checker
  resolves upstream's `__mlir_type[`!kgen.param_list<`, T, `>`]` body
  (`Checker::mlir_applied_type`, which reads a bracketed spelling as text
  with operand holes through `types::mlir_type_spelling`, then
  `mlir_param_list_type`, `type_resolution.rs`).
  The same reader resolves `SIMD`'s ``!kgen.simd<length, dtype>`` storage
  type to `TyKind::KgenSimd` (`types::mlir_value_operand` reads each
  operand, `mlir_index_operand` the length slot: a `SIMDLength`'s
  `_mlir_value`, whose length the slot holds).
  `TyKind::KgenSimd` is the storage, a type apart from the `SIMD`
  application it stores, with its slots: `types::simd_storage`/`storage_simd` convert
  between the two, `types::kgen_simd_ty` builds one, and
  `types::mlir_type_named` reads `` `!kgen.scalar<dtype>` `` by
  `Dtype::kgen_mnemonic`. `Checker::member_type` gives a vector's
  `_mlir_type`, `infer_storage_construction` (`call_inference.rs`) demands
  it of `mlir_value=`, and `method_calls/pop_ops.rs` types `pop` operands
  and results by it. Inference solves it as its vector
  (`generics::solve_value_args`; mono's `substitute_ty` substitutes it).
  The same reader resolves ``!kgen.simd<length, address>`` to
  `TyKind::KgenAddressSimd`, a vector of addresses whose only slot is the
  width, which those same arms solve and close as an `int` vector's;
  `types::mlir_type_named` reads its literal-width spelling, and
  `LayoutCx::layout_of` lays it out as `width` pointers.
  `symbol::ty_raw` keys it `__KgenSimd$…` from the resolved type, so an
  overload over either keys alike at its declaration and its call. `v._mlir_value` is the declared struct's
  field read (`Checker::member_type`'s struct-field lookup), a
  `Proj::Field` or `field.get` in MIR, and `self._mlir_value = s` a field
  initialization of `out self`. `MirDeclarations::field_types` answers a
  `SIMD`'s one field through `MirDeclarations::struct_instance` (the
  instance the elaborator declares for every closed `SIMD` a discovered
  body holds, in `discover_instance_structs` through `declare_simd_instance`, or
  else the `SIMD` template at its arguments, where an application to the
  template's own binders is its declared fields,
  `types::struct_field_types`), so `sroa`
  splits a `SIMD` slot into that field, and `canonicalize` folds a
  `SIMD`'s `struct.create`/`field.get` pair (`StructFolds::extracted`)
  and, through `mir::fold::{struct_create, field_get}`, a `struct.create`
  of a constant storage and the storage of a constant `SIMD`, upstream's
  `kgen.struct` folds. The constant folder (`const_ct_value`, `ct_const`)
  reads a `!kgen.simd` register as holding its vector's constants
  (`types::storage_value_ty`), as upstream folds `pop` ops over
  `!pop.simd` attributes, so a builtin op's storage result stays storage
  and its `SIMD` a `struct.create` of it. The checker types a literal
  conversion (`#pop.int_literal_convert<…> : Self._mlir_type`) at the
  storage it names (`build_literal_convert`, `fold_literal_convert`), as
  it does a typed `#kgen.simd<…> : !kgen.scalar<…>` attribute
  (`ParamContext::typed_constant`), `ParamContext::struct_value` folds a
  `SIMD` created from a constant storage to that constant, and
  `ParamContext::field` reads a constant `SIMD`'s storage. A `Bool`'s
  `_mlir_value` is its `!kgen.scalar<bool>` storage (`bool_storage`). The
  elaborator's `rebind` judge (`verify::types_agree`) takes a `SIMD` and
  its storage across, as the pin's `rebind` does. The verifier's
  `verify_struct_creation`, `canonicalize`'s `StructFolds::position`,
  the VM's loader (the instance's native layout), and Pliron's
  struct ops (`kgen_to_llvm/lower_kgen_to_llvm/aggregates.rs`) read a closed `SIMD` as its declared instance
  (`MirDeclarations::struct_instance`). Below the check a
  vector lowers to its storage, as upstream's `LowerKGENToLLVM` lowers
  the `SIMD` struct to its field: `MirDeclarations::translated_type`
  unwraps a `SIMD` to its instance's one `!kgen.simd` field as it does
  any one-field register-passable struct, layout (`LayoutCx::layout_of`)
  lays a vector out as its storage, and Pliron's `lower_ty` (through
  `translated_type`) and `simd_dims` classify the storage, so a
  one-lane storage stays an SSA scalar. The storage is never read back
  as a vector; the elaborator's `discharge_rebinds` gives a
  `Self(mlir_value=s)` rebind chain's root, read only by the chain, the vector it
  is rebound to, so a display reads the `SIMD`.
  The bundled struct conforms to `Writable` where its element type does
  (`_write_elements`, `write_to`, `write_repr_to`, upstream's members).
  `ParameterList.get_span` is upstream's body: the list's
  `#pop.variadic_to_array` (`Checker::mlir_bracket_attribute`,
  `ParamContext::variadic_to_array`, `ParamOp::VariadicToArray`) passed
  to `stdlib/std/builtin/globals.mojo`'s `global_constant`, whose
  ``__mlir_op.`pop.global_constant`[value=value]()``
  (`Checker::infer_global_constant_op`, `method_calls/mlir_op.rs`;
  `MlirOpKind::GlobalConstant`) MIR lowers to `MirInstr::GlobalConstant`
  over the `Const::Param` value, the elaborator closes
  (`Instantiation::process_global_constant`),
  the VM writes once into a `Constant` allocation
  (`Loader::decode_global_constant`, `Op::ConstantAddress`), and the
  native backend interns as a private constant global holding the
  value's image (`intern_image`, `kgen_to_llvm/lower_global_pop_to_llvm.rs`).
  A pack of callables' array holds each bound
  function's symbol (`ParamContext::constant_as` at a `ParamList` of a
  function type): the VM images each as its `{invoke, env}` value, the native
  backend's constant holds each `invoke` as a symbol address
  (`intern_image`), the elaborator enqueues each
  function (`Specializer::enqueue_function_value`), and
  `SymbolTable::closed_function_uses` (`mojito-ir`) counts each as a use. A call through an element
  (`fs[i]()`) is spelled as the invocation of the subscript
  (`Checker::infer_pack_element_call`, `comptime_validation.rs`). A
  reference the VM reaches through a heap pointer is an address into the
  heap allocation, so it outlives the slot that held the pointer. A pack spread
  whole into brackets (`Pack[*vs]`, `total[*vs]()`) binds the callee's pack
  to it (`Checker::value_pack_spread`, read by the bracket binding in
  `checker/declarations.rs`); the call carries the list in its
  instantiated arguments alone, the caller's `vs.values` reference or a
  list of the elements, and mono binds the pack from them
  (`bind_instantiated_arguments`, `mono/infer.rs`, a list of
  constructions element by element through `elementwise_list`) and folds the constants
  in each unrolled copy too (`Instantiation::process_comptime_for`).
  `Flatten::literal_or_name` and
  `param_value_register` (`mir/lower_expr/expr_access.rs`) lower it; the
  pack operand is never lowered. `verify/scope.rs` checks its binders and
  `verify/concrete.rs` rejects a survivor.
- `Specializer::param_constant`
  (`mono/specializer.rs`) folds it per instance to the constant typed by
  its register — a display application's answer is the frozen `Array`
  `ParamContext::answer_queries` keeps — and a reflected field-name list
  read at an `Array` constructed instead (R900;
  `constructed_parameter_constant`, `array_display_construction`,
  `mono/substitute.rs`, through the list-literal initializer
  `ConstructionDecls::list_literal_constructor` finds, the call MIR lowers a
  display to): a length through `eval_ct`,
  a membership or conformance as a `GenericConstraint` through
  `constraint_holds` (`mono/availability.rs`). `eval_ct`
  (`mono/symbolic.rs`) answers a reflection query through
  `ParamContext::answer_reflections` with `reflection_answer`, which reads
  the bound struct's fields off `Bindings::struct_shapes`
  (`declared_struct_instance`, `mono/substitute.rs`, which reads `SIMD`'s
  declaration too, as `close_field_index` does; `struct_instance` keeps
  `SIMD` out for its compiler-owned member rules) and applies
  `ReflectQuery::answer`; an unanswerable query
  (`ParamError::Reflect`) is a `MonoErrorKind::Instantiation` error that
  `param_constant` propagates. It then answers a builtin application
  through `ParamContext::answer_builtin_applications` and
  `builtin_application_value` (`param_expr.rs`): a `DType` float-format
  query at a float dtype is its `Int`, and at any other is
  `ParamError::Constraint`, the same instantiation error.
  `ParamContext::evaluate` answers them too;
  `ParamContext::replace` does not, since an application stays symbolic in
  a type. The checker's producer is
  `record_reflection_value` (`checker/reflection.rs`).

## Trait-valued parameters (2026-10-20)

- A trait used as a value is `CtValue::Trait` (`mojito-types`, `ct.rs`), its
  type the trait metatype `TyKind::AnyTrait` (`types.rs`, upstream's
  `AnyTraitType`, displayed `AnyTrait[...]`), each over the canonical trait
  set `types::trait_set` builds. `CtValue::is_trait_valued` answers a trait
  or a parameter expression over a trait-valued binder, which
  `is_parameter_attribute` counts as having no run-time form.
- A type binder or a trait read as an expression is typed by its metatype
  (`Checker::type_name_metatype`, `checker/inference.rs`; a `&` composition
  in `infer_impl`'s `Infix` arm): `TyKind::Trait` over the binder's bound
  (`binder_metatype_traits`), or `TyKind::AnyTrait`. `types::is_metatype`
  answers such a type; HIR lowers a discard or statement of one to nothing
  (`is_metatype_value`, `mojito-hir`), the `VarDecl` check rejects binding
  one, `infer_infix` reports its missing operator method, and the concrete
  MIR verifier rejects a register of one.
- A struct type read as an expression (a name or an application) is typed
  by its struct metatype `TyKind::AnyStruct` (`types.rs`, displayed
  `AnyStruct[S]`), through `Checker::metatype_of` (`comptime_validation.rs`)
  from `type_name_metatype` and `infer_impl`'s bracket arm. `Checker::infer`
  records no fact for one, so a probe typing a type operand leaves nothing
  behind; a discard or statement records its own
  (`record_discarded_metatype`). A call argument of a metatype is
  `TypeError::MetatypeArgument` (`argument_mismatch`, `call_inference.rs`),
  and a missing member through one `TypeError::NoTypeAttribute`.
- The checker types `type_of(...)` (an annotation, and a type-parameter
  bound) through the builder's `type_of_operand` (`constraints.rs`), which
  maps a trait operand to the metatype through `Checker::trait_value` (`traits.rs`),
  which drops a trait another one implies (`trait_implies`), so the binder
  classifies as an ordinary `ParamDecl::Value`; its default goes through
  `trait_param_default` (`declarations.rs`).
- `Checker::resolve_trait_param_arg` (`type_resolution.rs`) binds a trait, a
  composition, or a trait-valued binder in scope, accepts it when
  `traits_satisfy` its bound, records it as the argument's attribute, and
  otherwise reports `TypeError::ParamValueType`. MIR passes no register for
  it, as for any call's bracket argument (`Flatten::param_arg_regs`), mangling spells it `T`
  (`encode_specialization_value`), and concrete MIR rejects a register of
  the metatype (`verify/concrete.rs`).
- The elaborator classifies the binder by `any_trait_source_type`
  (`mojito-comptime`, `comptime.rs`).
- A trait constant (`comptime MyTr = Copyable & Movable`) is a
  binderless `comptime` value in `Checker::local_comptime_parameters`: a
  `ParamExpr` constant `CtValue::Trait` typed `AnyTrait[declared]`, its
  annotation's metatype. `Checker::bind_trait_constant` (`traits.rs`)
  checks the annotation and binds it; `check_program`'s
  `bind_module_trait_constants` (`statements.rs`) binds module ones ahead
  of the constant fold and again once the traits register, recording them
  in `Checker::module_trait_constants`, which the alias and constant
  passes skip; the `Comptime` arm of `check_stmt` binds a local one. It
  crosses a package through the interface's `comptime_parameters`.
  `trait_value` returns a `TraitValue` (the traits, and its metatype's
  bound), expanding each constant through `Checker::trait_constant`; a
  bound expands one in `classify_params_in_scope` (`declarations.rs`), and
  `conforms_to`'s readers go through `Checker::conformance_traits`.
- An origin parameter (`o: Origin[mut=m]`, `o: OriginSet`) is a
  `ParamDecl::Origin` (`mojito-types`, `types.rs`) declared in place, its
  `mut=` binder an infer-only `ParamDecl::Value`.
  `Checker::classify_param_list` (`declarations.rs`, through
  `origin_binder_decl`, which resolves the binder's annotation to
  `std.origin`'s `Origin`) classifies the whole list, which a struct keeps
  (`StructInfo::params`, its `GenericSite::Struct`), and so do a
  function's or callable type's `GenericFuncTy::decls`, a method's
  `MethodSig::declared`, and a function's or method's `GenericSite` row
  (`def_signature_in_scope`, `statements.rs`;
  `method_signature_owned_by`, `traits.rs`;
  `lower_anonymous_callable_type`, `declarations.rs`, which scopes a
  callable type's own list over its signature through
  `Checker::callable_type_params`, read first by
  `enclosing_origin_type_param`, `origins/binders.rs`). A function whose
  only binders are origins stays a `Func`. `origin_binder_decl` also
  rejects a `mut` argument that is not a `Bool`. The checker's
  `enclosing_param_decls` (`checker.rs`) mirrors `enclosing_type_params`
  classified, list by list, in the same `OriginParamId` domain; it is set
  wherever that list is (`enter_struct_scope`/`exit_struct_scope`,
  `method_signature_owned_by`, `traits.rs`; `check_method`,
  `declarations.rs`; `in_def_context`, `statements.rs`;
  `lower_parameterized_member`, `constraints.rs`). Origin signatures
  read their binders from a classified list only, through
  `origins::origin_decl` and `origin_decl_mutability` (`origins/sig.rs`):
  `lower_ref_param_sigs`, `lower_ref_sig`,
  `view_return_origins`, `sig_origin_for_binder`,
  `lower_sig_origin_expression` and `ref_binding_is_writable`
  (`origins/subst.rs`), `lower_ref_sig_resolved` and
  `delegated_call_ref_sig`, the free function
  `validate_origin_signature` (`origins/interior.rs`, run on the list
  once it is classified), and `function_signature_type`
  (`type_resolution.rs`), whose context `lower_anonymous_callable_type`
  builds. A contract over a callable's own origin binder names the binder
  (`SigOrigin::Bound(Origin::Param(o))`); `origins::bind_ref_binders`
  (`origins/subst.rs`) binds the binders a call leaves open from the `ref`
  arguments naming them (`bind_ref_binders_with_receiver` also from a
  method's receiver clause, `MethodSig::self_ref`), for `solve_call_origins_with_bool_bindings`
  (`origins/solve.rs`), `MethodSig::call_ref_return` (`checker.rs`), and a
  body's return check, and `bind_sig_origin` rebinds the ones a bracket
  binds (`Checker::bind_bracket_origins`, `generics.rs`). A checker site holding a
  declared AST list (`enclosing_type_params`, a parameterized member's or
  generic alias's `params`) looks an origin binder up through
  `Checker::origin_binder`/`origin_binder_at` (`generics.rs`), which
  classify it through `origin_binder_decl` with its siblings in scope, and
  `Checker::is_origin_metadata`/`declares_origin_metadata` add the `mut=`
  binder one names; `Checker::declared_origin_mutability`
  (`origins/construct.rs`) gives a reference's mutability through it, the
  `mut=` binder its declared type names, one its list classified by
  spelling alone resolved to the binder in scope. The classification reads an origin
  binder's mutability from its built `Origin[mut=…]` type's `mut` argument
  (`Checker::origin_annotation_mutability`, `declarations.rs`): a sibling
  binder by its name, an enclosing struct's binder (`Origin[mut=Self.mut]`)
  by its identity. A bracket's `mut=` argument is built by the one builder
  as any `Bool` argument (`Checker::origin_mutability_argument_value`,
  `generics.rs`), and an origin's `mut=` binder reads the enclosing
  struct's own binder through `Checker::own_struct_binder_read` before any
  bare name (`Checker::mutability_binder_read`, `origins/construct.rs`);
  `Checker::{enclosing_origin_mutability, rooted_binder_mutability}` give
  the declared mutability of an enclosing origin binder, and of the one an
  origin is rooted in.
  `Checker::classify_params` returns the argument view
  (`ParamDecl::{argument_binders, argument_decls, argument_view}`), which
  every consumer aligning binders with arguments reads, while a body's
  value scope binds the whole list's value binders, each `mut=` binder
  (`ParamDecl::mutability_binders`) included, and each origin binder as a
  value of its `Origin[mut=m, _mlir_origin=o]` type
  (`ParamDecl::origin_value_ty`, which `ParamDecl::binder_meta` reads, and
  the origin arms of `annotations::value_scope`,
  `Checker::self_param_ct_value`, and `Checker::infer_member`'s `Self.o`);
  a function's or method's signature resolves under its whole list, `mut=`
  binders included (`def_signature_owned_by` and the struct method
  signature in `traits.rs`), so `where o.mut` reads the binder and an
  instance slot the binder decides holds its read
  (`Checker::origin_mutability_slot`, `origins/construct.rs`), which every
  call path binds over the callee's whole list (`Checker::call_values`,
  `Checker::resolve_call_dependent_ty`) and defers where the call leaves it
  open (`Checker::defer_mutability_reads`, over
  `types::defer_mutability_reads`). A struct's `Self` holds its `mut=`
  binder (`ParamDecl::self_arguments`; a member reads it through
  `Checker::own_struct_binder_read` and `Checker::self_struct_params`), and
  every substitution of an instance into a member or field type binds it:
  the checker's receiver substitution (`Checker::substitute_at`,
  `substitute_at_instance`, both over `Checker::bind_instance_mutabilities`,
  `generics.rs`), a parameterized member's application
  (`type_resolution.rs`), a fieldwise construction
  (`Checker::own_mutability_values`), inline-parametric's owner instance
  (`Instantiation::new`), MIR's `MirDeclarations::field_types` (over
  `types::bind_instance_mutabilities`), and the elaborator's owner bindings
  (`unify::bind_mutability_args`, which erases an undecided one)
  (`Checker::declare_value_parameters`, `scopes.rs`; `check_def_inner`,
  `statements.rs`; `check_method`, `bind_and_check_method`,
  `declarations.rs`). The elaborator keys an instance on the read ones
  (`Specializer::mutability_arguments`, `nested_bindings`,
  `native/mono/specializer.rs`). Readers of the argument view: `StructInfo::decls`, `MethodSig::decls`,
  `GenericFuncTy::{argument_view, argument_binders}`,
  and `CheckedSignature::argument_binders` (`checked.rs`). A `where` clause
  attaches to the last argument binder (`ParamDecl::clause_constraints`);
  a function's attaches to its whole list's last type or value binder,
  an origin's `mut=` binder included
  (`ParamDecl::generator_clause_constraints`), whose clauses a call checks
  over its solved whole-list arguments
  (`Checker::validate_mutability_clauses`, `call_inference.rs`) and a
  signature compiles in its whole-list scope. A method's `where` clause
  reads its struct's whole list (`Checker::method_constraint_result`,
  `generics.rs`), so `where Self.mut` reads the receiver's `mut=`
  argument.
  MIR lowers the whole lists (`CheckedSignature::parameters`, a struct
  row, an initializer's struct prefix); code below the check that aligns
  a declaration's binders with arguments reads
  `FunctionDeclaration::{argument_view, argument_binders}` and
  `StructDeclaration::{argument_view, argument_binders}`
  (`mojito-checked`, `declaration.rs`). A package's struct row and its
  methods' and functions' lists are projected from the lowered
  declarations and joined back from them (`DeclarationInterface::project`,
  `join`, `interface.rs`). MIR text spells the binder `origin_binder`
  (schema 1.186). A lowered call's `param_decls` and a selected
  contract's `CheckedCallContract::param_decls` are the callee's whole
  list (`MethodSig::declared`, `GenericFuncTy::decls`), an explicit origin
  argument an erased `MirParamArg` named by its binder
  (`Flatten::param_arg_regs`, `mir.rs`); the call's
  `instantiated_args` hold a value for every declared parameter (schema
  1.205): the check's `Checker::declared_call_arguments`
  (`checker/origins/construct.rs`) places each origin binder's solved
  origin and each `mut=` binder's mutability (a raw binder no bracket or
  place binds takes the binding of the sibling naming it as its
  `_mlir_origin`, `ParamDecl::raw_origin_source`), for a free call
  (`record_generic_application`), a method call
  (`MethodInstantiation::declared`, `method_declared_arguments`), a
  construction (`record_construction_instantiation`,
  `bind_constructed_origins`, `construction_arguments`, whose struct
  prefix `Checker::constructed_prefix` takes from the constructed
  instance's own arguments wherever it decides them, its `mut=` slots
  included), and a conversion
  (`conversion_instantiation`, its constructor's own `mut=` binders from
  the origins the source binds, `Checker::own_origin_mutabilities`);
  `ParamDecl::constructor_call_arguments` (`types.rs`) takes an instance
  type's arguments, one per struct parameter, before a constructor's own
  for the calls MIR synthesizes (`struct_arguments`, `restated_arguments`,
  `constructed_arguments`, `build_variadic_list`), and
  `ParamDecl::argument_view_arguments` takes the view's solutions for a
  nested body's generator scope. `verify_param_arguments` rejects any other
  length. `nested::upgrade_call_parameter_lists` widens an artifact's call
  before schema 1.204, and `nested::upgrade_instantiated_arguments` its
  solved arguments before 1.205.
- A type binder bounded by a trait-valued sibling (`T: Tr`, `*Ts: Tr`) is a
  `ParamDecl::Type` whose `trait_param` names that sibling (upstream's
  `ParamType`) and whose `bounds` hold the sibling's declared set, the
  body's view. The checker classifies it in `classify_params_in_scope`
  through `sibling_trait_binder` (`declarations.rs`) and records it in
  `Checker::trait_bounded_binders`, which `archetype_conformance`
  (`traits.rs`) reads to destroy such a value by the generic default; the elaborator's
  `classify_ct_param` (`comptime/params.rs`) agrees.
  `Checker::validate_trait_parameter_bounds` (`checker.rs`), beside
  `validate_callable_parameter_bounds`, checks each argument against the
  trait the sibling received and reports `TypeError::ParamValueType`.
- A trait used as a type is `TyKind::Trait` (upstream's `TraitType`,
  displayed `A & B`), a raw list's element in `KGENParamList[AnyType]`.
  `DependentType::resolve` maps a trait constant to it, and
  `MetaTy::value` reads a value of a trait type (or of a trait-valued
  binder's dependent type) as a type. `Checker::trait_type_arg`
  (`type_resolution.rs`) resolves a trait, a composition, or a trait-valued
  binder where a trait is a type: a raw list's element
  (`mlir_param_list_type`) and a `!kgen.type` binder's argument
  (`resolve_param_arg`, `lower_assoc_application_arg`).
- A type pack's `Ts.values` is the pack itself, `TypeList`'s own `values`
  parameter read through `type_list_member`, typed by `Checker::type_pack_list_ty`
  (`comptime_validation.rs`) as a list of the pack's bound or of `Tr`;
  `CtValue::is_metatype_valued` gives it no run-time form. An infer-only
  trait binder solves from such a list in `solve_trait_binders_from_lists`
  (`declarations.rs`), a later parameter's type sees the bound trait
  through `with_trait_arguments`, and `Checker::param_list_converts`
  (`traits.rs`) accepts a list of a refining trait or reports
  `TypeError::ParamListConversion`. `MetaTy::is_trait_metatype_of` lets a
  trait-valued binder forward to one of a weaker bound.
- Upstream's KGEN metatype `` __mlir_type.`!kgen.type` `` is
  `TyKind::TypeType` (displayed `__TypeOfAllTypes`), the value of a
  `comptime` alias of it (`Checker::fold_ct_expr`, `constraints.rs`)
  and of the annotation (`build_ct`'s `mlir_member`), each through
  `types::mlir_type_named`. A parameter it types is a type binder:
  `fold_kgen_type_parameters` (`comptime/synth.rs`, run by
  `prepare_importing` over a new `MutVisitor::visit_type_param_mut` hook)
  rewrites one spelled directly, through a module alias (the program's own
  or the package's elaborated one), or through one of the program's own
  structs' member aliases to the bound `types::TYPE_OF_ALL_TYPES`, which
  `Checker::conforms_to` grants every type and `trait_implies` lets imply
  no other trait.
- Upstream's `` __mlir_type.`!pop.int_literal` `` and
  `` __mlir_type.`!pop.float_literal` `` are `TyKind::PopIntLiteral` and
  `TyKind::PopFloatLiteral` (displayed
  `types::POP_INT_LITERAL_TYPE_SPELLING`/`POP_FLOAT_LITERAL_TYPE_SPELLING`,
  named by `types::mlir_type_named`), the types of the `value` parameters
  of `IntLiteral` and `FloatLiteral` (`stdlib/std/builtin/int_literal.mojo`,
  `float_literal.mojo`, exported by the prelude through
  `implicit_public_identity` and its import). Their values are
  `CtValue::PopIntLiteral`/`PopFloatLiteral`, which
  `CtValue::literal_value` reads from a literal's `.value` (`(4).value`,
  `Checker::literal_operand` and `reads_literal_value`, `constraints.rs`);
  like a KGEN string they are compile-time only
  (`CtValue::is_compile_time_only`, `types::has_no_llvm_type`), mangle as
  the `J`/`G` codes (`encode_specialization_value`, `mojito-symbol`), and
  round-trip in MIR text as `ct_pop_int_literal`/`ct_pop_float_literal`.
  `mlir_bracket_attribute` reads the structs' attributes as
  `ParamOp::IntLiteralConvert` (under `#kgen.cast_to_builtin`, for
  `IntLiteral.__mlir_index__`), `IntToFloatLiteral`, `FloatToIntLiteral`,
  and the `FloatLiteralIsNan`/`IsNegZero`/`IsNormal` predicates
  (`literal_attribute_op`), built by
  `ParamContext::build_literal_attribute` and folded by
  `fold::fold_literal_attribute`. A bare `IntLiteral` or `FloatLiteral`
  parameter is auto-parameterized like any bare struct
  (`auto_parameterize.rs`), and the checker's unifier (`generics.rs`'s
  `solve_value_args`) binds a `FloatLiteral[v]` binder from an integer
  literal through `types::int_literal_as_float`; the elaborator binds it
  from the call's record.
- Upstream's `` __mlir_type.`!kgen.string` `` is `TyKind::KgenString`
  (displayed `types::KGEN_STRING_TYPE_SPELLING`), the type of a
  `StringLiteral`'s `value` parameter, and its values are
  `CtValue::KgenString`. `CtValue::literal_value` reads a compile-time
  string's `value` (`ct::LITERAL_VALUE_MEMBER`) for every evaluator:
  `Checker::fold_ct_expr` and
  `compile_dependent_ct_expr` (`constraints.rs`), and the member typing in
  `indexing.rs`, which types it in a compile-time position and rejects it
  at run time (`comptime_validation::kgen_string_runtime_read`, also for a
  binder read in `inference.rs`). `fold_kgen_type_parameters` spells a
  parameter typed by an alias of it as a value binder of the direct
  spelling, and a local `comptime` of one is compile-time only
  (`Checker::reads_literal_value`, `bind_compile_time_only_value`, which
  also binds a `TypeList` value and checks its annotation through
  `check_type_list_annotation`).
  `CtValue::is_compile_time_only` makes a bracket argument of one, or of
  a closed raw list of types, an attribute with no run-time form (`bracket_attribute`,
  `is_parameter_attribute`).
  `param_expr::fold::fold_infix` gives it no operator, and
  `conformance::reflects_no_conformance` makes a closed `conforms_to` over
  it `False` (`check_ct_bool`, `Checker::conformance_query`).
- Upstream's `` __mlir_type.`!kgen.deferred` `` is `TyKind::KgenDeferred`
  (displayed `types::KGEN_DEFERRED_TYPE_SPELLING`), the type of an untyped
  `` __mlir_attr.`#…` `` and of a function result returning one, and its
  values are `CtValue::MlirAttr` (MIR `ct_mlir_attr`). An attribute has
  no native layout, so the VM holds it in the frame's attribute table
  (`Op::Attribute`), which no op inspects, and a
  read of one is `Const::Value(ct_mlir_attr)` (`Const::of_parameter_value`,
  paired with an attribute-typed register by `verify/instr.rs`), so a
  function returning one runs as an elaborator request.
  `types::has_no_llvm_type` names the types whose values are attributes
  only: the concrete verifier admits them, and
  `verify::llvm_translation_findings` rejects a signature, call result,
  or value of one that survives the pipeline. `Checker::infer_member` (`indexing.rs`) and `build_ct`
  (`constraints.rs`) read an attribute through
  `comptime_validation::mlir_attribute`, which gives a typed `X : T` one
  the constant and type of `T`: an `` `N : index` `` a `CtValue::Index`,
  and a `` `#kgen.simd<…> : !kgen.scalar<dt>` `` (or `!kgen.simd<n, dt>`)
  a `CtValue::Simd` at its storage type, its lanes parsed by
  `ct::CtLane::parse_attribute`; a typed constant reads at run time too.
  The parser makes every bracketed `__mlir_attr[…]` one subscript node
  (`parser/suffix.rs`), which `Expr::bracket_application` reads as one
  application of its pieces, and `types::mlir_attribute_spelling` joins its
  pieces verbatim, a `{}` hole per operand, beside `mlir_type_spelling`
  over the same piece walk (a backtick-stropped piece is told from a bare
  name by its span). `Checker::mlir_bracket_attribute` (`constraints.rs`,
  reached from `build_ct`, and at run time from `infer_impl` through
  `Checker::read_attribute`, `indexing.rs`, which the dotted form shares)
  reads an operand-free one as the dotted form, and over a raw list
  `#kgen.param_list.size` as `ParamContext::list_length` cast to `index`
  and `#kgen.param_list.get` as `ParamContext::list_get`, and over a
  `StringSpan` and a list of them `#kgen.param.expr<data_to_str, …>`
  (upstream's `_get_kgen_string`, `stdlib/std/collections/string/
  string_span.mojo`) as `ParamOp::DataToStr`, which
  `fold::fold_data_to_str` (`mojito-types/src/param_expr/fold.rs`) folds
  to a `CtValue::KgenString` by reading each frozen view's pointer slots
  and length (`Checker::bracket_operand` reads a `+` operand as KGEN's
  splice, `Checker::bracket_raw_list` checks the list type), and over two
  `!kgen.string`s `#pop.string_concat` (`StringLiteral.__add__`'s result
  type) as `ParamOp::StringConcat`, which `fold::fold_string_concat` folds
  once both texts are known, and over a raw list
  `#pop.variadic_to_array` (`ParameterList.get_span`'s constant) as
  `ParamOp::VariadicToArray`, which `fold_primitive` folds to a
  `CtValue::PopArray` once the list is closed; any other is rejected. The VM holds a
  `!kgen.string` as the `MjStrDesc` over its interned text, and
  `verify::llvm_translation_findings` refuses
  one that survives the pipeline. A body whose result is `!kgen.deferred` runs only at
  compile time (`Checker::deferred_result_bodies`): elsewhere a run-time
  read is `kgen_deferred_runtime_read` and a run-time call
  `kgen_deferred_runtime_call` (`Checker::reject_runtime_deferred_call`,
  `inference.rs`). `ListedCallable::applicable` admits such a result,
  even on a non-builtin `self` method (`FastMathFlag._mlir_attr`), so its
  call is an application; `Checker::builds_attribute` makes a local
  `comptime` of one compile-time only, and `is_module_constant_attribute`
  folds a module one. `fastmathFlags=` takes any compile-time one
  (`Checker::fastmath_flags`, `method_calls/pop_ops.rs`), checking a closed
  attribute with `mlir::is_fastmath_attribute` and recording it on the op
  (`comptime_validation::mlir_attribute` rejects a misspelled
  `#pop.fmf<…>` where it is written). Concrete dead-symbol elimination
  (`eliminate_dead_concrete_symbols`) keeps a method only where something
  names it, so such a method, which only the comptime interpreter ran,
  leaves the concrete program (R1939).
- Upstream's `` __mlir_type.`!kgen.target` `` is `TyKind::KgenTarget`
  (displayed `types::KGEN_TARGET_TYPE_SPELLING`, listed in
  `types::has_no_llvm_type`), and its values are `CtValue::KgenTarget`
  over `ct::KgenTarget` (MIR `ct_kgen_target`), whose `parse` reads a
  `#kgen.target<…>` body and whose `field`/`has_feature` answer KGEN's
  reads. `comptime_validation::typed_mlir_attribute` reads a closed
  `#kgen.target<…> : !kgen.target` (upstream's `_empty_target`), and
  `comptime_validation::mlir_attribute_expr` makes
  `#kgen.param.expr<current_target>` the application
  `ParamContext::current_target` (`param_expr::CURRENT_TARGET_FUNCTION`),
  which the check keeps symbolic. `Checker::mlir_bracket_attribute`
  reads `target_has_feature` and `target_get_field` (`target_field_read`,
  `Checker::bracket_target`) as `ParamOp::TargetHasFeature`/
  `ParamOp::TargetGetField`, folded by `fold::fold_target_has_feature`/
  `fold_target_get_field`. The elaborator answers the application from
  `NativeTarget::kgen_target` (`mojito-native-core/src/target.rs`): in
  `symbolic::eval_ct_at` beside the layout queries through `LayoutOracle`, and in
  `Specializer::resolve_application` through `demand_current_target`.
  The library side is `stdlib/std/sys/info.mojo`'s `CompilationTarget`,
  whose string getters (`__triple`, `__triple_arch`, `__arch`, `_os`) read
  `KgenTarget::field` (`triple_arch` through `canonical_triple_arch`), and
  whose predicates and the free `is_gpu`/`is_nvidia_gpu`/`is_amd_gpu`/
  `is_apple_gpu` compare those fields as `StringLiteral` values.
  `ct::KgenTarget::stdlib_plugin` is the optional `stdlib_plugin` field
  (`ct::DEFAULT_STDLIB_PLUGIN` when omitted, `KgenTarget::OPTIONAL_FIELDS`),
  which the free `stdlib_plugin()` reads.
- `stdlib/std/_plugin/` is upstream's stdlib plugin package, in part:
  `_impl.mojo` (`CurrentPlugin`), `_trait.mojo` (`StdPlugin`,
  `PluginHooks`, `DefaultPlugin`, `DefaultPluginHooks`), and
  `selector.mojo` (`Plugin`, `_index_lt`). `CompilationTarget.stdlib_plugin`
  in `std/sys/info.mojo` names `DefaultPlugin.HookFor[Self()]` (R1694).
  The two modules import each other, as upstream's do, so the link hoists
  `_plugin`'s declarations ahead of `CompilationTarget`, which the check's
  order-independent passes (`Checker::check_program`'s shell, alias, and
  trait demands (`Checker::{serve_shell, serve_alias, serve_trait}`),
  the member-type demands (`Checker::check_struct_types_demanded`), and
  `declare_module_functions`) resolve.
  An alias reading a later shell registers that shell on demand
  (`Demand::Shell`), so `std.simd`'s `Scalar` above `struct SIMD` and
  `std.ffi`'s `c_int = Int32` resolve, and a read of a module constant
  still to settle settles it first (`Demand::Alias`), so every alias
  registers at its statement in the shells phase. The elaborator decides a
  `conforms_to` over a type that nests the current target
  (`Specializer::answer_conformance_subjects`, `subject_conforms`).
- Upstream's MLIR builtin `__mlir_type.index` is `TyKind::Index`
  (`Ty::index()`, displayed `types::MLIR_INDEX_TYPE_SPELLING`), resolved
  by `types::mlir_type_named`, which also reads
  `` __mlir_type.`!kgen.scalar<index>` `` as an `Int`'s `TyKind::KgenSimd`
  storage. It is what
  `Indexer.__mlir_index__` returns (`mc_infer.rs` types
  `Int`/`UInt`/literal receivers; `Checker::index_normalization_target`,
  `indexing.rs`, selects a struct's or bound's witness by that return), a
  run-time type both backends hold as `Int` (`lower_ty` in
  Pliron's `lower/types.rs`, `LayoutCx::layout_of` in
  `mojito-native-core`). Its compile-time value is `CtValue::Index`
  (MIR `ct_index`), which the VM images as an `Int` and its `Freezer`
  freezes back by type; the parameter domain's
  `IntDomain::Index` polynomial and `ParamOp::CastToBuiltin`/
  `ParamOp::CastFromBuiltin` (`ParamContext::cast_to_builtin`/
  `cast_from_builtin`, `param_expr.rs`; constants by
  `fold::fold_cast_to_builtin`/`fold_cast_from_builtin`) carry the casts
  between `index` and `Int`'s storage, `IntDomain::{IntStorage,
  UIntStorage}`, which `ParamContext::field` (`struct.extract`,
  `build_extract`) and `struct_value` (`struct.create`, `build_create`,
  `scalar_from_storage`, `int_of_index`) map to and from the scalar term
  by term (`map_polynomial`); a created atom is spelled
  `SCALAR_FROM_STORAGE_FUNCTION`.
  `Checker::scalar_storage_expression` (`constraints.rs`) builds from
  `__mlir_index__` and `Int(mlir_value=)` and `builtin_fold::mlir_op_operator`
  from the explicit ops; `ListedCallable::applicable`
  (`comptime_validation.rs`) admits any slot and result type.
  `MirInstr::BuiltinCast` (`builtin.cast`) is upstream's
  `pop.cast_from_builtin`/`pop.cast_to_builtin`: the checker's
  `builtin_cast_result` (`method_calls/pop_ops.rs`) types the explicit
  ops, `Int(mlir_value=i)` over an `index` is `std.simd`'s declared
  overload whose body spells one, and MIR's `Flatten::builtin_cast`
  (`lower_expr/mlir_op.rs`) emits it for those, for `__mlir_index__` (`expr_method.rs`), and after an `Indexer`
  normalization's call (`calls.rs`, `lower_expr/entry.rs`);
  `verify_builtin_cast` (`mir/verify/instr.rs`) checks it, the VM copies
  the register, and Pliron aliases the i64. `reflects_no_conformance`
  answers for it as for `!kgen.string`.
- Upstream's MLIR builtin `__mlir_type.i1` is `TyKind::I1` (`Ty::i1()`,
  displayed `types::MLIR_I1_TYPE_SPELLING`, MIR type `i1`), resolved by
  `types::mlir_type_named`. `Bool.__mlir_i1__()` (`mc_infer.rs`) and
  `index.cmp` (`index_op_result`, `method_calls/pop_ops.rs`) give one;
  `Bool(i)` (`ScalarConversion::casts_from`), `Bool(value=i)`
  (`infer_unbound_call`), and `Checker::record_implicit_conversion`'s
  stand-in for upstream's `@implicit Bool.__init__(value: i1)` take one;
  `Checker::condition_truthiness` rejects it as a condition.
  `builtin_cast_result` admits the casts between it and a `Bool`'s
  `!kgen.scalar<bool>` storage, which `builtin_fold::mlir_op_operator`
  folds as `Bool(mlir_value=s).__mlir_i1__()` and
  `Bool(i).__mlir_bool__()`. MIR holds it as a register type of its
  own: the verifier's `types_compatible` gives it no `Bool` counterpart,
  `verify_builtin_cast` admits it only beside `!kgen.scalar<bool>`, and
  `LlvmIntrinsic::signature_error` translates it as the `Bool` storage,
  both `i1` in LLVM. `require_bool` (`verify/structure.rs`) takes it as a
  condition, which an
  inlined `-> Bool` body returning `index.cmp` leaves. The VM holds an
  `i1`, a `!kgen.scalar<bool>`, and a one-lane mask in one byte, so its
  `builtin.cast` is a byte copy. A
  `Bool`'s `_mlir_value` is its declared field, read and stored as any
  held struct's.

## The compile-time branch and the request path (2026-10-03)

- `MirInstr::ComptimeIf { values: Vec<Const>, .. }` (`mir/ir.rs`) is a
  `comptime if` (HIR's `HirInstr::ComptimeIf`, built by
  `Flatten::lower_instr`), each value upstream's `i1` attribute, a `Bool`
  constant or a `Bool` parameter expression; each condition is lowered by
  `Flatten::comptime_condition` (`mir/lower_expr/entry.rs`) from the
  op's value (`CheckedStmtOp::ComptimeIf::values`,
  `CheckedMatchCase::condition_value`, `CheckedStmtOp::ComptimeAssert::value`,
  carried by HIR's `ComptimeIf`/`ComptimeAssert`) through
  `Flatten::comptime_test_value`, which respells a binder no
  enclosing declaration is by name (recorded in the whole condition's
  `NodeFacts::comptime_condition`, which the seal installs, the value
  composed leaf by leaf in `Checker::check_ct_bool` with `and`/`or` as
  `POC::Cond` (`ParamContext::short_circuit`), by
  `Checker::check_comptime_condition`, `checker/comptime_validation.rs`, per
  leaf under `not`/`and`/`or`; a leaf the constraint
  compiler does not close composes through `Checker::evaluated_condition`, a
  converting one's function returning its truthiness through
  `Flatten::lower_return_value`'s `condition_hir`); a leaf the one builder
  does not read is a checker error, and a condition with no record the
  explicit `MirInstr::Unsupported` (`Flatten::unrecorded_comptime_condition`). A lifted function is lowered by
  `lower_expression_thunk` over its binders (`mir.rs`,
  shared with `lower_default`, which reads a default's node off its
  declaration's op through the unit's `root` (`CheckedFnParam::default`); a nested
  `def`'s through `NestedNode::defaults`); the thunk reads an enclosing loop's index
  as a parameter reference (`Flatten::parameter_reads`, filled from
  `EnclosingBinders::loop_bindings`, read in `Flatten::identifier_read`). `verify/scope.rs`
  checks each value's binders and `verify/structure.rs`
  (`comptime_test_value`) that it is a `Bool`; `verify/concrete.rs` rejects a
  survivor; the text form is `comptime.if` (schema 1.54; its `values`
  field, schema 1.158, required alone since 1.167, the reader deriving a
  legacy artifact's from its `conditions` in
  `Decoder::legacy_condition_value`). The elaborator decides each value
  (`Specializer::decide_comptime_if`, over `decide_comptime_test`, then
  `decide_comptime_value`, which folds a `Cond` lazily and answers a
  proposition leaf through `proposition_constraint` and
  `Specializer::decide_proposition`, the `where`-clause oracle
  `constraint_holds`).
- `MirInstr::ComptimeAssert { value, message }` (`mir/ir.rs`) is a `comptime assert`,
  upstream's `kgen.param.assert`: `StmtKind::ComptimeAssert` (parsed by
  `Parser::parse_comptime` over `Parser::parse_assert_operands`;
  `driver.rs:reject_comptime_statement_outside_function`
  and the struct/trait member parsers reject it outside a function), or the
  op itself as an expression statement (`Expr::kgen_param_assert`, which
  `statements.rs:check_stmt` checks through `check_comptime_assert` and
  `checked.rs` records as the same `CheckedStmtOp`),
  `CheckedStmtOp::ComptimeAssert`, `HirInstr::ComptimeAssert`, then
  `Flatten::lower_instr`, its value from
  `Flatten::comptime_condition` and its message the `Const` of the parameter expression
  `Checker::check_assert_message` recorded (`CheckedStmtOp::ComptimeAssert`'s
  `denotes`). The elaborator decides it where its walk reaches it
  (`Instantiation::process_assert`, over `Specializer::decide_assertion`
  and `decide_comptime_test`), erasing a holding one and failing the
  instance at a failing one with its message
  (`Specializer::assertion_message`); `verify/scope.rs` checks its binders,
  `verify/concrete.rs` rejects a survivor; the text form is
  `comptime.assert` (schema 1.81; its `message` field, schema 1.139; its
  `value` field, schema 1.158, required alone since 1.167). A builtin
  `SIMD` dunder's or `pop` op's per-instance assertion is the checker's
  `ImplicitOp::ParamAssert { value, message }`, upstream's
  `kgen.param.assert`, wrapped innermost over the node
  (`Checker::record_instance_constraint`, `checker/operators.rs`, records
  it; `implicit_ops` seals it), which MIR's `Node::new` folds onto its
  operand's handle and `Flatten::expr_op` emits as a
  `ComptimeAssert` ahead of the op (`Node::assertions`); a `pop` op's
  carries `types::operand_verification_message`, which
  `types::is_operand_verification_message` recognizes so `inline_cost`
  prices it as the verifier it stands for.
- `mojito_vm::crossing` owns `CTFE_FUEL` and `literal_vm_to_ct`;
  `VmBackend::evaluate` (`machine/comptime.rs`) runs a verified fragment
  for the elaborator (`Backend::evaluate`). Its result freezes at the
  function's static result type (an initializer's `out self` type), so a
  struct held as its one field freezes nominal, a function value as the
  `CtValue::FuncSymbol` its `invoke` addresses, and a result of a type
  with no native layout is the attribute the frame's attribute table
  holds. `thaw` images each compile-time argument through the
  materializer, a by-address or `ref` one into fresh `Comptime` memory.
  The `Freezer` rejects a pointer into a dead allocation and cyclic
  pointer memory, and freezes a reference into compile-time memory
  (`store_to_mem`'s) or into the heap (a reference result such as
  `List.__getitem__`'s) as `CtValue::StoreToMem`, which `thaw` stores
  again; a reference to frame storage is rejected. `MirInstr::StoreToMem` (schema 1.56) is emitted by
  `bind_comptime_memory` (`mir/calls.rs`) in a lifted function's own body,
  for a local `comptime` binding (`bind_comptime_register`) and a lifted
  `$mat_r` borrow slot (`materialize_borrow_slot`, the reference-context path in
  `mir.rs`); `hidden_slot_place` reads such a slot through its reference.
  Pliron stores the shared materializer's image (`store_image`,
  `kgen_to_llvm/lower_global_pop_to_llvm.rs`): a frozen pointer's memory
  is a fresh allocation the image writes, and a `CtValue::StoreToMem`
  referent a private `mjcomptime_<n>` global (`comptime_image`).
- `native::mono`: `Specializer::demand_application` (the demand edge:
  the instance's reference closure — `Specializer::materialize_closure`
  over the instances the bodies demanded and the lifecycle members of the
  structs its types name, a member the elaborator has not built blocking
  the demand and a path into an instance being built the parameter-domain
  cycle — loaded as the fragment the elaborator compiles and verifies
  (`Instantiation::compile_fragment`), refusing the library `input`
  (`LangItem::Input`) reached through any reference edge
  (`effectful_member`; a `print` runs, its output
  `Elaborated::compile_time_output`), burn fuel, run, freeze, cache by
  instance name and runtime arguments; the arguments
  past the callee's compile-time parameters are its runtime ones, for a
  `def` the check applied by name), `resolve_applications` over a branch
  condition, `demand_layout` and `LayoutOracle` (`Bindings::layout`, read by
  `eval_ct` for `kgen.get_sizeof`/`kgen.get_alignof`), both over
  `mono::layout_query_answer`, which records each declared struct a
  queried type reaches through `mono::InstanceLayouts` (a generic
  instance's fields at its arguments, under its spelling), and
  `FunctionFrame` around a suspended build (`Specializer::{suspend, resume}`). No `def` is keyed on
  its compile-time control flow; MIR types a value parameter's slot at
  its declared type, which the elaborator closes
  under the application's bindings; an applied constant, a layout
  constant among them, stays its `ParamKind::Apply` through elaboration.
