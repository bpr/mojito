# Symbol-Level Architecture Map

This map answers “where does this rule live?” It names the production entry
points and the symbols that own cross-phase contracts. Keep it synchronized with
refactors; implementation details belong in `docs/architecture.md`.

Module paths below (`checker::…`, `dialect::…`) are the root `mojito` facade's
paths; since the crate split each phase lives in its own workspace crate
(`crates/mojito-<phase>/`) and the facade re-exports it unchanged. The crate
map and dependency DAG live in `docs/architecture.md` §Workspace Layout.

## Production Path

| Stage | Owning symbols | Output / invariant |
|---|---|---|
| Driver | `compiler::Compiler::{compile_path, compile_source, check_source, import_source, import_unlinked, execute, execute_on, with_std_package, elaborate_generators, elaborate_generators_placed}`, `compiler::{CheckedSource, ImportedSource, ModuleStage, finish_elaborated}`, `compiler::CompiledProgram::{module_at, concrete_pipeline, exports, emit_mir, imported_package}` | The only whole-program stage ordering. Holds the program's one module with its context (the private `ProgramModule`), which the check emits (`checker::check_and_emit`), `check_lifetimes` runs `check_lit_pipeline` over, and its one consumer takes (`checked_module`, `lit_lowered_module`, `elaborable_module`, `elaborate_placed`), a later read being an error. `check_importing` makes the compile's one context (`dialect::registered_context`) before the check and hands it on in `FrontEnd`; `CheckedSource::context` lends it. `emit_mir` elaborates a copy of the module in it (`dialect::import::copy_module`), and a package build takes it back (`take_context`). `elaborate_generators` runs the elaborator over the program's module and returns its context with the result, refusing a program with any instance it refuses, which the lowering through the dialects stages; `elaborate_generators_placed` also places each generator first (`native::elaborate::Placing`, the lowering's `pliron::SourceLines::point`), as `mojito_pliron` and the CLI's dialect path call it. `import_source` returns the module the emitter built from a source, before any pass and with no ownership checked, and `module_at` the program's module at a later `ModuleStage` (`Lifetimes`, `Elaborable`, `Concrete`). `tests/emission_test.rs` matches the cases of `tests/emission/` against them with `tests/filecheck/mod.rs`. |
| Bundled library package | `package::{bundled_std_package, precompile, installed_package, ImportedPackage, BUILD_ID, NO_LIBRARY_SOURCE}`, `module::{installed_prefix, ModuleError::InstalledPackage}`, `dialect::package_declarations::LibraryRoot`, root `build.rs` (`MOJITO_BUILD_ID`, over the compiler's and the bundled library's sources) | The bundled library compiled once per compiler build into a `std` package, and read once per process: an installed compiler (`module::installed_prefix`) maps `<prefix>/lib/mojito/std.mojoc`, which `mojito precompile` writes (`package::precompile`), and fails with `ModuleError::InstalledPackage` without it; a development build caches its own in `target/mojito-cache`. The package names every library file relative to the library's root (`LibraryRoot`: `CheckedUnit::{encode, decode}`'s file table, `DeclarationRecords::encode`/`PackageDeclarations::read`'s module table), and the build refuses one naming its root (`package::refuse_install_paths`). `Compiler::{compile_path, compile_source, compile_unlinked}` link once, with its module records (`Compiler::compile_linking`), and import it, a link error being the compile's error; `MOJITO_STD_PACKAGE=0` compiles the library from source in a development build and is refused by an installed one (`package::NO_LIBRARY_SOURCE`), which ships no library source; `Compiler::compile_linked`, given a source link, compiles the library from source. The check looks a package name up in the declaration directory, read in place (`ImportedPackage::checked`, `checker::DeclarationInterfaces::new` over `ImportedPackage::declarations`); each compilation marks the modules the link read from the package, by their positions in its module table (`module::LinkedProgram::packaged`) and decodes no record (`checker::InstalledInterfaces::reaching`), and prepares, elaborates, and checks the program's own statements alone, with the records as context, each decoded on first lookup (`Compiler::check_importing`, the front half `Compiler::compile_importing` and the check-only `Compiler::check_source` share); no module has a checker record. A package build exports its check's rows (`Compiler::compile_for_package`), and makes the declaration records of them once the library is lowered (`checker::InterfaceExport::records`); it slices the compiled program's checked tables into one checked record per lowering unit (`package::packaged_units`, `CheckedProgram::units`, `CheckedTables::extract`), each placing the functions the whole library's lowering attributes to it first (`ProgramEmitter::finish`), and refuses the package unless every unit, read back and emitted alone into the library's context, gives each function it places the generator the library's emission holds, by Pliron's `operation_eq` with locations and given names (the private `package::{library_bodies, refuse_unequal_units, equal_generators}`). |
| Package format | `checked_package::{write_package, read_package, Package, PackageHeader, PackageUnit}` (crate `mojito-checked`, `package/file.rs`; `Package::unit` decodes the unit placing a function row into a context, a `PackageUnit` of its checked program and the declarations it is read against); `dialect::package::{PackageBodies, HeldBodies, UnitEmission, EmittedUnit, UnitFunctions, BodyFinish, FinishedPipeline, StagedBody, Removals}` (crate `mojito-dialect`, `package.rs`: the bodies as generators in the package's one context, behind a lock; `UnitEmission` is the closure an importer lends it, `src/package.rs`'s `unit_emission` over the `ImportedPackage::units` file, which emits the unit placing a row; `PackageBodies::clone_into` clones a finished generator into a program's context, `header` reads its `GeneratorHeader`, `generators_at` answers a body, or its removals, as its finish's own run of a pipeline pass left it, `HeldBodies` is what a finish running under the lock reads the package through; each also answers the `_REMOVED_ARG` clone a body's finish made, `FinishedPipeline::clone`, keyed after its generator's row and finished on first use, `contains`/`row` answering it by that row, `PackageGenerators::declare_clone` declaring it as an op of the package's module (`kgen::module::declare_package_function`) and registering its name with `PackageDeclarations::register_clone`, and `HeldBodies::on_cycle_through_another` the cycle walk without a self-call's own cycle); `checked_unit::{CheckedBody, LoweringUnit, UnitKind, CheckedUnit, UnitProgram}` (`CheckedBody` is what the emission of one body reads of the check: its tables, its declarations' types by site, and the overload sets, `CheckedProgram::body`, `UnitProgram::body`; a unit names nodes, never syntax: every unit names its statement node, `root`: a `def`'s or constant's own, a method's, a wrapper's, or a synthesized fieldwise constructor's, destructor's, copy constructor's, or move constructor's struct's, a trait default's trait's; a method and a trait default also name their `index` among their declaration's methods, a wrapper its `index` among the default wrappers) and `CheckedProgram::{lowering_units, installed}`, `checked::DeclarationSites`, `CheckedProgram::units`, `checked::encoding` (the `masked_node!` encodings of `CheckedExpr` and `CheckedStmt`: an encoding mask, the node's parts, then only the attributes the mask names) (crate `mojito-checked`); `token::{encoding_occurrences, decoding_occurrences, node_syntax}` (crate `mojito-common`); `dialect::package_declarations::{PackageBytes, Payload, PackageDeclarations, DeclarationDirectory, ModuleEntry, PackagedModule, DeclarationEntry, PackagedBody, LoweredDeclaration, DeclarationRecords, DeclarationRecord, DeclaringModules, InterfaceTable, LibraryRoot, ReachedFailures}` (crate `mojito-dialect`; `PackageDeclarations::overloads` answers a name's overload set as entries, decoding nothing); `checked::package::{PackageScope, ProgramOverloads, ProgramConstants}` (crate `mojito-checked`, re-exported as `mojito::checked_package`, the check's lookups over the modules its link reached); `dialect::declaration::{StructDeclaration, FunctionDeclaration, TraitDeclaration, TraitRequirement, ExplicitDestroyObligation, InlineLevel, FunctionProvenance}` (`InlineLevel::of` reads a callable's inline decorators, which the checker validates and `CheckedDef`/`CheckedMethod`/`CheckedTraitDefault` carry to `FunctionDeclaration::inline`; `InlineLevel::names` tells an inline decorator apart, the only kind a trait method may carry) (a `TraitRequirement` carries its requirement's parameters' names and conventions, its collectors (a `DeclaredCollector` holds a positional one's convention, as a function's hold both), receiver convention, compile-time parameters, and dispatch symbol; no declaration holds a type but in its parameters, `receiver_ref`, and its members' values: `declaration::{FunctionTypes, StructTypes}` hold them as nodes of one context, beside the declaration in the `DeclaredFunction`, `DeclaredStruct`, or `DeclaredTrait` that a phase lowers, and in a package's `DeclarationForms`, which `PackageDeclarations::{forms_at, function_types}` read in the reader's context); `owner::encoding_packaged_owners` (crate `mojito-common`) | The container: a header (the package's identity and the byte ranges of the interface and the declaration directory) followed by bytecode records. The declaration directory is read in place: one string section holds every name once, and fixed-width tables hold the one module table, each declaration record's range, the struct table, one function row per library function in lowering order (name, declaration, runtime parameter count, the range of the unit it lowers from; `PackageDeclarations::{bodies, body_row, body_range}`) beside a by-name permutation, which answers a name prefix as one range (`PackageDeclarations::functions_prefixed`, `PackageBodies::{functions_prefixed, row}`), and the checker's key, method, and binding indexes (`DeclarationDirectory::{key_declaration, table_keys, methods_declaring, binding_position}`). The payload holds the interface (the package's declared names), one record per library declaration (its lowered part, the one exact value of the integer constant the declaration is included, naming each function by its directory row (`LoweredDeclaration::function_rows`), its struct, trait, and constant by the declaration's row (a nested closure's storage struct by its own name, `LoweredDeclaration::struct_names`; a nested `def` or closure belongs to the record of the declaration enclosing it), joined back on decode; then its checker residue as opaque bytecode, whose keys and projected names the checker restores from the declaration's directory keys), each module's link record as opaque bytecode (`PackageDeclarations::{modules, link_record}`; `PackageDeclarations::compiles` answers whether a statement comes from a package module), and one checked record per lowering unit (`CheckedUnit`: a module `def`, a struct method with its struct's name and lowered symbol, an inherited default's wrapper, a trait default, or a module constant; its `CheckedTables` (its checked expression and statement nodes, each holding its own op, type, and attributes, its roots, and the locations of spelled sugars beside their constructions' nodes; a node's identity is its position, given back on install), beside the rows of its own declaration sites, a member's struct's parameter list left to the struct's declaration and given back by `CheckedUnit::program`'s `struct_parameters`; written under `encoding_occurrences`, which numbers each `SyntaxId` densely within the unit and names each source file by an index in the unit's own file table, and decoded under `decoding_occurrences`, which draws one fresh identity per number and keeps each derivation; its binding owners encoded under `encoding_packaged_owners`, R561, R611, R616). `PackageBytes` is the file mapped (`memmap2`) or owned when just built; `PackageDeclarations::{function, structure, lowered_owning}` decode a declaration record's lowered part on first lookup, once per process, keeping its verdict in the record's own cell (`PackageDeclarations::decode`), and `residue` hands the check its bytes; `PackageDeclarations::{struct_entry, function_entry, trait_entry, owning}` name a lookup's record decoding nothing, and `ReachedFailures` is one compilation's record of the failed records its view reached (`PackageScope`, `InstalledInterfaces`, `declarations::ImportedDeclarations`, whose `failures` the pipeline reports); `PackageScope` implements `OverloadLookup` by looking a name up: its overload set is the reached function declarations under the name and its `$ov$` run (`FunctionDeclaration::overload_member`), or, for a reached trait's `Trait.method`, its trait declaration's requirements (`TraitDeclaration::requirements`), and a constant its record's (`LoweredDeclaration::constant`), under the program's own sets (`ProgramOverloads`); `PackageBodies` emits a body's unit on first use, once per process (the private `HeldBodies::lower`: `CheckedUnit::decode`, `CheckedUnit::program` over a view of the package's own `ProgramOverloads`/`ProgramConstants` and struct declarations of its own, as the body's finish and verify are, each noting the records it reaches that do not decode into the body's verdict, `PackageBodies::reached`, which installs the unit's tables as its checked program with no arena or syntax rebuilt (`CheckedProgram::installed`, whose program holds no statements), then `emission::emit_package_unit`, drop elaboration, and `lower-lit`), and finishes the body (the `BodyFinish` `PackageBodies::new` takes: `dialect::transforms::pre_elaboration::finish_package_body`, the pre-elaboration pipeline, or `lower_package_body`, nothing more, with the pipeline off; then, in debug builds, the ops' verifiers over the finished body, their findings joined with the finish's own); `PackageBodies::findings` is that body's verdict (why its unit is not emitted, or its finish's and the verifiers' findings), which the elaborator refuses when it materializes the body. `DeclarationRecords::{place_struct, place_function, place_constant}` put a lowered declaration in the record of the declaration its name belongs to, refusing a constant not its declaration's own and a function placed after a summary (`DeclaringModules::declaration_of`; `DeclaringModules::declare` adds a module constant the elaboration folded away). |
| Lex | `lexer::Lexer`, crate-level `lex` | Spanned token stream. A number or string literal token carries its value and its source spelling (`Token::IntLiteral(value, spelling)`, `Lexer::spelling`), which `parser/patterns.rs`'s `parse_spelled_operand` keeps on `MatchPatternKind::Literal`/`Equal` for coverage. |
| Parse | `parser::Parser::{parse_program, parse_program_diagnostic}`, crate-level `parse` | Spanned AST; diagnostic partial AST is quarantined. |
| Enum and union members | `mojito_parser::enums::{parse_module, synthesize_enum_members}` (the source parse every module load and the crate-level `parse` take), `ast::SumCases` (`SumKind` and `ast::EnumCase`s) on `StmtKind::Struct::enum_cases`, `comptime::synth::stamp_enum_storage_writes`, `LangItem::{SumType, UnionLike, Enum, Union}` (`mojito_ast::lang_items`; the bundled traits `checker/patterns.rs` matches cases through, and the `__Enum`/`__Union` conformance each declaration gets) | An `enum` or `union` is a struct whose members are generated from its cases as Mojo text and parsed, as upstream's `StructEmitter::synthesizeEnumMembers` declares them; an enum also gets `ImplicitlyCopyable`, or the conformance its `not` opt-outs leave (the private `implicit_value_conformance`), and the `Equatable`/`Comparable`/`Hashable` members it lists and does not opt out of. A conformance-list `not NAME [else STRING]` entry parses (`Parser::parse_struct_conformance`) to `NAME where False` or `where (False, STRING)`, which `ast::Expr::{is_never_condition, never_condition_reason}` recognize, keeping the entry's span in `StmtKind::Struct::conformance_opt_outs`, over which the check's private `traits::check_opted_out_conformances` rejects a resolved trait both listed and opted out or opted out twice: the checker skips its requirements (`verify_conformance_and_bodies`) and defaults (`trait_defaults::inherited_defaults`), comptime synthesis its `Hashable` hash (`comptime::synth::synthesize_hashable_hash`), and a `Deinitable` reason is the abandonment message (`check_struct_shell`). After elaboration the members `std.builtin._enum` would supply carry that module's source, so they reach the case-indexed `__EnumStorage` intrinsic (`checker::enum_support_source`, `ENUM_STORAGE_TYPE_NAME`). |
| Link | `module::{link_with_options, link_source_with_options, LinkOptions, ModuleError}`; with a package, `module::{link_with_package, link_source_with_package, inject_prelude_with_package}` (each a `module::LinkedProgram`: the statements and the modules read from records), and for a package build `module::link_source_recording`; `module::package::{PackageModules, PackageModule, ModuleIdentity}` (`PackageModules::entry`, `Linker::{resolve_module, find_at_root, load_packaged}`, `ResolvedModule`) | Dependency-first flat program with `SourceSpan` module identity, explicit-binding collision checks, the prelude's bindings as every public name `stdlib/std/prelude.mojo` imports, as upstream wildcard-imports its prelude, with the compiler-called `std.builtin._stubs` and `std.builtin._enum` loaded beside it by path (`Linker::ensure_prelude`), an entry declaration of an explicitly imported name refused (`ModuleError::Redefinition`), an entry declaration whose name a loaded module links bare, a builtin identity, or a prelude name qualified by the entry module (`module::entry_item_name`, in `Linker::resolve_entry`), `std.*` resolved at the bundled root alone (`Linker::find_module`), canonical self-import checks, and provisional exports for mutual cycles, a loading module's pending imports resolved on a peer's lookup (`Linker::{resolve_pending, force_pending}`, `ModuleError::RecursiveReference`), a qualified `import` of a loading module's member included (`Linker::resolve_namespace_members`), and a dots-only `from . import name` read as the package's member before its submodule (`Linker::{relative_package, package_member, publish_relative}`). `builtin_module_exports` gives the docstring-only `std.traits`/`std.origin` homes their builtin identity exports. `std.builtin.builtin_slice` declares `Slice`, `slice`, `ContiguousSlice`, and `StridedSlice` as ordinary library code; the prelude binds `Slice` (a bare lang-item row) and `slice` (`__module$std$builtin$builtin$slice$slice`), so only an import binds the two kinds, as at the pin. An import resolves once to a `ResolvedModule` (path, canonical identity, dotted name) that every later step reads; at the package's library root the package's module table, keyed by dotted name and built from the declaration directory's, answers with no filesystem probe. A module a package records links from its record (loads by dotted name and export tables, bytecode; no declaration), with no source read; a package build records each module as it links it from source. |
| Lang items | `mojito_ast::lang_items::{LangItem, LangMethod, LangItemRow, LangItemKind, STUBS_MODULE}` (one row per library declaration the compiler names: module, name, kind — struct, trait, function, or module `comptime` — linked identity; `SymbolRef::from(LangItem)` in `mojito-symbol`), `module::{resolve_lang_items, ModuleError::LangItem}`, and the package build's completeness check (`package.rs::build`) | The linker resolves each row against every module it loads from source and fails naming a row the module does not declare with its kind and identity, or a lang method's missing member; `implicit_public_identity` keeps a bare row unqualified, and every other bundled declaration links module-qualified; the `len` and `range` function rows are what the checker's reflection-length, constraint-display, scalar-`range`, and compile-time-request tests read (`builtins::{names_len, names_range}`, which also accept the checker's own prelude-less builtins); the package build fails on a row whose module no link loads or a lang method whose symbol the library does not lower. Readers spell the row's `linked()` for an identity and `name()` for a printed spelling, and ask `LangItem::of_linked` which row a linked name is when one test spans several (the checker's collection construction arms and keyed-display tests). The checker asks whether the link declared a struct row through `Checker::declares_lang_struct`, which an unlinked program (a phase test's) answers `false` for, so a `SIMD`-declared operator stays the built-in one there. Whether a declared trait is a lang trait or refines it (`RegisterPassable`, `TrivialRegisterPassable`) is `Checker::is_or_refines` above the emitter and `Declarations::is_or_refines` below it, both keyed by the row. A default construction (`T()`, `Ts[i]()`, a reflected `FT()`) asks `Checker::default_constructs`, whose bound test (`bound_default_constructs`) finds the nullary `__init__` requirement in the trait declarations and whose conformance test reads the `Defaultable` row; the check records the selected requirement on the call (`CheckedInitializer`), and the emitter's `KgenModule::witness` reads the struct's member for it. A library type's bounds are never re-tested by name: `Checker::check_declared_application` checks a `Set`/`Dict` application, a display's or comprehension's included, against the declaration's type parameters through the bound check `resolve_param_arg` uses. `scripts/check-stdlib-names` ratchets the string literals compiler code still spells a bundled declaration's name with against `conformance/stdlib-names.tsv`; the table file is exempt. |
| Scalar-kind names | `named_types::ScalarKind::{ALL, item, name, named, of, ty, materialized_name}` (crate `mojito-dialect`), the `std.simd` `comptime` lang-item rows `LangItem::{Int, UInt, Float64}` and the sized aliases `LangItem::{Int8, …, Float32, Byte}`, and `ast::Dtype::{scalar_alias_item, scalar_alias, repr_alias, from_scalar_alias}` (crate `mojito-ast`) | `Int`, `UInt`, `Float64`, `Bool`, and the three literal types each have one spelling, their lang-item row's. Every map to or from a kind's name (the VM's `type_name`; Pliron's capability table and return kinds; the elaborator's and checker's value-parameter scalar tables) and every diagnostic that names a kind reads `ScalarKind::name`, and the sized aliases read their rows through `Dtype::scalar_alias_item`. A materialized literal is named by `materialized_name` (`Int`, `Float64`, `String`). |
| `assert` statement | `Token::Assert`, `StmtKind::Assert` (`Parser::parse_assert_operands`; `driver.rs:reject_comptime_statement_outside_function` and the struct/trait body parsers reject it outside a function), lowered by `module.rs:rewrite_stmt` through `debug_assert_call` to the call of `stdlib/std/builtin/debug_assert.mojo`'s `debug_assert` (a prelude export); `Checker::check_stmt` rejects one an unlinked program keeps | The run-time assertion, upstream's `debug_assert` call. |
| Compile-time defines | `ParamOp::GetEnv` (`mojito-dialect/kgen/param/param_op.rs`, admitted by `Checker::mlir_bracket_attribute` as `#kgen.param.expr<get_env>` at `i1`/`!kgen.string`/`index`), `kgen::param::target::{get_env, compile_time_define, with_compile_time_defines}` (the per-thread define table, installed by `Compiler::with_defines` around the check and the elaboration, and reinstalled on the elaborator thread by `mono::on_elaborator_stack`; `-D`/`--define` in `src/main.rs`); `mlir::{MojoVersionOp, MOJO_VERSION}` (`mojito-dialect/mlir.rs`) with `Checker::infer_mojo_version_op` (`checker/method_calls/mlir_op.rs`, a `DecidedOp::ParamConstant`); `stdlib/std/sys/defines.mojo`, `stdlib/std/sys/_build.mojo` | `is_defined`, `get_defined_*` (incl. `get_defined_dtype`), `MojoVersion`/`MOJO_VERSION` (the `lit.mojo.version` ops), `is_debug_build`; the bundled package is built with no defines and folds them when a program elaborates it. |
| Comptime | `comptime::elaborate` | Ordinary AST with compile-time control resolved. |
| Check | `checker::{check_program, check_program_in, check_and_emit, EmitInto, Emitted, Checker}`, `checked::CheckedProgram` | Authoritative semantic handoff and side tables. A `Checker` borrows the compile's Pliron context mutably (`Checker::new`), as `check_program`, `check_program_in`, and `check_and_emit` do. `check_and_emit` is `check_program_in` that emits each statement where its check ends (`checker/open_body.rs`, `checker/emission.rs`) into the same context, over the package's declarations and the `Locate` of an `EmitInto`, and gives the program's module beside the checked program. `check_program_in` takes the reached modules' `InstalledInterfaces`, which hold no context (a lookup that may decode a record takes it) and which the check attaches (`Checker::attach_interfaces`) in place of the package's declarations: the declaration-keyed tables (`checker::declaration_table::{DeclarationTable, DeclarationSet}`) answer a key their own entries miss from its declaration's record, whose residue decodes on first lookup and joins its lowered part (`InstalledInterfaces::{declaration, has_key, keys, structs_declaring}`, `DeclarationInterface::join`), and a package module binding resolves below the module scope with a reserved owner (`Checker::installed_binding`, `InstalledInterfaces::binding`); a record that does not decode is reported by `InstalledInterfaces::failures`, which joins the records its package scope and effect lookups reached (`ReachedFailures`). `CheckContext::{record_interfaces, take_interfaces}` give a package build its library export (`Checker::export_interfaces`, `checker::InterfaceExport`): one `checker::interface::DeclarationInterface` per library declaration, which `InterfaceExport::records` encodes as its record's residue less what the record's lowered part says (`DeclarationInterface::project`: struct facts, method signatures beside a `MethodResidue` naming its function by its index in the record, whose name `symbol::method_of_symbol` splits back into the method's name and overload qualifier, and a `def`'s type beside a `ProjectedBinding`, each compared byte for byte first), and its integer constants as its check folded them (`InterfaceExport::checked_constants`, placed by `DeclarationRecords::place_constant`; each constant's integer row is left out by `DeclarationInterface::project` and joined back from `LoweredDeclaration::constant` by `DeclarationInterface::join`), after refusing a library whose lowered declarations imply other overload sets than its check scanned (`dialect::declaration::declared_overloads`, `OverloadSets::differing_name`); a module alias, generic or not, travels only as the check's `Aliases` row, which `InstalledInterfaces::type_alias` reads for the elaborator's prepare-time folds, and a residue also carries its module-scope compile-time facts, which a scope lookup the checker's own scopes miss reads (`Checker::{installed_comptime_dtype, installed_comptime_parameter, installed_comptime_value}`). The checker's overload sets are a shared `checked::package::ProgramOverloads`, which an importer attaches over its `PackageScope` (`InstalledInterfaces::package_scope`) and `CheckedProgram::overloads` carries to the emitter. Its module integer constants are a shared `checked::package::ProgramConstants`, built by the one parameter-expression builder once before anything spells a symbol (`Checker::fold_module_constant`, which also folds every other closed module constant it can build there), answered for a package name by `PackageScope::constant`, and carried to the emitter by `CheckedProgram::constants`. Struct shells, struct method signatures, module functions, module aliases, and traits register in upstream's demand order (`checker::demand::{Demand, DemandDriver}`, `Checker::with_demands` in `checker/demand.rs`): a struct's methods are pending from its shell's registration (`Checker::mark_methods_pending`), a module `def` until its signature binds (`Checker::pending_functions`), a module struct until its shell registers, and a module trait and a module `comptime`, generic or not, until they register (`DeclarationTable::{begin_pending, settle, registered, take_demands}` on `Checker::{structs, traits, comptime_aliases}`), and each `comptime` member a struct declares, and its typed fields, from its shell's registration until that member or the fields register (`StructInfo::{begin_types_pending, settle_member, settle_fields, settle_types, take_member_demands, take_fields_demand}`, demanded from the start of the shells phase on as `Demand::Member` and `Demand::Fields`, `DemandDriver::open_struct_types`); a struct's `checker::method_table::MethodTable`, its `checker::struct_types::{MemberMap, FieldList}`, and those tables record a lookup of a pending key as a demand, a method group's one its earlier overloads answer included (`MemberMap::registered` and `FieldList::registered` read without recording), and `Checker::lookup` a pending `def` (`Checker::demand_function`). `with_demands` wraps a struct's header, each of its members, and its fields (`check_struct_{header,member,fields}_demanded`, run in turn by `check_struct_types_demanded`, `checker/statements.rs`, over `Checker::{check_struct_header, check_struct_member_of, check_struct_fields}`, `checker/traits.rs`), each method signature and then its parameter defaults (`register_method_signature`, `Checker::check_member_defaults`, `checker/traits.rs`), each module function's signature (`serve_module_function`), each trait member's signature and each requirement's defaults (`Checker::register_trait_members`, `checker/trait_defaults.rs`), each module constant's fold (`Checker::fold_module_constant`, `checker/constraints.rs`) and predeclaration (`predeclare_module_constant`), each alias registration (`register_alias_demanded`) and the binding of a value it settles (`bind_settled_constant`), each struct shell (`check_struct_shell_demanded`) and its deferred defaults (`Checker::complete_shell_defaults`), each trait constant's binding (`bind_module_trait_constants`), and each trait check (`check_trait_demanded`), forgets an attempt that recorded a demand, serves it (`Checker::serve_method_group`, `checker/traits.rs`, in the owner's struct scope; `Checker::{serve_struct_member, serve_struct_fields}`, in the owner's struct scope after its header; `Checker::{serve_module_function, serve_alias, serve_trait, serve_shell}`, `checker/statements.rs`, at module scope, a served shell recorded by `DemandDriver::shell_served` so its own pass skips it), and types the item again; and from the module-constant folds before the shells on (`Checker::open_builtin_folds`), a builtin body is a demand (`Demand::Fold`, keyed by `ApplicableFunction::owner`, recorded through `builtin_fold::BuiltinFolds::record` and served by `Checker::serve_fold`). A demand reaching a registration under way that leaves the item untyped is `TypeError::RecursiveReference`; a trait's, a `def`'s, and a method group's is the error at once. |
| A body's slots | `Emitter::{declare_local, declare_binding_slot, synthesized_slot, synthetic_slot, typed_slot, type_slot, bound_slot}`, `SlotTypes` (`mojito-emit/src/emitter.rs`) | Each slot is numbered, labeled, and declared where the statement or expression needing it is emitted, as upstream's `IREmitter::emitVarDecl` makes a `lit.var.decl`: a variable's by `declare_local`, one the emitter needs by `synthesized_slot` or `typed_slot`, each over the private `new_slot`. `type_slot` alone gives a slot its type, and types its declaration. A frame is entered with its parameters', its named result's, its captures', and its error's (`Frame::{names, build}`). A name resolves to its checked binding's slot (`Emitter::local_slot`), an assignment to the slot `bound_slot` finds for its target. The number orders the destruction of values that die at one point, so where a slot is made is a fact of the program's run. A body's statements after a `return`, `break`, `continue`, `raise`, a `comptime assert` that folds to `False`, an expression statement whose value is `Never` (`CheckedTables::never_returns`, after which the emitter ends the block with an `hlcf.unreachable`), or an `if`/`comptime if` with an `else` whose every arm ends that way are never built, the emitter and `CheckedTables::nested_defs` reading `CheckedTables::live_statements`, as `LowerSemanticCF`'s `eraseOpToEndOfBlock` erases them. `ExprTree::of` (`expr_tree.rs`) reads an expression's tree and the place it denotes (`ExprPlace`) from the tables alone. A function lifted for an expression emits its prologue's bindings, then returns the value of its checked node (`BodySource::Expression`: a lifted request's `ThunkRequest::node`, a default's `CheckedFnParam::default`). |
| Emission | `emission::{emit_declared_program, emit_package_unit}` (root `src/emission.rs`, over `mojito_emit::ProgramEmitter`), `program::{ProgramEmitter, EmittedProgram}` and `declare::{declare_signatures, Signatures, BodyPlace, UnitFrame, LiftedThunk, body_parameter_ty}` (crate `mojito-emit`, `declare.rs`, `body_parameter_ty` typing a collector's one body slot for the emitter's frame, `declare_signatures` and `Signatures` the crate's public ones), `declarations::{link_declarations, ImportedDeclarations}` and `declarations::Declarations::{function, structure, declares_trait, trait_declaration, trait_refines, materialized}` (crate `mojito-dialect`), `Raises` (crate `mojito-dialect`, `value.rs`) and `kgen::param::type_attrs::GetWitnessAttr`, `symbol::requirement_method`, `mojito_dialect::location::{OpLoc, InlinedAt}` (an op's own location, MLIR's call-site chain, which `OpLoc::inlined` stacks a call onto, as the inliner does; `Emitter::at` sets the location each statement is emitted at), `KgenModule::{declaring_trait, called_requirement}` | A subscript naming an accessor is emitted as the call of that accessor over its placed operands, its compile-time arguments its instantiated arguments alone, as upstream's `a[i]` is a `kgen.call` of `__getitem__` (`subscripts.rs`). A method call resolving to a declared method taking its receiver is the `call` of that method's symbol, its receiver operand 0, as upstream's `kgen.call` (`Emitter::member_call`; a `ref self` receiver an immutable reference reaches is lent immutably, and a reference result's copy adapter becomes a `lit.ref_load`/`pop.load` and copy after the call's error region); a call through a trait bound whose bound's trait declares the requirement is the `kgen.call_param` of its witness (a `GetWitnessAttr` of the receiver's value type, the declaring trait, and the requirement's dispatch symbol), as upstream's `kgen.call_param` over `#kgen.get_witness` (`call_contract::method_witness`, by `KgenModule::declaring_trait`); a `def(...)` bound's `__call__`, a dispatch symbol no bound declares, and an unresolved call stay `mojito.call_method`. A raising call carries `Raises { ty, flag, error }`, its flag and error its results, as upstream's throwing call returns its error flag; lowering's `Emitter::emit` follows it with its error region (`Emitter::{raise_edge, error_region}`, upstream's `addErrorRegions`), or `Emitter::call` leaves the region to the call's lowering, after its tail; a call outside every `try` whose error converts to the type its function raises (`CheckedCallee::raise_conversion`, which `Checker::require_call_error` records from that type's `@implicit` initializers, `Checker::raise_conversion`) has its region call the initializer on the error before the raise (`Emitter::raise_edge`), passing a memory-only error by its edge slot's address where the initializer reads it; inside a `try` the region stores the error unconverted in the slot of its type, and the handler that takes it converts it there once the body is built (`CheckedRaise`, `Emitter::take_raises`, upstream's `finalizeErrorSlots`); the calls' verifier requires the region (`kgen/call/verify.rs`). The emitter reads the checker's overload sets (`CheckedProgram::overloads`, one `Arc<ProgramOverloads>` every lowered function shares, through `symbol::OverloadLookup`). The program's signatures are declared before any body: `declare_signatures` (crate `mojito-emit`, `declare.rs`; it reads the `checked_unit::ProgramDeclarations` the check lends, or `CheckedProgram::declarations` gives, and attaches the package's section to the program's context first) declares each struct, each function type inflated outside a body, each unit's frame (`declare_signature`, over `UnitFrame::of`, the one mapping of a lowering unit to its checked nodes, which `emit_unit` reads too), and each `$default$` function a frame's evaluated default lifts (`ParameterDefault`), then links the package's declarations, adopts the wrappers' member defaults, and records each struct's lifecycle members. `Checker::open_emission` hands them to a `ProgramEmitter` (`emission::emit_declared_program` does for a program checked without one, and holds the loop over its units), which reads one body at a time: `ProgramEmitter::open` begins one, an `OpenEmission`, and `ProgramEmitter::declare` declares what each statement of it, or each part of one, holds (`Signatures::declare` over an `OpenDeclaration` and a `DeclaredPart`: the function types it inflates and what it nests, `declare/nested.rs`: the functions its compile-time expressions lift, `ComptimeThunks::{take_statement, take_expression}`, its nested `def`s and lambdas, and each closure storage with its members and `__call__`), gives it to the module (`GeneratorModule::{declare_more_structs, declare_functions}`), asking what a type does of that module (`address_unchecked_arguments`), and `ProgramEmitter::emit` emits the unit once every statement is declared, its ops detached. `ProgramEmitter::body` does all three over a closed body. `ProgramEmitter::{open_constant, open_initializer}` begin a module constant at its statement and the module initializer, whose statements are declared between the function bodies. `Signatures::place_of` knows a unit by its `LoweringUnit::id` (`checked_unit::UnitId`). The bodies may come in any order: `ProgramEmitter::finish` puts the ops and the declarations at each body's `BodyPlace` (`Signatures::ordered`, `GeneratorModule::place_types`). A frame's body reads its result from its declaration. A package unit lowered alone declares its own frame first (`emit_package_unit`). A struct's spelled methods and its trait-default wrappers (`CheckedProgram::default_wrappers`) lower through one `member_functions` over a `StructMember` view, whose parameters are any `ast::DeclaredParam` (a method's `CheckedFnParam`s, read off its struct's op at `LoweringUnit::Method::member`, or a wrapper's `SignatureParam`s); a module `def` and a trait's member (`CheckedProgram::trait_members`) lower through one `lower_function`, which reads the `def`'s op, a trait member's its `def` node, which its trait's op names (`CheckedTraitMethod::default`). The emitter reads no declaration from syntax: the declaration pass's `struct_declaration` reads each root's `CheckedStruct`, and a default folds from its node (`declare.rs`'s `literal_node`). A struct's synthesized destructor (`ProgramDeclarations::synthesizes_destructor`, `LoweringUnit::Destructor`) lowers through `synthesized_member` to `S.__deinit__(deinit self)` with an empty body, `nodebug` and `synthesized`. An `@fieldwise_init` struct's synthesized `S.__init__` (`ProgramDeclarations::synthesizes_fieldwise_constructor`, `LoweringUnit::FieldwiseConstructor`, `UnitKind::FieldwiseConstructor`) is declared by `fieldwise_declaration` and lowered by `fieldwise_frame`, its parameter conventions the check's (`CheckedField::fieldwise_convention`, from `ConformanceFacts::fieldwise_conventions`, which `Checker::fieldwise_conventions` decides), and `fieldwise_frame` takes a `ref` parameter from that convention, never from the field's type; the fieldwise tail of `Checker::infer_construction` names it as the construction's `overload_target` and binds the arguments as its call (`record_constructor_call` over `ConstructorBinding::fieldwise`). A program lowers unit by unit (`CheckedProgram::lowering_units`, `emit_unit`), against its declarations, a module constant's lifted applications after the module initializer's. An importer declares its own declarations and attaches a package's, adding nothing to them, before lowering any body; every phase looks a declaration up by name through `Declarations::{function, structure}`, own first, then the package's, decoded on first lookup. A slot's `ref` binding is its declaration's (`mojito/slot/verify.rs`'s `binds_reference`; a parameter's by-address slot is `address_parameters_of`), recorded where lowering binds it (`Emitter::bind_reference`) and kept by every slot-making pass. |
| Emitter | crate `mojito-emit` (`mojito::emit`): `emit_unit`, returning every function its unit lowers to with what emitting it gave (`Emitted`), and `OpenUnit`, the unit between two of its steps (`open_unit`, `open_module_initializer`, `OpenUnit::{advance, take, finish, run, erase}`, `end_unit`), `EmitInput`, `EmitError` (`emitter.rs`, a unit's functions by the private `unit_functions` and `member_functions`, each body opened by `Frame::start` over its `BodySource`), what is emitted of a body so far, which borrows nothing (`OpenBody`), and the `Emitter` made of it for one step, the steps and the stack of open compound statements (`suites.rs`'s `BodyStep`, `body_steps`, `OpenSuites`, over `mojito_checked::steps::Suite`, and `Emitter::{step, abandon}`, over the private `Construct`), as upstream's `StmtParser` opens, enters, and closes a statement's op, the members the compiler synthesizes for a struct (`synthesized.rs`'s `fieldwise_frame`, `lifecycle_frame`, and `Emitter::synthesized_member` over `SynthesizedBody`), the functions lifted for evaluated defaults and compile-time expressions (`thunks.rs`'s `emit_defaults`, `emit_thunks`, and the private `LiftedExpression`), the reads of a compile-time name, an application, and a display, and what crosses to run time (`Emitter::{denoted_name, display_read, crossing_operand}`, `crossing`, `thunks.rs`, a lifted body's memory by `Emitter::comptime_memory`), the closures a body declares, each emitted where its declaration stands as upstream's `ClosureEmitter` emits it and returned beside the body (`Emitter::closures`, a lifted body framed by `emitter.rs`'s `open_closure_body` in its declaration's `closures::ClosureScope`), its declaration, a call of it by name, and its value as a `mojito.closure_make` (`Emitter::{closure, take_statement, take_expression, take_dead_parts, enter_closure, close_def, emit_closure, emit_unreached_closures, closure_declaration, nested_call, closure_value, lambda_value, nested_bracket}`, `closures.rs`, over `mojito_emit::closure_analysis`), a capturing closure's storage, the receiver its call passes, and its method's `self` and captures (`Emitter::{closure_storage, lambda_slot, closure_receiver, capture_loans, bind_capture, bind_named_captures, lift_into_method}`, `StorageReceiver`, `closure_storage.rs`), the move of the enclosing binders that storage declares as its own in every function emitted under it (`Emitter::own_storage_binders`, `closures.rs`), that storage's synthesized members and `__call__` witness (`StorageReceiver::{emit_members, emit_call_witness}`, `StorageCall`, `Emitter::storage_call`, `storage_members.rs`, the call by `calls.rs`'s `Emitter::forwarding_call`), and the captured owners a call accesses (`CapturedAccesses`, carried by `calls.rs`'s `CallTail`), a function inflated where it binds a `def(...)` bound (`exprs.rs`'s `Emitter::inflated_value`, a temporary operand by `calls.rs`'s `Emitter::inflates`), the loops and the conditionals, built from their checked statements as upstream's `ParserStmts.cpp` builds them (`control_flow.rs`'s `Emitter::{enter_arm, close_arms, enter_while, close_while, enter_for, open_for, close_for, enter_guard, close_guard, leave}` over `IfArms`, `WhileLoop`, `ForLoop`, `ForHeader`, and `LoopTarget`, each `hlcf.if` by `Emitter::{open_if, next_arm, else_arm, close_if, close_then}` over `OpenIf` and each `hlcf.match` by `Emitter::{open_match, enter_match_case, enter_match_else, close_match}` over `OpenMatch`), a `match` and the commands of a `case` condition, as its `emitCases` and `ExprPatterns.cpp`'s `PatternEmitState` build them (`patterns.rs`'s `Emitter::{open_cases, enter_case, close_cases, condition_commands}`, over `MatchCases` and `mojito_checked::checked::MatchEmission::cases`, with the private `case_step`, `enter_group`, `open_case`, `pattern_commands`, `path_reads`, `pattern_declaration`, `name_declaration`, and `case_test`, over `PatternState`), the compile-time statements, as its `parseIf`, `parseComptimeFor`, and `emitComptimeCases` build them (`comptime_flow.rs`'s `Emitter::{open_comptime_if, enter_comptime_arm, close_comptime_arms, open_comptime_cases, enter_comptime_case, enter_comptime_for, close_comptime_for, comptime_assert, comptime_test}`, over `ComptimeArms`, `ComptimeCases`, `ComptimeLoop`, and `CheckedMatchCase::comptime_arms`), the statements (`Emitter::{statement, end_body}`, each op located by `Emitter::{located, open_located, close_located}`), bindings (`Emitter::bind`), `ref` declarations (`ref_declaration`), stores into a field place (`store_place`), raises (`Emitter::raise_exit`, a slot's error moved out by `Emitter::move_out_of`), and a frame's exits (`stmts.rs`), a `try` and its regions, built from its checked statement (`try_stmt.rs`'s `RaiseContext` and `Emitter::{enter_try, close_try, open_guarded, close_guarded, enter_part, leave_part, error_slot_of, raise_from, terminated_region}`, over `OpenTry` and `GuardedBody`, with the private `slot_in`, `take_raises`, `convert_raise`, `bind_handler`, `pass_on`, and `forwarding_handler`), the slots the walk makes (the row above, `define_after_steps`) and the body's `ref` bindings (`Emitter::mark_ref_binding`), the places (`Emitter::{place, used, place_operand, establish_loans, establish_loans_into}`, its types handles, as the slots' and the values' are, each read by `Emitter::{slot_root, place_value_ty}` and `mojito_dialect::place::{place_handle_ty, stored_handle}`, an origin the attribute the checked fact holds, over the `aliases` and `aggregate_loans` tables, `places.rs`), a field chain over an owned expression temporary rooted at its storage (`Emitter::rooted_at_temporary`, `places.rs`'s `temporary_root` and `temporary_root_place`, over `Emitter::loaned_call_result` and `conversions::fresh_temporary`, one the check materialized stored by `unstored_place` where no op has yet) and a `ref` binding of a materialized temporary (`stmts.rs`'s `materialized_binding`, over `Emitter::stored_temporary`), the leaf expressions, reads and transfers of a local, member reads of a place and their copies (`member_value`, `load_place`), functions read as values (`callable_constant`, `Emitter::function_name`, `exprs::callable_value`), parameters read through a value (`parameter_receiver`, `dtype_constant`), reference results, literals and parameter constants, a literal's materialization, and a value its consumer takes from its call-result slot among them (`Emitter::{local_slot, return_value, materialize_at, call_result_operand, slot_forward}`, `exprs.rs`), the operators, truthiness tests, and conditional expressions (`Emitter::{prefix, infix, truth, conditional, conditional_into_slot, conditional_reference}`, `operators.rs`), `and` and `or` (`Emitter::{short_circuit, short_circuit_into_slot}`, `short_circuits.rs`, the left operand written, held, tested, and taken by the private `write_tested`, `hold_written`, `test`, and `take_tested` over `Tested` and `Held`), a truthiness test's `__bool__` call (`Emitter::{bool_call, bool_call_on}`, `methods.rs`, the callee named by `Emitter::method_callee`), a chained comparison (`Emitter::compare_chain`, `comparison_chains.rs`, its links by the private `chain_link` and `compare` over `Link`, whose `taken` says how each operand is taken, and its middles by `write_middle`, `owned_middle`, and `middle_argument` over `Middle`, a link's operand adapted by `Emitter::value_adjustments`, `conversions.rs`, the place a read loaded recorded in `Emitter::value_places`, and lent instead of loaded for a consumer that takes its address: `values::Uses::addressed`, `Emitter::{emit_load, lent_place}`), and the calls: a call's run-time arguments, written in source order, converted in the callee's parameter order, then loaded, as upstream's `UncheckedCallEmission.cpp` emits them (`arguments.rs`'s `Emitter::{write_arguments, write_argument, convert_arguments, load_arguments, arguments_as_written}` over `Argument` and `Passed`, one whose consumer takes it where it is written by `Emitter::{passed_operand, addressed_temporary}`), a direct call written and then finished (`Emitter::{write_call, finish_call}` over `calls::WrittenCall`), and where each argument, its keyword ones after the positional, and each default it leaves out is passed (`calls::written`, the placement by `defaults.rs`'s `Emitter::{place_filled, place_filled_call}` into a `defaults::FilledCall`, a method's by `methods.rs`'s `place_method_operands`, a subscript's by `subscripts.rs`'s `place_subscript_operands`, and an `@implicit` constructor's by `conversions.rs`'s `constructor_operands`, over `mojito_emit::call_shape` and `mojito_emit::call_defaults`, their bindings by `Emitter::callee_bindings`; each default built at its own parameter by `Emitter::filled_defaults`, its result's slot by `Emitter::filled_result_slot`), a display or an initializer list bound to a parameter, its elements written and its construction finished as the argument's conversion (`Emitter::write_display`), its call-result slot (`Emitter::{result_storage, produced_in_place}`), its error region (`Emitter::raise_edge`, a converting raise's edge taking the conversion `calls::raise_conversion` reads and its region converting the error by `conversions.rs`'s `Emitter::converted_error`), a `copy=` construction, an expression statement's call (`Emitter::eval`, `stmts.rs`), the anchor a loan-carrying temporary argument takes (`Emitter::{anchors_allowed, pending_anchors}`, `arguments.rs`'s `anchor`, kept alive by `Emitter::flush_anchors`, `stmts.rs`), and an `pop.external_call` (`Emitter::{call, external_call}`, `calls.rs`, the `kgen.call` built by `Emitter::{callee_symbol, call_op}` and a call-result slot by `call_result_slot`, a reference's mutability narrowed by `place_handle_ty` over the frame's `read_params` and `handle_binders`), and the `@implicit` conversions and the hidden slots temporaries take (`Emitter::{conversion, write_source, convert_source, convert_value, held_result, view_loans, interior_place_loans, materialize_in_slot, slot_operand, converts}`, `conversions::{Source, owned_temporary}`, `conversions.rs`, over the `conversion_view_loans` table), the loans a value carries into its storage, a construction's, a view's, an origin-bearing pointer's, and any other call's (`Emitter::{aggregate_borrows, call_loans}`, `loans.rs`), each over the storage a borrowed place's origins name (`Emitter::{storage_loans, reference_places}`, with the private `container_place` and `subscripted_origins`), a call's, an accessor's, or a method's reference result, its handle, the hidden slot holding it, its value, and a `ref` binding of it (`Emitter::{read_reference, reference_handle, reference_result_place, reference_operand, reference_binding, reference_roots, chain_root_reads_place}`, `references.rs`, with the private `place_chain`, `chain_objects`, and `uses_materialized`, the call built by `Emitter::call_returning`, `Emitter::subscript_call_returning` (`subscripts.rs`), or `Emitter::method_call_returning` (`methods.rs`), the slot bound by `Emitter::bind_reference`, and a place below it built by `Emitter::lvalue`), a call operand, conversion source, or copy source a reference reaches (`arguments.rs`'s `retained_reference`, `Emitter::{addressed_read, stored_handle_operand, whole_reference_parameter, slot_handle}`, `places::read_origin`, `conversions::ReadSource`), with the synthetic slots the walk declares typed (`Emitter::{synthetic_slot, typed_slot}`), and the method calls and operator dunders the check resolved, their receivers a place's read or reference or a temporary in its call-result or `$view_recv_r<N>` slot (`Emitter::{method_call, operator_call}`, `methods.rs`'s `member_call`, the receiver written, converted, and loaded with the arguments by `receivers.rs`'s `Emitter::{write_receiver, convert_receiver, load_receiver, place_receiver}` over `Receiver`, or built alone by `Emitter::receiver`, a static method's call by `static_method_call` and `elided_receiver_call` over `calls.rs`'s `Emitter::function_call` (the direct call's emission, its `FunctionCall` carrying the static receiver), and a method called at explicit compile-time parameters by `parameterized_method_call`, which picks among them, its spelled parameters by `method_param_args` and its receiver by `Emitter::method_receiver`, over `CheckedOp::{is_method_call, call_arguments}` and `CheckedTables::method_receiver`, the test of a method call the lowering's `Node::object` shares, and the loans a method's result carries by `loans.rs`'s `method_loans`), a call through a trait bound, the `kgen.call_param` of its witness (`methods.rs`'s `member_call` over `MethodCallee` and `witness_target`, the op built by `Emitter::call_op` from a `calls::CallTarget`, the `#kgen.get_witness` by `Emitter::witness_call_target`), a construction through an initializer's witness (`Emitter::initializer_witness_call`, its `copy=` source read by `calls.rs`'s `copy_source`, shared with `copy_construction`), a membership test (`Emitter::contains_call`, negated by `Emitter::unary`), an integer literal's `__mlir_index__` (`methods.rs`'s `literal_index`); a subscript read through its accessor (`subscripts.rs`'s `Emitter::subscript_call`, one a `__getitem_param__` reads by `methods.rs`'s `Emitter::member_call`, its index the call's parameter alone by `bound_parameters`, `p[]` passing no index by `Emitter::subscript_operands`, the calls of `__getitem__` it makes kept from `produced_in_place` by `Emitter::subscript_calls`), over the method call's `method_target`, `method_lends`, and `method_call_target`, and `receivers.rs`'s `receiver`, and the loans a view's result carries (`loans.rs`'s `Emitter::subscript_loans`); the stores through a getter's reference or an in-place dunder, as upstream's `emitAugAssign` builds them (`stores.rs`'s `Emitter::{augmented_assignment, subscript_store, destroy_pointee, element_place}` and `element_store`, the accessor call shared with the read as `subscripts.rs`'s `Emitter::accessor` over `AccessorCall` and `ResultRegister`, a setter's result numbered after the body's values by `Emitter::{late, define_late}` and `pending_stores` (`emitter.rs`), its defaults by `Emitter::filled_defaults_spanned` and `locate_appended`, a call's boundary invalidations by `calls.rs`'s `Emitter::call_boundary`, a getter's reference held by `references.rs`'s `Emitter::held_reference_place` and an operand reading it uncopied by `Emitter::uncopied_reference` (over the private `held_referent`), and the receivers by `receivers.rs`'s `Emitter::{shared_receiver, accessor_receiver, receiver_of_place}` over `SharedReceiver`); a destructuring assignment, as upstream's tuple unpacking builds it (`destructuring.rs`'s `Emitter::destructure`, its leaves stored by `dlvalues.rs`'s `Emitter::store_dlvalue` and `stmts.rs`'s `Emitter::{write_through_binding, store_into}`); a call of a function value, as upstream's call emission over an expression callee builds it (`callables.rs`'s `Emitter::{named_value_call, invocation, value_target}`, a `CallTarget::{Value, Bound}` of `calls.rs`'s `Emitter::call_op`); a subscript an accessor pair loads and stores, or a field of one, as upstream's `DLValues.cpp` holds it (`dlvalues.rs`'s `Emitter::{is_dynamic, dlvalue, load_dlvalue, store_dlvalue, assign_dlvalue, walrus_dlvalue, store_write_backs}` over `DLValue`, `SubscriptDLValue`, `StoredElement`, and `WriteBacks`); a comprehension, as upstream's `emitComprehension` builds it (`comprehensions.rs`'s `Emitter::comprehension`, whose clauses are `Emitter::open_for`s and `open_if`s, nested by `Emitter::clauses`, and `Emitter::insert_element`, its innermost step); the builders it shares with the import: `dialect::mojito::slot::declare_slots`, `dialect::location::locate_op`, `dialect::kgen::decl::undeclared_signature`, `dialect::import::{place_reference, binary_op, unary_op, pointer_conversion}`, the rules it reads: `mojito_checked::checked::{CheckedOp::{callable_target, resolved_callable, selected_call}, CheckedExpr::{static_receiver, static_value_receiver}}`, `mojito_emit::binders::{EnclosingBinders, value_and_type_binders, comptime_binding_value}`, `mojito_dialect::{value::Const::value_ty, place::{place_handle_ty, place_holds_reference, place_value_ty, stored_handle, StoredHandle, Place::rebound}, lifecycle_rules::{use_constructor_member, initializer_arguments}, slots::{ARG_LOAN_SLOT, CALL_REF_SLOT, CALL_RESULT_SLOT, MATERIALIZED_SLOT, VIEW_RECEIVER_SLOT, VIEW_SLOT}, call_bindings::{passes_receiver, lends_receiver_immutably, lends_parameter_immutably}, call_contract::method_witness, variadic_list::element_lit_ref_type, type_facts::{owns_droppable_storage, carries_references}}`, `mojito_emit::{operand_bindings::{OperandBinding, receiver_by_address, lends_receiver, lends_argument}, collector_rules::{CollectedOperands, collector_kind, kept_order}, origin_loans::{borrowed_ref_arguments, is_construction, place_fields, source_within, construction_origin_places, pointer_place_loan, pointer_origin_loans, view_type_interior_loans, interior_path, reference_loan_mutable, reference_binding_loans, anchors_call_arguments, lends_interior, LoanSlots (the owner-to-slot and slot-type tables, asked through `Emitter::loaned`)}}`, `mojito_dialect::type_facts::literal_materializes_to`, `mojito_symbol::symbol::single_nominal_string_ctor`, a member's owner (`mojito_checked::unit::MemberOwner`, its binders and `self` type, `MemberOwner::self_type`), and where an initializer's result is passed (`declarations::Declarations::initializer_byref_result`) | Upstream's `IREmitter`: a lowering unit's `kgen.generator` (a top-level `def`, a method or initializer, a trait default, a trait default's wrapper, each with its receiver and its named result) or the module initializer's, built straight from its checked statements, a direct, method, or witness call's or an `@implicit` constructor's `VariadicPack`, borrowed or owned, built by `Emitter::collector` and `Emitter::{references, concatenated_pack, converted_pack, reference_list}` over the elements it takes with no load built (`collectors::{Gathered, Element}`, each one's address by `Emitter::collected_reference`; a call's written arguments gathered by `arguments.rs`'s `Emitter::{collected, convert_element, element, owned_element, borrowed_element}`, a pack it unpacks placed by `calls.rs`'s `Emitter::unpacked_place`, an accessor's by `Emitter::written_collector` from `subscripts.rs`'s `Emitter::accessor` over its `AccessorShape` and the operands `Written` for it, which `Emitter::accessor_operands` and `stores.rs`'s `adapted_indexes` give, a conversion's source by `conversions.rs`'s `Emitter::{constructor_shape, constructor_operands}`), a `**kwargs` collector's `StringDict` by `keyword_collectors.rs`'s `Emitter::keyword_collector` (both collectors placed by `defaults.rs`'s `Emitter::place_collectors`, a function value's operands by `callables.rs`'s `Emitter::place_value_operands`), and the referents it borrows kept live after the call by `Emitter::postlude` (`collectors.rs`), as the import makes it of the emitter's body, a construct it does not build refused by a stable label. A `for` loop's iteration protocol is built as upstream's `emitForStmt` by `iteration.rs`'s `Emitter::{iteration_source, get_iter, next_element, bind_iteration}`, its `__iter__` and `__next__` member calls over the contracts `mojito-checked`'s `IterationProtocol::prepare_contract` and `CheckedIteratorCall::contract` state, with `emitter.rs`'s `Emitter::mark_ref_binding` (a `ref` binding no read goes through) and `places.rs`'s `Emitter::establish_copied_loans`. An inline `__mlir_op` (`CheckedOp::Mlir`) is built by `mlir_ops.rs`'s `Emitter::mlir_op`, the counterpart of upstream's `emitMLIROperatorCall`, over the builders it shares with the import (`mojito_dialect::import::{pop_op, atomic_op, AtomicAttributes, builtin_cast, binary_op, unary_op, pointer_conversion}`), and the assertions a folded builtin puts ahead of its op by `exprs.rs`'s `Emitter::{assertions, asserted}`. An address builtin is built by `address_ops.rs`'s `Emitter::{address_op, store_uninitialized}`, a variant storage op by `variant_ops.rs`'s `Emitter::variant_op` (an `init_with=` factory's call by `callables.rs`'s `Emitter::placed_payload`), a walrus by `walruses.rs`'s `Emitter::{walrus_value, walrus_place, walrus_transfer, yields_destination, yields_kept}` over the `Stored` a store reports, a storage subscript and a payload as a place or a read by `places.rs`'s `Emitter::{storage_value, index_step, takes_ops, lends_place}`, and a reflected `field_ref` by `references.rs`'s `Emitter::reflected_place`. `tests/emit_test.rs` checks that named fixtures' bodies emit, and every body of the library (`library_bodies_emit`). |
| Program declarations | `declarations::{Declarations, ImportedDeclarations, link_declarations}` (crate `mojito-dialect`, `declarations.rs`) | One table of a program's struct, function, and trait declarations, its package's attached and decoded on first lookup, which the emitter, the dialects, the elaborator, and the backends read: a struct's lifecycle members, and the types, parameters, clauses, and member values of a function or a struct in a context (`Declarations::{function_types, struct_types}`). What a type does is `TypeDeclInfo`'s, over the declarations' ops. It sits in `mojito-dialect`, below the check and the emitter that fill it, as upstream's passes read the module's own declarations. |
| Verify | each op's own verifier, beside the op (`crates/mojito-dialect/src/{hlcf,kgen,lit,mojito,pop}/`), its cases under `tests/dialect_verifier/`; the walk over symbol uses (`kgen::call::verify_symbol_uses`, `kgen/call/verify.rs`, `transforms::symbol_uses::SymbolUses`); `dialect::transforms::verify_parameters` (`VerifyParametersPass`); `transforms::kgen_verifier`, `transforms::ensure_no_parameters`, `transforms::translation_check`; `transforms::check_lifetimes::register_ends::RegisterEnds` | An op's verifier holds its operands, attributes, and regions; the walk over symbol uses holds what the program's declarations decide: a call's operands, conventions, and compile-time arguments against its callee's declaration or its bound's requirement, the member a copy, move, or destroy names, a field step, and the slot a place goes through. `verify_parameters`, upstream's `VerifyParameters`, is the binder-scope and kind rule for every parameter a body or a declaration names, an origin's among them (`docs/notes/param-expr-attributes.md` §Register types), its cases under `tests/dialect_passes/verify-parameters/`. The checker's side of a call's compile-time arguments is `Checker::record_display_application` for a display's construction, `CheckedCallContract::instantiated_args` for a selected method call or subscript, and `Checker::tuple_unpack_plan` for a destructuring's element read. A literal materialization whose source its target cannot take, and every rebind, is the elaborator's to judge per instance (`native::mono`'s `discharge_rebinds`), as the pin judges its constrained literal `__init__` and `kgen.rebind`. `check-lifetimes` holds what a value's end decides: a slot or an owned value ends once, and nothing reads it after. `RegisterEnds` is that rule's classification, built once per function: which values are owned, and which operands take ownership of one, as each call's conventions say (`mojito_dialect::call_contract::{owned_register, owned_convention, ParameterContract, ArgumentBinding, Callee}`), the one binder and resolver drop elaboration's register-loan facts read too (`check_lifetimes/register_loans.rs`). |
| Interface registration | crate `mojito-dialect`: `registration::{register_op_interfaces, register_attr_interfaces, register_type_interfaces}` (crate-private `macro_rules!`), `op_attributes::{op_attr, has_op_attr, set_op_attr}` (crate-private) | A file's table names what implements each Pliron interface, so a cast finds it and the verifier runs its checks. An `impl` no table lists compiles, and a cast to it answers `None`: `registration::tests::every_interface_implementation_is_registered` refuses one. |
| Op effects | `effects::{MemoryEffectsInterface, op_effects, would_be_trivially_dead, declare_effects, derive_side_effects}` (crate `mojito-dialect`), `mojito_dialect::effects::Effects`, `inventory::DIALECT_OPS` (every registered op) | Each op declares its own effects, as an MLIR op does through `MemoryEffectOpInterface`, in its file's `declare_effects!` table, or by its own `impl` when they depend on the op: `Effects::ALLOCATES` for `pop.stack_allocation` as MLIR's `MemAlloc`, and for `pop.stack_alloc_lifetime_start` on each allocation it names, `Effects::FREES` for `pop.stack_alloc_lifetime_end` as its `MemFree`, and none for a marker naming none, which is then trivially dead as upstream's `getEffects` makes it. An op declaring none may do anything. `cse::free_of_effects` and `hoist-trivial-invariants`' speculatability test read them. A lane op folds by the `mojito_dialect::mlir` evaluator the VM runs too (`mojito_dialect::fold::rules`), and the VM loads an op it does not run as `Op::Unsupported`. |
| The ops' values | crate `mojito-dialect`: `value::{Reg, Const, RefinedBound, ResultAdapter, IntrinsicSubscript (the storage a subscript no accessor serves reads, by `of`), ErrorSlot}`, `place::{Place (its `rebound` step), Proj, OwnedStep, UseMode, PlaceLoan, InteriorOrigin, LoopLabel, TryLabel}` (types as handles, each parametric index the op's attribute), `location::{SourcePoint, OpLoc, InlinedAt, inline_frames, unknown_source_location}`, and `effects::Effects`; `slot::{VarId, SHADOW_SLOT_TAG}` (crate `mojito-common`) names a slot | What a dialect op holds. |
| Shared pass rules | crate `mojito-dialect`: `call_bindings::{passes_receiver, lends_parameter_immutably, signature_operand_parameters, by_address_parameter, by_address_receiver, parameter_bindings_of, ParameterBinding, loaded_call_operands, spilled_call_operands, owned_operand_positions, addressed_operand, slot_types, entry_value, by_address, lends_receiver_immutably}`, `type_facts::{types_compatible, types_agree, rebound_types, accessible_as, atomic_holds, erased_instance_of, is_untranslatable, integer_constant, llvm_index_finding}` (over type handles, as `lifecycle_rules`, `storage_parts`, `aggregate_parts`, `effects::lane_type`, the rules that bind a call's operands, `call_bindings`, `call_contract`, `callable_contract`, and `memory_rules`, those that instantiate and inline a call, `instantiation`, `splice`, `inline_cost`, and `symbol_table`, those for the parameters a callee reads, `parameter_rules` and `parameter_reads`, and an op's folds, `fold::rules`, are), `call_contract::CalleeResults` (what a callee's function type gives back), `fold::rules`, `scalar_truth`, `inline_cost::{FreshSplice, fresh_splice, SymbolicReads}`, `splice`, `instantiation::{Instantiation, binding_of, call_owner, owner_instance}`, `aggregate_parts`, `read_only_memory`, `pack_spreads`, `memory_rules::{entry_rebinding, field_index, index_constant, projections_agree, spreads_open_pack}`, `parameter_rules::{has_parameters, method_struct, RecursiveCall, is_view_cast, argument_candidates, declaration_without_arguments, removed_call_operands}`, `struct_reads::{StructReads, LIFECYCLE_MEMBERS}`, `symbol_table::SymbolTable`, `call_order::{bottom_up, BottomUp}`, `call_contract::{method_witness, calls_bound_callee}` (the witness a method call through a trait bound calls, which the dialects' `method_calls::method_call_witness` and the emitter's `witness_target` read), `call_contract::{CalleeSignature, Input, ArgumentBinding}` (how a call's operands bind, read out of the callee's `!kgen.generator` or `!kgen.func`: a declared function's in `kgen::module::Callee::operands`, a requirement's by `CalleeSignature::{witness, of_requirement}`, a callable value's by `of_value`, and a method, operator, or subscript call's by `resolve`), `variadic_list::{element_lit_ref_type, element_origin, list_array_type, array_lit_ref_type, list_constructor_args, variadic_list_type, variadic_pack_type, pack_owned, pack_element_types, pack_spread}` (each element reference's type, the array a list's constructor takes and that constructor's arguments, a collector's type, and what a pack holds, which the emitter's collectors read); `call_contract::CallShape` (what a call binds its written arguments against, read out of its callee's `!kgen.generator` or `!kgen.func`, which the check and the emitter read); crate `mojito-emit`, private: `call_shape::{ShapedCallee, resolve_callee, bound_requirement, requirement_member, place_operands, Unplaced, subscript_keyword_names}` (the callee a call is shaped by, and where each written argument goes), `call_defaults::{DefaultBindings, BoundParam, Declared, Omitted, OmittedDefault, omitted_arguments, passes_positionally, bindings_of, value_bindings, passed_bindings, literal_type, literal_constant, constructed_arguments, declared_params}` (what each argument a call leaves out takes and the bindings its default closes over, which the emitter's `defaults.rs` reads), `collector_rules::{CollectedOperands, Bound, CollectorKind, collector_kind, Concatenation, Segment, pack_value_type, converted_pack_type, reference_pack_type, kept_order, keyword_collector_type, collected_keywords}` (which operands a `*args` collector takes, its type and kind, the segments of a concatenated pack, the type of a pack's references and of an owned pack rebuilt for its callee, and the order its borrowed places are kept live after the call, which the emitter's `collectors.rs` reads), `origin_loans` (the loans a value takes on the storage the origins its type names) | The rules of calls, the inliners, instantiation, folds, memory lowering, and unused parameters and arguments that the dialects' passes and the emitter's both read, over declarations, types, and constants alone. `construction::{initializer_construction, copy_construction, InitializerConstruction, TypeConstructionError}` decides what an initializer witness call constructs, and `parameter_reads::{ParameterReads, LiftedBodies, drop_arguments, drop_receiver_arguments}` which compile-time parameters an attribute's part or a type reads and which lifted bodies it names. A dialect pass reads an op's attributes as they hold them through `attr_type_walker::{HeldPart, held_parts}`, or as the values they stand for through `{AttrPart, attribute_parts}` (crate `mojito-dialect`, private), upstream's `AttrTypeWalker`. |
| Lowered memory ops (`pop.stack_allocation`, its `pop.stack_alloc.lifetime.start`/`.end` markers, `kgen.struct.gep`, `pop.load`, `pop.store`, `pop.variant.bitcast`, `pop.variant.discr_gep`) | `pop::memory` (the allocation, its markers and their verifier, each operand an allocation, none repeated, the load, and the store), `pop::variant`, and `kgen::memory` (the struct GEP) (crate `mojito-dialect`); `TypeDeclInfo::struct_gep_fields` (`mojito-dialect`, the fields a struct GEP indexes); `kgen::memory::GepIndex` (a GEP's or bitcast's index, a template's a parameter the elaborator closes: `close_field_index` and `close_variant_index` in `mono/substitute.rs`) | Upstream's ops after `LowerLIT`, M1 of `docs/memory-lowering-plan.md`: the VM's `Op::StackAllocation`/`Op::Gep` and `RefRead`/`RefWrite` (`machine/load.rs`, `machine/access.rs`), and Pliron's `kgen_to_llvm/lower_pop_to_llvm/memory.rs` and `kgen_to_llvm/lower_kgen_to_llvm/aggregates.rs` (`struct_gep`). `lower-lit` emits them; `tests/snapshots/artifacts/vm_lowered_memory_ops.mlir` runs each on the VM. |
| Memory lowering | `dialect::transforms::lower_lit_types`; `transforms::spliced_lifecycles::pass_result_slots`, `mojito_dialect::memory_rules::{entry_rebinding, EntryRebinding}`, `mojito_dialect::call_bindings::{ParameterBinding, parameter_bindings_of}`, `kgen::decl::passes_byref_result`; an initializer's `out self` as its result, over `FunctionDeclaration::byref_result` and `SlotParameter::Result` (`mojito-dialect/declaration.rs`) and `Declarations::declares_register_passable` (`mojito-dialect/declarations.rs`) | M2 and M6 of `docs/memory-lowering-plan.md`. The elaborator's `kgen.func` ops arrive lowered, so `finish_concrete` runs only the passes after it. Before the pre-elaboration pipeline, as upstream runs it after `LowerLIT`, `lower-lit`'s type phase lowers each body, at both seams on the dialects (`dialect::transforms::lower_lit_types`, R3371); no corpus body keeps its slots past it, and the pipeline's passes have only their lowered forms; the callee half of the dialects' `lower-arg-conventions` (upstream's `lowerFuncOp`, `mojito_dialect::transforms::lower_arg_conventions`) rebinds an instance's entry registers its concrete types pass differently by `entry_rebinding` (`EntryRebinding::{Store, Load}`, upstream's `applyPointerTransform` and `applyValueTransform`), retyping the function by `kgen::ops::FuncOp::retype_arguments`, and what the elaborator adds to an instance of a lowered body is lowered ops, so it fails an instance of a lowered body that keeps a slot. Each slot becomes a `pop.stack_allocation` (at its one `lit.var_decl` when every use follows it there, else at the entry), each place a `kgen.struct.gep`/`pop.array_gep`/`pop.offset`/`pop.variant.bitcast` chain, each slot, place, or reference access a `pop.load`/`pop.store`, each parameter an entry argument, each error slot its allocation's address, and each closure capture an address (`mojito.closure_make`'s `captured`). Pliron's `lower-kgen-to-llvm` (`kgen_to_llvm/lower_kgen_to_llvm.rs`) binds the readers of each entry argument to the value its `parameter_bindings_of` binding gives (`convert_entry`), and a raising return copies the function's error slot into its outcome (`error_slot`, `convert_error_return`). `kgen::param::order::same_lowered` is whether `LowerLIT` gives two types one, which decides where `lower-lit` bitcasts an address, and which accesses `mem-2-reg` and `sroa` read as their allocation's. The inliners splice a callee with `transforms::inlining_utils`, binding each entry register as `parameter_bindings_of` passes its parameter, and `lower-arg-conventions` loads a lowered body's operands with `pop.load` (`loaded_call_operands`). A lowered direct call of an initializer that keeps its result in memory (`CallOp::passes_result_slot`: its struct does not declare `RegisterPassable`, or it raises) passes its `byref_result` slot as its last operand, the value loaded after it, past its error region (`pass_result_slots`, run after the copies and moves are called in `lower-lit` and `inline-parametric`, and over every instance and compile-time fragment the elaborator emits, which also promotes a slot back to a returned value where the instance's callee returns one, as `LowerArgConventions` rewrites a call site); the VM, Pliron, and the inliner bind the callee's `out self` to that slot, and the elaborator infers the initializer's instance from the slot's element (`Specializer::infer_call`) (R3084). |
| Attribute walks | `attr_type_walker::{HeldPart, held_parts}` and `attr_type_replacer` (crate `mojito-dialect`, private) | Every type and compile-time parameter an op's attributes and values hold, read (MLIR's `AttrTypeWalker`) or replaced (its `AttrTypeReplacer`). `inline-parametric` and the elaborator substitute an instance's bindings through the replacer; the verifiers and the unused-parameter census read through the walker. |
| `lower-semantic-cf` | `dialect::transforms::lower_semantic_cf::{lower_semantic_cf, LowerSemanticCfPass, PASS_NAME}` (`crates/mojito-dialect/src/transforms/lower_semantic_cf.rs`), upstream's `LowerSemanticCF`'s `lowerTryFinally` and the dead code `lowerBlock` erases (`lower_block`, `lower_if`, `mark_region_dead`): each `lit.try`'s `finally` (`lit::ops::TryOp::{has_finally, has_trivial_finally}`) copied before every exit of its other parts, later copies named past the function's last register (`export::ops_defined_values`, `dialect::rename_error_slots`, which the elaborator's `unroll.rs` shares). It runs at the head of every seam before `check-lifetimes`: `check_lifetimes::check_emitted`, `pre_elaboration::{lower_lit_pipeline, lower_artifact_module}`; golden cases under `tests/dialect_passes/lower-semantic-cf/`. |
| Ownership | `dialect::transforms::check_lifetimes::check_and_elaborate` (the compile's check, by `pre_elaboration::check_lit_pipeline` in `Compiler::compile_importing`; `check_emitted`, the same over a module its caller drops, for `mojito::check_ownership`'s unchecked callers); the shared lattice `mojito_dialect::move_lattice::{Own, Key, Node, join_node, join_states, keys_overlap, place_path, place_display}` and the loan lattice `mojito_dialect::loan_lattice::{LoanAccess, LoanPlace, Loan, Lends, LoanGenerationState, join_loan_generation_states, places_overlap, reaching_loans, reborrow_conflict, access_conflict, loan_conflict, convention_access, positional_access, receiver_access}` and the interior lattice `mojito_dialect::interior_lattice::{InteriorState, InteriorGeneration, InteriorGenerations, interior_origin_invalidated_by, first_use_per_reference}` (crate `mojito-dialect`; the emitter reads them too) | Move/init, interior-origin, and loan validation over the `kgen.generator` ops the emitter built: per function in module order, the lifetime scan, moves and interior origins in one walk, as upstream's `TrackedAndInteriorLiveness`, then the check of loans (`check-lifetimes` below). A call into an imported package reads the callee's declaration. |
| `check-lifetimes` | `dialect::transforms::check_lifetimes::{LifetimeCheck, check_and_elaborate, check_emitted, elaborate_drops, MODULE_INITIALIZER}` (`LifetimeCheck::check_function`, `LifetimeCheck::check_loans`, `LifetimeCheck::owned_values`); `check_lifetimes/region_walk.rs` (`walk_forward`, `ForwardScan`, whose `enter_op`, `enter_block`, and `terminate` see an op's results, a region's arguments, and a terminator's operands, `ForwardObserver`, `Flow`; `walk_backward`, `BackwardScan`, `BackwardRecorder`, `BackWalk`); `check_lifetimes/facts.rs` (`MoveFacts`, `RegisterFacts`, each op's owned operands in their order and the owned values it defines, and `Slots` and `Body`, which the interior and loan readers share); `check_lifetimes/interior.rs` (`InteriorFacts`); `check_lifetimes/moves.rs` (`check_lifetimes`, `check_module_scope_refills`, `LifetimeState`, whose `ended` holds the owned values some path has ended, and `LifetimeObserver`); `check_lifetimes/loans.rs` (`LoanFacts`, `check_loans`, `ReferenceLiveness`, `LoanScan`); `check_lifetimes/register_ends.rs` (`RegisterEnds`, whose `positions` says which operands an op takes, and `owned_results_of`, which results of an op own a value, which the emitter's collector reads too) and `check_lifetimes/values.rs` (`DropValues`), drop elaboration's owned values and layout read off the ops (`Body::owned_path`); `LifetimeCheck::insert_destructors` with `check_lifetimes/destructors.rs` (`plan`, `DropLiveness`, `ExitDemands`, `DropPlan`; region_walk's `BackwardScan::{terminate, enter, loop_entry, op_defines, op_uses, region_args}` and `BackwardRecorder::block` with `BlockLiveness`) and `check_lifetimes/destructors/splice.rs` (`Splice`, `BlockReplay`, `Edits`, `apply`, and `Placed`, `Kill`, whose `Kill::Stored` copies a write's own steps before the old value's `mojito.destroy`), with the deaths at the writes the walk does not follow before it (`check_lifetimes/destructors/stores.rs`, `plan`, `apply`, `StoreDrops`, `Stores::in_place_initializer`, replayed by `moves.rs`'s `observe_move_states` over `MoveFacts` read as `facts::Reading::Replay`), and what that replay says reaches the exits (`moves.rs`'s `reached`, `destructors::Reached`: the ops an `out self` reaches partly built and the values whole at each call that never returns), deciding by `mojito_dialect::destructor_rules` (`entry_states`, `receiver_entry`, `receiver_fields`, `overwrites_initialized`, `overwrites_through_reference`, `refills_maybe_moved`, `droppable_store`, `owns_its_bits`, `INITIALIZER_OPERAND_DEPTH`); upstream's `DestructorInsertion`, over each op's accesses (`check_lifetimes/register_loans/accesses.rs`, `OpAccesses`, `DropFacts::{stands, accesses}`), the import's `import::place_reference` building a dying part's steps; `check_lifetimes/abandoned.rs` (`abandoned`), upstream's `emitDestructorCall` where a type has no destructor, over the insertion's output: the last death of a value that must be explicitly destroyed, judged by `lit::type_decl_info::TypeDeclInfo::destructor_for_type` (`SpecialMemberInfo`, upstream's `getDestructorForType`) under what `lit::assumptions::Assumptions` says the death's context proves (upstream's `getConstraintsFromContext`), located by `location::own_span` and reported as `OwnershipError::Abandoned`, the first one in the order of `check_lifetimes/scan_order.rs` (`ScanOrder`, the order upstream's `DestructorInsertion` meets a body's points in, which ranks a destructor fault too); `LifetimeCheck::optimize_copy_destroys` with `check_lifetimes/copy_destroys.rs` (`plan`, `apply`, `CopyDestroys`), upstream's `optimizeCopyDestroys` over the insertion's output, deciding by `destructor_rules::{copy_elidable, is_copy_initializer, is_call_result_slot}`, reading `Body::{moved_slots, defined_slot}` (shared with `register_loans`), and setting a lent load's origin with `location::{with_origin, set_result_origin}`; `LifetimeCheck::emit_destructor_calls` with `check_lifetimes/destructor_calls.rs` (`emit`, `refine_packs`, `spill_register_deaths`, `call_destructors`, `death_spans`), upstream's `emitDestructorCall` over copy elision's output, refining by `mojito_dialect::pack_deaths::{pack_deaths, PackDeath}`, typing a death's reference by `mojito_dialect::place::consumed_place_handle`, naming by `mojito::lifecycle::{set_destructor, clear_destructor}`, calling through `transforms::lifecycle_calls::{lower_drop, lower_destroy_death}`, and numbering its values from the caller's count (`PatternRewriter::{numbered_from, define_spanned}`); `LifetimeCheck::lower_copies_and_moves` with `check_lifetimes/constructor_calls.rs` (`lower`, `name`, `plan`, `apply`, `Planner`, `Site`), constructor naming and the lowering of copies and moves to their constructors' calls over the destructor calls' output, naming by `mojito_dialect::lifecycle_rules::use_constructor_member`, `mojito::variant::{set_constructor, clear_constructor}`, and `transforms::spliced_lifecycles::name_constructors`, judging each site by `mojito_dialect::lifecycle_rules::constructor_call_arguments`, `mojito_dialect::place::{place_handle_ty, place_holds_reference, place_value_ty}` and the slot ops' effects (`effects::op_effects`), and calling through `transforms::lifecycle_calls::{lifecycle_member, lower_copy, lower_move}` | Upstream's `CheckLifetimes`, the only ownership check and drop elaboration, its move/init and interior-origin scan in one walk (`LifetimeState`, upstream's `TrackedAndInteriorLiveness`), and the check of loans of places over the parametric import's `kgen.generator` module of the emitter's output: the forward walk keys a frame by the node `parent_node` names and a raise's by `matching_try`, and the backward walk is `DestructorInsertion`'s shape over the same frames; `MoveFacts` reads each op's uses and effects once, its place as the key path of its steps; `InteriorFacts` reads a body's interior generations and each op's reference reads and transfers once, only for a body installing one; `LoanFacts` reads each op's loan accesses, generation, uses, and definition once, a marker keyed by its result's register; the slot table is `export::slot_values` (shared with the export and `lower_lit_types`), and a `deinit` receiver and a by-address call operand are `transforms::callees::{deinit_receiver, passed_by_address}` (shared with `lower_lit_types`). |
| Drops | `dialect::transforms::check_lifetimes::check_and_elaborate` (a program's module, each function checked and then given its destructors, by `pre_elaboration::check_lit_pipeline`; the pass `check_lifetimes::{CheckLifetimesPass, PASS_NAME}`, `mojito opt`'s `check-lifetimes`, runs the same function) and `elaborate_drops` (a package body, checked before, in `pre_elaboration::lower_lit_pipeline`; golden cases under `tests/dialect_passes/check-lifetimes/`) over `LifetimeCheck::{insert_destructors, optimize_copy_destroys, emit_destructor_calls, lower_copies_and_moves}` (`check-lifetimes` above); its layout `mojito_dialect::value_set` (`ValueSet`, upstream's `ValueSet`, laid out from a reader's `StoredParts` and `RootRules`, with `droppable_root`, `mojito_dialect::slots::out_self_slot_of`, `DenseSet`, `ValueRef`, `ValueDeath`) and its rules `mojito_dialect::{destructor_rules, register_loan_lattice}`, `mojito_dialect::pack_deaths::{pack_deaths, PackDeath}` with `mojito_dialect::slots::owned_pack_slot`, `mojito_dialect::place::consumed_place_handle` (`place.rs`), `mojito_dialect::lifecycle_rules::{use_constructor_member, constructor_call_arguments, constructs_from_one_value, forwards_trivially, LifecycleSite, relocated_types}` (crate `mojito-dialect`), `TypeDeclInfo::struct_member`; the emitter names each copy's and move's constructor and each storage destroy's destructor as it lowers; `dialect::transforms::lower_lit_ops::lower_consumes` over `mojito_dialect::consumes::{ConsumeJudge, destroy_lowering, DestroyLowering, destroy_witness, is_destroy_requirement, untracked_reference_ty}`; `mojito_dialect::storage_parts::{destruction, Destruction, DestroyedPart, DropParts, payload_constructors, CopyParts}`, which `Specializer::{storage_destruction, payload_constructors}` answer for an instance and `dialect::transforms::storage_parts::{destroy_storage, copy_storage}` write; `lifecycle_rules::{relocated_types, close_over_fields, destroyed_by, StructTable, Destroyed}` (crate `mojito-dialect`) | Each owned value's death, a `mojito.destroy` of a slot or part or a `mojito.drop_reg` of a register, is placed after its last use over the structured body, upstream's `DestructorInsertion`, with the old value's death before each write the walk does not follow and a partly built `out self`'s fields' deaths at a raise; a dying copy becomes its source's move, forwarding, or loan; each death names its type's `__deinit__` and becomes that destructor's call taking its `deinit self`, a pack's death refined per element and a dying memory-only register spilled to a `$drop_r<N>` slot; each copy and move names its constructor and is lowered to its call. The module initializer gets the deaths at its writes, the destructor calls, and the lowering of its copies and moves alone. The elaborator respells a lifecycle call to its instance (`Instantiation::lower_lifecycle`), writes each destroy still naming none as its parts' destructor calls (`destroy_storage`), and each `Variant` storage copy naming none as a `kgen.variant_is` switch of `mojito.variant_copy`s (`copy_storage`), so concrete ops hold no drop and neither backend runs one; a `mojito.pointer_take` or `mojito.pointer_destroy`, upstream's `lit.load.consume`, is lowered by `lower-lit` (`destroy_lowering`; the elaborator's `Instantiation::lower_destroy_site` in an instance), one it cannot call becoming the call of `Deinitable.__deinit__`'s witness, which each instance folds. Re-verified before execution. |
| `lower-lit` | `mojito_dialect::scalar_truth::{truth_lowering, TruthLowering, zero_literal}`, `mojito_dialect::consumes::{destroy_witness, untracked_reference_ty}`; `dialect::transforms::lower_lit_ops::{lower_lit_ops, lower_function_ops}` (`crates/mojito-dialect/src/transforms/lower_lit_ops.rs`), `dialect::transforms::lower_lit_types::{lower_lit_types, lower_function_types, function_bindings, module_functions}` (`transforms/lower_lit_types.rs`), `dialect::transforms::lower_lit::{lower_lit, LowerLitPass, PASS_NAME}` (`transforms/lower_lit.rs`), `dialect::transforms::pre_elaboration::{lower_lit_module, lower_lit_pipeline}`, `dialect::kgen::module::KgenModule::witness_signature` | Upstream's `LowerLIT` in two phases, as `lowerLITOps` runs before `lowerLITTypes`. `lower_lit_ops` erases a body's lifetime-only markers, calls a drop still naming its destructor, lowers each consuming pointer load at index 0, each truth test, and each reference pack; `lower_lit_types` lowers memory, calls the destroys that writes, and calls or forwards each copy and move. `exec` lowers an artifact's unlowered bodies (`pre_elaboration::lower_artifact_module`), as a compile's seams lower theirs. The op phase is one walk per step in source order, naming each value it makes after a fresh register in minting order; the cases under `tests/dialect_passes/lower-lit/` pin the whole pass. The type phase lowers each slot to a `pop.stack_allocation` each parameter slot to an entry argument, each access to a `pop.load` or `pop.store`, each place's steps to the GEPs, offsets, variant bitcasts, and rebinds that reach it (`transforms/lower_lit_types/places.rs`, reading `mojito_dialect::memory_rules::{field_index, index_constant, spreads_open_pack}`), each reference made of a place, each access through a reference or an address, each place reached through a reference binding or a by-address parameter (the binding's recorded prefix read with `mojito_dialect::memory_rules::projections_agree`), each error slot that is a variable, and the lifetime end after a call consuming a slot as its `deinit` receiver (`mojito::memory::passes_address_at` reading a by-address operand), and each destroy, copy, and move, reading each place by `export::chain_place`. Both seams run it after drop elaboration and before the pre-elaboration pipeline, on the same module: a program's (`lower_lit_module`) and a package body's (`lower_lit_pipeline`, upstream's `buildLowerLITPipeline`). |
| Pre-elaboration pipeline | The program seam: `dialect::transforms::pre_elaboration::{PIPELINE, PreElaborationPass, PipelineInputs, run_pipeline}` (`crates/mojito-dialect/src/transforms/pre_elaboration.rs`), which the private `CompiledProgram::elaborable_module` runs over the program's module once `lower_lit_module` lowered it (`lit_lowered_module`, the elaborator's input with the pipeline off; `CompiledProgram::module_at` hands out the result), its call-graph passes reading package callees across a `PackageSeam` keyed by `dialect::transforms::pre_elaboration::package_successors`. The package seam: `dialect::transforms::pre_elaboration::finish_package_body`, the package's `BodyFinish`, runs over each body's generator when a caller first reads it, in a module of its own in the package's context, which `lower_lit_pipeline` lowered (a `_REMOVED_ARG` clone comes already lowered); with the pipeline off it is `pre_elaboration::lower_package_body`, its call-graph passes in package-caller mode (`transforms::callees::SeamCaller::PackageBody`, which `remove_unused_params::RemoveUnusedParamsRun::seed` hands the body's `_REMOVED_ARG` clone from, `PackageCallees::staged_removals` answering a package callee's removals), each `inline-parametric` stage a clone carrying `InlineParametricRun::{fresh_registers, registers}` over its values (`StagedBody`). `HeldBodies::on_cycle` (and, for `inline-parametric`, `HeldBodies::reaches_cycle`) keeps the package seam from finishing a body on a cycle of its bodies' calls, read after drop elaboration and `lower-lit` (`package_successors`), and `HeldBodies::finishing_body` from re-entering one a pass's rewrite closed. The switch picks the finish, and `package::bundled_std_package(pre_elaboration)` imports the package once per setting. |
| Post-elaboration pipeline | `dialect::transforms::finish::{ConcretePipeline, FinishPlan, finish_concrete, run_named}` (`crates/mojito-dialect/src/transforms/finish.rs`; `ConcretePipeline::{Optimizing, Mandatory}` names a pipeline and its `final_body_passes`, every pass after `lower-memory`, which has run before the elaborator, and `ConcretePipeline::plan` is what `finish_concrete` runs over the elaborator's `kgen.func` ops by the names `transforms::pass_named` registers, rooted at the entries and the compilation's exports: the elaborator's symbol passes, `eliminate-duplicate-functions` (which merges each set of functions identical up to the numbering of their registers into its first and redirects the others' references) then `eliminate-dead-symbols`, then the final body passes, then the pipeline's symbol passes; its callers are `compiler::finish_elaborated` (from `CompiledProgram::module_at` and `emit_mir`, `Compiler::execute_on`, and `artifact::run_artifact`) and `mojito_pliron::kgen_to_llvm::finish_staged`, and the driver recounts the elaboration counts over the finished module (`ElaborationCounts::recount`), dropping the instances it removed. `sccp` clears the in-place flag of a binding whose producer it folds. The elaborator writes a dispatched `copy()` on a receiver the instance makes a built-in as the receiver's read or copy (`native::mono::method_call::copies_builtin_receiver`; `Copyable.copy` is `Self(copy=self)`), so `canonicalize` forwards it. An instance keeps the substituted generic register types, which type a whole-root load of a reference root by its referent, so a receiver read through a `ref` binding folds too. |
| Execute | `compiler::Compiler::{execute, execute_keeping_output, execute_on}`, `compiler::{Execution, ExecutionFailure, finish_elaborated}`, `backend::Backend::{run_module, load_fragment, evaluate}`, `backend::{VmBackend, ConcreteProgram}`, `artifact::run_artifact` | Production execution (`Compiler::execute_on`, on the configured backend or one the caller gives) elaborates the generators placed for the VM (`CompiledProgram::elaborate_placed`, `lowering_detail::{PlacementFor::Interpreter, place_for_interpreter}`), runs the rest of the pipeline over the instances (`finish_elaborated`, over `dialect::transforms::finish::finish_concrete`), and runs the module through `run_module`; `Backend::evaluate` is its CTFE twin, over a `ConcreteProgram` that `load_fragment` loads from a compile-time application's fragment (`ConcreteProgram::loaded_from`). `execute_keeping_output` returns what the compile-time applications wrote (`Execution::compile_time_output`, on a failure too) and the output a failed run wrote, which the CLI prints ahead of the error; a loaded artifact is elaborated the same way first. The VM runs the structured instances as they stand, each frame's `RegionCursor` (`machine/regions.rs`) stepping the region ops the loader laid out (`LoadedProgram::load_module`, `machine/dialect.rs`); only Pliron lowers them. The VM (`machine/`, `docs/vm-memory-plan.md`) runs both at the native layout, the elaborator's compile-time evaluation through `VmBackend::evaluate` (`machine/comptime.rs`). |
| Artifacts | `dialect::artifact::{write_artifact, read_artifact, read_module, artifact_version, clear_artifact_version, ModuleArtifact, ArtifactError, ArtifactVersionAttr, ARTIFACT_VERSION, ATTR_KEY_MOJITO_ARTIFACT_VERSION}` (`crates/mojito-dialect/src/artifact.rs`); `dialect::link::link_package` (`crates/mojito-dialect/src/link.rs`); `artifact::{run_artifact, ArtifactRunError}` | The artifact format (`docs/artifact-format.md`): `link_package` joins the package a module links to it: the reached bodies cloned (`PackageBodies::clone_into`), every declaration materialized, and its items ordered; `write_artifact` (`CompiledProgram::emit_mir`) verifies such a module and prints it, carrying `mojito.artifact_version`, once in a fresh context with its given names kept; `read_artifact` reads it (parse, version, verifiers, and each value named), and refuses the text of the retired format 1. `mojito import-mojo` prints `Compiler::import_source`'s module (`ImportedSource::text`), with no version, so `exec` refuses it. `run_artifact` composes read-then-execute: the reader, then the elaborator from the artifact's entry roots, no package (`native::elaborate::elaborate_module` over the module read, its unlowered bodies lowered in place by `pre_elaboration::lower_artifact_module`), `compiler::finish_elaborated` with `ConcretePipeline::Optimizing`, and `Backend::run_module`, shared by the CLI `exec` subcommand and tests. |

## Cross-Phase Contracts

| Concern | Sole owner | Consumers |
|---|---|---|
| Structural call binding | `call::{match_call_slots, match_fieldwise_slots, ArgSlot, CallSlots}`, `call::{CallLayout, LayoutSlot, LayoutOperands}` (a callee's positional operand layout; `FunctionDeclaration::call_layout`, `TraitRequirement::call_layout`), `call::{match_parameter_slots, bracket_keywords, CompileTimeParam, ParamMatchError}` (`CompileTimeParam::keyword_only`, recorded by the parser on `TypeParam::keyword_only` and enforced for the checker's `BuiltinParam` lists, `Pointer`'s `address_space`), `call::{unbound_marker, bracket_unbound_slots, Unbound, UnboundSlots}` | Checker call adapters and `filled_defaults`, which writes each call in its callee's `CallLayout` (`place_positionally`, `CallLayout::place`), reporting a keyword it cannot place as an invariant error, except a struct-named `S(copy=x)`, whose one operand is the struct's copy; no `call`, `mojito.call_method`, or `kgen.call_indirect` carries a keyword list; below lowering the verifier, ownership (`register_ends::ParameterContract`, `loan_lattice::positional_access`), `inline-parametric`, `remove-unused-params` (`removed_argument_operands`), the elaborator, the VM's call loading (`Loader::decode_call`, `machine/load.rs`), and Pliron's `lower_kgen_to_llvm/calls.rs` bind operand *i* to `CallLayout::slot(i)`; `match_fieldwise_slots` binds a `@fieldwise_init` construction's keywords to fields for the checker only (R218); the emitter places a construction's keywords as any call's by the parameter names of the synthesized `S.__init__` declaration. `match_parameter_slots` binds a compile-time bracket list as Mojo does (positional arguments to the slots that are not infer-only, then keywords by name) for the checker's `bracket_bindings`, `bracket_argument_slots`, and `bound_bracket_origins`, and `bind_parameter_slots` is the same rule per argument (each binding or its mismatch) for the consumers that tolerate an argument binding nothing: the checker's `callable_value_argument` (`checker/origins/subst.rs`) and, over a lowered list whose erased origin arguments bind no declaration, `mojito_dialect::parameter_rules::supplied_parameter_arguments`; the dialects' `DeclaredParam` implements `CompileTimeParam` and records the parser's keyword-only flag, which its `CompileTimeParam::keyword_only` does not yet enforce (R1735). `unbound_marker` recognizes a `_` or `...` argument for `partially_bound_generator`, `auto_parameterize`, and `bracket_unbound_slots`, which marks the slots a list leaves unbound for `resolve_partial_use_params`. |
| Parser-to-call marker normalization | `call::{regular_marker_index, effective_keyword_only_index}` | Checker and the declarations pass. |
| Callable identity, overload/dispatch, and native instance names | `symbol::{SignatureKey, OverloadSets, OverloadLookup, OverloadFamily, overload_family, CallableLookup, resolve_callable_symbol, resolve_method_symbol, removed_argument_symbol, static_method_symbol, applicable_owner, declaration_owner, declaration_owner_name, owns_binder, qualified_method_symbol, method_of_symbol}`; the one walk that spells a type's or an instance's key, `mojito_symbol::type_key::{type_key, instance_name, KeyForm, KeyNode}`, and its one form, over type handles, `mojito_dialect::mangling::{HandleForm, instance_symbol, member_table_name, contract_target, requirement_target}`, by which the check keys a signature and which the elaborator asks through `native/mono/naming.rs`; lifted functions' names `symbol::{lifted_constant_name, lifted_check_name, lifted_default_name, lifted_owner, LiftedOwner}` | Checker, emitter, VM, native monomorphization, symbol tests, and the package build, which places a lifted function in the record of the declaration `lifted_owner` names and refuses one whose owner is no function it packages. The elaborator's callable resolution asks a `CallableLookup` table for an exact name and a base's `$ov$` family rather than taking a candidate list; its `Bodies` answers by name. A receiver-overloaded static (`Tuple.__len__()` beside the instance `__len__`) keys as `static_method_symbol`; an overload that takes no run-time parameter keys its explicit compile-time parameter names (`SignatureKey::with_parameter_names`, `bit_width_of[T: ...]()` beside `bit_width_of[dtype: ...]()`), which the check spells from a typed signature (`overload_support::{callable_lowered_name, method_lowered_name}`, over its handle's `mangling::HandleForm`) for a declaration and a call alike; a minted Tuple instance spells bare in overload keys and with its elements in instance names (`KeyMode`). An instance's arguments leave out each parameter its template's body removed (`GeneratorHeader`'s removals), and such a template's instance is always spelled by `instance_symbol`, `f$mono` when no argument is left. An `instance_symbol` whose argument spelling passes 96 characters names its arguments by a SHA-256 digest (`W$mono$H…`), and a nested instance argument spells as its own symbol, so a symbol's length is bounded at any nesting depth. An overloaded module `def`'s symbol is the checker's, spelled once from its typed signature by the key its call spells (`Checker::def_signature`, `overload_support::callable_lowered_name`; its signature is typed once, its binders owned by the declaration-relative `symbol::declaration_owner`, its position among the module's `def`s of that name, which no lowered symbol spells, and which the emitter's and the analysis' own-binder readers match through `symbol::owns_binder`), recorded per declaration (`DeclarationSites::declaration_symbols`, which the seal's `Signatures` reads), and read as `CheckedDef::symbol`. Its compile-time-applicable entry (`comptime_validation::ApplicableFunction`) owns its builtin body's slots under the declaration-relative `symbol::applicable_owner`, and, overloaded, is named by its registration, which publishes the symbol it spelled (`Checker::{publish_def_symbol, publish_method_symbol}`), so an application, which applies a call its check bound, names the symbol the emitter declares. An overloaded struct method's symbol is the checker's the same way, its binders owned by `declaration_owner` over its index in its struct (`Checker::method_binder_owner`), spelled once from its registered `MethodSig` (`register_struct_method_signatures`, `overload_support::method_lowered_name`), recorded per `GenericSite::Method`, and read as `CheckedMethod::symbol` and `MethodSig::overload`; an overloaded trait requirement is named from its typed `MethodSig` the same way (`Checker::requirement_signature`), which names its default's member. The lifecycle-constructor name (`lifecycle_name` over a `LifecycleShape`; `lifecycle_method_name` for syntax) takes any `ast::AnnotatedParam`; the seal records each method op's symbol and registered name once (`Seal::structure`, `CheckedMethod::{symbol, registered}`), and every later reader reads the op. The backends run the constructor a call names and resolve none by arity; the elaborator rejects a call naming a struct. |
| Call through a `def(...)` bound | `mojito_dialect::call_contract::{bound_callee, callable_bound_requirement, calls_bound_callee}`, `mojito_dialect::callable_contract::inflated_bound_contract`, `Emitter::called_bound_requirement` (`mojito-emit/src/callables.rs`), `mojito_dialect::mangling::{requirement_target, contract_target}`, `symbol::is_callable_contract_dispatch`, `KgenModule::callable_witness` | the emitter (`named_value_call`, `value_call`, the `Variant(init_with=)` factory) emits the bound's `__call__` requirement `mojito.call_method`; `CalleeSignature::resolve` binds its arguments for `register_ends`/`register_loans`; `loans.rs` classifies its places and capture accesses; `dialect::transforms::witness_folds::fold_witnesses` and the elaborator's `Instantiation::process_method_call` fold it to a struct's witness or an inflated function type's callee (a function value conforms to no bound: `Checker::callable_bound_argument` rejects one, and `Checker::declared_callable_contract` answers only a declared conformance, `Checker::callable_value_contract` the signature a call of a value binds); `kgen::call::verify_call_method` checks it (`kgen/call/verify.rs`, against the bound, or against an inflated nested callee's signature at the receiver's application, which `inline_parametric` leaves for the elaborator to fold) and rejects a `kgen.call_indirect` through any `def(...)` bound, a generic one included. |
| Inflated function types at a `def(...)` bound | `Checker::{callable_bound_argument, inflate_function_argument}` (`checker/constraints.rs`), `Checker::register_inflated_function` (`checker/statements.rs`), `Checker::{inflated_signature, inflates_to}` (`checker.rs`), `AstType::same_generic_callable`, `mojito_dialect::mangling::{inflated_function_name, canonical_generic_callable}`, `package_declarations::SYNTHESIZED_MODULE` and `DeclarationRecords::record_of` (`mojito-dialect/src/package_declarations.rs`), `DeclarationTable::synthesize` (`checker/declaration_table.rs`), `checked::ImplicitOp::Inflate`, `symbol::{inflated_function_name, is_inflated_function_name, INFLATED_CALLEE, INFLATED_FUNCTION_CONFORMANCES}`, `mojito_dialect::call_contract::inflated_callee`, `inflated_functions` and `inflated_function_declaration` (`mojito-emit/src/declare.rs`) | The checker binds a module function's compile-time reference at a `def(...)` bound to its signature's field-less inflated struct applied to the callee, as upstream's `inflated$<signature>` with `#__CALL__#`; `record_implicit_conversion` records the inflation, the seal wraps the reference in its node, the emitter's `inflated_value` (`mojito-emit/src/exprs.rs`) lowers it as an empty `kgen.struct_create`, the statement that inflates it declares its struct (`Signatures::declare`), and `witness_folds::fold_witnesses` makes the requirement call the callee's direct call. A capture-free nested `def` or lambda, generic or not, inflates through `Checker::nested_callable_symbol`, a generic one applied to its enclosing binders with its own left open; `inflated_function_name` digests the signature with its own binders alpha-normalized (`canonical_generic_callable`) and each enclosing binder it names by identity and `inflates_to` accepts a generic signature equal up to them (`same_generic_callable`), so one inflated type serves every such spelling; the bundled package holds each inflated type its library synthesizes as its own record, under no module (`SYNTHESIZED_MODULE`), found by name; and `Specializer::apply_nested_generator` (`mono/specializer.rs`) names its direct call as the nested generator under the instance its leading arguments spell. |
| Checked semantic facts | `checked::{CheckedProgram, CheckedTables, Walked, WalkResult, CheckedExpr, CheckedOp, CheckedStmt, CheckedStmtId, CheckedStmtOp, CheckedDef, CheckedSignature, CheckedFnParam, CheckedStruct, CheckedField, CheckedStructComptime, CheckedMethod, CheckedTrait, CheckedTraitMethod, CheckedTraitComptime, CheckedWithItem, CheckedParameter, CheckedParamArg, bracket_arguments, BracketBinding, CheckedKwArg, CheckedSubscriptArg, CheckedSliceLiteral, OmittedSliceOperand, CheckedComprehensionClause, CheckedTStringPart, AnnotationSite, CheckedCallContract, CheckedCallParameter, CheckedSubscriptLValue, CheckedSubscriptStore, CheckedSubscriptWriteBack, CheckedIteratorCall}`, `dialect::declaration::{CheckedConst, StructConformance, ResultConvention, ExplicitDestroyObligation}` and `dialect::value::CheckedResultAdapter`, which a declaration or an op holds too | The emitter. `CheckedProgram::tables` is the one `Arc<CheckedTables>` (expressions, statements, and declarations) that the emitter reads for every body — lowering never copies program-wide tables. A `CheckedExpr` holds its own `CheckedOp`, whose `operands()` are its child nodes (an annotation's lifted applications are named apart, in `TypeValue`/`CheckedParamArg::Attribute`/`VarDecl`'s `applications`); a type operand is what the check resolved, never annotation syntax: `CheckedParamArg::Attribute` holds the `PayloadTyArg` of a type-shaped bracket argument or of a value-shaped one the check bound to a type or an origin (`NodeFacts::parameter_attributes`, a `BracketBinding` recorded once by `Checker::record_declared_attributes`, holding what the binder of the bracket list returned keyed by declaration (`DeclaredAttributes`), which the seal's call shaping (`Seal::shape_expression` over `parameter_layout`) builds into a call's `CheckedParameter`s, one per declared parameter in declaration order, and the method call contract's `checked_parameter_arguments` (`checker/method_calls/call_contract.rs`) into its `CheckedCallParameter`s, a run-time operand named by its source occurrence, which `Emitter::accessor_shape` (`mojito-emit/src/subscripts.rs`) finds among the `SubscriptOperand`s its caller evaluated: `resolve_use_params`'s `BoundParameters::attributes` (a struct application's origin arguments in their declared slots, bound over `StructInfo::params` as a call's are, an explicit specialization's in their origin binders' slots of the callee's whole declared list, which `bind_bracket_params` binds in one pass through `bound_bracket_origins`, the bound origins returned in `BoundParameters::origins` and substituted into the callee's signature by `bind_bracket_origins`), and a compiler builtin's — `applied_type`/`applied_type_value`, `simd_application`, the builtin type constructors, `pop.external_call`, `reflect`, the `Variant` storage methods, the one-type-argument trait tests — keyed by the upstream list its `BuiltinParam` table spells (`DeclaredAttributes::of_builtin`, `checker/type_resolution.rs`); a value-shaped one's attribute is carried by the call alone, `resolve_param_arg` answering it as a `BoundArgument`, and the checker's `runtime_param_arg_expressions` and `checked_parameter_arguments` read the call's attributes) and `CheckedOp::TypeValue` its `AstType` (`NodeFacts::type_operand`, `Checker::type_value`), which the emitter's `EnclosingBinders::named_by` reads (the last also a `CheckedOp::Lambda` node's checked function type, in place of its hidden `def`'s annotations); `CheckedTables::live_statements` is a statement list's live prefix, through its first `return`, `break`, `continue`, `raise`, or `comptime assert` that folds to `False` (or a scope ending in one, or an `if`/`comptime if` with an `else` whose every arm does); `CheckedTables::{walk, walk_expression}` visit a body's statement and expression nodes in source preorder, a `Walked` visitor answering a `WalkResult` (`SkipBodies` leaves a statement's `CheckedStmtOp::bodies` or a lambda's `def` unwalked), as upstream's `Operation::walk` does; the emitter rebuilds no body syntax: it lowers each expression from its checked node and that node's op, a name at its binding's slot (`Emitter::local_slot`; no checked expression is looked up by its source location). A `CheckedStmt` holds its own `CheckedStmtOp` (bodies as statement-id lists), binding, binding type, and declaration; a declaration op holds no signature syntax: a `CheckedDef` or `CheckedMethod` holds its symbol (a method also its registered name) and its `CheckedSignature` (its parameter list's handle, whose `ParamList`s `CheckedSignature::{param_list, argument_list}` give, each declared parameter's `AstType`, result `AstType`, `DeclarationEffect`), which the seal's declaration composition (`Seal::def`, `Seal::structure`, `Seal::trait_declaration`) reads from the check's declaration sites through `Signatures` (a package method unit takes its symbol and member index from its `LoweringUnit`, since its struct shell spells neither), `CheckedDefaultWrapper::signature` is filled the same way by the seal, and a `CheckedStruct`'s fields are `CheckedField`s holding their checked types; the declaration pass (`mojito-emit/src/declare.rs`) and `member_functions`, and `nested.rs` read these and look up no `AnnotationSite` but a nested closure's `FunctionType`; `CheckedTables::roots`/`wrapper_roots` are the module's and each default wrapper's root lists, and a trait's op holds each requirement's checked signature at its trait's method sites (`CheckedTraitMethod::signature`) and names each default's member `def` node (`CheckedTraitMethod::default`), built once, where the trait is. The emitter builds a straight-line statement by matching its `CheckedStmtOp` alone (`Emitter::{statement, simple_statement, return_statement, raise_statement}`, `mojito-emit/src/stmts.rs`), its operands the nodes the op names, each slot it declares made there, a discard's treatment `CheckedTables::discard` (`Discard`), and lowers a `try`'s parts through `Emitter::enter_part`, which scopes each part's alias, loan, display, and pack tables (`Emitter::open_guarded`, which labels the `try` from `Emitter::next_try`, and builds its body under a `RaiseContext`, whose slot of the error's type `Emitter::raise_exit` stores into, and which `Emitter::raise_from` records the raise in, for `Emitter::error_region` and a `raise` statement); `Emitter::enter_try` keeps the `finally` as the `try`'s region (`lit.try`'s `finally` region, which `lower-semantic-cf` copies); `mojito-emit/src/try_stmt.rs` builds upstream's `parseTryStmt`'s handlers after the body: each takes its raises, and `Emitter::forwarding_handler` gives a raising body without an `except` the parser's forwarding handlers, one for each type it raises, each moving the error out of its slot (a `finally` ending in its own exit leaves it there); `reassigned_names` walks the ops. No checked statement is found by its source location: nested discovery walks statement ids (`CheckedTables::nested_defs`, `NestedDefSite`, in `mojito-checked`'s `closure_uses.rs`), each nested `def` and lambda and enclosing `comptime for` its node, a lambda found among its statement's own value expressions (`statement_lambda_operands`). Nothing rebuilds syntax from the nodes. A lifted function's request (`ThunkRequest`, from `ComptimeThunks::{request_applications, bind_display}`) carries its returned node and no syntax, which the lifted function returns after its prologue (`BodySource::Expression`). |
| The check's view of a dialect type | `mojito_checked::ast_type::AstType`, upstream's `ASTType`: a type's handle with the queries that ask of the type alone, each an adapter over the dialects' rule (`kgen::param::{domain, order}`, `kgen::utils`, `type_facts`, `lit::type_decl_info`, `pop::memory`, `variadic_list`, `instantiation::default_literal`, `mangling::callable_contract`) | Every file of the checker. A type expression resolves to one (`Checker::{ty_from_anno, resolve_return_annotation, resolve_storage_annotation, annotation_type, denoted_type, emit_expr_type}`). A resolved call holds them (`MethodCallResolution`, `SelectedMethodCall`, `BoundCall`, `CollectedArguments`). `Checker::{infer, infer_with_expected, infer_in_context}` give an expression's type as one, and so do the rule of each expression kind (`infer_impl` and the `infer_*` functions it calls) and a scope's `Checker::lookup`. The types the language names are its constructors (`int`, `bool`, `none`, `list_of`, `string_literal`, `of_literal_value`, `index`, `scalar_storage`, `lanes`, `storage_of`, `simd_length`, `set_of`, `dict_of`, `tuple_of`, `variant_of`, `runtime_pack`, `reference_pack`, `vector`, `pointer_over`, `array_storage`, `kgen_pointer`), beside `mlir_named` for an MLIR name, `{self_type, associated, denoted, trait_type, param}` for a type of a parameter, and `function` over `SignatureTypes` and a `SpelledContract` for a function type, as the accessors of upstream's shared state are. `{referent, storage_elements, variant_alternatives, runtime_pack_elements, held_parts}` give the types a type holds. `is_equal_canon` is equality; there is no `==`. `display` and `unqualified_name` spell a type in a diagnostic, upstream's `ASTPrinter`, through the `PrinterContext` they are given. |
| A type in a declaration table | `mojito_checked::ast_type::AstType`, as a resolved annotation gives it; `MethodSig::{with_types, param_tys, is_same}` | Every type of `StructInfo`, `MethodSig`, `CtMemberReq`, `AliasBody`, `MemberTemplate`, and the scopes. Two types are compared in their context (`AstType::is_equal_canon`), and two signatures by `MethodSig::is_same`. |
| Inference over handles, and a use's bindings put into a type | `checker::generics::unify::{TypeSolver, ValueSolver, solve_value_args}`, `Checker::{unify, deduced_type}`; `checker::generics::replace::{SolvedTypes, SolvedValues, Solutions, rewritten}`, `Checker::substitute_self`; `checker::origins::{replace_struct_origins, map_member_origins, bind_self_origin_arguments}` (`origins/subst.rs`) | Each walk reads an `AstType`. A type parameter's solution is a handle of a `SolvedTypes`, and a value parameter's a `ParamKey` of a `SolvedValues`, each keyed by the parameter's `ParamId`. `Solutions` holds both, and one `ParameterEvaluator` of `mojito-dialect` puts them into a type. `SolvedValues::of_application` leaves out an argument that is open, and `of_instance` keeps it. Any other replacement is a `ParameterReplacer`. |
| A parameter list in a declaration table | `mojito_checked::ast_type::TableParams` (`ast_type/table.rs`): a list's `!kgen.generator`, made of a built list (`of`), of a callee's type (`of_callee`), of a fact's list (`of_recorded`), or of a lowered declaration (`of_declared`). `TableClauses`, beside it, holds a member's `where` clauses, and `TableParam` a value: a struct's associated value, an alias's or a member's body, and a constant's application | `StructInfo::params`, `MethodSig::declared`, `ComptimeAlias::params`, `MemberTemplate`'s lists, and `Checker::{self_params, enclosing_params}`, those of the declaration being checked. A rule takes the list and reads `.generator(ctx)` through `DeclaredParams` (`checker/param_lists.rs` holds the reads several share). |
| A parameter list while it is built, upstream's `TypeCheckedParamList` | `mojito_dialect::kgen::param_list::{ParamList, Parameter}` (`kgen/param_list.rs`), `mojito_dialect::kgen::param::renaming::{Renaming, Renamed}`; the checker's rules over one, `checker/param_lists.rs` | `ParamList::{declare, place_pack, declare_clause, bind_names, extend, owned_by}` edit the arrays of a generator over nothing, and `over` closes it over a body. A parameter that moves takes every reference to it along (`Renaming`). `Checker::{joined_params, argument_params, function_over, sole_param}` make the lists the check holds. |
| A function type built from its spelling | `mojito_checked::ast_type::{SpelledArgument, SpelledContract}`, `AstType::{function, in_environment}` (`ast_type/signature.rs`) | Each argument's name, convention, passing, and whether it is required, with its type or its `!lit.ref`. `SpelledArgument::list` pairs them, and `AstType::function` places a keyword collector before the first keyword-only argument. |
| Whether two declarations have one signature | `mojito_checked::ast_type::{SignatureTypes::are_same_over, AstType::takes_same_arguments}` (`ast_type/signature.rs`), over `kgen::param::generator::contract_identity` | `overload_support::same_callable_signature` (a redeclaration), `traits_support::{same_resolved_shape, method_satisfies_requirement}` (a default's stub, a witness); `MethodSig::signature_types`. |
| What a scope binds a name to | `scopes::ScopeValue`, an `AstType` or an `OverloadSet`, upstream's (crate `mojito-checker`, `checker/scopes.rs`) | `Checker::lookup` answers a typed value's `AstType`, and nothing for a set, which has none; `Checker::binds` answers whether a name is bound at all, and `Checker::names_function` whether to one function or several. `declare_with_mutability` is what makes a set, from a module `def` whose name is already bound to one. A use selects one of the set through `Checker::{selected_overload, infer_toward}` (`checker/inference.rs`) and `specialized_callable_value` (`checker/generics.rs`), upstream's `filterOverloadSetForValueType` and `filterOverloadSetForParamBindings`. |
| What a dialect type converts to and conforms to | `AstType::{coerces, storage_coerces, generator_converts, callable_bound_accepts, same_generic_callable, canonical_generic_callable, declares_same_arguments, is_same_contract}` (`ast_type/conversions.rs`, crate `mojito-checked`), upstream's `ExprConversions.cpp`; `AstType::{leaf_conformance, modeled_conformance, reflects_no_conformance, storage_closure_trait}` (`ast_type/conformance.rs`); `lit::origin::{coerces_to, provenance_coerces, is_specialized_within, reduced}`, `kgen::param::generator::{same_signature, contract_identity}`, `type_facts::environment_coerces`, `conformance::{leaf_conforms, modeled_declares}` (crate `mojito-dialect`) | The checker asks these, through `Checker::converts_by_origins` (`checker.rs`) where an origin decides its own `mut=` value. |
| Closure uses from above | `closure_uses::{NestedDefSite, LoopIndex}`, `CheckedTables::{nested_defs, expression_lambda_defs, lifted_lambda_defs, lifted_function, statement_lambda_defs}`, `NestedDefSite::loop_indices`, `ClosureLift`, `BodyLift`, `CheckedProgram::unlifted_names`, `checked::{CheckedClosureUses, StorageReference}` (crate `mojito-checked`); the module initializer `CheckedTables::module_initializer` (`unit.rs`); the type walk `checked/rewrite_types.rs` (`RewriteTypes`), and `SiteTypes::rewrite_function`, one `def`'s sites | The lift of one body's closures, as upstream's `usesFromAbove` runs once a closure's body is emitted: the check lifts each statement where its seal ends, over the sealed tables and the body's own declaration sites (`ClosureLift::{open_body, statement, open, expression, close, enter_def, close_def}` over a body's `BodyLift`, which holds a `LiftFrame` for each open `def`, from `checker/handoff.rs` and `checker/open_body.rs`), walking it from its root scope (a function's or trait default's parameters, a method's or default wrapper's struct's then its own, none at module scope), a closure's scope adding the `comptime for` indices around it and each enclosing declaration's parameters (`BinderScope`), registers each lexical scope's closures before entering their bodies, and records on each `CheckedClosureStorage::uses` the binders its fields, signature, and body name, in scope order, declared as the storage's own (`CheckedClosureUses::parameters`), and whether its body is its storage's method (not when it names a callable binder); `None` where a field names an unbound binder. It names each nested declaration as it goes (`CheckedDef::symbol`, `CheckedClosureStorage::name`, `symbol::{nested_lifted_name, closure_storage_name, closure_method_name, MODULE_INITIALIZER}`) under the symbol of the body declaring it, a `def` by the signed name the check recorded for it (`declaration_symbols`) and a storage by its source name, as `getNestedSymbolPath` joins them. As `liftClosure` replaces every use of a nested op's symbol, it renames each reference the check made to a capture-free nested body by its check-time symbol (`symbol::nested_check_name`, which `Checker::nested_function_ref` records) to the lifted symbol applied to the binders its lowered generator closes over (a `NestedReferences` rewrite through the `ParameterReplacer::symbol` hook; `BinderScope::applied`, restarted at a closure's storage parameters in its method and at a lifted function's parameters in a compile-time expression). Inside an open closure with storage it withholds the name (`WithheldReference`), and `close_def` gives it at each `DeclaredSite` over the parameters the storage kept, and hands the declarations the same names (`LiftedReferences`). Then, as `liftClosure` replaces every reference to the nested storage struct, it types each closure by its storage struct (`ClosureStorageTypes`: every type the statement's nodes and its nested `def`s' sites record, through the exhaustive `RewriteTypes` walk) and points each call through one at `<storage>.__call__`. Only the body declaring a closure names it: a debug build's `CheckedProgram::new` asserts that no check-time name of a lifted closure is left (`unlifted_names`). The emitter's closure analysis (`mojito_emit::closure_analysis`: `analyze_node`, `register`, and the private `closure_storage`), which its `declare/nested.rs` and `closures.rs` read, and `Emitter::own_storage_binders` (over `storage_binders::StorageReplacement`) read these. |
| Source annotation syntax | The annotation `Expr`; `Checker::{emit_expr_type, ty_from_anno}` | Parser, checker input, the emitter source metadata. Every annotation slot (`VarDecl`/`Comptime` `ty`, `StructComptime::ty`, `TraitComptime::ty`, `Param::ty`, `EnumCase::payload`, `FnParam::ty`, a `def`/method/trait method's `ret`, `raises_type`, and `self_type`, `Struct::callable_conformance`, `TypeParam::{value_type, callable_bound}`) stores the annotation `Expr`, which `emit_expr_type` types with the one compile-time builder (`annotation_type`, whose member subscripts reach the resolver leaf `Checker::indexed_projection_type`; `body_type` types a parameterized `comptime` body the same way under its binders, but keeps the builder's failure rather than reading the body as a runtime expression), and every structural reader reads the expression itself: the origin, binder (`declarations.rs::origin_application`), field, trait (`traits.rs::{binder_type_name, names_member_type}`), alias, builtin-fold, constraint (`constraints.rs::spells_member_root`), and initializer-list (`initializer_list.rs::type_member_read`) readers. A reader that asks whether a chain is rooted at a type resolves the root name (`Checker::may_denote_type`), never its letter case. The AST has no type node: a synthesized slot stores the expression source would spell, the checker stores annotation expressions (`ApplicableFunction::{result, refined_self}`, `StructInfo::{associated_spellings, declared_field_types}`) and reads them as expressions, `Expr::is_self_annotation` tests for `Self`, `initializer_list.rs::type_spelling_at` rebuilds a member's name-chain spelling at its use site, and `Checker::trait_value` reads a struct or trait `comptime` member's `&` composition. The unit tests of the expression predicates are `constraints.rs::body_spelling_tests` and `initializer_list.rs::type_spelling_tests`, over the builders in `checker/expr_builders.rs`. Walks report a slot through `visit::{walk_annotation, walk_annotation_mut}` (`Visitor::visit_annotation`, `MutVisitor::visit_annotation_mut`), an elaborator rewrite substitutes along a slot's type positions with `visit::walk_annotation_names_mut` (`auto_parameterize.rs::Substitute`, `constraints.rs::BoundSiblings`), the linker renames it through `module.rs::rewrite_expr`, and comptime substitutes it with `comptime/rewrite.rs::{retype_annotation, retype_composition}`, which substitute as the converted type's substitution does. |
| Bracket view | `ast::Expr::bracket_application`, `ast::Expr::{is_sentinel, spread_pack_name, self_member}`, `ast::ParamArg::spread_operand` (structural reads of an annotation's sentinel and pack-spread operand), `ast::{subscript_param_args, multi_subscript_param_args, subscript_param_arg, subscript_arg, subscript_application, named_subscript}`, `Checker::parameter_application` (`checker/generics.rs`) | A bracket after a name read as `name[operands]` whatever subscript node it is (`Index` or `MultiIndex`; empty brackets as no operand, a parenthesized tuple as one), upstream's `SubscriptNode` before sema classifies it; each caller decides what the name denotes. `subscript_param_arg` reads an index as its operand expression and `subscript_arg` is the inverse operand conversion, shared by `comptime/rewrite.rs`'s `retype_bracket_head`; `ast::ParamArg::spread_operand` is a positional spread's operand, whose `spread_pack_name` is the pack it spreads (`*Ts`, `*Self.Ts`); `subscript_application` builds the subscript node from compile-time operands, the one builder the parser's bracket suffix and pattern head and every synthesizer of an application (the checker's `view_expression`, alias, and contextual-root spellings, the elaborator's `with_contextual_base`) share, and `named_subscript` is its form over a bare name. `parameter_application` is the shared classification: a bracket whose base is no value binding, or a callable `bracket_callable` binds, is an application; a runtime value's is a subscript. `Checker::denotes_type_value` (`checker/constraints.rs`) is upstream's `emitExprType` question, whether an expression evaluates to a type: the `var` binding check, `infer_impl`'s type-read-as-value arm, `type_of`, and type comparisons ask it. |
| Source location/provenance | `token::{Span, SourceSpan}` | AST, checker side tables, the ops' locations and diagnostics. |
| Compile-time values | `mojito_dialect::kgen::param::value::{typed_constant, elaborated_constant, elaborated_argument, nested_key, nested_type, self_typed, is_function_or_memory, spelled_constant, ScalarValue}`, `kgen::param::type_attrs::TypeParamAttr`, `kgen::param::callable::{FuncSymbolAttr, GeneratorAttr}`, `interp::{MemRefAttr, PointerAttr, StoreToMemAttr, UninitMemAttr, PayloadCell, is_memory}`, `kgen::param::domain::{dtype_constant, length_constant, address_space_constant}` (crate `mojito-dialect`) | A closed value is a typed constant attribute of the class upstream has for its kind, held by a `ParamKey`, which the check, the elaborator, and the VM all read. An aggregate is one of `ParamListAttr` (`kgen/param/attrs.rs`), `StructAttr` and `VariantAttr` (`kgen/param/aggregate.rs`), `ArrayAttr` (`pop/attrs.rs`), and `LITStructAttr` (`lit/attrs.rs`), each verifying its parts by `aggregate::{verify_parts, verify_constants}`. `ParamKey::{as_list, as_storage, as_sequence, as_array, as_struct, is_aggregate, parts, over_parts}` read one, and `aggregate::in_struct` reads a storage at the `Tuple` or `Array` it is the field of. What an aggregate holds is a `ParamKey`, a constant of its own: `nested_key` makes one from a constant, typed by its value alone, and `nested_type` from a type. A fold takes and gives the constant itself: `ParamKey::{int, uint, index, float64, boolean, vector}` build a scalar or a vector typed by its value, `ParamKey::{int_literal, float_literal, string_literal, kgen_string, none}` a literal, a string, or `None`, `self_typed` types any constant so, `ParamKey::{as_scalar, as_vector, lanes, as_bool, as_index, as_integer, is_folded, mask_lanes}` read one whatever types it, and `ParamKey::is_constant` (upstream's `isConstant`, `ParameterAttr::is_constant`) says whether an attribute is one. An `index`, `i1`, or `ui8` constant is an integer attribute: `mojito::integer::IntegerAttr` (`mojito/integer.rs`) at `index`, and Pliron's own at the other two (`kgen/param/integer.rs`), written in a package by `mojito/bytecode.rs` and `bytecode.rs`. Any other constant of lanes is upstream's `SIMDAttr` (`kgen/param/simd.rs`): `SIMDAttr::get` picks among the three classes from the type (`integer::builtin` for the first two), its verifier is upstream's, and `lanes_term` is its place in the canonical order. Seven more are each a `LeafConstant` (`kgen/param/leaf.rs`), whose `leaf_constants!` gives it a parameter expression's interfaces: `NoneAttr`, `DTypeConstantAttr`, `TargetParamAttr` over a `TargetInfo`, and `DeferredAttr` (`kgen/param/constants.rs`), `IntLiteralAttr` and `FloatLiteralAttr` (`pop/literal.rs`), and `StringAttr` (`mojito/string.rs`), a text at `!kgen.string` or at `String`. `ParamKey::{is_none, as_dtype, as_deferred, as_pop_int, as_pop_float, as_kgen_string, as_string, as_text}` read them. A library literal is a `LITStructAttr` of no field, whose type holds the number or the text: `ParamKey::as_literal` reads it (`LiteralValue`), `value::literal_of_type` makes the literal of a type, and `ParamKey::as_struct` answers `None` for one. `as_scalar` and `as_vector` both answer for one `bool` lane typed as a `SIMD` or its storage, which its type alone tells from a `Bool`. A type, closed or not, and a trait or a composition of traits are a `TypeParamAttr`: `type_value::{as_type, closed_type, open_type}` read a type, `ParamKey::as_traits` the names of the traits, and `TypeParamAttr::of_traits` makes one. A reader that means an open type asks `open_type`, never the class. A generator value is a `GeneratorAttr` over its body and its parameters, whose type is computed (`GeneratorAttr::signature`). Memory is a class of `interp` (`interp.rs`): `MemRefAttr` a pointer into frozen slots, `PointerAttr` an address, `StoreToMemAttr` over a constant a stored reference (`ParamKey::as_stored`). A `FuncSymbolAttr` is a thin function's symbol bound to a callable-typed parameter, upstream's `#kgen.func.symbol`, and a `kgen.call`'s callee: the symbol and, for a specialization (`twice[4]`, `S.gst[3]`), the arguments its bracket bound in declaration order, closed when its arguments are; `ParamKey::{func_symbols, map_func_symbols}` read and rewrite a constant's, for the elaborator's instance walk (`mono/specializer.rs`) and `SymbolTable::closed_function_uses`. The checker's callable argument and default (`Checker::callable_value_symbol`, `checker/declarations.rs`) and the elaborator's callable binding hold one, read as `Const::Function`, or as `Const::FunctionInstance` for a specialization, which the elaborator names (`function_value_instance`). A capture-free nested `def` or lambda is the symbol of its lowered body applied to the binders in scope where it is declared (`Checker::{nested_function_ref, record_nested_symbol, nested_callable_symbol}`, `checker/comptime_validation.rs`, read by `resolve_callable_param_arg`), which `function_value_instance` names at the nested body's instance (`Specializer::bound_enclosing_arguments`, then `nested_bindings`) at a `Func` register; at a `def[...] thin` value binder (a generic function's slot) the argument is the symbol with its own binders open, a generic lambda's included, and `Specializer::name_nested_value` names a nested one as its generator under the enclosing instance (`apply_nested_generator`), which each call through the binder applies; a callable binder bound to one reads as it directly (`Specializer::param_constant`). A function named where a compile-time value is read is that symbol too, typed by its signature: `Checker::function_symbol_value` (`checker/constraints.rs`, reached from `build_ct_name`), over a signature the constant's fold registers on demand (`Checker::serve_module_function`, `checker/statements.rs`); a bracket over a function, and a non-parametric struct's static read bare or bracketed (`S.inc`, `S.twice[5]`, `Checker::{static_method_bracket, static_method_read}`), is its specialization's symbol (`Checker::function_specialization_symbol`, over `Checker::specialized_callable_value`, `checker/generics.rs`), and `Checker::annotated_function_value` selects an overload at a `comptime`'s declared function type; `Checker::folded_function_callee` names the function a call through such a constant calls (`infer_call`, which records a specialization's `GenericInstantiation` at the call, over the declared list `Checker::function_symbol_signature` reads for a module function or a static; `Checker::ct_value_ty` types a bare symbol by the same signature, so a callable slot's open binders solve from it). An `UninitMemAttr` is an erased struct argument, upstream's `_REMOVED_ARG`: closed and concrete, never a runtime value; `type_facts::erases_an_argument` finds one in a type. |
| Parameter expressions | `mojito_dialect::kgen::attr_interfaces::{ParameterAttr, ContextuallyEvaluatedAttrInterface, SubElementReplacer}`, the interface of every expression's class; `kgen::param::ParamKey`, the uniqued handle of any of them (`new`, `of`, `held`, `hold`, `dyn_cast`); the classes `kgen::param::attrs::{ParamDeclRefAttr, ParamIndexRefAttr, UnknownAttr, ParamListAttr, ParamListSizeAttr, ParamListGetAttr, ParamListTabulateAttr, ParamListConcatAttr, ParamOperatorAttr, ParamIdenticalAttr, CastToBuiltinAttr, CastFromBuiltinAttr, SIMDSplatAttr}`, `kgen::param::type_attrs::{TypeParamAttr, BindParamsAttr, GetWitnessAttr, TypeConformsToTraitAttr, IsStructTypeAttr, StructFieldNamesAttr, StructFieldTypesAttr, StructFieldIndexByNameAttr, StructFieldTypeByNameAttr, GetTypeNameAttr, GetBaseTypeNameAttr}` (over `kgen::param::type_query::TypeQuery`, which writes the interfaces of a class that asks a type), `lit::attrs::{LITStructAttr, StructExtractAttr}`, `pop::attrs` (`StringSizeAttr`, `CastAttr`, `IntLiteralBinAttr`, and the others `POPAttrs.td` has a class for, with their kinds in `pop::enums`), `interp::StoreToMemAttr`, and `mojito::param::{HoleAttr, ParamListSatisfiesAttr, ParamListContainsAttr, ParamListIndexOfAttr, TypeIsTrivialAttr, UnqualifiedTypeNameAttr}`, and the constants of the row above; the constructors of each kind of node in `kgen::param::{operator, boolean, comparison, polynomial, literal, dtype, string, target, memory, list, struct_value, type_value, proposition, generator, conversion, value}`, `kgen::param::param_op::ParamOp`, `kgen::param::binder::{ParamId, ParamRef}`, `kgen::param::error::ParamError`, `kgen::param::order`, `kgen::param::arithmetic` (the machine, lane, and exact-literal arithmetic every fold computes by), `kgen::param::lane::CtLane`; replacement in `kgen::{parameter_evaluator, parameter_replacer}` (crate `mojito-dialect`) | The typed, canonical, uniqued form of a value argument, a value default, a callable default's condition, and a dependent type, upstream's `ParameterAttr`. A constructor folds as it builds, `operator::get_typed` builds an operator whose operands do not give its type (`rebind`, `get_env`, and what the elaborator answers), `operator::rebuild` rebuilds an operator from its parts, `ParameterEvaluator::{rebound_param, rebound_type}` replace binders (type identity), and `ParameterEvaluator::evaluated_param` answers a required value; a client answers its own applications and queries through `QueryEvaluationContext`. `LITStructAttr` (`struct_value::struct_value`) is the struct value a builtin `__init__`'s call folds to, equal by its fields and carrying the call's application, which equality ignores and `Display` prints. An operation, an operator or a class of its own that a constructor folds, is a `kgen::attr_interfaces::OperationAttr` (`ParamKey::operation`), whose `fold_over` folds it over other operands, and `ParamKey::given_type` is the type one such as a cast is given apart from its operands. `kgen::param::unary::UnaryOperation` is what tells one class over one operand from another, and its `unary_operations!` writes their interfaces. `DTypeToUI8Attr` and `DTypeFromUI8Attr` are `pop.dtype.to_ui8` and `pop.dtype.from_ui8`, inverse over binders. `StoreToMemAttr::get` builds upstream's `#interp.store_to_mem`, the reference a compile-time call passes at a `ref` parameter, `memory::load_from_mem` the read of one, and `memory::referent` reads one back for a folded builtin body. A `ParamOperatorAttr` of the opcode `apply` is a compile-time application (`struct_value::apply` builds one, `ParamKey::application` reads one), never folded by a replacement and equal by structure; the checker builds one for a module constant whose initializer applies a function (`Checker::applied_constant_expr`), and a type argument naming such a constant carries that application. Users: the checker, the emitter, the ops' verifiers, native monomorphization (`mono/symbolic.rs`), and the VM's default resolution. A `SIMD` application's slots are read by `kgen::param::domain::vector` as a `SimdDtypeSlot` and a `SimdWidthSlot`, and built by `lit::application::vector`; the storage's, `!kgen.simd`, are its `SimdType`'s. A binder is one identity wherever it stands: a `ParamType`, a `ParamDeclRefAttr`, and a declaration name the same `ParamId`; `binder::CONTRACT_BINDER_OWNER` owns a canonicalized contract's slots (`ParamId::signature_slot`), and `generator::bind_params` binds a generator value's own. Design: `docs/notes/param-expr-attributes.md`. `Checker::resolve_dependent_ty` closes a use's value parameters under a `SolvedValues`, by their declarations' `ParamId`s, as upstream substitutes a signature's own parameter declarations, so a caller binder an argument mentions is never rebound by a callee binder of its spelling. |
| Semantic types | A dialect type by its handle (`pliron`'s `TypeHandle`), each named after its upstream one and defined in `kgen::types`, `lit::types`, `pop::types`, and the `mojito` module's gap types; `lit::application::{application, vector, pointer_over, scalar}` build a declared struct's application in its canonical form, `named_types` the types a rule names, `kgen::func::FuncSignature::build` a function type, and `kgen::param::generator` a generator's (crate `mojito-dialect`); `mojito_checked::ast_type::AstType` is the check's view | Every phase. The context uniques a type, so `==` compares handles; `kgen::param::order::{same_type, same_lowered, same_template}` compare past sugar, past what `LowerLIT` erases, and past a backend instance's name. A generic function's type is a `GeneratorType` over a `FuncType`: `AstType::callable` reads either form's signature, `AstType::generic_func` the generic one's, and `kgen::param::generator::{body_of, yielded}` put on and take off the generator of no parameters a yielded function type is under. `call_contract::variadic_convention` is how a type's `*args` collector takes each argument, `FuncSignature::keyword_only_start` drops a declaration's marker no parameter follows, and `PogDefault::Declared` names the function whose defaults a call through a value of the type takes, put on by the checker's `with_named_defaults` and `with_declared_defaults` (`checker/generics.rs`) through `shared_defaults` (`checker/comptime_validation.rs`), which gives functions declaring equal defaults one representative. Design: `docs/architecture.md` (Types). |
| Arguments of an application | `mojito_dialect::types::PayloadTyArg` (`kgen/argument.rs`, over `kgen/param/value.rs`) | What the check binds a parameter to, upstream's typed attribute: a type, a value's `ParamKey`, or an origin, whose own type is its parameter's `!lit.origin<m>` or `!lit.origin.set`. `PayloadTyArg::{value, constant, type_value, trait_value, pack_trait, type_list, value_list, origin, with_origin}` build one, and `DeclaredParams::convert_origins` casts each origin of a whole list to the type its parameter has there (`origin_type`), `{as_type, as_origin, as_key, as_constant, as_residual, as_type_value, as_bool, as_binder, bound_value, type_list_elements, value_list_elements}` read one, and `{is_value, is_origin, is_parameter_list, is_trait_valued, is_metatype_valued, is_compile_time_only, is_parameter_attribute, is_symbolic}` say what it is. A rule compares two through `kgen::param::order::{same_argument, same_origin, same_type}`, never `==`, which tells apart two spellings of one attribute. `DeclaredParam::{own_argument, pack_argument, deferred, unsolved}` give a parameter's own. `Checker::value_argument` makes one of a `ParamKey`, and `Checker::applied` a struct's application over a list. |
| Type value arguments | `mojito_dialect::types::PayloadTyArg` and its queries (`kgen/argument.rs`), `kgen::declared_params::DeclaredParam::{reference, deferred, unsolved, leaves_open, own_argument}`, `PayloadAddressSpace` (crate `mojito-dialect`) | Every phase that builds or reads a struct's value argument. Upstream's type parameter is one typed attribute, closed or not; `PayloadTyArg::Val` holds that attribute as a `ParamKey`: a closed value its constant, a type a `TypeParamAttr` (`type_value::type_shape`; `type_value::as_type` reads a type closed or not, `open_type` an open one), and anything else the residual itself. A binder's own declaration reference (`DeclaredParam::{deferred, reference}`) is its read in its declaration, the node `Self` holds at the slot, or a callee binder an application leaves open, as upstream binds it to its `#kgen.param.decl.ref`; `DeclaredParam::leaves_open` asks whether an argument is that reference. A slot inference has not solved is `DeclaredParam::unsolved` (`UnknownAttr`), upstream's `?`, which names no binder and which the ops' verifiers reject. The checker asks whether an origin decides a `mut=` slot through `Checker::slot_mutability`. `list::type_list` is a type pack's list, a constant when no type is open and otherwise the `ParamListAttr` of them; `list::value_list` is a value pack's list of its elements' arguments, upstream's one `#kgen.param_list<[…]>` attribute, whose list of residuals is a `ParamListAttr`. The checker's solved values (`SolvedValues`) and its origin `mut=` slots (`origin_mutability_slot`, `StructBracket::mutabilities`), the elaborator's value bindings (`native::mono`'s `Bindings::values`), and its instance keys hold the same attribute; `instance_symbol` spells a constant by its value's display. |
| Package type section | `dialect::bytecode::{Bytecode, AttributeEntry, SectionWriter, Section, Writer, Reader, encoding, decoding}` (crate `mojito-dialect`); each dialect's field lists, `{kgen,lit,pop,mojito}/bytecode.rs` | Every type and attribute a package's records hold, once, as those dialects hold it: what the ops of its declarations hold, and what the checker residues and the units do. `checked_package::write_package` writes it from its build's context; `Section::attach` opens a context's table of what it has read, which `kgen::module::load_package` and the compile's front end do; `PackageDeclarations::forms` reads each op's `StructForm` (`lit/structs.rs`), `TraitForm` (`lit/traits.rs`), or `FunctionForm` (`kgen/decl.rs`), which builds it. `encoding` and `decoding` hold the context for a derived encoding, `AstType`'s among them. |
| Runtime values/operations | `runtime::{RuntimeError, integer_dtype_bits, bounds_check}`, `mojito_dialect::mlir::{binary_lane, unary_lane}` | The VM, for programs and compile-time applications alike: a register holds its type's bytes at the native layout. `binary_lane` computes a binary `pop` op over lanes of one storage type or `Bool`, the operands the op's verifier admits (`pop/scalar.rs`). |
| Backend contract | `backend::{Backend, BackendKind}` | Compiler driver and CLI. |
| Phase timing (`--timings`) | `timing::{enable, enabled, span, round, count, report}` (crate `mojito-common`) | Every phase crate records spans; the CLI enables collection and prints the report; `scripts/bench-compile`, `scripts/instantiation-report`, and `tools/bench` parse it. Disabled, a span is one relaxed atomic load. |
| `print` | `stdlib/std/io/io.mojo` (`print`, linked as `__module$std$io$io$print`), over `stdlib/std/format/_utils.mojo`'s `_FlushingWriteBuffer` and, through the `RawFileDescriptor` its `BorrowedFileDescriptor` `file` views (`stdout` by default, `stdlib/std/sys/_io.mojo`), `RawFileDescriptor.write_bytes`'s `external_call["write"]` | An ordinary library call on every phase; the prelude re-exports it as upstream's does. The elaborator's `effectful_member` (`native/elaborate/fragments.rs`) refuses a compile-time application reaching its template. |
| `repr` and `String(x)` | `stdlib/std/format/repr.mojo` (`repr[T: Writable]`, `repr(None)`, linked as `__module$std$format$repr$repr`); `stdlib/std/string.mojo` (`String.__init__[*Ts: Writable]` and the `StringLiteral`/`StaticString` initializers) | Ordinary library calls and constructions on every phase; `std.format` and the prelude re-export `repr` as upstream's do. An intrinsic receiver's `write_to`/`write_repr_to` (`DType`, `Error`) is the writer's `$write_formatted`/`$write_repr_formatted` (`mojito-symbol`'s `WRITE_FORMATTED`, `WRITE_REPR_FORMATTED`). |
| Constructed defaults (`dir: Optional[String] = None`) | `ArgDefaultPayload::Construct` in the callee's declaration | The VM's `bind_for_call`; the elaborator's `Specializer::instantiated_default` (enqueues the constructor instance for the parameter type and respells the default's target), and Pliron's call lowering (`lower_kgen_to_llvm/calls.rs`, which runs the instance over fresh storage). |
| Evaluated defaults (`s: String = String("a")`) | `emit_defaults` lowers the default as the zero-parameter function `$default$<owner>$<parameter>` recorded as `ArgDefaultPayload::Evaluate`; the checker's `dynamic_default_reference` rejects one naming runtime storage. A default that solves the binders its parameter's type names (`s: StringSpan[O] = StaticString("d")`) is checked against the type it solves (`check_default_fits` in `checker/statements.rs`, over `call_inference.rs::solved_default_parameter`, checked where the signature registers: `check_member_defaults` in `checker/traits.rs` for a method, a trait member, or a requirement, whose own signature types it ahead of that check through `signature_default_solve`, for the wrappers registered before it); the signature carries it (`CallableOriginSignature::default_solves`, `MethodSig::default_solves`, the package's `MethodResidue`), `infer_generic_call` and `instantiate_method_generics` add it to a call's solve for an omitted argument, and `AnnotationSite::{FunctionParamDefault, MethodParamDefault}` hands it to `emit_defaults` (`CheckedSignature::default_param`) | Every omitted argument is the call's: `Emitter::filled_defaults` (`mojito-emit/src/defaults.rs`) builds each omitted argument right before the call op: a literal materialized at the parameter type, a conversion's constructor, or the compile-time application (`Const::Param`, `mojito_emit::call_defaults`' private `default_application`) of the default function to the call's `instantiated_args`, receiver struct arguments, and enclosing binders, which the elaborator folds once per instance, through a read-temporary or forwarding slot (what each omitted argument takes and the bindings it closes over are `mojito_emit::call_defaults`' `omitted_arguments`, `bindings_of`, `DefaultBindings`, and `passes_positionally`, which the emitter's `defaults.rs` shares); a call through a bound (a method call or a subscript) takes its trait member's declared defaults when the requirement has a body, else its requirement's (`FunctionTypes::defaults`, which `emit_defaults` in `mojito-emit/src/thunks.rs` lowers from the defaults `Checker::check_requirement_defaults` types at the trait), binding the requirement's own binders to the compile-time arguments the call passes (`mojito_emit::call_defaults::passed_bindings` over the call's compile-time arguments) and a trait member's `_Self` to its receiver, a lifted default declaring only the binders it reads (`EnclosingBinders::read_by`), and a function value's call to the function whose defaults the value's type holds (`PogDefault::Declared`, bound by `mojito_emit::call_defaults::value_bindings`, which the emitter's `callables.rs` shares), which the dialect's function type holds as `PogDefault::Declared` and `type_facts::without_argument_names` drops from every type an instance holds. The callee evaluates none: `native::mono` enqueues no default function from a declaration, the VM's `bind_for_call` errors on an `Evaluate` slot a call left out, and Pliron's call lowering refuses a call leaving a default (`lower_kgen_to_llvm/calls.rs`). A call of a generator without the argument passes none, and `transforms::unused_parameters` erases a left-out default's `$default$` application and its read temporary, destruction included, unless that destruction runs code (`TypeDeclInfo::drop_runs_no_code`), from the view `transforms::forward_view` builds. The emitter builds each call's positional collector (`mojito-emit/src/collectors.rs`, R1102): a `read` heterogeneous one's `VariadicPack` (`mojito_dialect::variadic_list::variadic_pack_type`) over the `!lit.ref.pack` (`lit.ref_pack_create`) of references to the elements through `Emitter::references` (`mojito-emit/src/collectors.rs`; each element addressed where it lies by `Emitter::collected_reference`), an owned one's over the storage that owns each element, or a homogeneous one's `VariadicList` (`mojito_dialect::variadic_list::variadic_list_type`), a `call` of its `@implicit` constructor (`LangMethod::VariadicListInit`, recognized by `mojito_symbol::symbol::is_variadic_list_constructor`) on the `!lit.ref` of the `!pop.array` (`pop.array_create`, typed `ArrayType`) of the elements' `!lit.ref`s (`element_lit_ref_type`) through `Emitter::construct_list`; each collector type and the constructor's application are built over the declared lists binder by binder (`DeclaredParams::apply_named`), read from the declared structs (the checker's `Checker::variadic_collector_ty`, the emitter's `body_parameter_ty`) (a `read` element the caller's place, a variable the check copies included; a register-passable `read` parameter a temporary, `Emitter::is_value_parameter`, `arguments.rs`, as upstream's `emitMBValue` materializes it), and passes it as the call's `spread` operand, a call through a bodiless requirement builds its collectors from the requirement's call shape (`mojito_emit::call_shape::bound_requirement` finds it, a package's included); the call's verifier (`kgen/call/verify.rs`) rejects a call of a declared collecting callee that passes none. |
| Keyword-pack collectors (`var **kwargs: T`) | The callee declaration's `kw_variadic`, collected into the `StringDict` instance `instance_symbol("StringDict", [T])` | The call builds the collector, as upstream's call emission does: `Emitter::keyword_collector` (`mojito-emit/src/keyword_collectors.rs`, a call through a bodiless requirement by the requirement's shape, and one through a function value or a `def(...)` bound by its function type), over `mojito_emit::collector_rules::{keyword_collector_type, collected_keywords}`, emits `LangMethod::StringDictInit` into a forwarding slot and one `LangMethod::StringDictInsert` (`StringDict._insert` over a `StringLiteral` key, `stdlib/std/collections/string_dict.mojo`) per collected keyword, passing the slot at the collector's layout slot, the call's last operand, as a forwarded `**kwargs^` is passed; `call::bind_keyword_forward` (`mojito-ast`) rejects a keyword beside a forward, and the call's verifier (`kgen/call/verify.rs`) a call passing no collector at its slot, and `Checker::refuse_keyword_collecting_accessor` (`checker/indexing.rs`, over `symbol::dispatches_keyword_collector` for a bound's requirement) a subscript whose accessor collects keywords. The VM's call loading (`Loader::decode_call`), Pliron's `lower_kgen_to_llvm/calls.rs`, and `inline-parametric` (`CallArguments::keyword_collector`) bind that operand to the collector slot whole. |
| By-address call operands (`same(p, p)`, `bump(p)` over `mut a: Pt`, `p.bump(q)`, `b[k]`) | `Emitter::{write_argument, load_argument}` (`mojito-emit/src/arguments.rs`: a `mut`/`ref` argument, and a `read` one the check's `Checker::declared_by_address` verdict passes by address), `Emitter::{materialize_operand, materialize_in_slot, load_temporary}` for an operand with no place, `Emitter::{convert_receiver, load_receiver}` (`receivers.rs`) for a receiver; `mojito_dialect::place::{place_handle_ty, stored_handle}`; the binding rules `mojito_dialect::call_bindings::{call_operand_parameters, signature_operand_parameters, signature_passes_receiver, requirement_operand_parameters, by_address_parameter, by_address_receiver, requirement_by_address_receiver, requirement_by_address_parameter, signature_by_address_operands, addressed_operand, passes_receiver}`; `KgenModule::call_requirement`, which binds a call through a trait bound to its requirement, and the emitter's `mojito_emit::call_shape::bound_requirement`; `FunctionDeclaration::receiver_ref`, `call_contract::value_types`, and `CalleeSignature`'s `Input::writes` | A `mut`/`ref` or memory-only `read` operand of a `kgen.call`, `kgen.call_param`, `mojito.call_method`, or subscript's accessor call, the receiver or base included, is a `mojito.ref_make` of its place (R1425, R1918, R1919), a temporary's its call-result or `$mat_r` slot (R1917). A place holding a reference passes the handle it holds, and `mojito.ref_make` never forwards one. A `mojito.call_method` through a trait bound binds the requirement `KgenModule::call_requirement` finds (R2180); a `kgen.call_indirect` binds its callee's function type, and a `def(...)` bound's `__call__` the bound's (`mojito_dialect::call_contract::callable_bound_requirement`). Readers: the calls' verifiers (`kgen/call/verify.rs`: each operand's type against its parameter's, and a reference wherever the rule passes an address); the elaborator's `infer.rs`; `inline-parametric`, which binds an addressed receiver or argument to its place; `lower-arg-conventions` (`transforms/lower_arg_conventions.rs`), which loads a reference at a register-passable instance parameter (`loaded_call_operands`), and stores an owned operand kept in memory (`owned_in_memory`: a memory-only type, or a register-passable one over `MEM_TO_REG_SIZE_LIMIT` bytes) into a temporary whose address it passes (`spilled_call_operands`, R1351, R3035); the VM's call loading (`Loader::decode_call`, `VmBackend::indirect`, `machine/load.rs`), which binds each operand as the callee's `Binding` for its slot says (`parameter_bindings_of` over `address_parameters_of`); and Pliron (`lower_kgen_to_llvm/calls.rs`), which passes a by-address operand's pointer. A `deinit` receiver is a mutable `mojito.ref_make` of the consumed place, or the owned value moved out of it. |
| Operand addresses (what storage a call's `mojito.ref_make` operand addresses) | `export::chain_place` (`mojito-dialect/src/export.rs`), `mojito::slot::RefMakeOp`, `mojito_dialect::call_bindings::addressed_operand` | An operand is an SSA value, so what it addresses is the place its defining `mojito.ref_make` names; no call carries a place table beside its operands (upstream's `lit.call` carries none). A `!lit.ref` value at a `!lit.ref` parameter (`__get_mvalue_as_litref`, a parameter list's address) is passed as itself. Readers: the lifetime check (`transforms/check_lifetimes/`: `loans.rs`, `register_loans.rs`, `register_ends.rs`, `moves.rs`, `interior.rs`), `inline-parametric`, and `remove-unused-params`. |
| Narrow float lanes (`Float16`, `Float32`) | `ast::Dtype::{is_narrow_float, round_lane, float_literal_lane}` over `common::float::{f16, round_f16, f16_bits}` and `literal::FloatLiteral::{to_f16, to_f32}` (crate `mojito-common`) | The VM's lane encoding (`machine/lanes.rs`) and the shared materializer (`mojito_dialect::materialize`); `CtLane::{of_int_literal, of_float_literal}` (`mojito-dialect/kgen/param/lane.rs`), the one literal-to-lane rule of the parameter folds and the materializer; `mlir::binary_lane` (`mojito-dialect/mlir.rs`, by `Dtype::round_lane`), the lane rounding of `+ - * /` shared by the VM and `kgen::param::arithmetic`; Pliron's `widen`, `round`, and `narrow_float_binary` (`kgen_to_llvm/lower_pop_to_llvm/arith.rs`). |
| `DType` values | `stdlib/std/builtin/dtype.mojo`'s `struct DType` (upstream's, bundled; exported by the prelude), its value model `LangItem::DType`, `AstType::is_dtype`, `domain::{dtype_value, dtype_constant, known_dtype}`, and `named_types::dtype` (crate `mojito-dialect`: a closed `DType` is a `LITStructAttr` over its one `_mlir_value` field, a `DTypeConstantAttr` typed `DTypeType`), and `ast::Dtype::{code, is_integral, is_floating_point, is_signed, is_unsigned, is_numeric, is_float8, is_half_float, repr_alias, write_name, has_lane}` with the `DTYPE_*_MASK` bits (crate `mojito-ast`; host-side mirrors of the declared bodies for the VM, layout, and native code), and the lane guard `domain::laneless_dtype` and `display::laneless_simd_message` (crate `mojito-dialect`) with its sites the elaborator's instance check (`native/elaborate.rs`) and `kgen::param::scalar` | The struct's declared members answer `==`, the `is_*` queries, display, `repr`, `hash`, and the four float queries (`mantissa_width`, `max_exponent`, `exponent_width`, `exponent_bias`) on both backends. The checker's `dtype_constant` (`checker/indexing.rs`) reads a `SIMD` type operand's or value's `dtype`, and `DType.<name>` by name only before the bundled struct's members register, or to reject a name it does not declare; Every `@always_inline("builtin")` body of the struct folds in `fold_builtin_bodies` (`checker/builtin_fold.rs`), so `build_ct` decides a `DType` predicate or comparison in a `where` clause or symbolic `comptime if` through `folded_builtin_application`, as upstream's `foldInlineBuiltinFunction` does; `builtin_fold::dtype_code_op` reads the bodies' `pop.dtype.to_ui8`/`pop.dtype.from_ui8` and `ui8` builtin casts as the `get` of `DTypeToUI8Attr`, `DTypeFromUI8Attr`, `CastToBuiltinAttr`, or `CastFromBuiltinAttr`, the first typed the builtin `ui8`. Every upstream member is a `Dtype`, but only a dtype `has_lane` admits forms a `SIMD` lane: an elaborated instance holding any other is refused. A `Const::Value` of one is the `!kgen.dtype` attribute; the VM holds a `DType` as its field's one-byte code at the native layout, and pliron as `ScalarTy::Dtype`. |
| `Error` values | `stdlib/std/builtin/error.mojo`'s `struct Error` (upstream's, bundled without `StackTrace`; exported by the prelude), `LangItem::Error`, `AstType::is_error`, and `AstType::error` (crate `mojito-checked`); a raised `String` converts through the checker's `@implicit` selection (`StmtKind::Raise` in `checker/statements.rs`, `Checker::direct_conversion_constructor`, whose `@implicit` initializer may default its later parameters or be a lone positional collector, `check_method_inner` in `checker/declarations.rs`); the VM reads an unhandled one's message (`VmBackend::{unhandled, string_text}`, `machine/mod.rs`, at `runtime::ERROR_MESSAGE_FIELD`); Pliron lays it out as the runtime's `MjError` (`kgen_to_llvm/lower_kgen_to_llvm.rs`, `lower_kgen_to_llvm/drops.rs`, `lower/release.rs`). | The one `Error` the language raises by default: its initializers, `write_to`, and `write_repr_to` are the library's; `format._utils.Repr` is upstream's repr wrapper its `write_repr_to` builds on. |
| Scalar construction from a literal | `pop::attrs::{IntLiteralConvertAttr, FloatLiteralConvertAttr}` (`mojito-dialect`), folded by their `get`s (`kgen/param/literal.rs`), `Checker::literal_initializer_body` (`checker/constraints.rs`), `literal_convert_op` (`checker/constraints.rs`) | `UInt(7)`, `Int8(300)`, and `Float32(2.5)` select `std.simd`'s declared `@implicit __init__(value: IntLiteral)` and `__init__(value: FloatLiteral)`, whose bodies read `#pop.int_literal_convert<v> : T` and `#pop<float_literal_convert<v>> : T` (`Checker::mlir_bracket_attribute`): two attributes over the literal, given the result type, folding the literal into every lane once the operands are constant (wrapping an integer lane, rounding a float lane once, a `bool` lane nonzero). The compile-time domain types the node as the `SIMD` vector, and a run-time read as its `!kgen.simd` storage (`read_bracketed_attribute`). A literal construction through a vector alias evaluated before `SIMD` registers its initializers folds to that attribute directly (`literal_initializer_body`, R2743); `std.hash`'s `DefaultHasher` (`AHasher[SIMD[DType.uint64, 4](0)]`) applies the declared initializer its call check resolves (`Checker::selected_application`), so the alias registers beside the shells and the shell defaults naming it (`S: HasherBuilder = DefaultHashBuilder[DefaultHasher]`) complete right after (`Checker::complete_shell_defaults`). `scalar_zero` (`mojito-emit/src/callables.rs`) materializes `UInt()` from the literal `0` |
| A literal's conversion at a call argument, pointer write, or default | `checked::ImplicitConstruct::source_literal` (crate `mojito-checked`) and `ArgDefaultPayload::Construct`'s `parameter` (crate `mojito-dialect`), `SelectedConversion::parameter` and `Checker::record_selected_conversion` (`checker.rs`), `Checker::infer_uninit_storage_method`'s write arm (`method_calls/builtin_types.rs`), `Checker::comprehension_element_ty` (`checker/inference.rs`), `Emitter::convert_value` (`mojito-emit/src/exprs.rs`), `Emitter::evaluate_constant` (`mojito-emit/src/defaults.rs`), `mojito_dialect::type_facts::types_compatible`, `Emitter::method_param_args` (`mojito-emit/src/methods.rs`) | Upstream's IR has no implicit conversion: a literal reaches a non-literal slot only through `#pop.int_literal_convert`. An `@implicit` conversion whose source is a numeric literal records the constructor's substituted scalar parameter (`ImplicitConstruct::source_literal`), which `convert_value` materializes before the constructor's `call` (`g(5)` at a `Tag` parameter, `var o: Optional[Int] = 8`); a converted default carries the same type as `Construct`'s `parameter`, closed per call (`filled_defaults`) and per instance (`substitute_declaration`). `Pointer.unsafe_write`/`write` record the materialization of a literal value, as does a comprehension element at the type its collection deduces. `types_compatible` admits a numeric literal only at its own type, so the verifiers reject a literal value at any closed non-literal slot it compares, and a literal compile-time subscript argument converts at its closed value parameter (`method_param_args`) |
| A `@__nonmaterializable` value's conversion through its target | `checked::ConversionMaterialization`, `ImplicitConstruct::materialization`, and `CheckedCallValueAdjustment::MaterializeSource` (crate `mojito-checked`), `Checker::implicit_conversion_constructor`, `materializing_conversion_constructor`, `direct_conversion_constructor`, and `conversion_instantiation` (`checker.rs`), `Emitter::convert_value` (`mojito-emit/src/exprs.rs`), `Emitter::materialize_source` (`mojito-emit/src/calls.rs`) | Upstream materializes a value whose struct declares `@__nonmaterializable(T)` to `T` before converting it: when no `@implicit` constructor of the parameter type takes the value itself, the checker selects `T`'s constructor from the value and the parameter type's from `T`, recording both. The emitter calls the materializing constructor first, binding a memory-only `T` the converting constructor reads to a call-result slot (`g("a")` at an `Optional[String]` parameter, `big(Lit(4))` at an `Optional[Big]` one) |
| Built-in scalar conversion | `mojito.scalar_truth`, `named_types::ScalarKind` | `Bool(x)` binds `Bool`'s declared initializers; `Int(x)`, `UInt(x)`, and `Float64(x)` bind `SIMD`'s declared initializers, a literal its `IntLiteral` or `FloatLiteral` one; the emitter's `scalar_truth` (`mojito-emit/src/operators.rs`, the truthiness test of a numeric scalar, literal, or `Bool`, the folded body of its `@always_inline("builtin")` `__bool__`) emits it; any other truthiness test is its operand's `__bool__` `mojito.call_method`, which `Emitter::truth` emits from the `checked::CheckedTruthinessCall` the check records on its operand (`Checker::record_truthiness`) and the seal carries on the `checked::ImplicitOp::Truthy` node wrapping it, and which the elaborator resolves like any method call; the dialects' `lower-lit` (`lower_lit_ops::lower_truth_tests`, by `truth_lowering` in `mojito-dialect`'s `scalar_truth.rs`) writes it as that `__bool__` body (a `binary ne` of the `_mlir_value` against zero, a symbolic `Scalar[dtype]`'s zero a `mojito.literal_materialize` at its storage, and the `Bool`'s `kgen.struct_create`, a literal's `const`, a `Bool` itself), so concrete ops and finished library bodies hold none and neither backend runs one; `sccp` folds one a template still holds by `scalar::converted_lane` |
| `SIMD` construction | `Checker::{infer_unbound_call, infer_instance_construction}` (`checker/call_inference.rs`), `Checker::infer_construction_of` (`checker/declarations.rs`), `overload_support::is_bundled_ownership_marker_source`, `kgen::param::scalar::{converted_lanes, cast_lanes}` (`mojito-dialect`) | A `SIMD` construction selects among the `__init__` overloads `std.simd` declares, as any struct's does: a call through an alias (`Int`, `Int32`, `Scalar[dt]`, a vector alias, `Self` in `SIMD`'s body) arrives through `infer_type_alias_read` as the construction of the instance the alias names (`infer_instance_construction`), and `infer_construction_of` binds the struct's parameters from that instance before matching the overloads (`instance_argument_subst` types each argument under its type arguments, so a display at a `Self.T` slot is built at the bound type); the struct's own bracket arrives through `infer_unbound_call`'s struct arm. No checker rule keys on an alias's name. A `_` slot is bound by the selected initializer from the arguments (`Checker::bind_bracket_params` solving the slots `bracket_unbound_slots` opens), and a call of the partial alias `Scalar` arrives through `Checker::unbound_alias_application` as `SIMD[_, length=1](…)`. A module alias constructing `SIMD` before its initializers register (`AHasher[SIMD[DType.uint64, 4](0)]`) demands them (`Demand::Methods`), as the pin resolves the initializer on demand. An instance construction's `mlir_value=` tries the declared path before `infer_storage_construction`. The declared element list marks `out self` initialized (`is_bundled_ownership_marker_source` admits `std/simd.mojo`'s marker) and writes it lane by lane, each lane of the unwritten `SIMD` slot holding no value on the VM until its write. The constraint evaluator builds only the constructions `Checker::staged_simd_construction` stages (a vector alias's one argument and a lone literal through it, folded by `literal_initializer_body`), every other compile-time construction being its declared initializer's application or fold: a literal at a symbolic `Scalar[dtype]` parameter is `SIMD.__init__(FloatLiteral)`'s application (`Checker::implicit_parameter_application`, which reads the `SIMD` bridge). Among tied generic candidates, an initializer binding a lane-carrying argument through a `SIMD` or literal pattern beats one binding it to a bare type parameter (`GenericConstructorMatch::simd_erasures`), so `Float64(2.5)` selects the `FloatLiteral` initializer beside `[T: Floatable]`. |
| `__mlir_op` `pop` and `index` ops | `mlir::{MlirOp, MlirOpError, MlirLowering, LaneKinds, CmpPredicate, PopOp, SimdReduction, FastMathFlags, is_fastmath_attribute, storage_bits, pop_int_lane, pop_float_lane, pop_bool_lane, Lane, LaneFault, binary_lane, unary_lane, cast_lane, splat_lane}` (`mojito-dialect/mlir.rs`; the last four are the evaluators of the binary and unary `pop` ops, `pop.cast`, and `pop.simd_splat`, which the folder and the VM (`machine/mod.rs`, `machine/vector.rs`) both call), `checked::{CheckedOp::Mlir, MlirOpKind::{Pop, SimdShuffle, ArrayRepeat, ArrayGet, ArrayReplace, ArrayGep}}` (crate `mojito-checked`), the ops of `mojito_dialect::pop::{scalar, simd, array, memory}` (`pop.select`, `pop.simd_select`, `pop.simd_extractelement`, `pop.simd_insertelement`, `pop.simd_reduce_and`, `pop.cast_to_builtin`, `pop.array_repeat`, `pop.array_get`, `pop.array_replace`, `pop.array_gep`), `pop::types::ArraySizeSlot` and `pop::attrs::ArrayAttr` (`mojito-dialect`) | The checker's `infer_mlir_op` (`checker/method_calls/mlir_op.rs`) passes every name but the two ownership markers and `pop.call_llvm_intrinsic` to `infer_pop_op` (`method_calls/pop_ops.rs`), which reads the `pred`/`fastmathFlags`/`_type` attributes (`fastmathFlags` only on the ops `MlirOp::takes_fastmath_flags` names), verifies the operands as upstream's op verifiers do, and records the op with its flag as `MlirOpKind::Pop` (`Checker::record_mlir_op`, which the seal installs as the node's `CheckedOp::Mlir`); the emitter carries the flag as the op's fast-math attribute, the elaborator closes it per instance (`Specializer::close_attribute`, set back by `pop::scalar::set_fastmath`), `inline_parametric`'s `fold_parameter_constants` folds an inlined closed one, `ensure-no-parameters` requires a closed `#pop.fmf<flag>`, and Pliron's `fastmath_attr` (`lower/support.rs`) maps it to the LLVM flags `kgen_to_llvm/lower_pop_to_llvm.rs` writes on each float op; `Bool(value=b)` is `infer_storage_construction` (`checker/call_inference.rs`) and `SIMD[dt, n]._mlir_type` is `associated_type_from_base` (`checker/type_resolution.rs`); the emitter's `mlir_op` (`mojito-emit/src/mlir_ops.rs`, reached from `Emitter::mlir_op`) emits the op `MlirOp::lowering` names, which its own verifier checks; the VM runs it as `Op::Pop` over the `pop_*_lane` evaluators, Pliron through `kgen_to_llvm/lower_pop_to_llvm.rs` and `lower_pop_to_llvm/arith.rs`. `pop.dtype.to_ui8` and `pop.dtype.from_ui8` (`MlirOp::PopDtypeToUi8`/`PopDtypeFromUi8`, `PopOp::DtypeToUi8`/`DtypeFromUi8`) are typed by `dtype_code_result` (`pop_ops.rs`) over `DTypeType` and `named_types::ui8` (`AstType::mlir_named`), the `#kgen.dtype.constant` attribute is `comptime_validation::dtype_attribute`, a typed constant of either type is `value::typed_constant`; the VM as a copy of the one-byte code (`Op::Copy`), Pliron as the identity on the `i8` (`kgen_to_llvm/lower_pop_to_llvm.rs`), and `builtin_cast_result` admits the `ui8`/`!kgen.scalar<ui8>` pair. A `pop.cast` to or from `bool` lanes is run by the VM's `Op::Cast` (`cast_lane`) and Pliron's `numeric_cast` (`lower_pop_to_llvm/arith.rs`). `pop.bitcast` is `pop::simd::BitcastOp`: `pop_op_result` rejects closed operand and result types whose `mlir::storage_bits` differ, the op's verifier an elaborated one, and the VM runs it as a copy of the operand's bits (`Op::Bitcast`), Pliron through one LLVM `bitcast` (`lower_pop_to_llvm/simd.rs`). `stdlib/std/memory/unsafe.mojo` bundles upstream's `bitcast` and `pack_bits` over it. `pop.select` is typed by `select_result` (`pop_ops.rs`) over the one-lane `bool` vector `Bool.__mlir_bool__()` gives (`mc_infer.rs`, lowered to a `pop.simd_splat` splat in `mojito-emit/src/methods.rs`), is checked by `verify_select` (`pop/scalar.rs`), and runs as the VM's `Op::Select` and Pliron's `select` (`kgen_to_llvm/lower_pop_to_llvm.rs`); `builtin_fold::mlir_op_operator` reads it as `a if c else b` in a builtin body. The lane ops are typed by `lane_op_result` (`pop_ops.rs`); `Bool(mlir_value=s)` and `Scalar[dt](mlir_value=s)` are `call_inference.rs`. `SIMD`'s `reduce_and`/`reduce_or` are declared members over `llvm.vector.reduce.and`/`or`, whose `bool` lanes `LlvmIntrinsic::signature_error` (`mojito-dialect/llvm_intrinsic.rs`) admits and `llvm_intrinsic::evaluate` reduces; a lane subscript `v[i]` is the declared `SIMD.__getitem__`/`__setitem__` call (`infer_index` and `subscript_lvalue` through `Checker::nominal_struct`, `checker/indexing.rs`), whose `pop.simd.extractelement`/`insertelement` bodies lower to `pop.simd_extractelement`/`pop.simd_insertelement`; a SIMD lane is no place. The ops' verifiers (`pop/simd.rs`) check them; the VM runs them as `Op::{LaneSelect, LaneExtract, LaneInsert, Reduce}` (`machine/vector.rs`), Pliron through `simd_select`/`extract`/`insert_lane`/`reduce` (`kgen_to_llvm/lower_pop_to_llvm/simd.rs`). `pop.simd.shuffle` is not an `MlirOp`: `infer_mlir_op` passes it to `infer_simd_shuffle_op` (`pop_ops.rs`), which reads its `mask` through `shuffle_mask` (a compile-time `!pop.array<n, index>`, the typed `ArrayAttr` `comptime_validation::index_array_attribute` reads, or an attribute whose type a template leaves open), checks it by `shuffle_result`, and records `MlirOpKind::SimdShuffle` with the known lanes or that attribute; the emitter's `lane_op` (`mojito-emit/src/mlir_ops.rs`) emits a two-operand `pop.simd_shuffle`, and the elaborator's `close_blocks` (`native/mono/gather.rs`) lowers an attribute mask, closed per instance (`Specializer::close_mask`, `mono/seam.rs`), to its lanes, and the op's verifier re-checks the mask against an instance's widths. The `pop.array` ops are `infer_pop_array_op` (`method_calls/pop_array_ops.rs`), which reads `_type` and the `index` attribute (`pop_array_index`) and checks the element rule (`pop_array_element`: a register-passable element, an element type parameter bounded `RegisterPassable` included); a `!pop.array`'s drop and copy run no code whatever its element (`TypeDeclInfo::drop_runs_no_code` and `copy_runs_no_code`, `mojito-dialect/src/lit/type_decl_info.rs`), and the elaborator's `Specializer::trivially` (`native/mono/availability.rs`) answers its `IsTrivially*` by its shape; the `!pop.array` spellings are `mlir_applied_type`'s arms (`mlir_array_size_operand`, `mlir_type_operand`, `checker/type_resolution.rs`) and `AstType::mlir_named`; the emitter's `array_op` (`mojito-emit/src/mlir_ops.rs`) emits them, their verifiers (`pop/array.rs`) check them, the elaborator closes a template's index (`Specializer::close_index`, `mono/seam.rs`) and checks it per instance in `verify_array_index` (`native/mono/gather.rs`, through `Specializer::check_array_index`), and the VM runs them as `Op::{Assemble, Extract, Replace}` at byte offsets fixed at load, Pliron in `kgen_to_llvm/lower_pop_to_llvm/memory.rs` (`array_repeat`, `array_index`, `array_replace`). `pop.array.gep` is `infer_pop_array_gep` (`method_calls/pop_array_ops.rs`), which infers the element `!kgen.pointer` from its operand; `array_op` emits `pop.array_gep`, reached from `mlir_op`, which its verifier (`pop/memory.rs`) checks; the VM's `Op::Offset` advances the address by the element stride, and Pliron's `kgen_to_llvm/lower_pop_to_llvm/memory.rs` offsets the address by the element stride |
| `__mlir_op` pointer ops | `mlir::PointerOp`, `PopOp::PointerToIndex`, and `PopOp::Offset` (`mojito-dialect/mlir.rs`), `checked::MlirOpKind::Pointer` (crate `mojito-checked`) | `infer_mlir_op` (`checker/method_calls/mlir_op.rs`) passes `lit.ref.to_pointer`, `lit.ref.from_pointer`, `pop.pointer.bitcast`, `pop.offset`, `pop.pointer_to_index`, `pop.load`, and `pop.store` to `infer_pointer_op` (`method_calls/pointer_ops.rs`), which checks the attributes `PointerOp::attributes` lists, types the operands as the pin's verifiers do, admits a volatile access only where `isVolatile` is false (an instance assertion for a parameter one), and records the op; the emitter's `Emitter::pointer_op` (`mojito-emit/src/mlir_ops.rs`) writes the conversions as `mojito.pointer_convert`, the bitcast as `pop.pointer_bitcast` (`verify_pointer_bitcast` admits two `!kgen.pointer`s), the offset as `pop offset` over the `!kgen.pointer` and its `index` (`verify_pop`; the VM's `Op::Offset` advances the address by the element stride, Pliron's `lower_pop_to_llvm/memory.rs` a byte `getelementptr`), the address as `pop pointer_to_index` (`verify_pop`; the VM copies the address, Pliron's `lower_pop_to_llvm/memory.rs` a `ptrtoint`), and the load and store as `lit.ref_load` and `lit.ref_store` through an untracked reference. A `pop.load` or `pop.store` carrying an `ordering` is atomic: `infer_pointer_op` records it as `MlirOpKind::Atomic` (next row) |
| Atomic `__mlir_op`s (`std.atomic`) | `mlir::{AtomicOp, AtomicOrdering, AtomicBinOp}` and `AtomicOp::ordering_error`, the one statement of which orderings each op takes (`mojito-dialect/mlir.rs`); `checked::MlirOpKind::Atomic`; `pop::atomic::{AtomicRmwOp, AtomicCmpxchgOp}` and `pop.fence` (`mojito-dialect/src/pop/atomic.rs`) | `infer_mlir_op` passes `pop.atomic.rmw`, `pop.atomic.cmpxchg`, and `pop.fence` to `infer_atomic_op` (`checker/method_calls/atomic_ops.rs`), which with `atomic_ordering_attribute`, `syncscope_attribute`, and `record_atomic_op` also serves the atomic load and store; the emitter's `Emitter::atomic` (`mojito-emit/src/mlir_ops.rs`) retypes the address to an untracked `ref` and emits the op, a store and a fence with no result and their expression's value a `Emitter::none_at` (as a call that yields nothing); the op's verifier types it and `verify_access_ordering` (`pop/atomic.rs`) judges the orderings the op takes; the elaborator closes the attributes per instance (`Specializer::close_attribute`) and rejects a refused ordering (`Specializer::check_instance`, `atomic_failure`); the VM's `Op::Atomic` (`machine/access.rs`) reads and writes at the reference's address (one thread; refused under compile-time evaluation, `VmBackend::gated`); Pliron's `lower_atomic` (`mojito-pliron/src/kgen_to_llvm/lower_pop_to_llvm/atomics.rs`, over `lower/atomics.rs`) emits LLVM's atomic load, store, `atomicrmw`, `cmpxchg`, and `fence` |
| `__is_run_in_comptime_interpreter` | `Token::IsRunInComptimeInterpreter` (crate `mojito-common`), `ast::ExprKind::IsRunInComptimeInterpreter`, `checked::CheckedOp::IsRunInComptimeInterpreter` (crate `mojito-checked`), `kgen.is_run_in_comptime_interpreter` (`kgen::constant::IsRunInComptimeInterpreterOp`) | `parse_prefix` (`parser/exprs.rs`) builds the node; inference types it `Bool`; `reads_comptime_interpreter_query` (`checker/comptime_validation.rs`) makes `reads_compile_time_alone` false over it, and the checker's `comptime` statement, `dynamic_default_reference` (`checker/statements.rs`), and `infer_template_materialize` reject an initializer, a default, or an operand reading it; the emitter's `constant` (`mojito-emit/src/exprs.rs`) emits the op, which `sccp` leaves overdefined and no pass folds; the VM answers whether a compile-time evaluation runs the frame (`VmBackend::gated`, `machine/comptime.rs`), Pliron writes `False` (`kgen_to_llvm/constants.rs`) |
| `kgen.source_loc`, `SourceLocation`, `source_location`, `call_location` | `stdlib/std/reflection/location.mojo` (exported by `std.reflection`), `Checker::infer_kgen_source_loc_op` (`checker/method_calls/mlir_op.rs`), `MlirOpKind::SourceLoc` (crate `mojito-checked`), `kgen.source_loc`, `mojito_dialect::transforms::resolve_source_locations`, `mojito_dialect::location::{SourcePoint (`parameter_context` the pin's placeholder), inline_frames}`, `locations::SourceTexts` (root crate, `src/locations.rs`, each text indexed by line start), `token::{line_column, LineIndex}` (crate `mojito-common`; the index places a byte by search, for `SourceTexts` and both native lowerings) | The checker types the op's `inlineCount` and `_type`; the emitter's `source_loc` (`mojito-emit/src/mlir_ops.rs`) emits it with its own span as its chain; the elaborator closes its count (`mono/specializer.rs`); `extend_source_locations` (`crates/mojito-dialect/src/transforms/inline_parametric.rs`) relocates it at each splice; `mojito_dialect::transforms::resolve_source_locations` folds it to the point `SourceTexts::locate` gave its site; the VM answers the parameter-context placeholder, the materialized `unknown_source_location()` (`machine/load.rs`); `lower-kgen-to-llvm` converts each |
| `global_constant` and `pop.global_constant` | `stdlib/std/builtin/globals.mojo` (upstream's `global_constant`), `Checker::infer_global_constant_op` (`checker/method_calls/mlir_op.rs`), `MlirOpKind::GlobalConstant`, `Emitter::mlir_op` (`mojito-emit/src/mlir_ops.rs`), `pop.global_constant`, `Instantiation::process_global_constant` (closes its value, `pop::memory::GlobalConstantOp::set_constant`), `Loader::decode_global_constant` (VM), `kgen_to_llvm/lower_global_pop_to_llvm.rs` (Pliron); the `#pop.variadic_to_array` value `ParameterList.get_span` passes it is a `VariadicToArrayAttr` (built by `Checker::mlir_bracket_attribute`) | The static, read-only address of a compile-time value, laid out once per program. |
| `llvm_intrinsic` and `pop.call_llvm_intrinsic` | `llvm_intrinsic::{LlvmIntrinsic, SignatureType, SignatureForm, FloatMath, IntMath, VectorReduction, SpliceDirection, OverloadSlot, IntrinsicFault, LaneVector, evaluate, int_lane, float_lane, fpclass_lane, reduce_ints, reduce_floats, step_lanes, scalef_lane}` (`mojito-dialect/llvm_intrinsic.rs`; `evaluate` computes a call's result vectors over its operands' lanes for the VM; `is.fpclass`'s `bool` lanes are `fpclass_lane`, its class test an `immarg` `index_operand`; AVX-512 `scalef`'s lanes are `scalef_lane`, its rounding an `immarg` `index_operand`; `pshuf.b.128`'s and `tbl1`'s lanes are `LlvmIntrinsic::table_lookup`; a shuffle's lanes are `LlvmIntrinsic::shuffle_sources`, its index operand `index_operand`/`index_is_immediate`/`index_error`, the comptime interpreter's refusal `compile_time_error`, and `deinterleave2`'s literal-struct arity `result_elements`), `checked::MlirOpKind::{LlvmIntrinsic, StructExtract}` (crate `mojito-checked`), `TypeDeclInfo::translated_type` (the result type LLVM translation sees), `pop::call::CallLlvmIntrinsicOp` and `Const::llvm_intrinsic` (`mojito-dialect/src/value.rs`), `stdlib/std/sys/intrinsics.mojo` (`llvm_intrinsic`, `_RegisterPackType`, `expect`, `likely`, `unlikely`, `assume`) | `infer_mlir_op` sends `pop.call_llvm_intrinsic` to `infer_llvm_intrinsic_op` (`checker/method_calls/llvm_intrinsic.rs`) and `kgen.struct.extract` to `infer_kgen_struct_extract_op` (`checker/method_calls/mlir_op.rs`, the element typed by `Checker::tuple_storage_element`, `indexing.rs`; the emitter's `struct_extract`, `mojito-emit/src/mlir_ops.rs`, emits `kgen.struct_extract`), and `mlir_applied_type` resolves `!kgen.struct<~Ts.values>` to tuple storage (`mlir_param_pack_struct`, `type_resolution.rs`); `infer_llvm_intrinsic_op` builds `intrin` and `hasSideEffects` with the one compile-time builder (a `StringLiteral` binder's `s.value` is `struct_value::field`, folded per instance), rejects a closed name outside the table or a closed non-struct signature it refuses, and records the call with the position of a heterogeneous collector operand (`AstType::is_heterogeneous_collector`); `Bool.__mlir_i1__` is an identity in `mc_infer.rs` and `mojito-emit/src/methods.rs`; a `VariadicPack`'s `get_loaded_kgen_pack` is its declared member (`stdlib/std/builtin/variadics.mojo`). The emitter's `Emitter::mlir_op` (`mojito-emit/src/mlir_ops.rs`) emits the op; `inline-parametric` substitutes and folds its constants (`fold_parameter_constants`); the elaborator closes them and rejects a reached call outside the table or its signatures on the translated result type (`Specializer::check_llvm_intrinsic`, `mono/specializer.rs`, over `translated_type` and `type_facts::signature_type`), and `Instantiation::expand_pack_spreads` (`native/elaborate/spreads.rs`) passes the pack's elements. The op's verifier (`pop/call.rs`) checks the spread and the elaborated call; after the post-elaboration pipeline, `check-llvm-translation` (`mojito_dialect::transforms::translation_check`, the last of `finish_concrete`'s optimizing passes) refuses what LLVM translation does (`type_facts::llvm_index_finding`, crate `mojito-dialect`: a non-constant `immarg` index or one LLVM's verifier rejects), the index folded by `canonicalize`'s `lit.ref.pack.extract` fold, `sroa`, `mem-2-reg`, and `sccp`; the VM runs it through `machine/vector.rs` by `llvm_intrinsic::evaluate` (refusing under compile-time evaluation what LLVM cannot constant fold, `VmBackend::gated`), Pliron through `lower_llvm_intrinsic` (`kgen_to_llvm/lower_pop_to_llvm/simd.rs`) |
| `Pointer`'s raw values `!kgen.pointer` and `!lit.ref` | `PointerType` (`mojito-dialect/kgen/types.rs`) and `RefType` (`mojito-dialect/lit/types.rs`, upstream's one reference type, whose `origin` and its mutability are a `Pointer`'s `origin` and `mut` arguments), `mojito::memory::PointerConvertOp` (`mojito.pointer_convert`) | `Checker::associated_type_from_base` (`checker/type_resolution.rs`) reads `Pointer[T, o]._mlir_type` and `._mlir_lit_ref` as the declaration's `comptime` members, through its declared-member arm, and `mlir_applied_type` the brackets ``__mlir_type[`!kgen.pointer<`, T, `>`]`` and ``__mlir_type[`!lit.ref<`, T, `, `, o._mlir_origin[, `, `, `0`], `>`]`` (`mlir_lit_ref_type`, its origin read by `mlir_origin_operand`, which `mlir_ref_pack_type` shares). `p._get_kgen_pointer()`, the casts, and both `Pointer[T, o](_mlir_value=)` overloads are the declared struct's bodies in `std/memory/pointer.mojo`, reached as any declared member or initializer is (`declared_receiver_member`, `infer_construction`); `Checker::infer_member`'s field arm (`indexing.rs`) types the `p._mlir_value` read from the declared field through `member_struct`; `Checker::infer_mvalue_as_litref` types `__get_mvalue_as_litref(place)` through `infer_place_address` (a call's reference result, `p[]` included, is the `!lit.ref` itself under its declared origin; any other place's is the `RefType` under the place's origin and `mut`, a `ref[o]` binding's, receiver included, the binder its clause names (the struct's or the signature's own) and its declared `mut`, through `Checker::clause_bound_place` (`origins/ref_params.rs`), which `origin_of`, `reference_argument`, and `solving_reference_actual` read too), recording the call as `AddressOp::MvalueAsLitRef`, which the emitter lowers as a `mojito.ref_make` of the place (`mojito-emit/src/address_ops.rs`); the declared `Pointer.__init__(to=)` body takes it. `Checker::infer_address_builtin` (`operators.rs`, reached from `infer`'s `Call` arm) checks `__get_litref_as_mvalue(r)` as the builtin node `AddressOp::LitRefAsMvalue` and `__get_address_as_owned_value(k)` as `AddressOp::OwnedValue` over `k` (the declared `unsafe_take_pointee` body calls the builtin), which a discard (`record_discarded_owned_address_value`, reached from the checker's `_ =` arm) turns into `AddressOp::DestroyOwnedValue`, and rejects a read of `__get_address_as_uninit_lvalue(k)`; `Checker::check_uninit_lvalue_assignment` (`operators.rs`, reached first from `check_set_place`) checks `__get_address_as_uninit_lvalue(k) = value` by recording the place as the builtin node `AddressOp::UninitLvalue` over `k`, which `Emitter::store_into` (`mojito-emit/src/stmts.rs`) finds and stores through (`mojito-emit/src/address_ops.rs`), at offset 0 of `k` held as the untracked `Pointer[T, MutUntrackedOrigin]` the storage ops address through; the checked arena's `spelled_construction` carries a `mut`/`ref` argument's or `ref` binding's place use onto the spelled node, and `reference_actual` and the returned-reference origin rules read through it. `Emitter::converted_pointer` (`mojito-emit/src/mlir_ops.rs`) emits `mojito.pointer_convert`; the emitter's loans (`mojito-emit/src/loans.rs`) lend the place a declared `Pointer` initializer's checked result names. The op's verifier checks it, `mojito_dialect::type_facts::reference_capability` takes a `!lit.ref` as a handle, the VM copies the address (each of the three types is one pointer at the native layout), and Pliron copies the `ptr`. A write to `p._mlir_value` is rejected in `check_place` (R1681). `infer_pointer_method`'s `unsafe_bitcast` arm records `PointerConvert { origin: Some(o), bitcast: true }` and binds `[U]` as a `U_PARAMS` attribute; the emitter lowers it to `pop.pointer_bitcast` (`pop::memory::PointerBitcastOp`), the receiver's place lent as an origin cast's is, Pliron copies the `ptr`, and the VM copies the address (`Op::Copy`). A typed access through it reads or writes the bytes at the address at the access's type, so a retype from a `!pop.array` to its element (`MaybeUninit.unsafe_ptr()`) addresses element 0 as `pop.array.gep` does, and a view of differing layout covers the bytes it addresses. A libc byte buffer is a byte range of an allocation (`machine/host.rs`), so a byte view or a frame byte array is a buffer too. |
| `Pointer`'s memory members and `__get_address_as_owned_value` | `stdlib/std/memory/pointer.mojo` (upstream's `unsafe_write` overloads, `unsafe_write_move_from`, `unsafe_take_pointee`, `unsafe_deinit_pointee`, `unsafe_deinit_pointee_with`), `Checker::infer_spelled_address_builtin` and `record_discarded_owned_address_value` (`checker/operators.rs`), `checked::AddressOp::{OwnedValue, DestroyOwnedValue}` (crate `mojito-checked`), `Emitter::address_op` (`mojito-emit/src/address_ops.rs`) | The members are declared bodies over the two `!kgen.pointer` builtins, resolved as any declared member (`POINTER_RULE_MEMBERS` no longer names them). The owned value's take lowers as a `var` transfer: `mojito.pointer_take` into a fresh slot, then `lit.ref_load` (`forward` when the operand is bound owned, else `move`, which `name_constructors` names the element's move initializer), so a bound, returned, or written value runs one move as at the pin; a discard lowers to `mojito.pointer_destroy` with the element only as a type operand, binding nothing. |
| `VariadicPack`'s reference pack `!lit.ref.pack` | `RefPackType` (`mojito-dialect/lit/types.rs`; its origin a `ParamKey` whose type holds its mutability, as a `!lit.ref`'s), `stdlib/std/builtin/variadics.mojo` (`VariadicPack`, exported by the prelude and `module::implicit_public_identity`) | `mlir_applied_type` resolves ``__mlir_type[`!lit.ref.pack<:param_list<`, Trait, `> `, Ts.values, `, `, origin._mlir_origin, `>`]`` through `mlir_ref_pack_type`, whose elements `mlir_type_list_elements` reads as `mlir_param_pack_struct`'s do (`checker/type_resolution.rs`); `infer_kgen_struct_extract_op` (`checker/method_calls/mlir_op.rs`) types `lit.ref.pack.extract` as the element's `!lit.ref` under the pack's origin, recording `MlirOpKind::StructExtract`, which the emitter lowers to upstream's `kgen.struct_extract` (`kgen::aggregate::StructExtractOp`), whose element types the checker's `literal_struct_elements` (`method_calls/mlir_op.rs`) names; `LayoutCx::layout_of` (`mojito-native-core/layout.rs`) lays it out as one pointer per element. A call builds one for a `read` collector (`lit.ref_pack_create`), which `lower-lit` makes the `kgen.struct_create` of its references (`lower_lit_ops.rs`'s `lower_ref_packs`, verified by `kgen::aggregate::verify_struct_creations`) and `canonicalize` folds an element `kgen.struct_extract` of; `VariadicPack` declares upstream's `get_as_kgen_pack` (the `rebind` of the pack to the `!kgen.struct` of `!kgen.pointer`s it lowers to, `type_facts::ref_pack_pointers`, which `mojito_dialect::type_facts::types_agree` holds when the elaborator's `discharge_rebinds` judges it, `mem-2-reg`'s `slot_typed` reads a pack's slot at, and `canonicalize`'s literal-struct extract fold and dead-copy erasure see through) and `get_loaded_kgen_pack`, typed through the `variadic_ptr_map` and `variadic_ptrremove_map` parameter expressions (`list::{pointer_map, pointer_remove}`, `mojito-dialect/kgen/param/param_op.rs`, read by `mlir_bracket_attribute`'s arms, `checker/constraints.rs`) and the `!kgen.struct<:param_list<type> L>` of their list (`mlir_param_list_struct` and `Checker::param_list_tuple`, `checker/type_resolution.rs`); its ``__mlir_op.`kgen.struct.load_indirect` `` (`infer_kgen_load_indirect_op`, `checker/method_calls/mlir_op.rs`, recording `MlirOpKind::StructLoadIndirect`) lowers to `kgen.struct_load_indirect` (`kgen::aggregate::StructLoadIndirectOp`), which the elaborator's `transforms::pack_spreads::expand_pack_spreads` expands per element (`native/elaborate/spreads.rs`), and `sub_spread_types` (`mono/substitute.rs`) and `variadic_list::pack_spread` close the tuple storage spreading the open pointer list, which a member read on a receiver over a caller's open pack names through `forwarded_pack_lists` (`checker/generics.rs`, `substitute_at`) and the elaborator's `unify` binds a pack from; the VM holds the pack as a C struct of one address per element, Pliron (`lower_literal_struct_create`, `lower_struct_extract`, `places.rs`) as storage of one pointer per element. |
| `IntLiteral[value]`/`FloatLiteral[value]` as a literal's type | the declared struct's `StructType` application, `named_types::{int_literal, float_literal}`, `ParamKey::as_literal`, `value::literal_of_type`, `domain::{literal_slot, int_literal_slot, is_numeric_literal}`, `LangItem::{IntLiteral, FloatLiteral}` and `lit::application::application`'s fold of a closed slot, `TypeDeclInfo::struct_instance` and `StructReads::layout` (`mojito-dialect`), `FloatLiteral::pop_attribute_spelling` (`mojito-common`), `value::self_typed` (`kgen/param/value.rs`) | A literal `4` is typed `Struct("IntLiteral", [Val(PopIntLiteral(4))])` (`infer_impl`, the emitter's constant types); every literal type carries its value, a constant or a symbolic `!pop.int_literal`/`!pop.float_literal` residual. An `IntLiteral` reaches a `FloatLiteral` through the declared `@implicit FloatLiteral.__init__(IntLiteral[_])`, whose result the parser reads as its `out self` (`parse_method`), so `IntLiteral`'s `FloatLiteral`-taking `+ - *` and `/` are declared dunders typed `type_of(FloatLiteral(self) OP rhs)`, and deduction binds a `FloatLiteral` binder from an `IntLiteral` argument as `#pop<int_to_float_literal>` of its slot, folded when closed; a literal-domain polynomial node's type is the `IntLiteral` of its `#pop` image. An operator over two value-carrying literals is the declared dunder of `stdlib/std/builtin/{int,float}_literal.mojo` (`Checker::infer_literal_operator`, `operators.rs`), whose `#pop<int_literal_bin>`/`float_literal_bin`/`…_cmp` attribute the checker reads (`literal_binary_attribute_op`, `constraints.rs`) as the arithmetic or comparison `ParamOp` over `!pop.int_literal`/`!pop.float_literal` operands (`kgen::param::literal`, folded by `kgen::param::scalar::fold_infix`). The type is the struct's own application, so `declared_receiver_member` resolves the struct's members, and the elaborator declares the field-less struct under its template name (`domain::declared_struct`), which `TypeDeclInfo::struct_instance` reads at the application's value: `IntLiteral[v]()`, `Self()`, `{}`, and a `T()` bound to a literal call the declared `__init__(out self)`, a `copy=` construction and `.copy()` the declared copy, and a `kgen.struct_create` of it is the VM's zero-sized register and Pliron's empty struct (`kgen_to_llvm/lower_kgen_to_llvm/aggregates.rs`). `domain::declared_struct` answers the application as the struct it is, so its conformances are the declared struct's (the struct arms of `Checker::conformance` and the elaborator's `type_conforms`); a compile-time literal value still folds its operators through the shared folder (`folds_as_struct`, `constraints.rs`), a literal owns no droppable storage (`owns_droppable_storage`, `may_alias_owned_storage`), and a read its use materializes is never a borrowed place (`write_place_read`). Mono's `declared_operator_receiver` dispatches its operators to the declared dunders, a pair no dunder takes materializes its left operand (`infer_infix`), and `StructReads::layout` counts its `value` read wherever the type is. `struct_origin_mismatch` words a value mismatch as the pin does. The checker (`solve_value_args`) and the elaborator (`unify`, `close_type`) bind and close a symbolic value; mangling keys a carried value as its application (`ty_raw_in`), and the verifier holds a literal register to its own type (`types_compatible`) and rejects an operator with a literal beside a non-literal operand (`verify_value_instruction`). Below the waist a literal register carries no value: the VM holds it in no bytes, its `mojito.literal_materialize` imaging the literal `crossing::literal_vm_to_ct` reads off the closed type. An implicit conversion of a literal into a `SIMD` is admitted by `SIMD`'s declared `@implicit` `IntLiteral` and `FloatLiteral` initializers, which `implicit_conversion_constructor` selects as any struct's when `AstType::splats_to`, now only the closed-lane `mojito.literal_materialize` fold, does not admit it; `record_literal_materializations` selects the `FloatLiteral` one for every `FloatLiteral[v]` it converts into a `SIMD`, since that initializer is no builtin body, so the instance's assert decides. |
| `StringLiteral[value]` and `pop.string.size`/`pop.string.address` | `stdlib/std/builtin/string_literal.mojo` (the struct, exported by the prelude through `implicit_public_identity` and its import, `mojito-module`), `pop::attrs::StringSizeAttr` and `ParamOp::StringAddress` with `kgen::param::string` (`mojito-dialect`); the literal's type: the struct's `StructType` application, read through `domain::literal_slot`, built by `named_types::string_literal`, and canonicalized by `lit::application::application`, `LangItem::StringLiteral`, `Checker::{declared_receiver_member, struct_origin_mismatch}`, `generics::solve_value_args`, `DeclaredParams::own_arguments` (crate `mojito-dialect`), the elaborator's `close_type` and `unify` (`mono/closing.rs`, `mono/unify.rs`) | The parser reads `StringLiteral`, bare or applied, as a `Type::Named` (`parser/types.rs`); as a run-time parameter annotation the bare name auto-parameterizes (`auto_parameterize.rs`), and mono's `is_symbolic` and `unify` solve its binder from the argument's literal type. `infer_mlir_op` sends both ops to `infer_string_op` (`checker/method_calls/mlir_op.rs`), which builds a compile-time `!kgen.string` operand and records the folded op as a `DecidedOp::ParamConstant`, or records a run-time operand's op as `MlirOpKind::Pop` (`MlirOp::PopStringSize`/`PopStringAddress`), which the emitter lowers to `pop.string_size`/`pop.string_address`, the VM reads as the `MjStrDesc`'s `len`/`data` words or a literal type's interned text (`machine/constants.rs`), and Pliron reads from the `MjStrDesc` descriptor (`kgen_to_llvm/lower_pop_to_llvm.rs`); `pop.string.address` is admitted only in the bundled `string_literal.mojo` and `string.mojo` (`overload_support::is_bundled_kgen_string_source`). A run-time `!kgen.string` is an `MjStrDesc` on the VM and natively (`layout.rs`, `lower_ty`, a constant through `lower-global-pop-to-llvm`'s `store_image`, a closed list of them through its `intern_image`); a literal's run-time `.value` records its parameter constant (`infer_member`, `checker/indexing.rs`), and a call returning one lifts as a compile-time application (`lifted_application`, `ListedCallable::applicable`). The emitter reads that value as a parameter constant; `Constant::of_param` (`mojito-dialect/src/kgen/constant.rs`) keeps a frozen pointer read at a pointer type. Both backends take its image from the shared materializer, its bytes interned text (`machine/constants.rs`; `kgen_to_llvm/constants.rs`). A literal `"ab"` is typed `Struct("StringLiteral", [Val(KgenString("ab"))])` (`inference.rs`, the emitter's `constant_at`), and `lit::application::application` folds a closed slot of an application `StringLiteral[v]` to its text, as it does `SIMD`'s; an application with a known or `!kgen.string`-typed symbolic argument is a literal type, whose run-time value is the empty struct its type carries the text of: the VM's zero-sized register (frozen by `crossing::literal_vm_to_ct`) and Pliron's empty struct; its copy, its register passability, and mono's `declared_operator_receiver` are the declared struct's, and `domain::declared_struct` answers its application as any struct's (`member_table_name` answers a known text's instance ahead of it), but `TypeDeclInfo::field_types` (R1971) still leaves it out; a builtin body's `return {}` folds as the declared result type's `__init__()` (`initializer_call`, `builtin_fold.rs`), a field-less value at a known literal type is the text constant (`struct_value::struct_value`), and a signature's result reads its receiver and runtime parameters as typed names (its registered signature), so `StringLiteral.__add__` folds in the parameter domain; a materialization records its constructor's own solved arguments (`materialize_at`, `conversion_instantiation`); the elaborator keeps a literal's type under its template name, closing its text ahead of the struct arm (`close_type`), so a literal receiver carries its instance in its slots rather than a `self_instance` (`Specializer::uninstanced_owner_arguments`, `mono/infer.rs`; R2065); It is the application `StringLiteral[value]`, so a member the struct declares resolves there first (`declared_receiver_member`, `infer_intrinsic_receiver_call`), `Bool(x)` and `not x` reach `__bool__` (`Specializer`'s conversion rewrite, `prefix_op`), and `type_member_value` reads `type_of(x).value`. `StringLiteral[v]()`, `Self()`, and `Self(copy=x)` are the declared struct's `__init__` and copy, as any struct's construction is, and a brace `{}` at a literal type reaches `infer_instance_construction`'s struct arm (`instance_construction`); `mojito_dialect::construction::default_construction` calls the declared `__init__` of the closed instance the elaborator declares (`declare_table_instance`). A literal's comparisons and `+` are the struct's dunders (`infer_infix`, `checker/operators.rs`, keeping literal-pair rules only for an unlinked program); a reflected operator is the `NodeFacts::reflected_operator` flag, so its result may also be a materialized borrow source. A literal's text solves a `StringLiteral[v]` binder in the checker (`solve_value_args`, `ct_value_ty` against a literal slot) and the elaborator (`unify`), and `close_type` closes a symbolic text. Every string literal type carries its text (R1861); the ops' verifiers hold a literal to its own type, two texts being two types (`types_compatible`). Mangling spells a value-carrying literal as its application (`ty_raw_in`). `#kgen.param.identical<a, b> : !kgen.scalar<bool>` is `proposition::identical` (`mlir_bracket_attribute`). A typed ``#lit.struct<{field = v}> : T`` is `Checker::lit_struct_attribute` (`checker/constraints.rs`), a constant `LITStructAttr` whose fields `lit_struct_field` parses at their types, read from `StructInfo::declared_field_types` when a module alias (the bundled `Scalar`'s length) reads it before the typed fields register. |
| `Origin`, `ImmOrigin`, `MutOrigin`, and the named origins | `stdlib/std/origin/__init__.mojo` (the `Origin[mut: Bool, _mlir_origin: _LitOriginTypeOfMut[mut], //]` struct, with upstream's builtin `__init__`, its `@implicit` immutable conversion, `unsafe_mut_cast`, and the `comptime` members `_get_element[index]`, `_get_owned_interior[name]`, and `_subtree`, the two `comptime` aliases, upstream's named origins as `Origin[_mlir_origin=__mlir_attr[…]]()` values (`ImmStaticOrigin`, `UntrackedOrigin`, `AnyOrigin`, `UnsafeAnyOrigin`, and their `Imm`/`Mut` aliases), `OriginSet` as `!lit.origin.set` (`OriginSetType`, text `lit_origin_set`), and upstream's `_LitOriginTypeOfMut[mut]`, whose `!lit.origin<mut>` is `OriginType` over a `OriginMutSlot` slot (`mojito-dialect/lit/types.rs`, text `lit_origin`), resolved by `mlir_applied_type`'s `mlir_bool_operand`; exported by the prelude through `implicit_public_identity` and its import, `mojito-module`, whose `BUILTIN_MODULE_EXPORTS` no longer names an origin) | A module `comptime` whose value is an origin is recorded before any declaration reads one (`Checker::declare_origin_values` into the `origin_values` table, `OriginValueDecl`, exported as `InterfaceTable::OriginValues`), and every origin slot reads a named origin through its declaration (`Checker::named_origin_value`, `origins/binders.rs`; a removed alias such as `StaticConstantOrigin` names none), `Origin` itself is tested through `LangItem::Origin` and its declaration (`Checker::{is_library_origin, library_origin}`, `declarations.rs`), and the aliases the checker prints or synthesizes are `comptime` lang-item rows (`LangItem::{ImmOrigin, MutOrigin, ImmStaticOrigin, ImmUntrackedOrigin, MutUntrackedOrigin, OriginSet}`), the raw attribute through `Checker::lit_origin_attribute` and `{of_attribute, attribute}` (`mojito-dialect/src/lit/origin.rs`). The signature lowerings that hold no checker read the declarations through the `origins/sig.rs::OriginDecls` trait the checker implements (`lower_ref_sig`, `lower_sig_origin_expression`, `validate_origin_expr`, `view_return_interior_tags`, `ref_binding_is_writable`): a named origin's value, a conversion's operand and mutability, and a projection (`OriginDecls::projection`, an `OriginProjection`'s base and `ProjectionKind` operand). `Checker::origin_projection` (`origins/binders.rs`) reads `base._get_owned_interior[tag]`, `base._get_element[index]`, and `base._subtree` through `Origin`'s declared members (an `OriginProjection`'s `ProjectionKind`), whose checked values' origins are projections over the struct's own `_mlir_origin` (an interior's tag the member's `StringLiteral` binder, an element's index its `Int` binder); `lit_origin_attribute`'s `origin_projection_in` reads their `#lit.interior.origin`, `#lit.origin.element`, and `#lit.origin.subtree` attributes in the declaration, and `member_subject` (`constraints.rs`) types an `Origin` binder (`origin` of `comptime E[origin: Origin] = origin._subtree`) as its `Origin`, whose members a compile-time read folds. An origin argument applying such an alias or member (`E[origin_of(x)]`, `List._InteriorOrigin[o]`) binds each `Origin` binder's implicit `_mlir_origin` from its operand (`declared_partial_arguments`, `declarations.rs`) and the origin into the folded value's type (`DeclaredParams::bind_origins`, from `apply_parametric_value`, `constraints.rs`), and `Checker::applied_origin_value` (`origins/binders.rs`) reads it there; a signature naming a place it cannot resolve leaves the slot to the call, and the call's contract lowers the application as its declared path below the operand (`Checker::applied_origin_projection`, `OriginApplication`, through `OriginDecls::application` in `lower_ref_sig`, `lower_sig_origin_expression`, `origin_roots`, `validate_origin_expr`, and `view_return_interior_tags`). A generic one is `AliasBody::OriginValue`, whose application `value_alias_application` builds as the construction `origin_construction` spells. The parser records an origin binder's bound as spelled, `Origin[mut=e]` as its value type like any other application, and preparation leaves an alias-typed bound as spelled. The check classifies a binder by its annotation's resolved type (`Checker::{binder_annotation_type, origin_binder_decl}`, `declarations.rs`): an `Origin`, or a raw `!lit.origin<m>`, which sets `DeclExtra::Origin`'s `lit` (`mojito-dialect/lit/types.rs`), and an `Origin` whose `_mlir_origin` argument names a raw sibling (`o: Origin[mut=m, _mlir_origin=r]`, an origin binder's implicit `$_mlir_origin_o`), which sets its `mlir_origin` (`Checker::origin_struct_slot`; `verify_parameters.rs::misnamed_raw_origin` rejects a link to a binder not declared raw); `origins/sig.rs::raw_origin_argument` reads `X._mlir_origin` as `X`'s origin for `resolve_origin_param_arg`, `explicit_origin_argument`, and `mlir_origin_operand`, and `check_origin_argument_representation` (`type_resolution.rs`, run by `bound_bracket_origins` for calls and types alike) rejects a raw origin in an `Origin` slot and the reverse. Type-member reads of a parameter (`value_type_argument`, `struct_parameter_at`, `member_value_type`, `constraints.rs`; `is_parameter_member`, `indexing.rs`) look the name up in the whole declared list, so an origin's `mut=` binder reads back. A binder's origin sites still read `bounds == ["Origin"]` (R2340, R2341). A conversion `X(o)` is read through `Origin`'s declared `@implicit __init__` by `Checker::origin_conversion` (`origins/binders.rs`), which resolves the callee `X` as a type (an alias or the bare struct included), instantiates the declared result's origin with the operand's, and rejects a callee whose `mut` the result does not have (`declarations.rs::no_constructor_match`); `origins/sig.rs::conversion_operand` gives the operand, and `removed_origin_cast_from` keeps the `cast_from` migration diagnostic. Before the check, the checker's own classify any one-argument call over an origin as an origin argument, naming no callee. `resolve_comptime_alias`'s `alias_infer_only_application` (`type_resolution.rs`) takes an alias's keyword argument for an infer-only parameter its struct application leaves unbound, `check_origin_argument_representation`'s `origin_argument_is_raw` reads a raw binder's rawness from its declaration, and `Checker::origin_typed_value` reads `v._mlir_origin` from a value's type; the evaluator binds a `!lit.origin`'s mutability operand, so an applied `_LitOriginTypeOfMut[m]` names `m`. Upstream's `#lit.origin.mutcast` is `OriginMutCastAttr` typed by the mutability it casts to, built only through `origin::mut_cast` (`mojito-dialect/lit/origin.rs`), which `ImmOrigin(o)` is at `False`. `Checker::origin_method_cast` (`origins/binders.rs`) reads `o.unsafe_mut_cast[m]()` from the bundled method's checked result type, `lit_origin_attribute`'s `origin_mut_cast_in` reads the attribute in the declaration itself, `Checker::fold_origin_mut_cast` (`generics.rs`) folds a cast to its base's own mutability, and the checker-less signature lowerings recognize the call by spelling (`origins/sig.rs::origin_mut_cast_syntax`, `cast_sig_mutability`). |
| `std.utils.StaticTuple` | `stdlib/std/utils/static_tuple.mojo` (upstream's file, exported by `std/utils/__init__.mojo`), over the `pop.array` ops' row; its `lit.ownership.mark_initialized` is admitted by `overload_support::is_bundled_ownership_marker_source`, and the VM holds the `uninitmem` its inlined default initializer leaves as bytes holding no value (`Op::Uninit`). `index` is `stdlib/std/builtin/int.mojo`'s, which the prelude imports; `std.reflection`'s root re-exports the builtin `reflect` from the docstring-only `std/reflection/reflect.mojo` (`BUILTIN_MODULE_EXPORTS`). A compile-time parameter's name shadows an imported one through the linker's `without_parameter_names` (`mojito-module/module.rs`), and the emitter's `named_value` reads a recorded parameter value before a same-named function. |
| `std.collections.Array` | `stdlib/std/collections/array.mojo` (upstream's storage, `_array: !pop.array<length, T>`, over the `pop.array` ops' row): `Array(uninitialized=)`'s `lit.ownership.mark_initialized` is admitted by `overload_support::is_bundled_ownership_marker_source`; copy, move, and `_ArrayIterOwned` run over upstream's `unsafe_uninit_copy_n`, `unsafe_uninit_move_n`, and `unsafe_destroy_n` (`stdlib/std/memory/memory.mojo`, re-exported by `std.memory`), and `__deinit__` over `Span.unsafe_deinit_elements` (`stdlib/std/span.mojo`, a `@__allow_legacy_custom_self_type` member over the bundled `MutSpan`). The elaborator's `fields_equivalent` (`mono/equiv.rs`), over type handles, compares a `!pop.array` field's element types as it compares struct arguments, origins erased, so two substitutions of one instance agree. |
| `std.utils.IndexList`, `Index`, `product` | `stdlib/std/utils/index.mojo` (upstream's file, exported by `std/utils/__init__.mojo`, its departures listed in its header), over `std.utils.StaticTuple`'s row; `_int_type_of_width` is `stdlib/std/builtin/dtype.mojo`'s. A leading-dot value-parameter default (`element_type: DType = .int64`) is rooted at the parameter's type by `Checker::value_param_decl` (`checker/declarations.rs`) over `Checker::contextual_parameter_base` (`checker/inference.rs`), which the bracket path in `checker/type_resolution.rs` shares. |
| `SIMD`'s declaration and its declared members | `stdlib/std/simd.mojo`, `LangItem::Simd`, `lit::application::application`'s canonicalization of the application (crate `mojito-dialect`), `Checker::{nominal_struct, declared_receiver_member}`, `DeclaredParams::own_arguments` (crate `mojito-dialect`), `Specializer::declares_witness` (`mono/instances.rs`), `mangling::member_table_name` (crate `mojito-dialect`), `Specializer::{declare_table_instance, table_owner, slot_instance_ty}` (`mono/specializer.rs`) | A closed `SIMD` type's instance has a concrete struct declaration (`SIMD$mono$VDType$int32$VSIMDLength$4$`) whose member table names the members a backend reaches from the type: `declare_table_instance` declares it when the first such member is demanded (display today), `table_owner` files the `SIMD` members the elaborator instantiates under it, `member_table_name` is the one name every consumer reads from the type, and `SymbolTable::type_uses` keeps it live for every register of the type. A `SIMD[dtype, length]` application is the declared struct's `StructType`, its arguments a `DType` and a `SIMDLength` value (or expression); `lit::application::application` folds closed slots so `Int`, `Scalar[DType.int]`, and `SIMD[DType.int, SIMDLength(1)]` are one type, and `domain::vector` decodes it. The elaborator keeps a closed `SIMD`'s name and arguments (`close_type`), as upstream names the application, so `named_types::int()` stays one type below it; its instance's table stays under `member_table_name`. A rule written for a declared struct other than `SIMD` reads `domain::declared_struct` rather than matching `StructType`, since `SIMD`'s operators, copies, and lanes are still the compiler's rules. The checker reads a member `std.simd` declares from the declaration first (`resolve_receiver_method`, `struct_dunder_signature_for`, `len_result_for_type`), and a `SIMD` construction takes a declared `__init__` where its arguments select one (see the `SIMD` construction row), and a construction no declared initializer selects is rejected. Conformance of a `SIMD` to a trait the declaration lists, or one such a trait refines, is the declaration's: `Checker::conformance`'s `SIMD` arm answers it through `struct_conformance`, and the elaborator's `Specializer::decide_type_conforms` (`mono/availability.rs`) through the `SIMD` template; `conformance::modeled_conformance` keeps only the traits `std.simd` does not declare yet. `std/sys/info.mojo` bundles `bit_width_of` and is `size_of`'s home in `BUILTIN_MODULE_EXPORTS` (`mojito-module`), and `std/builtin/dtype.mojo` bundles `_uint_type_of_width`, `_integral_type_of`, and `_unsigned_integral_type_of`. `std/utils/numerics.mojo` bundles `FPUtils`, `nan`, `isnan`, `inf`, `neg_inf`, `max_finite`, `min_finite`, `max_or_inf`, `min_or_neg_inf`, `isinf`, and `isfinite`; `inf` through `min_or_neg_inf` are behind the declaration's `comptime` members `MAX`, `MIN`, `MAX_FINITE`, and `MIN_FINITE`. `std/math/` is upstream's package (`__init__.mojo`, `math.mojo`, `constants.mojo`); the compiler names its traits by the declaring module `std.math.math` (`implicit_public_identity` in `mojito-module`, and `conformance::modeled_conformance`'s linked-name prefix). A `SIMD` dtype slot spelled as the enclosing struct's `comptime` member (`Scalar[Self.integral_type]`) folds as the expression `Self.integral_type` does (`Checker::dtype_from_arg`, `checker/annotations.rs`). A `SIMD` method's `self` is that type at the struct's binders (`DeclaredParams::own_arguments`). The elaborator binds a `SIMD` receiver's `dtype` and `length` (`infer_call`), names the method's instance by them before its own arguments, owned by no struct instance (the instance's declaration only tables it), and selects `SIMD`'s witness for a trait-dispatched call (`declares_witness`). The VM runs the `call` of a declared member as any call, and Pliron calls the compiled instance, passing a by-reference `mut` receiver by address (`kgen_to_llvm/lower_kgen_to_llvm/calls.rs`). The reductions `reduce`, `reduce_add`, `reduce_mul`, `reduce_min`, and `reduce_max` are upstream's declared `reduce` tree: its closure overload's `FuncType` bound is closed over the call's value arguments (`Checker::validate_callable_parameter_bounds`) and the receiver's (`Checker::method_decls_at_receiver`), and the ops' verifiers read a `SIMD` receiver's parameters off its `StructType`. Infix `+`, `-`, `*`, `&`, `|`, `^`, `<<`, and `>>` beside a `SIMD` operand and prefix `-` and `~` over one are the declared dunders' calls (`Checker::{infer_infix, infer_prefix}` through `infer_operator_call`, `checker/operators.rs`), and an augmented assignment over a `SIMD` target whose in-place dunder the declaration has is that dunder's call (`check_augmented_assign`'s `inplace_operand` and `select_inplace_operator`, through `declared_receiver_member`, `checker/statements.rs`); the comparisons beside a `SIMD` operand are the declared dunders' calls in a compile-time position too, folded there (`record_folded_simd_operator`). `x.copy()` on a `SIMD` value is the nominal resolver's builtin-copy rule (`builtin_copy_is_value_read`), the value read itself. A compile-time `~x` is `__invert__`'s body folded (`Checker::inverted_value`, `checker/constraints.rs`): a closed operand folds through `fold_invert`, a symbolic one is `x ^ -1`. The elaborator gives a `kgen.rebind`'s operand that only the rebind reads the rebind's type (`discharge_rebinds`, `mono/rebind.rs`), so a `SIMD` its body builds from storage is held at the `SIMD`'s type. `Self(mlir_value=v)` in `SIMD`'s own body, like a bracketless `SIMD(mlir_value=v)`, selects the declared `mlir_value=` initializer, whose `!kgen.simd` parameter pattern binds `dtype` and `length` only from slots a binder spells (`solve_value_args`, `checker/generics/unify.rs`). A register-passable receiver a `read self` method reads, `SIMD` among them, is passed by value, retaining no place, as the checker judges it `RegisterPassableRead` (`read_place_receiver`, `checker/places.rs`; `Emitter::place_receiver`, `mojito-emit/src/receivers.rs`). `inline-parametric` reads a callee's owner off its `StructType`, so a `SIMD` method splices, and splices a callee's `kgen.param_assert`s with its body; a `mut` parameter's whole `mojito.ref_make` the next instruction alone writes or reads through is a store to, or load of, the caller's place (`access_bound_parameters_in_place`), so an inlined `self = self + rhs` stores where the caller's `+=` names. A `pop` op's lane rule over a symbolic dtype is an instance assertion at the op (`record_symbolic_lane_rule`, `method_calls/pop_ops.rs`, through `Checker::record_instance_constraint`). |
| `Bool`'s declaration and its declared members | `stdlib/std/builtin/bool.mojo`, `LangItem::Bool`, `named_types::bool` (crate `mojito-dialect`), `AstType::is_bool` (crate `mojito-checked`), `mangling::member_table_name` (crate `mojito-dialect`), `Checker::{conformance, infer_type_receiver_instance_call}` (crate `mojito-checker`) | `Bool` is the declared struct, `StructType("Bool", [])`, which code asks `is_bool()` of; it answers struct lookups, conformance (`struct_trait_conformance`), and member resolution as any declared struct does, and below the waist it is held as its `!kgen.scalar<bool>` field (`TypeDeclInfo::register_field`). The checker reads `MIN`, `MAX`, the `__bool__`, `__mlir_bool__`, `__mlir_i1__`, `__int__`, `__float__`, and `__hash__` bodies, and the comparison and bitwise dunders from the declaration, which `infer_infix`, `infer_prefix`, and `select_inplace_operator` call for an operator beside a `Bool`; `implicit_conversion_constructor` selects its `@implicit` `i1`, `!kgen.scalar<bool>`, and `Scalar[.bool]` initializers; `infer_type_receiver_instance_call` reads the receiver's identity off its `StructType`. `Bool(...)` is `infer_construction` over the declared initializers, `Bool(copy=b)` included, and an initializer's `self._mlir_value = …` is an ordinary field store. Its declared `write_to` and `write_repr_to` display it everywhere a `SIMD` value's do, through the `Bool` declaration's member table: `mangling::member_table_name` names it, the elaborator's `enqueue_format_ty_instance` (`mono/instances.rs`, over its private `struct_receiver`) demands the instance, and `symbols`' `member_table_uses` keeps it live. Its `SumType` members answer in `Checker::{subject_value_member, sum_type_list, enum_constructors}` and the elaborator's `struct_instance` (`mono/substitute.rs`). `not` (not a dunder upstream) stays a rule. |
| `@__allow_legacy_custom_self_type` receivers | `mojito_ast::ast::allows_custom_self_type`, `Checker::{custom_receiver, signature_receiver}` (`checker/declarations.rs`), `MethodSig::custom_self` (`checker.rs`), `parameterize_with_receiver` (`mojito-comptime/src/comptime/auto_parameterize.rs`), the `"self"` pattern and `check_custom_receiver` in `instantiate_method_generics` (`checker/generics.rs`), `AnnotationSite::MethodReceiver` and `CheckedSignature::receiver` (crate `mojito-checked`), `SignatureKey::with_custom_receiver` (crate `mojito-symbol`) | The receiver is argument 0 at its annotated application of the struct: its holes are infer-only binders (`$origin_self`), a call deduces the method's binders from it and requires an exact match up to origins, the body binds `self` at it, and types the receiver parameter by it. Overloads may differ by receiver type alone. A refined `out self` (`MethodSig::refined_self`) is recorded at the same site by `record_method_sites` (`checker/traits.rs`), so types its receiver by the declared type too. |
| `Pointer` as a type: its construction and decoding | `lit::application::{application, pointer_over}`, `LangItem::Pointer`, `pop::memory::{pointer_struct, pointer_layout}`, `type_facts::pointer_or_lit_ref`, `boolean::{mutability_read, read_binder}`, and `lit::origin::{static_at, is_held_by_pointer, binder_projection, without_projection}` (crate `mojito-dialect`); `AstType::{is_pointer, pointer_lit_ref, matching_pointer_parts, non_pointer_struct}` (crate `mojito-checked`) | A pointer type is the application `StructType("Pointer", [mut, T, origin, address_space])` of upstream's `struct Pointer`, which the bundled `std/memory/pointer.mojo` declares, in the canonical form `lit::application::pointer_over` builds from its `origin` and `mut` arguments, a `ParamKey` and an `OriginMutSlot` (`origin::static_at` the static storage's origin), the `mut` one a `Bool` or the read of the `Bool` binder that decides it, `m` in `o: Origin[mut=m]` (`OriginMutSlot::Expr` holds that binder's read, which `boolean::mutability_read` builds and `boolean::read_binder` decodes, as upstream's `!lit.origin<m>` holds `#kgen.param.decl.ref<"m">`). `lit::application::application` casts the application's origin to its `mut` argument, so the origin's type and the `mut` say one thing. `pointer_lit_ref` reads those arguments back as the `RefType` the pointer is built from (`pointer_or_lit_ref` for a pointer or a `!lit.ref`, `matching_pointer_parts` for a pair), which provenance readers read; an application over an origin no pointer holds (`origin::is_held_by_pointer`: the bare template, an unbound origin) is the nominal struct alone and not `is_pointer`. `domain::declared_struct` answers a pointer, so below the waist it is the declared one-field struct, held as its `!kgen.pointer` field (`TypeDeclInfo::translated_type`, which reads the application's own address space, as one elaborated `Pointer` declaration stands for every instance), its elaborated instance erasing a `mut` its layout does not read, which `pop::memory::pointer_layout` reads without decoding provenance; above the waist the checker, symbol, and comptime crates read the staging `AstType::non_pointer_struct`, which excludes a decoded pointer, whose copies, loans, and origin binding are still the compiler's own rules there (R2501); reflection (`eval_reflection`, `mono/symbolic.rs::reflection_answer`) reads the declared struct, so `field_count()` is `1`. `named_type` routes the name to `pointer_type` before its `structs` lookup, and `infer_unbound_call` sends every `Pointer(...)` construction to the declared initializers (`infer_construction`), `to=` included; `pointer_type` binds through `Checker::pointer_bracket`/`PointerBracket` (`checker/type_resolution.rs`), which runs `match_parameter_slots` over `POINTER_PARAMS` and applies a `mut=` literal (`generics::origin_mutability_literal`) to the origin; and a construction through an instance (`Self(_mlir_value=…)`, `{_mlir_value = …}`, the synthesized `Self(copy=self)`) reaches the rules through `instance_construction` (`initializer_list.rs`) and `infer_instance_construction`'s pointer arm (`call_inference.rs`, `pointer_from_mlir_value` in `operators.rs`). `POINTER_RULE_MEMBERS`/`pointer_rule_member` (`method_calls/builtin_types.rs`) name the members a rule answers ahead of the declaration (the construction rules); `write` is the declared custom-self method. A `ref` argument a `Pointer` construction binds lends its own capability (`ConstructorOriginBindings::references`, filled by `bind_constructor_origins` through `reference_argument`, `checker/origins/construct.rs`): a pointer dereference lends the pointer's, and a place reached through a bare `ref` lends immutably, as the fold carries no symbolic `mut` over a place; a construction's solve reads a `ref[_, a]` argument, or a `ref[o]` one over the initializer's own `o`, as the reference it lends (`reference_solve_pairs`, `checker/declarations.rs`), binding `address_space`, or `o` and its `mut=` binder. The emitter loans the bound place exactly (`aggregate_borrows`'s declared-initializer arm, `mojito-emit/src/loans.rs`); the register-loan dataflow keeps the argument's storage live through a tracked pointer a call constructs (`origin_operands`, `check_lifetimes/register_loans.rs`); and inline-parametric binds a pointer parameter's `mut` from the pointer the call passes or constructs, through `!lit.ref` types too (`pointer_mutabilities`, `BoundMutabilities`, `crates/mojito-dialect/src/transforms/inline_parametric.rs`). `declared_receiver_member` (`method_calls/resolution.rs`) admits a pointer receiver for a declared member off the list, and `infer_unbound_call` and `infer_instance_construction`'s pointer arm send every keyword construction to the declared initializers (`infer_construction`/`infer_construction_of`, whose instance binding reads the `StructType`). `Checker::member_struct` (`method_calls/resolution.rs`) is `nominal_struct` with them excluded, which the subscript getter and setter sites read (`indexing.rs`). A store to a pointer's `_mlir_value` is a whole-pointer store (`Emitter::store_at`, `mojito-emit/src/stmts.rs`). `lit::application::application` casts the origin of any other spelling to its `mut` argument, closed or symbolic, so a pointer to `o.unsafe_mut_cast[m]()` keeps the cast at `m` until a call binds it (`origin::symbolic_cast` reads it). Code builds one only through `lit::application::pointer_over` (which folds through `lit::application::application` to the canonical form) and reads one only through the accessors; every reader reads `pointer_lit_ref` and asks its origin and mutability (`origin::binder_projection` for the binder a pointer origin is rooted in, `origin::without_projection` to drop a binder pattern's projection from an actual): `address_parts` the pointee and space of a pointer, `!kgen.pointer`, or `!lit.ref` alike, `pointer_or_lit_ref` reads a `Pointer` or the `!lit.ref` it is built from (the latter's provenance decoded from its `RefType`), `pointer_lit_ref` gives a pointer's `_mlir_lit_ref` record straight off its arguments and `lit::application::pointer_over` the pointer a `!lit.ref` builds, and `matching_pointer_parts` reads two of one kind. Above the waist, a guard arm reading an accessor sits above a match's struct arm, and a raw `StructType` match that would treat a pointer as a declared struct excludes it with `is_pointer`. Mangling keeps `Pointer$…`. |
| A struct's parameters read through a value, and `Pointer`'s as its declaration's | `Checker::{struct_parameter_at, struct_type_parameter_at, struct_origin_argument, member_subject}` (`checker/constraints.rs`), `Checker::{explicit_origin_argument}` (`checker/origins/binders.rs`), `Checker::{value_base_type, associated_type_from_base}` (`checker/type_resolution.rs`), `Checker::conformance` (`checker/traits.rs`), `AstType::modeled_conformance` (crate `mojito-checked`), `Specializer::decide_type_conforms` (`native/mono/availability.rs`) | Upstream reads a value's parameter through its type (`type_of(s).T`). `type_member_value`'s declared-struct arm answers a value or origin binder through `struct_parameter_at` (an origin binder's value typed at the instance through `substitute_at`) and a type binder through `struct_type_parameter_at`; `explicit_origin_argument` reads `other.origin` in an origin-argument position through `struct_origin_argument`; and `value_base_type` types a type-position member read's runtime base (`var z: s.T`) through `member_subject`. A pointer is the declared struct for these reads, so `associated_type_from_base`'s declared-member arm also answers a pointer's type parameter. A `SIMD`'s or a `Pointer`'s conformance is its declaration's in both `conformance` and `decide_type_conforms` (`modeled_conformance` answers no `Intable` or `Writable` for a pointer). A pointer receiver's call runs the declared body the elaborator resolved (`__int__`, `write_to` through a `Writable` witness), as every method call in concrete ops is the `call` of its program function: the VM enters it as any `call`, and Pliron lowers it as any `kgen.call`. |
| The `None` type and the `NoneType` struct | `stdlib/std/builtin/none.mojo`, `LangItem::NoneType`, `LangMethod::NoneFromNone`, `named_types::none_type`, `AstType::is_none_type`, `NoneType`, `conformance::reflects_no_conformance` (crate `mojito-dialect`), `CheckedSliceLiteral::marker` (crate `mojito-checked`) | The `None` expression and a function without a result are `NoneType`, upstream's `!kgen.none`, which conforms to no trait. `NoneType` is the declared struct, `StructType("NoneType", [])`, an implicit public identity of the prelude (`mojito_module::module::implicit_public_identity`), which code asks `is_none_type()` of; `None` reaches it through its `@implicit` initializer like any converting construction. The emitter converts a display's literal marker through `LangMethod::NoneFromNone` (`literal_marker`, `mojito-emit/src/exprs.rs`), and a slice literal's marker through the checked `marker` conversion. A rebind between `NoneType` and `None` agrees as LLVM translation sees them (`TypeDeclInfo::translated_type`, in the ops' verifiers and `mono/rebind.rs`). |
| `SIMDLength` into a vector | `LangItem::SimdLength`, `named_types::simd_length`, `domain::{is_simd_length, length_value, length_constant, known_width}`, `lit::application::{width_slot, width_key}` (crate `mojito-dialect`), `LangMethod::SimdLengthFromInt` (crate `mojito-ast`), `stdlib/std/builtin/simd_length.mojo` | Upstream's struct is bundled verbatim; a vector's symbolic width slot holds the `SIMDLength` itself, an `Int` width its implicit `__init__(Int)` conversion (`Checker::simd_width`, `simd_length_of_lanes`, which closes a slot whose lane count is known), whose lane count `domain::known_width` reads and the slot displays, and `v.length` is the slot's length (`Checker::simd_length_parameter`, `MlirOpKind::SimdLength`, lowered by `Emitter::mlir_op`). `Int(m)` of a length in a parameter position is its lane count (`build_ct`'s scalar-conversion arm, `constraints.rs`), and so is a length bound to an `Int` value parameter, as an argument or a parameter default (`Checker::simd_length_lanes`, `comptime_validation.rs`, the one rule `resolve_param_arg` and `converted_parameter_value` call). The checker's `implicit_conversion_constructor` selects upstream's declared `@implicit SIMD.__init__(SIMDLength)` by ordinary overload resolution, an `ImplicitOp::Construct` the emitter lowers as its call; `Int(w)` and `SIMD[dt, n](w)` call it by name, and a right operand beside a vector or a literal takes it (`simd_length_operand`, `operators.rs`; `infix_value`, `constraints.rs`, folded). The emitter reads a `SIMDLength` operand converted to a vector (`2 * w`) as its lane count. A length's own operators are its struct's, `__floordiv__` over `index.floordivs` among them. |
| Pointer address spaces | `LangItem::AddressSpace`, `PayloadAddressSpace`, `named_types::address_space`, `domain::address_space_constant`, `lit::application::{address_space_slot, address_space_key}`, `library_names::ADDRESS_SPACE_VALUE_FIELD` (crate `mojito-dialect`), `AstType::is_address_space` (crate `mojito-checked`), `stdlib/std/memory/address_space.mojo` | A pointer's `address_space` argument, `PointerType`, and `RefType` carry upstream's `address_space: AddressSpace` parameter, read as a `PayloadAddressSpace` (`lit::application::address_space_slot`): `Known(index)` once it folds, else the `AddressSpace`-valued `Expr` (a binder), which closes by the value's `_value` index. The bundled struct keeps its unqualified identity (`implicit_public_identity`, and the prelude's import, `mojito-module`). The checker reads `Pointer[..., address_space=a]` and `unsafe_address_space_cast[a]` through `Checker::address_space_arg` and the raw spellings' `as._value._mlir_value` or literal index through `mlir_address_space_operand` (`checker/type_resolution.rs`); `_mlir_type`/`_mlir_lit_ref`/`_mlir_value` keep the pointer's slot, `solve_value_args` (`generics/unify.rs`) and `mono/unify.rs` bind an `AddressSpace` binder from an argument's space, and the evaluator, `ParameterEvaluator::rebound_type`, `mojito_dialect::callable_contract`'s `instantiate_address_space`, and `mono/substitute.rs::substitute_address_space` close a symbolic slot. `coerces`, `mono/equiv.rs`, and `type_facts::types_compatible` keep two spaces distinct; only `pop.pointer_bitcast` (`unsafe_address_space_cast`'s `pop.pointer_bitcast`) moves an address between them. Mangling appends `$as<N>` for a non-generic space (`symbol.rs::address_space_raw`), the VM erases the space, and `LayoutCx::pointer_in` (`mojito-native-core/layout.rs`, through `Triple::{pointer_size_in, pointer_align_in}`) lays a pointer out by its space's data-layout entry. Pliron's `lower_ty` gives a pointer or reference `ScalarTy::Ptr(space)`, `ptr addrspace(N)` (`lower/types.rs::{address_space_slot, pointer_scalar, value_address_space}`); `kgen_to_llvm/lower_pop_to_llvm/memory.rs` lowers a cross-space `pop.pointer_bitcast` to `llvm.addrspacecast` and refuses storage outside the generic address space, the `llvm.memcpy`/`llvm.memset` overloads take their operands' spaces (`release.rs`), and `lower_global_pop_to_llvm/externs.rs` refuses an `pop.external_call` pointer outside the generic space (R2432). A reference carries one too: `RefType`'s `address_space` (`mojito-dialect/lit/types.rs`). A `ref[...]` specifier's `AddressSpace` operand is told from its origins by `origins/sig.rs::{is_address_space_operand, clause_origins, split_ref_clause}` (the value read through `OriginDecls::address_space`, i.e. `address_space_arg`), which every clause consumer goes through (`lower_ref_sig`, `lower_ref_sig_resolved`, `lower_callable_ref_sig`, `validate_origin_signature`, `register_reference_binder`, `reference_parameter_struct_binder`, `reference_parameter_clause_binder`, `ref_binding_is_writable`). `Checker::place_address_space` (`origins/actuals.rs`) reads the space a place lives in, `reference_actual` carries it, `call_inference.rs::reference_solve_pair` solves an `AddressSpace` binder, and a callee's own `ref[o]` origin binder with its `mut=` binder (the lent capability, `ConstructorOriginBindings::references`), from a `ref` argument or receiver (a temporary as its materialized slot, `origins/actuals.rs::solving_reference_actual`), `call_inference.rs::close_address_space` closes a reference type's space at the call's binders, `solve_call_origins` rejects a `ref` argument in another space (`TypeError::RefAddressSpaceMismatch`, through `origins/solve.rs::check_ref_actual`), a method's receiver clause is its `!lit.ref` type (`MethodSig::receiver_clause`, lowered by `origins/sig.rs::lower_ref_convention_sig`, solved by the receiver pair `instantiate_method_generics` adds before the slots', checked by `Checker::check_receiver_ref`, with `TypeError::RefMutabilityMismatch` for a read-only receiver of a mutable clause, and compared with a witness's by binder position in `traits_support.rs::canonical_references`, an own origin binder's `mut=` binder by its place in the own list), and the `return` check rejects a returned place in another (`TypeError::ReturnAddressSpaceIncompatible`). |
| Scalar splat into a vector | `stdlib/std/simd.mojo`'s `@implicit __init__(Scalar[Self.dtype])`; `Checker::implicit_conversion_constructor` (`checker.rs`), `Checker::selected_application` (`comptime_validation.rs`) | The checker selects the declared initializer by ordinary overload resolution and records it as any `@implicit` conversion (`ImplicitOp::Construct`); the emitter lowers the conversion as its call. A compile-time call (`comptime MAX = Self(...)`) applies the overload its call check resolves; a tie the run-time typing does not resolve selects nothing, and `run_time_call_rejection` reports the check's error. A literal's implicit conversion at a vector is no splat: `Emitter::materialize_at` (`mojito-emit/src/callables.rs`) and `call_defaults::materialize` emit one `mojito.literal_materialize` at the whole `!kgen.simd` storage at any width. |
| Host call allowlist (`pop.external_call`) | `mojito_dialect::ffi::{CType, FfiCallee, CALLEES, callee}`, `mojito_dialect::pop::call::{accepts_arg, accepts_ret}` | The checker's `infer_external_call` (rejects any other callee, checks arguments and the declared return type), the VM's `machine/host.rs` (`Callee`, `Host`; std-only execution: descriptor table, `errno` slot, environment overlay, glibc `dirent` byte images, `_CStat` filled at glibc's layout), and Pliron's `kgen_to_llvm/lower_global_pop_to_llvm/externs.rs` (on-demand `llvm.func` declarations, `open` variadic, real C calls, over `lower/externs.rs`'s C types). The checker records the call as `MlirOpKind::ExternalCall { symbol }`; `Emitter::external_call` (`mojito-emit/src/calls.rs`) emits `pop.external_call`, its result absent for a `void` callee, which the VM's `Loader::decode_external` and pliron's `lower_external_call` read the callee from, verified by the op's own verifier (`pop/call.rs`: table, arity, a result exactly when the callee returns a value, and the types); the result type is the result's checked type. |
| `SIMD`'s power | `stdlib/std/simd.mojo` (`SIMD.__pow__` ×3, `__rpow__`, `__ipow__`, `_pow`, `_powf_scalar`, `_powf`, `_powi`), `Checker::{infer_infix, infer_operator_call}` (`checker/operators.rs`) | `**` and `**=` call the declared dunders, as every routed operator does; a literal left operand tries its default type's dunder before the reflected one. Only an `IntLiteral` pair's `**` and `ParamOp::Pow` (`kgen/param/arithmetic.rs`, folding as `_powi`) stay compiler arithmetic. |
| `SIMD`'s text members | `stdlib/std/simd.mojo` (`SIMD.write_to`, `SIMD.write_repr_to`, `_scalar_repr_alias`, `_write_scalar`), `stdlib/std/builtin/format_int.mojo` (`_write_int`), `stdlib/std/builtin/_format_float.mojo` (`_write_float`, over an `pop.external_call` of the runtime's `mjrt_fmt_f64`) | Upstream's members and helpers; a direct `x.write_to(w)` on a `SIMD` value calls them (`intrinsic_receivers.rs` leaves its inverted write to `DType`). `_write_float` is a staged leaf: the runtime's `mjrt_fmt_f64` writes the float's display text into its byte buffer until R159 ports upstream's Dragonbox body. `print`, `String`, `repr`, and `Writer.write` of a `SIMD` value call them too, through the instance its dtype and width name, which the elaborator's `enqueue_simd_format_instance` (`mono/instances.rs`) demands at the `String` writer, a literal's at the type it materializes to. |
| Generated string tables | `stdlib/std/_string_tables.mojo` (written by `scripts/gen-string-tables` from the pinned upstream `_unicode_lookups.mojo` and `_parsing_numbers/constants.mojo`) | Fixed-width hex records in string literals: the Unicode 16 case-mapping tables behind `StringSpan.upper`/`lower`/`isupper`/`islower` and the Eisel-Lemire power-of-five table behind `atof`; `string.mojo`'s `_hex_at`/`_hex_u64_at`/`_table_find` decode and binary-search them. Regenerate at every re-pin; never edit by hand. |
| String formatting | `stdlib/std/string.mojo` (`_FormatUtils`, `_FormatCurlyEntry`, `_PrecompiledEntriesRuntime`, and the `format` methods of `String` and `StringSpan`), and `StringLiteral.format` in `stdlib/std/builtin/string_literal.mojo` | Upstream's `collections/string/format.mojo`, kept beside `String` because `format` builds a `String`. A string literal's `format` is upstream's body over `_FormatUtils.format_to_comptime`, which parses its template at run time (R425); nothing in the VM or the native backend formats a template. |
| Native compile (`backend-pliron`) | `backend::pliron::{compile_staged, StagedProgram, CompileOptions, NativeModule, EmitKind, OptLevel, NativeTarget, JitValue, TrapCategory, PlironError, runtime_declarations}` | CLI `compile`/`run --backend pliron` and the capability-manifest differential harness. `compile_staged` takes a `StagedProgram`, the elaborator's module over the dialects (`native::elaborate`), through the dialects' final passes (`kgen_to_llvm::finish_staged`) and the lowering in `kgen_to_llvm/`, the only native lowering; an entry it is asked for by name is one the compilation exported (`Compiler::with_exports`, `kgen::module::elaboration_roots`). Region ops lower as upstream's `LowerControlFlow` lowers `hlcf` and `lit.try`, in `kgen_to_llvm/lower_control_flow.rs` (each node's block split at the node, its regions inlined before an `after` block whose arguments are its results, each branching terminator an `llvm.br` to the target its `ControlFlowTree` resolves); a call's raise edge in `lower_kgen_to_llvm/calls.rs` (the flag is the outcome's tag compared with the error tag, and an `hlcf.if` on it copies the outcome's error into the call's error slot on the raise path; a call the callee cannot raise from raises a false flag); a variant construction moves an aggregate payload in by the `__moveinit__` it names (`lower_kgen_to_llvm/variants.rs`); concrete bodies hold no drop, since the elaborator writes each as its value's destructor calls, so `lower_kgen_to_llvm/drops.rs` destroys only an `MjError` a raise edge releases. |
| Shared native ABI | `native::target::{Triple, TargetCpu, NativeTarget, BuildConfig, OptLevel, EmitKind}` (the CPU table `target/x86_cpus.rs` is written by `scripts/gen-x86-cpu-table` from the pin; regenerate at every re-pin, never edit by hand), `native::target::host_cpu_name` and `TargetCpu::host` (the default CPU; `target/x86_host.rs` is a hand port of the x86 arm of LLVM's `sys::getHostCPUName`, re-diffed against `llvm/lib/TargetParser/Host.cpp` when the pin's LLVM moves), `native::layout::{LayoutCx, StructFieldIndex, LayoutError, compose}`, `native::mangle::mangle`, `native::rt_abi` | Every native backend, the elaborator's answer to a layout query (`native::mono`, under the compilation's target; `LayoutError::Symbolic` is the one refusal of a type that still names a parameter), the CLI, `crates/mojito-runtime` agreement tests, and the LLVM cross checks. |
| The elaborator's shared core | `native::mono::{ElaborationCounts, GeneratorCount, MonoError, MonoErrorKind, on_elaborator_stack}` (counts in ops and blocks, a generator's by `dialect::header::body_size` and an instance's by `elaborate::concrete_sizes`) (an instance's bindings and key share one origin erasure, `mojito_dialect::type_facts::erase_origins`, applied by `Bindings::erase_origins` in `Specializer::enqueue`; `inline-parametric`'s splice reads it to give a value an inlined instance returns the call's own type) (`MonoErrorKind::Decode`: `native::elaborate::elaborate` refuses an elaboration whose lookups reached a package declaration that does not decode, `ImportedDeclarations::failures`; a package body whose `PackageBodies::findings` are non-empty is refused as the elaborator clones it, `import::GeneratorModule::materialize`), `mono/headers.rs`: `Headers` (each generator's `dialect::header::GeneratorHeader`, `crates/mojito-dialect/src/header.rs`: the module's own by `GeneratorHeader::of`, listed by `import::GeneratorModule::headers`, and an imported package's by `PackageBodies::header` on first use; a by-name table answering a name, a name prefix, and a base's overload family, as upstream's symbol table finds an overload set, and the package functions a lookup reached), `mono/catalog.rs`: `StructCatalog` (the program's module and the package's behind it, `mojito_dialect::kgen::module::KgenModule`: a struct's op, a function's `Callee`, a struct's parameters), `mono/specializer.rs`: `Specializer::{demand_application, materialize_closure, evaluated, attempted}`, `LayoutOracle`; `mono/rebind.rs`: `Specializer::rebind_types_agree` and `StructCatalog::rebind_types_agree`, `rebind_mismatch`; `mono/gather.rs`: the shuffle and array-index checks `Specializer::{check_shuffle, check_array_index}` (`mono/seam.rs`) run | What the elaborator over generators (next row) shares: the worklist, instance keys and names, bindings, the compile-time evaluator (`demand_application`), struct discovery, and the per-site decisions it asks for. `Specializer::new` takes the generator module and its declarations, and it reads no body: the elaborator clones the ops. `entry_roots` is the one definition of a whole program's roots (`main`, `__toplevel__`), below the waist so the pre-elaboration pipeline shares it. An instance's signature is its template's at the bindings: a callable parameter binds a function or a capture-free closure, folded by name, and a capturing closure reaches a callee as its storage struct value. `mono/availability.rs` owns the verdict of a member's `where` clause (`FunctionDeclaration.availability`) under an instance's bindings, read from `StructDeclaration::{declared, conformances}` (a struct's declared conformances and synthesized lifecycle rows) and `Declarations::{declares_trait, trait_refines}` when a clause asks it; the checker states those facts in `Checker::state_struct_conformances` (`checker/traits.rs`), before any body is checked, handed over as `CheckedProgram::conformances`, for the program's own structs and traits only, and answers no struct for a trait ahead of use. `mojito_dialect::conformance::{struct_trait_rule, refines, compiler_trait_parents}` is the rule the checker and the elaborator share for a struct's conformance and trait refinement, `compiler_trait_parents` answering the parents upstream's `std.traits` declares for a compiler-known lifecycle trait (`Copyable(Movable)`, `ImplicitlyCopyable(Copyable)`), which a declared trait may refine (`TrivialRegisterPassable`). `mojito_dialect::conformance::leaf_conformance` is the rule for a compiler-known type's conformance to a built-in trait, read by the checker's `conforms_to`, and `modeled_conformance` its conformance to a library-declared trait (`Sized`), as the upstream struct it models declares; `mojito_dialect::conformance::{leaf_conforms, modeled_declares}` are the elaborator's copies over a type handle. `INSTANCE_BUDGET` (`mono.rs`) is the one elaboration bound, checked in `Specializer::enqueue`; `native::elaborate::elaborate_module` runs on its own deep-stack thread (`on_elaborator_stack`), so its pass statistics (`ElaborationCounts`, built by `mono/specializer.rs::elaboration_counts` from the instance list and the concrete output) travel back in `Elaborated::counts`, and `CompiledProgram` reports them on the driver thread, whose timing log is the one reported, after recounting them over the finished module. `mono/closing.rs` closes a type or an argument at an instance (`close_type`, `close_argument`, `close_field`, over the `ParameterReplacer` `InstanceTypes`), and `mono/evaluator.rs` a parameter (`evaluate`, `evaluate_reached`, `closed_argument`, `position`), as upstream's `IREvaluator` does: a `ParameterEvaluator` over the bindings whose context, `InstanceContext`, answers a reflection and a member from the struct's op (`StructInstance`), an application from `Applications`, and a layout query from the `LayoutOracle`. `closing::close_signature` closes a declaration's own type, and `Specializer::instance_signature` names each constructed default's instance in it. `InstanceKey` holds parameter attributes, and `mangling::{instance_symbol, member_table_name}` spell the instance and its struct's table from them. `StructCatalog::info` is the source module's `TypeDeclInfo`, which answers how a value is passed, copied, dropped, and translated. |
| The elaborator over generators | `native::elaborate::{elaborate_module, ElaboratorOptions, Elaborated, Elaborated::whole, Refusal, Construct, generator_constructs, concrete_sizes}` (`crates/mojito-native/src/native/elaborate.rs`): upstream's `ElaborateGenerators` over an `import::GeneratorModule`, from the roots `kgen::module::elaboration_roots` picks (the entry roots and the compilation's exports), each instance a `kgen.func` whose body is its generator's region cloned (`clone_region_into`), each bound direct call renamed by `kgen::call::CallOp::set_callee` (upstream's `concretizeCallee`) and retyped by its callee's instance once the module is rebuilt; every other construct is a `Refusal` naming the plan slice that owns it (`Construct::owner`), and an instance refused drops its callers (`callee-refused`). A parametric instance is cloned like any other and each parameter use on its ops closed in place by upstream's `processOp` dispatch: every value type (`Value::set_type`), a `kgen.param_constant` (`kgen::constant::ParamConstantOp::set_constant`, its result retyped by the value), a `kgen.param_assert` (erased when it holds, else the instance's `constraint failed`), a call's facts, a `pop.simd_shuffle`'s mask, a `mojito.converted_pointer` re-picked by `import::pointer_conversion`, and every other attribute (orderings, scopes, fast-math flags, field indexes, `pop::memory::GlobalConstantOp::set_constant`), and the properties an array index, a variant index, or a source location's inline count hold (`pop::array::{ArrayGetOp, ArrayReplaceOp}::set_index`, `kgen::constant::SourceLocOp::set_inline_count`). Each accepted instance's value types seed `mono`'s struct discovery (`Specializer::discover_instance_structs`, over `discover_struct_stack`), and the module declares `mono`'s struct instances in place of its templates (`import::GeneratorModule::declare_structs`); the lifecycle members a body demands are demanded from the summary `mono` takes (`Specializer::demand_lifecycle_members`, over `enqueue_lifecycle_demands`, `mojito_dialect::lifecycle_rules::close_over_fields`), and each lifecycle op becomes its member's call, a forward, or an erasure through `mojito_dialect::transforms::lifecycle_calls::{lower_drop, lower_move, lower_copy, copy_source, spill_copied_value, forward}` by `mono`'s answers (`Specializer::{lifecycle_member, copy_runs_no_code, drop_runs_no_code, register_passable, owned_register, member_declaration}`, `mojito_dialect::lifecycle_rules::constructs_from_one_value`), a `mojito.drop_reg` whose type names no destructor yet runs code (no corpus program reaches one) refused as `drop-by-parts`; once the module is rebuilt, each call of an instance passing its result in a slot passes one (`lower_arg_conventions::pass_result_slot`). It shares `native::mono`'s worklist, binding, and closing through `mono/seam.rs` (`Specializer::{begin, settle, bind_direct_call, discover_instance_structs, close_type, close_constant, close_declaration, close_attribute, close_index, close_variant_index, close_mask, decide_assertion, decide_comptime_if, close_call_facts, reads_value_parameter, output_structs}`, `Closed`, `CallFacts`, `DirectBinding`, `calls_operator_method`, `InstanceKey::template`), each closer running `mono`'s own rule (`close_type_answering`, its propositions answered by `Specializer::decides`, `Specializer::evaluated`, `decide_comptime_test`, `position`, `variant_position`, `erase_valueless_call_arguments`, `function_instance_declaration`) and each compile-time application they meet runs on `mono`'s evaluator (`demand_application`) over instances the elaborator builds: a fragment member not yet built, or a fragment whose members are all built but not yet loaded (`Blocker::Fragment`, a `mono::FragmentRequest` from `Specializer::{fragment_closure, fragment_declarations}`), raises a `mono::Blocker` (`Specializer::{closure_blocker, block_on}`, recorded as `Specializer::blocked` so no swallowed failure makes a value), which the elaborator answers (`Instantiation::{answered, answer}`): it builds the pending member between `Specializer::{suspend, resume}` under the application's demand (`enter_demand`, `leave_demand`), loads a fragment from clones of the accepted members (`native/elaborate/fragments.rs`: `Instantiation::{answer_fragment, compile_fragment}`, upstream's `compileIfNecessary`), each typed by its callees' instances as `rebuild_module` types them (`type_by_instances`), verified, run through `INTERPRETER_PASSES` at `-O0` alone (`ElaboratorOptions::optimize_interpreter`), refused when it reaches `input` (`effectful_member`), loaded by `Specializer::load_fragment` and recorded by `Specializer::record_fragment`, which the closing runs once closed again; the lifecycle members a fragment holds come from the types `discover_instance_structs` lists (the specializer's `instance_types`), or refuses the use as `application-refused` when the member is refused, and closes again. A closer answers the applications its substitution leaves pending under the instance's bindings (`substituting`), or leaves them for a later step to demand (`closing`); a struct discovery a blocker interrupts resumes where it stopped (`discover_instance_structs`, over `discover_struct_stack`), and `Specializer::compile_time_output` carries what the runs printed. A `pop.call_llvm_intrinsic`'s closed name and flag are set back by `pop::call::CallLlvmIntrinsicOp::{set_intrinsic, set_side_effect}` and checked by `Specializer::decide_llvm_intrinsic` (over `check_llvm_intrinsic`); and `Specializer::{new, reduces, demand_entry, next_pending, direct_receiver, instance_name, body_bindings}`, `mono::infer::{infer_call, CallReceiver}`, and `mono::DirectReceiver`. `elaborate_module` takes a module that holds the program's generators already, as `Compiler`'s passes left it or as `exec` read it (`import::GeneratorModule::of_module`), from its `kgen::module::entry_roots`. An instance of a generator that removed arguments clones its `_REMOVED_ARG` clone when a direct call names it (`Specializer::reduces`), made by `import::GeneratorModule::without_removed_arguments` over `remove_unused_params::clone_without_removed_arguments`. `examples/elaborate_census.rs` runs it over a corpus and counts each refusal and, through `generator_constructs`, what the generators it reached hold. A `comptime if` is decided by `Specializer::decide_comptime_if` (over `mono`'s `decide_comptime_test`), its taken arm walked and then spliced by `mojito_dialect::replace_with_region`, a leaving arm's dead tail's assertions decided first (`dead_tail_asserts`); a `comptime for` is unrolled by `native/elaborate/unroll.rs` (`Instantiation::process_comptime_for`, upstream's `processComptimeForOp`): its iterators stepped by `Specializer::comptime_for_iterators` (over `trip_elements`, giving back the unroll fuel of a trip a blocker stopped), each iteration bound by `Specializer::iteration_bindings`, each clone of the body inside a `param_for_outer` loop deciding its `has_next` test and answering the suite's element (`Specializer::answer_comptime_for_element`), naming its values in the ops' `defined_registers` order (`mojito_dialect::export::defined_values`) and its `lit.try` error slots with them, turning its exits into breaks (`makeCompletion`), and walked with a type cache and constructions of its own; `simplify_param_for_loop` folds the loops as upstream's `simplifyParamForLoop`. A `kgen.struct_extract`'s index is a property `mono` closes (`kgen::aggregate::StructExtractOp::set_index`). Once an instance's walk ends, its `kgen.rebind`s are judged and erased by `mojito_dialect::transforms::rebinds::{discharge_rebinds, Undischarged}` (upstream's `processRebindOp`), its fresh values named by `PatternRewriter::numbered_from` past the instance's registers, each pair of types judged by `Specializer::rebind_types_agree` and a mismatch reported by `Specializer::rebind_mismatch` (`mono/rebind.rs`); a retyped entry argument retypes the function (`kgen::ops::FuncOp::retype_arguments`). A `kgen.call_param` with a receiver, a `mojito.call_method`, and an operator on a struct are bound where the walk reaches them by `native/elaborate/method_calls.rs` (`Instantiation::process_method_call`, upstream's `processCallOp`): each is read off its op (`mojito_dialect::export::{binary_operator, prefix_operator}`), its facts closed by `Specializer::close_method_facts` and bound by `Specializer::bind_method_call` (`mono/seam.rs`) through the resolver in `mono/method_call.rs` (`Specializer::resolve_method_call`, `MethodCallSite`, `ResolvedMethod`, and the questions an operator and a builtin copy ask, `copies_builtin_receiver`, `Specializer::{compares_as_builtin, answers_requirement_itself, keeps_operator_dispatch, operator_calls_method, prefix_calls_dunder}`), and made the `kgen.call` of its member's instance by `mojito_dialect::transforms::method_calls::concretize_callee` (upstream's `CallParamOp::concretizeCallee`); a builtin receiver's `copy()` becomes `transforms::method_calls::builtin_copy`, and a `def(...)` bound's `__call__` the direct call of its callee. A result adapter keeping the member's reference is read and copied once the walk ends (`Instantiation::mint_postludes`, `transforms::method_calls::{read_reference_result, postlude_placement}`), in the ops' op order (`export::mir_ordered_ops`). A destroy through `Deinitable.__deinit__`'s witness (`Site::Destroy`, `mojito_dialect::consumes::is_destroy_requirement`) mints its index constant before the walk (`Instantiation::fold_destroy_witnesses`, `transforms::lifecycle_calls::fold_destroy_witness`), closes its witness type (`Instantiation::process_destroy`, `kgen::call::CallParamOp::set_callee_type`), and lowers before the drops (`Instantiation::lower_destroy_site`, `transforms::lifecycle_calls::{lower_destroy, Destroy, LoweredDestroy}`) by one decision (`Specializer::destroy_lowering`, over `mojito_dialect::consumes::{ConsumeJudge, destroy_lowering, DestroyLowering}`); one `mono` destroys by its parts (`DestroyLowering::Stays`, `Variant` storage) is written after every destroy and before the drops by `native/elaborate/by_parts.rs` (`Instantiation::destroy_by_parts`): `Specializer::storage_destruction` (`mono/seam.rs`, over `InstanceParts`) says what each part runs, by `mojito_dialect::storage_parts::destruction`, and `mojito_dialect::transforms::storage_parts::destroy_storage` writes it, each destructor call naming its template (`Specializer::instance_template`) until `kgen::call::CallOp::set_callee` names the instance. A function value is named at its instance where the walk reaches it, by `native/elaborate/function_values.rs` (`Instantiation::{set_function_value, name_global_value, process_global_constant, process_closure}`, upstream's `processParamConstantOp` and `concretizeSymbolsWithin`): a `kgen.param_constant` naming a function, a `pop.global_constant`'s symbols, and a `mojito.closure_make`'s callee (`mojito::aggregate::ClosureMakeOp::set_callee`) are each named by `Specializer::name_constant`, over the `Constant`, or `Specializer::name_callee`, over a closure's symbol and arguments (`mono/seam.rs`), which run their per-site steps in order: `Specializer::region_reference` (`mono/unroll.rs`), then `named_function_instance`, `name_nested_body`, or `name_nested_callee`, and `name_reached_body` or, for the symbols within a closed value, `name_value_symbols` (`mono/specializer.rs`); each instance named joins the instance's references, so a referrer of a refused instance is refused as a caller is. A direct call of a nested body binds under the instance, or under its `comptime for` clone's iteration (`Specializer::bind_region_call`), and a generic nested body's generator binds as its template under that scope (`Specializer::bind_direct_call`'s `nested_generators` lookup); a `def(...)` bound's `__call__` of a nested callee applies its generator first (`Specializer::bind_nested_bound_call`, over `apply_nested_generator`). A `kgen.call_indirect` is bound by `native/elaborate/indirect_calls.rs` (`Instantiation::{process_call_indirect, erase_unread_generic_callees}`): `Specializer::{name_constant, name_callee}` answer a `mono::NamedValue` whose `callable` is the body the value names, recorded per value (`Instantiation::callables`), and a call through a recorded value is bound by `mono/indirect.rs` ( `Specializer::{bind_known_callee, spills_deinit_receiver}`, `mono::KnownCallee`; `Specializer::{close_indirect_facts, bind_indirect_call, names_instance}` in the seam) and made the instance's `kgen.call` (`kgen::call::CallIndirectOp::replace_with_call`); any other stays indirect, rewritten by `mono::kept_indirect_call` (`kgen::call::CallIndirectOp::set_gap`). A memory-only `deinit` receiver is spilled among the method-call postludes (`elaborate::method_calls::Postlude::DeinitReceiver`, `transforms::lifecycle_calls::spill_deinit_receiver`), and each unread `!kgen.generator` constant or closure is erased after them; a call through a value reached through a copy or a generic allocation, and a kept call binding a non-origin parameter, are refused as `call-indirect` (owner `none`). An initializer witness call with no receiver (`Site::Initializer`) is folded by `native/elaborate/initializers.rs` (`Instantiation::{fold_initializers, fold_clone_initializers, construct_at, reject_unconstructed}`) into its construction: `Specializer::initializer_construction` (`mono/seam.rs`) runs `mojito_dialect::construction::initializer_construction` under the instance's bindings, and `transforms::initializers::construct` writes it in the call's place, as `inline-parametric` does, the call read by `transforms::initializers::initializer_witness` (which the dialects' `inline-parametric` shares); one left unfolded fails the run with `Specializer::unconstructed` (`mono/seam.rs` `unconstructed_error`). A call passing a pack whole is bound like any other, and a witness or method call keeps its spread past its receiver (`concretize_callee`'s `spread`); once the walk ends, before the rebinds, `Instantiation::expand_pack_spreads` (`native/elaborate/spreads.rs`) expands each `kgen.struct_concat`, `kgen.struct_load_indirect`, and intrinsic pack spread by `mojito_dialect::transforms::pack_spreads::{expand_pack_spreads, Unexpanded}` (upstream's `LowerCallingConventions` rewrites and `getCallLikeOperands`, by the decision `mojito_dialect::pack_spreads::{spread_expansion, concat_operand_elements}`), splicing an intrinsic's elements with `pop::call::CallLlvmIntrinsicOp::expand_pack_operand` and checking it once expanded; after the rebinds, `Instantiation::check_lane_gathers` runs `mono/gather.rs`'s shuffle and array-index checks through `Specializer::{check_shuffle, check_array_index}` (`mono/seam.rs`). An instance of a generator without its unused arguments is built from the generator `Specializer::reduced_generator` (`mono/seam.rs`, over `import::GeneratorModule::without_removed_arguments`) answers, named by `mojito_symbol::symbol::removed_argument_symbol`, and a call bound to one (`DirectBinding::Bound`'s `reduced`, `KnownCallee::Bound`'s) drops the operands `Specializer::{drop_removed_call_arguments, drop_removed_arguments, removes_receiver}` (`mono/specializer.rs`, generic over `mojito_dialect::parameter_rules::CallOperands`) position, through `kgen::call::CallOp::drop_arguments` (`Instantiation::drop_removed_call_operands`); a copy of `Variant` storage naming no constructor is written by `Instantiation::copy_by_parts` (`native/elaborate/by_parts.rs`): `Specializer::payload_constructors` names each alternative's `__copyinit__` and `mojito_dialect::transforms::storage_parts::copy_storage` writes the switch. Each built instance is checked as `rebuild_module` places it by `transforms::kgen_verifier::KgenVerifier::function`, whose refusal `Elaborated::whole` reports as a failed instantiation of its template, and a debug build checks the whole module by `verify_uses`. Nothing is exported, and `concrete_sizes` counts the ops. `tests/dialect_test.rs`'s `elaborat*` tests pin it, and the driver runs it for every backend (`CompiledProgram::elaborate_generators`, `artifact::run_artifact`). |

## Source Versus Checked Naming

Names crossing a phase boundary must say which representation they contain:

- Annotation `Expr`s, `source_annotation`, and `param_annotations` preserve syntax
  written in the source program. They are not proof that a type is valid.
- `AstType`, `checked_type`, and `FunctionTypes` are checker-produced semantic
  facts.
- `AnnotationSite` identifies a source annotation; `CheckedProgram::checked_type_at`
  retrieves the semantic type resolved for that site.

Do not use an unqualified `type` field for source syntax in a checked node or the ops.
Compiler invariant failures—such as checked metadata missing at a required
annotation site—must be returned as diagnostics, never encoded with `expect`,
`unwrap`, or `unreachable!` at a phase boundary.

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
  instance each spells (`Checker::canonical_arguments`, through
  `Checker::applied`, whose node of a `SIMD` or a pointer is its struct's
  application), which folds a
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
  `check_stmt` statement dispatcher, whose `within_statement` enters a
  statement, checks it, and ends it: its nodes
  are final (`Emitter::end_statement`); `check_suite` opens a suite of a compound
  statement and checks it, and `check_declaration` checks a `ref` or a
  `var` the check synthesized, the `ref` read-only when its pattern writes
  nothing; the dispatcher includes generic comptime alias lowering
  (`check_generic_comptime_alias` fills the `Checker.comptime_aliases`
  registry of `ComptimeAlias` entries — a classified `TableParams` plus an
  `AliasBody`: a symbolic type template or, for a Bool-bodied predicate
  alias, its clause, a `ConstraintKey`; `check_program` pre-registers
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
  `declarations.functions` phase, registers every module function's signature
  ahead of any body, as a demand for it would (`serve_module_function`), and
  its statement takes the `DefSignature` kept in `predeclared_functions`, so
  only a nested `def` or a lambda resolves one with its body, and lambda mode (`lambda = true`)
  applies the lambda-specific capture-default/thinness/diagnostic deltas.
  A parameter named `self` is writable by its own convention.
- `checker/destructure.rs` owns destructuring assignment (`check_destructure`)
  and destructuring loop targets (`check_loop_target`: the store of the loop's
  hidden `$for<id>` binder into the target, a bare name being an immutable leaf
  — a reference `Declare` in a tuple plan, `bind_read` in a sequence store). A
  sequence target is `check_sequence_destructure`'s desugar (anchor, raising
  `check_list_length`, per-element `__getitem__(i)` reads stored by
  `store_sequence_element`; a star's slice subscript and a suffix read at
  `$suffix<id> + k`, its start read once; a subscript leaf gated by
  `require_mutable_subscript`), recorded in `statement_desugars`. A tuple
  target is the recursive walk of a `DestructureTarget` against the value's
  tuple type (a tuple display typed against the leaves' types,
  `display_target_ty`), declaring `var`/`ref` leaves (their bindings and
  storage types recorded on the statement in its target's pre-order,
  `declared_leaves`, which the checked target carries), writing name and place
  leaves — a nominal subscript leaf with a setter through
  `destructure_into_subscript`, which selects `__setitem__` over a synthetic
  element-typed value as a plain subscript store does — and attaching the
  extraction plan — a tree of `CheckedTupleUnpackElement`s built by
  `tuple_unpack_plan` per level — to the statement
  (`NodeFacts::tuple_unpack_plan`), whose own field the seal makes it
  (`CheckedStmtOp::Destructure::elements`); the emitter's `destructure`
  (`mojito-emit/src/destructuring.rs`) consumes it, forming a setter leaf before
  the value (`Destination::Dynamic`, a `DLValue`) and storing it after
  (`store_dlvalue`), and writing a name leaf that binds
  another place through it (`write_through_binding`, shared with `bind`). The
  leaves' slots are made after its value, in source order (from
  `CheckedTarget::declared_bindings`), a comprehension clause's desugar
  (`CheckedComprehensionClause::For::target`) being statements as a `for`
  body's first are, and the emitter's counterpart is `Emitter::destructure`
  (`crates/mojito-emit/src/destructuring.rs`). A shadowing slot's name carries
  `slot::SHADOW_SLOT_TAG` (`mojito-common`), which `mojito_dialect::slots::binding_slot_spelling`
  strips for a diagnostic.
- A walrus (`CheckedOp::Named { target, value, yields_value }`) takes any
  expression as its target, as an assignment does. The checker's
  `register_named_bindings` (`checker/inference.rs`) updates a name in scope or
  checks a place target through `check_set_place`, caching the destination's or
  the store's type at the walrus (`Checker::record_walrus`), with whether it
  `yields_value`, the stored value a register-passable type's walrus is, read
  where it is written (`Emitter::stored_walrus_place`); any other yields its
  destination. A walrus over a memory lvalue — a name, a field, a subscript
  through its getter's reference, a pointer dereference, or a call's reference
  result — yields its destination borrowed, as upstream's `emitWalrus` does:
  the checker's `places::walrus_destination` makes it a place (`is_place_expr`,
  `place_path`) and `Checker::walrus_place` (`reference_actual`,
  `transfer_root`) its destination, which consumers copy or borrow, and the
  emitter's `Emitter::walrus_place` (`mojito-emit/src/walruses.rs`) builds the
  store and returns its destination, where `Emitter::yields_destination` says it
  has one, and `walrus_value` reads it. The destination is the place
  `store_place` reports (`Stored`), a getter's reference held in a `$call_ref`
  slot. A subscript its `__setitem__` stores, or a field of one
  (`Checker::walrus_stores_through_setter`, the emitter's `is_dynamic`), is no
  memory lvalue: `Emitter::walrus_dlvalue` keeps the value, stores it, and yields
  it (`yields_kept`), which the checker requires to be `ImplicitlyCopyable`.
- `mojito-emit/src/dlvalues.rs` owns the lvalues a value getter loads and a setter
  stores (`DLValue`, upstream's `DLValues.cpp`): a subscript (`SubscriptDLValue`),
  whose op carries `CheckedSubscriptLValue::{Set, WriteBack, Store}`, and a field of
  one. `is_dynamic` tells one, `dlvalue` forms it with no accessor called,
  `load_dlvalue` calls the getter, and `store_dlvalue` the setter over a
  `StoredElement`. Its consumers are `assign_dlvalue` (a store), `walrus_dlvalue`,
  `augmented_dlvalue` (`stores.rs`), `Destination::Dynamic` (`destructuring.rs`),
  `State::Dynamic` (`arguments.rs`), and `Held::Dynamic` (`receivers.rs`); the last
  two join a call's `WriteBacks`, which `store_write_backs` stores once the call has
  returned. Its receiver is a `SharedReceiver` (`receivers.rs`), and each index a
  `SharedIndex`.
- `mojito-emit/src/pair_reads.rs` owns an accessor pair, or a field of one, that is only
  read (`PairRead`), whose op carries `CheckedSubscriptLValue::Load`. `write_pair_read`
  forms it for one load, `hold_pair_read` for several (`HeldRead`), and `load_pair_read`
  calls the getter around the emission of its consumer, whose accessor call takes the
  operands back through `getter_operands` (`subscripts.rs`). Its consumers are
  `State::Pair` (`arguments.rs`), `Held::Read` (`receivers.rs`), `HeldIndex::Pair`
  (`arguments/held.rs`), `Middle::Read` (`comparison_chains.rs`), `Yielded`
  (`short_circuits.rs`), and `Destination::Read` (`destructuring.rs`).
  `Checker::mark_destined_reads` (`checker/inference.rs`) finds the elements of a display
  whose getter runs where they are written.
- `mojito-emit/src/arguments/held.rs` owns operands evaluated once for more than one
  call, upstream's `CallOperands` of a `SubscriptDLValue`: `shared_indexes` holds a
  pair's as a `HeldOperand`, `accessor_indexes` makes each an `Argument` of one
  accessor, `load_indexes` loads those, and `held_element` finds a display's element
  where a construction writes it. The checker says what both accessors take in
  `CheckedPairIndexes` (`accessor_pair`, `formed_indexes`, and `adapt_displays`,
  `checker/indexing.rs`).
- `checker/patterns.rs` owns the `match` statement (`check_match`): it
  synthesizes the hidden `$match<id>` anchor over the subject (`Synth`;
  `anchor_subject`, which sequence destructuring shares with
  `check_declaration` and the `require_sized` gate) — `ref $match<id> =
  place` for a place, `var $match<id> = value` for a temporary — and reads
  every case's pattern to a list of `PatternCommand`s first
  (`case_check_lists`, `case_check_list`), as upstream's `buildCheckList`
  does, which types the paths and neither tests nor declares anything.
  `check_match_cases` then judges coverage, plans the emission, records the
  `MatchPlan` (`record_match_plan`), and has `checker/patterns/emission.rs`
  check the cases in that order; `join_case_exits` joins the definite
  initialization each leaves. In `build_check_list` a literal or `== expr`
  pattern is a `PatternCommandKind::Equal`, a binding a `Bind`, and `as` binds
  after its pattern's commands; a tuple pattern (`tuple_check_list`) checks the
  arity and reads each element over `subject[i]`; a struct pattern
  (`struct_check_list`) checks the head's nominal type and, with a
  contextual `{field=p}` (`field_check_list`), reads each field over
  `subject.field`; a sequence pattern (`sequence_check_list`) gates the
  subject on its declared `Sized` conformance, lists one
  `ListLength` (the call to
  `std.builtin._stubs.list_length_matches`, named by its
  `LangItem::ListLengthMatches` row), and reads each element's pattern but
  `_` and `*_` over an unread element subject (`sequence_path`) — a
  `Step::SequenceElement`, `SequenceFromEnd`, or the star's `SequenceSlice`,
  spelled by `spell`, typed by speculatively evaluating its subscript and
  marked `MatchSubject::valued`, upstream's subject `CValue`, which gates the
  qualified-owner check and makes an `as` over an owned read an immutable
  binding; over a subject declaring the bundled
  `SumType` (`is_sum_type`, by `LangItem::SumType`'s linked identity) a case (a
  bare `MatchPatternKind::Head`, or `enum_check_list` over a `UnionLike`
  subject, `is_union_like`; over a `union` declaration, `is_union_declaration`
  by `LangItem::Union`, every case takes parentheses, and over any other
  conformer the free `enum_case_subpattern` applies upstream's enum rule)
  resolves its case (`enum_case`, with the root-only nominal
  `check_enum_owner`) through `enum_case_index` / `enum_case_payload` over the
  conformer's folded `_sum_case_names` / `_union_case_types` (`sum_type_list`,
  through `constraints.rs`'s `struct_value_member`), lists an
  `EnumTag`, and reads its payload pattern over a `Step::EnumPayload`
  (`subject._unsafe_get_union_payload[case]()`); over any other subject a bare
  head is an `Equal`; a `|` pattern is an `Or` of a list per alternative; a case
  over an owned rvalue tuple (`Anchored::Owned`) that `case_check_list` finds
  consuming (unguarded, a tuple pattern, `var_bindings_only`) lists its tests,
  a `Consume`, and then its bindings. The `MatchPlan` at the statement's facts
  holds the anchor statement, the `MatchEmission`, and each case's
  `CheckedCommand`s and `CheckedPathRead`s (`Alternatives` nested, one command
  per coverage command, in pattern order), which a case adds before its guard
  and body are checked, each operand the
  node the check entered for it (`emitted_statement`, `emitted_expression`), as
  upstream's `PatternCommand`s hold values;
  `MatchSubject` is the projected subject (the hidden name, a path of `Step`s,
  the projection's type, whether the whole subject is a temporary and whether
  its projections are of one, whether it is the root, whether it is an owned
  path read, and the path's pending reads) and `value()` spells it; `Binding`
  is a name's mode, `as` included; `irrefutable` (re-exported as
  `irrefutable_pattern`) decides whether a pattern is irrefutable. Each
  command's shape is a `coverage::CoverCommand` of it (`Equal` with the
  literal's spelling from `MatchPatternKind::Literal`/`Equal`, `EnumTag`,
  `ListLength`, `Bind`, `Or`),
  and `check_match_cases` hands the cases (`CoverCase`) to
  `checker/coverage.rs`'s `Checker::match_coverage`, the port of upstream's
  `checkCaseExhaustivityAndUnreachability`: `covering_space` builds the
  subject's `Space` (a `SumType`'s constructors through `enum_constructors`,
  `Bool`'s modeled there; a product of closed leaves through `finite_dims`,
  capped by `product_cells`; the open literal set; opaque; too complex) and
  credits each case in order, returning a `CoverageVerdict` — the unreachable
  cases, the concluding case, and the warnings in emission order
  (`NodeFacts::statement_warnings`, a statement's nonfatal diagnostics, which
  `OccurrenceIndex::recorded` gathers per statement in source order into
  `CheckedProgram::warnings`). `checker/clusters.rs`'s
  `Checker::plan_match_emission` then ports upstream's `emitCases` /
  `emitCaseCluster` decisions over the same commands: `find_cluster_size` cuts
  the cases into runs, ending one at a test `clusters` refuses (an enum test and
  a spelled literal cluster), `Entry::key` is `SpellingOrEnumCase`,
  `Entry::residual_entry` is `internResidualCommandList`, and
  `mark_residual_concluding` calls `coverage.rs`'s `residual_concluding`
  (`markResidualConcludingCase`) on each group's residuals, giving the
  `MatchEmission` tree (`EmittedArm::Case`/`Cluster`, `CaseCluster`,
  `ClusterGroup`, `ResidualCase`, `CommandRef` in `checked.rs`). The plan
  records `MatchPlan::concluded` (the emission seals the fall-through) and
  `MatchPlan::unreachable`; `Checker::stmt_reach` answers both as a `StmtReach`
  to the return and initialization analyses (`declarations.rs`'s `match_reach`,
  which adds the irrefutable-case fallback), with a `comptime assert`'s
  `failing_assertion` fact (its condition folded to `False`,
  `check_comptime_assert`) as `fails`, and the checked program carries each case's
  `CheckedMatchCase::unreachable`. The checked program carries the commands as
  `CheckedCommand`s (`crates/mojito-checked/src/checked.rs`: `Equal`,
  `ListLength`, `EnumTag`, `Bind`, `Alternatives`, each test or binding with
  its read chain), the reads as `CheckedMatchCase::reads` (`CheckedPathRead`),
  and the emission as `CheckedStmtOp::Match::emission`; `statements()` lists
  the reads, discriminants, and bindings. `check_comptime_match` reads the same
  lists in compile-time mode (`MatchSubject::comptime`):
  `anchor_comptime_subject` reads a type or compile-time name in place
  (`MatchSubject::base`) or binds `comptime $match<id> = subject`, and
  `check_comptime_cases` checks every case's condition (`comptime_case_condition`:
  the tests conjoined (`conjoin`) with the guard, read through
  `substitute_bindings`, upstream's `emitComptimeCases`), records the plan with
  its `MatchPlan::conditions`, and then checks the bodies, each with its
  bindings declared (`bind_comptime_case`) under `assume_arm` (its own condition
  and every earlier case's failure), the first case that always matches last;
  `CheckedMatchCase::condition` carries it, and
  `Emitter::open_comptime_cases` builds the `hlcf.comptime_if`. The emitter's
  `pattern_commands` (`patterns.rs`) is
  upstream's `emitCommands` then `materializePatternBindings`: each command first
  makes its read chain through a `PatternState` (`path_reads`, upstream's
  `getPathValue` memo: a path the state holds names its slot by
  `name_declaration`, which binds it again in
  `owner_slots`), a test (`Equal`, `ListLength`,
  `EnumTag` after its discriminant) is an `hlcf.if` whose else
  advances, `Alternatives` to an inner `hlcf.match` whose alternatives start
  from copies of the state and whose else region advances the enclosing case,
  and every binding's declaration follows the commands. `check_case_test`
  checks the `case pattern = value` of an `if`, `elif`, or `while` branch as one
  case (`anchor_case`, then `check_anchored_case`), which leaves its names in the
  current scope and records a `CasePlan` among the statement's `case_plans`
  before the branch's body is checked (an `if case` body is a scope inside the
  names', a `while case` body shares it); the seal finds the plan by the value's
  node. `CheckedCondition::Case` carries the anchor
  (`CaseSubject::Anchor`, which the seal puts in place of the value's own node)
  and the commands, and the emitter's `next_arm` and `enter_while` build them as a one-case
  `hlcf.match` in the chain's else region or the loop's header. A runtime
  `guard` (`StmtKind::Guard`, `parser/stmts.rs`'s `parse_guard`) is
  `check_guard` in `checker/patterns.rs`, upstream's `parseGuardStmt`: a `case`
  condition is anchored in the enclosing scope and tested in one of its own,
  which `Checker::take_scope` takes away before the `else` block is checked and
  `Checker::merge_scope` joins to the enclosing one after it; the `else` ends in the
  parser's `StmtKind::Unreachable` marker, which `check_block` rejects with its
  fallthrough error unless `declarations.rs`'s `definitely_exits` holds for the
  statements before it. `CheckedStmtOp::Guard` is built by `Emitter::enter_guard` as one
  `hlcf.match` whose case region tests the condition and whose else region is
  the `else` block, sealed unreachable, its bindings left in the enclosing name
  scope. `parse_block_body`'s `fold_comptime_guards` nests a `comptime guard`'s
  continuation into the `comptime_if_chain` it builds, so no later phase sees
  one. `main.rs`'s `format_warning` prints `CompiledProgram::warnings()` after
  a successful compile. The emitter's `open_cases` flattens the
  `MatchEmission` into steps (`CaseStep`), and `enter_case` takes those up to the
  case it enters, over a stack of the lists and clusters open (`CaseLevel`): one
  case whose commands all bind (`MatchEmission::inline`, the check's) stands
  inline, a cluster is an `hlcf.if` with an elif per further key (`enter_group`,
  the tested path's read and discriminant once, each arm the group's residuals
  from a copy of the state, the else arm the complement), and any other list is
  an `hlcf.match` whose else region yields, advances the enclosing case, or is
  unreachable when the list concludes (`close_cases`). `open_case` advances from
  a covered case's region in a match and runs a case's commands and guard.
  `case_order` is the order the cases are entered in. The VM runs its exits by its
  `RegionFrame` (`machine/regions.rs`), and Pliron's
  `kgen_to_llvm/lower_control_flow.rs` lowers them.
- `checker/patterns/emission.rs` checks the cases of a `match` in the order its
  `MatchEmission` lists them, over the command lists `checker/patterns.rs` read:
  `Checker::emit_match_cases` is upstream's `emitCases`, `emit_match_cluster`
  its `emitCaseCluster` (the shared value read once, each group's test, then its
  members), and `emit_case` its `emitCaseBody` (the commands the case still
  runs, its commands and reads added to the plan, its guard, its body).
  `OpenMatch` holds the match meanwhile and a `CaseState` what each case has
  emitted, as upstream's `PatternEmitState` does.
  - `emit_commands` runs a list's tests (`emit_tests`, `emit_test`) and then its
    bindings (`materialize_bindings`). A test is a synthesized `subject == value`
    (`test_for_value`), a binding (`bind_declaration`) a synthesized `ref name =
    subject`, recorded immutable for a bare name and rejected for a
    register-passable temporary subject under `ref`, or `var name = subject`.
    `consume_subject` takes an owned tuple apart with `var ($own<id>_i, _, ...) =
    $match<id>^` (a `CheckedCommand::Consume`, upstream's
    `getConsumedBindingValues`) before its bindings read their elements' owners.
  - `path_value` is upstream's `getPathValue`: it declares an unread path
    (`read_path`) at the first command that needs it as a hidden `$elem<id>`, a
    `CheckedPathRead` whose path the statement's `PathTable` numbers, `ref` over
    a reference result and `var` over an owned one. `PathValues` remembers it,
    and an alternative starts from a copy. `reach_read` refuses a second
    projection of an owned register-passable tuple, which the first consumes at
    the pin.
  - The alternatives of a `|` run their tests first, `agree_on_bindings` compares
    the names and types they bind, and the bindings join the case's (`Join`).
  - `comptime_condition` is upstream's `emitComptimeCondition`: each test checked
    with `check_comptime_condition` under `ComptimeTest::MatchSubject`, each name
    a `ComptimeBinding` (`var` and `ref` rejected), and a `|` the disjunction of
    its alternatives (`comptime_or_condition`).
- `checker/try_stmt.rs` owns the `try` statement's raise routing, as
  upstream's `parseTryStmt` routes through its `RaiseContext`:
  `Checker::check_try` opens a raise-site frame for a handling `try` or a
  handler-less one in a raising context; `check_except_clauses` walks the
  `except` clauses (`ast::ExceptClause`, `ast::ExceptHead`) in source
  order, `except_filter` reading a clause's type (a bare `except NAME:`
  only when `NAME` names one struct), `route_typed_handler` splitting the
  pending sites as `finalizeErrorSlotsForHandler` does, and a catch-all
  unifying the rest (`Checker::unify_try_errors`). It records `TryHandling`
  (`HandlerFacts` per clause, before the clause's suite is checked), each with
  the types it takes and their conversions (`CheckedRaise`, made by
  `Checker::caught_raises`), and the `unreachable 'except' clause` warnings. A
  type no clause takes is `TypeError::UnhandledTryErrors`.
  `forward_try_errors` records the handlers of a `try` without an `except`
  (`CheckedForward`). Every raise reaches its context through
  `Checker::raise_into_context` (`checker.rs`). The seal installs the facts as
  `CheckedStmtOp::Try`'s `handlers` (`CheckedExcept`) and `forwards`, and
  `CheckedStmtOp::Raise::raised`.
- `mojito-emit/src/try_stmt.rs` owns the emission of a `try`, and `RaiseContext`,
  upstream's: the error slots and the raises of the innermost `try`
  (`Emitter::{open_guarded, error_slot_of, raise_from}`), which each handler
  takes (`take_raises`) or passes on (`forwarding_handler`). A loop's step opens
  one too (`Emitter::next_element`, `iteration.rs`).
- `checker/with_stmt.rs` owns the `with` statement: `check_with` classifies the
  manager into a `WithForm` (`context_manager_form`: consuming `__enter__`,
  plain and error-taking `__exit__` overloads, upstream's rejections),
  synthesizes the desugar (hidden `$with<id>_*` names, which
  `is_hidden_binding` tells; `StashedError`, upstream's `__with_exc__` and
  `__with_exc_value__`, of the type `exit_error` reads off the error-taking
  `__exit__`) and checks it in a block
  scope, recording a `StatementDesugar`; `KEEP_ALIVE_BUILTIN` names the
  `_mojito_keep_alive` liveness anchor the call inference accepts and the
  emitter lowers to `lit.ownership_use`.
- A discard (`_ = x^`, `_ = x.f`, the statement `x^`) is typed by
  `checker/places.rs`'s `Checker::{discards_place, infer_discarded}`, sorted by
  `CheckedTables::discard` (`Discard::Place`), and emitted by
  `Emitter::{discard, discard_place, use_place}` (`stmts.rs`): a `lit.ownership_use` of a whole slot, or a
  `mojito.ref_make` of a part nothing reads, each a use of its place in
  `check-lifetimes`.
- `checker/desugar.rs` owns the statements the checker desugars: the
  `Synth` node factory (node identities `SyntaxId::derived` from the
  statement's, used by `with`, sequence destructuring, and `match`'s
  commands; `Synth::for_target` for a loop target's), `StatementDesugar`
  (a statement's replacement, kept in `Checker::statement_desugars`; a loop
  target's names its `binder`), whose nodes the seal splices.
- A call through a trait bound (`resolve_bound_method` in
  `method_calls/resolution.rs`, which selects through `Checker::refined_bound`
  and records it on the call as `CheckedCallContract::refined_bound` where it
  differs from the receiver type's bound) leaves a requirement default it omits
  to the emitter's fill of the call; `reject_renamed_bound_keywords` beside it
  rejects binding by name a parameter some conformer's witness renames
  (`witness_renames`). `record_method_call_instantiation` records a call
  through a bound's solved requirement arguments (`bound_instantiation`, the
  call op's `CheckedCallee::instantiated_args`). `requirement_default` in
  `checker/traits.rs` makes a requirement default its signature's attribute;
  `check_requirement_defaults` types a bodiless requirement's defaults in its
  trait's scope (`enter_trait_scope`, `Self` its `_Self`), before any body
  (called from `register_trait_members` in `checker/trait_defaults.rs`),
  through `check_member_defaults`, which checks every method's, trait
  member's, and requirement's defaults where its signature registers, so their nodes hold
  their types and conversions for the emitter to lower.
- `checker/inference.rs` owns expression inference (`infer`/`infer_impl`) and
  list/tuple/variant construction. `checker/template_string.rs` owns t-string
  typing: `infer_template_string` spells a `t"…"` as the call of
  `LangItem::MakeTString` (`std.format.tstring`'s `__make_tstring`, by its
  row's linked name) under identities derived from the literal's, with the
  snapshot capture policy (a place that is not `ImplicitlyCopyable` wrapped in
  `String(...)`), and records the literal's `NodeFacts::spelled_construction`.
  `infer_variant_storage_method` is the `__VariantStorage` primitive's
  operation dispatch (`isa`, `unsafe_get`, the unchecked `unwrap` of upstream's
  `_VariantStorage`, and an `enum`'s `get_discriminant`), each recorded as the
  `VariantOp` the call is (`Checker::record_variant_op`), reachable only on a
  `VariantType` receiver (the bundled `Variant`'s `_storage` field) through
  `infer_method_call`, which the parameterized `Invoke(Member)` spelling and
  the ordinary method call both dispatch to after the static receiver arms (a
  type-name receiver is never inferred as a value); the public API is
  `stdlib/std/utils/variant.mojo`, whose type-keyed methods `native::mono`
  instantiates at each call's type argument (`set(init_with=)` and
  `deinit_with` call their callable in the body, as upstream's do, so a
  closure's `__call__` is an ordinary call), and `type_keyed_projection` routes
  a `v[T]` subscript to the struct's type-keyed `__getitem_param__[T]` accessor
  in value and place positions: the seal makes the index of every
  `__getitem_param__` the `CheckedOp::Index` key as the accessor's attribute
  (`subscript_argument`), and the emitter's `Emitter::accessor_call` builds the
  method call by that op. `check_lambda` runs a lambda expression's hidden definition
  through `check_def` during statement-root registration and caches the
  finalized function-value type under the expression span (the comprehension
  pattern); `ast::lambdas_in_expr`/ `lambdas_in_stmt` are the shared
  lambda-discovery walkers used by the checker and `checked.rs`.
- `checker/indexing.rs` owns place validation, subscript/index inference and
  assignment (including keyword slices and the `view_result` fact marking
  view-typed subscript results), the subscript lvalue (`SubscriptLValue`,
  formed by `subscript_lvalue` as upstream's `emitGetterSetterAccess` forms its
  `SubscriptDLValue`: a setter requires a getter
  (`TypeError::SetterWithoutGetter`), the getter is resolved over the indices
  inside a probe with `Checker::resolving_accessor_only` set, so its `raises`
  is no effect, and its result is the element type; the value name is the first
  declared setter's last argument, `setter_value_name`), the one store through
  it (`store_through_subscript`, the setter call taking the indices and `<value
  name>=value`, which `check_nominal_subscript_assignment` (from
  `check_set_place`, the store of a `SetPlace` statement and of a walrus over a
  place, `checker/statements.rs`), the `AugAssign` arm, and
  `record_subscript_write_back` call; a right-hand side not already of the
  element type is converted to it and the setter is selected over a
  `synthetic_store_value`, whose facts `release_synthetic_store_value` forgets,
  keying the setter's value argument at the store's site, where the emitter's
  `setter_value` applies the setter's own adaptations, a by-address `read` one
  passing its conversion's call-result slot by `mojito.ref_make`), the
  getter-reference place (`subscript_reference_place`), the write-back of a
  value getter's result used as a mutable place (`record_subscript_write_back`,
  which selects both accessors over the shared index operands,
  `subscript_argument_sources`, and records them as a
  `mojito_checked::checked::CheckedSubscriptWriteBack`
  (`ValueUse::subscript_write_back`), which the seal makes
  the subscript op's `CheckedSubscriptLValue::WriteBack`
  (`CheckedOp::subscript_lvalue`), upstream's `SubscriptDLValue` loaded,
  modified, and stored; a `mut` argument reaches it through
  `bind_mutable_subscript_arguments`, `checker/places.rs`, beside
  `reject_transfer_into_mutable`), slice-literal binding (a literal is one
  `ExprKind::SliceLiteral` operand of its subscript, typed at its default type
  while its subscript's overload is selected, `slice_literal_type`;
  `slice_literal_binding` binds it to a parameter type through that type's
  `__slice_literal__` constructor, each viable type at one cost
  (`slice_literal_constructs`), and `bind_selected_slice_literals` spells the
  literal as the construction upstream's emitter makes, `T(lower, upper,
  stride, __slice_literal__=None)` (`slice_literal_construction`, through
  `initializer_list_construction`), checks it at the bound type, and records it
  as the literal's `NodeFacts::spelled_construction`, whose node the seal hands
  over in the literal's place; at a compile-time position
  `selected_application` applies that construction as the receiver's
  `__getitem__` argument; a store through `__setitem__` records
  `NodeFacts::setter_value_keyword` and `ValueUse::subscript_store`, the subscript op's
  `CheckedSubscriptLValue::Set`, where an accessor pair's setter, `pair_setter`, is a
  call of its own, `call_of_its_own`, whose contract `Checker::take_call` takes off
  its record, as an in-place dunder's is), the getter a struct subscript reads through
  (`Checker::subscript_getter`, a `SubscriptGetter`: `__getitem_param__[i]()`
  when the struct declares it, else `__getitem__(i)`), which `infer_index`
  types and `selected_application_at` applies at a compile-time position, one
  policy for both (an `Array` receiver is declined until R511 gives it
  `__getitem_param__`, R2043; a pointer receiver's subscript is a call of its
  declared `__getitem__`s too, whose bodies end in `__get_litref_as_mvalue(r)`,
  the call `infer_spelled_address_builtin` records as
  `AddressOp::LitRefAsMvalue` with the reference result `litref_reference`
  builds from `r`'s `!lit.ref`, at an origin binder's interior when `r`'s
  origin projects one), the subscript receiver chain's write check over the
  getters' reference results (`require_writable_reference`, which rejects an
  `Origin[mut=m]` binder's in the generic body), the pointer-write capability
  (`pointer_write_capability`, the per-binding resolution of a symbolic origin
  binder — through a call result's recorded `call_result_origins` and a holder
  type's `ImmOrigin` slot (`holder_slot_is_immutable_cast`) too — also the
  source of a dereference place's mutability in `origins/actuals.rs`, where
  `record_call_result_origins` resolves a callee's `ViewReturnOrigin` contract,
  `materialize_borrow_place` gives a borrowed non-place its owner (a field
  chain over an owned temporary, `temporary_field_chain`, materializes the
  chain's root and lends the field's projection inside it; every borrow site
  that materializes a non-place goes through it), `record_place_address`
  records `__get_mvalue_as_litref(place)` as `AddressOp::MvalueAsLitRef`,
  keeping its `materialized` owner mutable, and
  `returned_pointer_dereference_origin` names a returned pointer dereference's
  own origin), the positional String-slice rejection hint, and member access.
- `checker/method_calls.rs` (split across `method_calls/`) owns method-call
  inference. `mc_infer.rs` keeps `infer_method_call` as a sequence of stages
  over one `MethodCallSite`: `type_receivers.rs` types a receiver that spells a
  type (one arm over `Expr::bracket_application` for a bracket over a struct
  name, whatever shape the bracket parsed as), `intrinsic_receivers.rs` the
  receivers that answer without a declared signature, `resolution.rs` selects a
  signature per receiver family (struct, bound, builtin), `receiver_effects.rs`
  checks the receiver and argument conventions and builds the reference result,
  recorded by `record_reference_result`, the one place a call's `ref` result is
  recorded (a `ref[Self.o]` result over `o: Origin[mut=m]` takes the receiver
  instance's `mut`, which its origin argument's type holds), and `call_contract.rs`
  records the `CheckedCallContract`. `selection.rs`, `statics.rs`, and
  `builtin_types.rs` hold the scoring, static, and pointer/List helpers,
  `mlir_op.rs` the ownership-marker `__mlir_op` statements the bundled modules
  spell, `pop_ops.rs` the `pop` and `index` op expressions, `pointer_ops.rs`
  the pointer ops over a `!kgen.pointer` or `!lit.ref` (`infer_pointer_op`),
  `atomic_ops.rs` the atomic ops (`infer_atomic_op`), and `llvm_intrinsic.rs`
  the `pop.call_llvm_intrinsic` call. `mc_infer.rs:infer_selected_method_call`
  is the tail every selected signature takes (overload target, effects,
  receiver and argument contracts, result). A member of `Tuple` or `TString` is
  an ordinary struct method of its declaration in `std/builtin/tuple.mojo` or
  `std/format/tstring.mojo`; no Rust surface types one. A method's named `out`
  result is read off `mojito-ast`'s `named_result` / `FnParam::is_named_result`
  by `declarations.rs:method_sig`, `check_method_inner`, and the emitter's
  method lowering alike. How a body's `return` meets its result is
  `checker::BodyResult` (`named_result_context`): an `out self` initializer's
  `return value` is typed at the receiver, and the emitter's
  `Emitter::return_value` stores it into the receiver slot.
  `checker/initializer_list.rs` owns the initializer list:
  `display_construction` spells `{}` / `{a, b}` (a `BraceLit`) or `{a, kw=b}`
  (the parser's `ExprKind::InitializerList`) at the contextual type as that
  type's construction under an identity derived from the brace's, a list
  display at a `List` or an `Array`, contextual or not (`infer`'s `ListLit`
  arm, after the element merge), as `List[T](a, b, __list_literal__=None)` or
  `Array[T, n](a, b, __list_literal__=None)` bound to the instance
  (`instance_construction`), and one at any other type whose struct
  declares a `__list_literal__` initializer
  (`inference.rs:list_literal_constructs`) as `T(a, b, __list_literal__=None)`,
  and a set display, contextual or not (`infer`'s `BraceLit` arm), at a type
  whose struct declares a `__set_literal__` initializer
  (`inference.rs:set_literal_constructs`) as `T(a, b, __set_literal__=None)`
  bound to the instance (`instance_construction`), or `T()` for an empty `{}`
  whose set-literal `where` clause fails, and a tuple display in a storage
  context of matching arity (`infer_with_expected`'s tuple arm, after each
  element is checked against its element type) as `Tuple(a, b)` bound to the
  contextual tuple (`instance_construction`, `pub(super)` for it), a natural
  one (`infer`'s `TupleLit` arm) as the bare `Tuple(a, b)`, typed by ordinary
  overload resolution; `derived_construction` gives each distinct spelling of a
  sugar identities of its own (`Checker::spellings`), the first's derived from
  the sugar's; `infer_initializer_list` checks it and records it as what the
  sugar's consumer makes of it (`make_construction`,
  `ValueUse::construction`), as the tuple arm and `converted_receiver` do; the
  seal hands over its node in the sugar's place and marks a display's
  (`Seal::mark_display`, `CheckedCallee::display`, which the emitter's
  `write_display` reads); a
  parameter argument resolves it in the display's place (`resolve_param_arg`);
  a sugar spelled in its own check records `NodeFacts::spelled_construction`
  instead (`record_spelled_construction`, shared by t-strings and by
  `infer_initializer_call`, which spells an explicit `T[ps].__init__[ks](…)`
  over a type-spelling receiver as the construction `T[ps](…)`, its bracket the
  type's, and keeps `[ks]` in the checker-only `spelled_initializer_args` by
  the spelled call; a re-spelled construction (`infer_spelled`: `Self(…)` as
  the struct's, an alias's) takes the entry over, `infer_construction_of` binds
  it to the selected initializer's own parameters and marks it bound, and an
  unbound list (a type parameter's construction) is rejected as unsupported,
  and with the leading-dot chain, which `infer_with_expected` checks as
  `inference.rs:with_contextual_root`'s resolution, rooted at the base type
  with every spine node under an identity derived from the written one), which
  `mojito-checked`'s seal answers at the sugar's location
  (`spelled_construction`); the sugar's node operand is that
  construction, so the emitter builds it in the sugar's place. A contextual type with no closed spelling (over a type
  parameter, a symbolic `SIMD`, a raw list, an origin argument, or a reflected
  field type) is constructed as itself: `instance_construction` spells a bare
  call of the struct and records the instance in the checker-only
  `spelled_instances`, and `call_inference.rs:infer_instance_construction`
  checks that call against it — `declarations.rs:infer_construction_of`'s
  `constructed` instance, unified ahead of the arguments
  (`constructed_unification`) and typing them (`instance_argument_subst`: `{[1,
  2], [3]}` at `Set[List[Int]]` builds each inner display as `List[Int]`), a
  `SIMD`'s declared initializers or rule, or
  `reflection.rs:construct_dependent`. The same file owns a body's local type
  alias: `bind_local_type_alias` records its type and parameter expression, and
  `infer_type_alias_read` spells an expression a local or module type alias
  heads (`type_alias_read`; a module alias's parameter expression is
  `ComptimeAlias::value`) (a call, a static call, a member read) over that
  parameter expression, a call as the type's construction, and records the
  spelling the same way; a generic alias's application (`generic_type_alias`)
  is the type it resolves to, a call of it that type's construction
  (`type_construction`; a `SIMD` instance, `simd_instance_construction`, is
  `SIMD`'s own call bound to it, as a closed `SIMD` alias's call is) and a
  receiver through it the type's spelling (`alias_application_spelling`), and
  `infer_type_member_construction` constructs `Self._T[w](v)` the same way;
  `infer_type_of_read` spells a call of `type_of(value)` as the construction of
  the type it denotes, and a receiver over a type parameter as its binder
  (`binder_spelling`; `over_receiver` is the read both rebuild around the
  spelled receiver); any other `type_of` receiver is the type itself
  (`type_of_receiver`), which `indexing.rs:member_type_operand_resolution`
  reads members on and
  `method_calls/type_receivers.rs:infer_instance_receiver_call` calls statics
  on (`infer_struct_static_method`'s receiver instance solves the struct's
  parameters through `constructed_unification`; the emitter's `comptime_name`
  names the static by the instance recorded on the `type_of` node); `Self(...)`
  in a struct's body is the construction of the instance `self_ty` `Self` is
  bound to, with no bracket spelled (`instance_construction`), and a static
  call through `Self` takes that instance as its receiver (`self_struct_owner`
  names the struct); the instance solves the struct's parameters through
  `constructed_unification`, its own pack binder forwarded whole; a type
  member's receiver is respelled by `type_member_spelling` (as the expression
  `mojito_dialect::source_expr::type_expr` spells a closed type, with
  `type_operand` for a bracket operand, `type_call_head` for a construction's
  head, and `value_expr` for a constant; an
  infer-only argument by keyword, `keyword_spelling`; a member over an
  application with no source spelling, `T[n=f()]`, by its own spelling when it
  reads nothing of `Self`), and `type_member_construction` hands
  `comptime_validation::called_application` the construction a call of a type
  member spells (`g[T.four()]()`). Together they own method-call inference (a
  struct's, a `SIMD` value's, a literal's, or a `Writable`-bounded parameter's
  `x.write_to(writer)` calls its member or the requirement's witness; a plain
  `writer.write(...)` resolves to the bundled `Writer` trait's declared `write`
  like any method; an instance method called through its type with the receiver
  as the first argument — `infer_type_receiver_instance_call` in `statics.rs` —
  records `NodeFacts::receiver_from_first_argument`, and the seal installs the
  method call on the first argument in its place (`Seal::respelled`,
  `emitted/seal.rs`); a receiver spelled as a generic alias's application,
  `Scalar[DType.int]` for `Int`, is the type
  `type_receivers.rs:alias_application_instance` resolves, and a first argument
  that converts implicitly checks as the construction
  `initializer_list.rs:converted_receiver` spells over it), overload scoring
  (score ties on receiver-overloaded methods break by the call's explicit `^`
  transfer), and static/pointer/uninit-storage/List/Tuple method inference
  (`infer_struct_static_method` dispatches statics on parameterized structs —
  explicit bracket receivers, whose bracket binds over the struct's whole
  declared list once through `struct_bracket` as construction does, and bare
  receivers with struct parameters inferred from argument types via
  `resolve_use_params`, or filled from their defaults —
  `infer_struct_static_call` returns the arguments the selected static was
  solved at, which `infer_struct_name_call` records as the bare name's instance
  for lowering; `finish_static_call` completes every static, on both the
  parametric and the bare non-parametric path, over the signature
  `select_method_overload` chose, and records its instantiation — binding `ref [Self.o]` slots
  and explicit origins through the constructor's
  `bind_constructor_origins`/`record_constructor_reference_borrows`, retaining
  `mut`/`ref` argument places and solving a reference result's origin over the
  arguments via `solve_call_origins` and `call_reference_result`, as a free call
  does, and alias-checking; both method paths and the constructor paths record
  a generic method's solved arguments as the call's
  `NodeFacts::method_instantiation`
  (`method_calls/resolution.rs:record_method_call_instantiation`), which the
  seal turns into its op's `CheckedCallee::instantiated_args`;
  `unify_through_callable_bounds` solves
  an infer-only type parameter through a callable-bounded sibling).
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
- `checker/type_resolution.rs` resolves source annotations into `AstType`s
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
  `origin::mut_cast` gives the origin at the pointer's `mut`; a body place rooted at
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
  bracket's arguments with the declared list by `DeclaredParams::aligned`,
  since the solved arguments omit origin binders. `declared_associated_type`
  substitutes a struct's associated type at the instance
  (`substitute_at`), so its origin binders bind too. `constraints::mlir_bracket_attribute`
  reads `std.sys.info`'s `#kgen.param.expr<rebind>` (the type operand's own
  shape, through `bracket_type_operand`) and `<get_sizeof>`/`<get_alignof>`
  (`target::layout_query` over that type and `bracket_target`'s
  target), and `ParameterEvaluator::rebound_type` replaces type binders inside
  the slots.
  The elaborator answers a layout query wherever it stands in a
  parameter expression (`InstanceContext::layout`, `mono/evaluator.rs`), so a comparison over one folds in a condition and in a
  bracket argument alike.
- `checker/trait_defaults.rs` owns trait defaults as upstream's `StructEmitter`
  emits them: each default is its trait's member `Trait.m` (`member_symbol`), a
  method of its trait (`member_method`: the default's signature and body as
  spelled, its receiver `self: _Self` over the trait's binder
  `TraitDeclaration::self_binder`). `Checker::register_trait_members` registers
  every member before any body, once the module's functions have: in its trait's scope
  (`Checker::enter_trait_scope`, which encloses it in the trait's `_Self` as
  `enter_struct_scope` encloses a struct's methods in its binders, `Self` that
  binder) `register_trait_member` types its signature as a struct method's
  (`compiled_method_signature`), checks its parameter defaults, and records it at its trait's method sites
  (`Checker::record_method_sites`) and on its trait's
  `DefaultShape::signature`. `Checker::check_trait_members` checks every
  member's body after the module walk (`check_trait_member`), over that
  signature, through `Checker::check_member`, as `check_method` checks a
  struct's. No module name binds it:
  `Checker::trait_member_signature` resolves a wrapper's forwarding method call
  through its trait's record (`resolve_receiver_method`,
  `resolve_struct_candidates`), own or imported, and `checked_trait_members`
  hands it over as `checked::CheckedTraitMember`
  (`CheckedProgram::trait_members`), its trait's op holding its signature and
  body (`checked::CheckedTraitDefault`). A trait's check records its defaults
  in its `TraitInfo` (a `DefaultShape` from `default_shapes`, naming its
  requirement row in `TraitInfo::methods` by overload index, its forwarded
  binders and its origin-binder unforwardability read off that requirement's
  classified list by `DefaultShape::at_requirement`), which a package exports.
  The check gives each conformer one stub per inherited default
  (`inherited_defaults`, `default_wrappers`, `DefaultWrapper`), as upstream's
  struct declares them: `Checker::plan_default_wrappers` counts every stub in
  the overload prescan, so a name a stub shares is overloaded and its members'
  symbols spell their signatures. After the struct's spelled methods,
  `register_default_wrappers` resolves each stub's signature at the conformer
  and drops it when an own member satisfies it (`Checker::default_is_provided`,
  by `method_satisfies_requirement_under` against the default's requirement at
  the conformer); a surviving stub beside an own member of its symbol is marked
  `MethodSig::generated`, which `SignatureKey::with_generated` spells `$gen`.
  It records a dropped stub in `StructInfo::provided_defaults`, which the
  emitter carries to the struct's `StructDeclaration::provided_defaults`
  (`CheckedProgram::provided_defaults`) so `declared_overloads` counts it as
  the check's sets do; it rejects a second surviving stub of the same signature
  (`TypeError::ConflictingTraitDefaults`), and a surviving stub's binder named
  as a struct parameter. A surviving stub is the wrapper: its signature
  registers from the default's, its binders reowned
  (`ParamList::owned_by`), its member position following the
  struct's spelled methods, and it lists it under `Type.method` in
  `applicable_functions` with that signature (`Checker::list_default_wrapper`),
  so a compile-time call (a `where` comparison's operator method) applies it,
  `check_default_wrappers` checks its one statement after every trait member,
  which calls the trait's member with `Self` bound first and every argument
  forwarded, and `checked_default_wrappers` hands it over as
  `checked::CheckedDefaultWrapper` (`CheckedProgram::default_wrappers`), whose
  `CheckedDefaultWrapper::INLINE` (`nodebug`) the emitter's `emit_unit` gives
  every wrapper's declaration. A wrapper declares no default of its own: the
  declaration pass's `adopt_member_defaults` (`mojito-emit/src/declare.rs`)
  gives its declaration its member's, an evaluated one applied to the wrapper's
  own parameters, its instantiation of the member (`ArgDefaultPayload::Evaluate`'s `arguments`), which
  `native::mono`'s `default_function_bindings` substitutes. A surviving
  `deinit`-receiver wrapper joins the struct's named destructors when it
  registers. It reports the pin's conflicting default and struct-parameter
  name-conflict rejections. A method body's check binds and walks a spelled
  method and a wrapper alike (`declarations::{MethodBody, BodyParam}`,
  `Checker::{bind_receiver, bind_parameter, check_method_body}`).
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
  `deduced_type` (what `generics::unify` binds a type parameter to), and
  `materialize_at` (an inferred binding's or display element's implicit
  constructor). The inline level itself stays
  `mojito_dialect::declaration::InlineLevel::of`. An unavailable `def`'s
  message rides on its `CallableOriginSignature` (`unavailable`), which
  `call_inference.rs` rejects when overload selection picks it or a value
  reference names it (`reject_unavailable`,
  `Checker::reject_unavailable_reference`); `CheckedDef::unavailable`
  (`mojito-ast::ast::is_unavailable`) keeps its body out of
  `CheckedProgram::lowering_units`. A struct's `@__transparent_wrapper`
  needs one field there and an unconditional `RegisterPassable`
  conformance once its traits resolve
  (`Checker::check_struct_rules`, `traits.rs`); the emitter reads it
  (`mojito-ast::ast::is_transparent_wrapper`) into
  `CheckedStruct::transparent_wrapper`, which the emitter carries to
  `StructDeclaration::transparent_wrapper`, and `inline_cost` prices
  such a struct's creation and field read as nothing
  (`TypeDeclInfo::{transparent_wrapper, flattened_singleton}`, asked in
  `transforms/inline_cost.rs`).
- `checker/traits.rs` owns trait/struct declaration checking, conformance
  (nominal and built-in), and type-capability queries. A struct is checked in
  steps: its declaration's own rules (`check_struct_rules`), its conformances'
  witness tables and the facts later phases read of it
  (`settle_struct_conformances`), then its method bodies
  (`check_struct_bodies`). `Checker::settle_conformances` runs the first two for
  every module struct in `check_program`'s `declarations.conformances` phase,
  ahead of any body. `Checker::conformance`
  is the one query, upstream's `doesConformTo`, over an `AstType`: it answers a
  `mojito_dialect::conformance::Conformance` (proven, refuted, or unknown),
  a struct through `struct_trait_conformance`/`struct_conformance` (a
  conditional declaration's condition through `conformance_condition`, a
  residual the scope's assumptions do not prove being unknown), an
  archetype — a type parameter or an associated projection — through
  `archetype_conformance` (what its `refined_bound` provides, else
  unknown), a `SIMD` through its declaration for the traits `std.simd`
  lists, a numeric literal through its declared `IntLiteral`/`FloatLiteral`
  struct (`struct_trait_conformance`, as the elaborator's `type_conforms`
  filter admits it), and any other leaf through `AstType::leaf_conformance` and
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
  (`origins/construct.rs`: `bind_constructor_origins` and
  `bind_fieldwise_origins` bind a struct's origin binders, read off its declared
  list (`origins::declared_origin_binders`), from a `Pointer[Self.T,
  Self.origin]` argument, a `ref [Self.origin]` argument, or a struct-typed
  argument carrying the binder among its arguments (a source converting
  implicitly to that struct as the view its conversion builds, or the instance a
  refined `out self` names, `call_inference.rs::view_conversion_actual` over
  `Checker::converted_instance`, which a local binding's annotation hole reads
  too (`var v: StringSpan = "abc"`), and which `reference_solve_pair` and
  `reference_solve_pairs` read too, so a call's or construction's one solve
  binds the binder and its `mut=` binder from the converted type, the reference
  the argument lends read under a probe so a candidate the call does not select
  materializes nothing; a temporary's hidden slot is minted once per source span
  across probes, `origins/actuals.rs::Checker::temporary_owner`), check an
  explicitly applied origin, and return `ConstructorOriginBindings`, whose
  `substitute` rewrites the parameter types and whose `applied_origins` fills the
  constructed value's origin arguments, each at its binder's position
  (`constructed_type`), and those of the
  instance a static call on the struct's bare name is made on
  (`statics.rs::solved_static_origins`); `bind_callee_origins`
  does the same for a callee's own binders: a generic call and a method or
  static call bind their declared list's open origin binders in their one solve,
  `resolve_call_params` (`call_inference.rs`, `CalleeBinders::Declared` over
  `declared_origin_binders`; methods through `instantiate_method_generics`,
  whose declared origin binders are its own list's), beside their type and value
  binders, rejecting an immutable argument origin for a binder whose `mut=`
  binder the bracket fixed to `True` (`check_bracket_fixed_mutability`, over
  `bracket_mutable_binders`, which `bind_constructor_origins` reads for a
  construction's bracket too), and rejecting an origin binder no bracket,
  argument place, or parameter type binds (`reject_uninferred_origins`), named
  as upstream names it by `uninferred_origin_parameter` (`origins/construct.rs`:
  `mut`, a `mut=` binder's name, `origin_of(r)`, or `origin_of(_mlir_origin)`),
  which `constructed_type` and a bare-name static call
  (`reject_uninferred_struct_origins`, `statics.rs`) share for a parent
  struct's, a function value whose open parameters are only origins included,
  since its type is the generator over them, and
  `ConstructorOriginBindings::operand` carries the bindings, each as mutable as
  its type, into the `ref` result), the argument
  exclusivity rule (`origins/exclusivity.rs`:
  `check_argument_origin_exclusivity` judges every pair of arguments — receiver
  included — by their own places and the origins their types carry, both the
  declared parameter type's and the bound one's, which alone shows an origin
  received through a type argument; an `ExclusivityCallee` names the callee and
  its `AccessContract` (`mojito-dialect/src/lit/signature.rs`), an
  `ExclusivityReceiver` the receiver; `origins/accesses.rs` owns that
  contract: `Checker::access_contract` resolves a signature's nested-origin
  decorators and `__accesses(...)` clause over an `AccessSignature`,
  upstream's `checkAccessesSpec`, into `MethodSig::accesses`, or
  `CallableOriginSignature::accesses` for a free function;
  `bind_access_contract` binds its origin binders as the call does; and
  `refine_accesses` replaces an argument's default accesses with the declared
  ones, upstream's `EffectiveCallAccesses`; reporting
  upstream's `AliasingArguments`; `Checker::may_alias` compares two places,
  by `origin::may_overlap` (upstream's `OriginPath::mayOverlap`), whose
  pairs of symbolic element indices are disjoint only where
  `assumptions_prove` one unequal; an argument's own places are
  `Checker::designated_places`, which reads a `ref` binding through to its
  referent, or to each of several, names nothing for a value getter's result,
  and reads an in-place operator's element temporary as the element
  (`Checker::inplace_element`); `CallReferences::writes_argument` says which `ref` arguments the
  callee reaches mutably, those whose declared origin is mutable, for this
  rule and for the interiors a call invalidates; `Checker::borrowed_in_register`
  (`checker/traits.rs`) says which `read` parameters borrow in a register,
  upstream's `ArgConvention::ImmReg`, whose arguments reach no place; a subscript is at the origin its
  accessor's reference result or its pointer's type names
  (`Checker::subscript_reference`), and `Checker::place_origin` gives a
  place's origin where that is no single place), the return-origin check (`origins/solve.rs`: `reconcile_return_origins`
  judges a returned struct's origin arguments against the body's
  `return_annotations` entry resolved over the body's own places, so
  `origin_of(self.items)` stays a field, which fits a bound naming its holder
  (each parameter's clause binder read at its place,
  `Checker::clause_binders_in_body`), judges a returned `Pointer`'s provenance
  by `origin::provenance_coerces`, and rewrites a fitting origin to the
  signature origin the declared return names), the call-result origins
  (`origins/actuals.rs`: `bind_call_result_origins` writes the
  `call_result_origins` a view-returning call resolved into the result's origin
  arguments, and `call_slot_origins` reads the origin each argument slot
  supplies a contract; a contract's `ViewReturnSlot` (`checker.rs`) is a
  struct's origin binder at its `ResultOriginSlot` path of type-parameter
  positions below the result (empty for the returned struct's own, `->
  List[RefBox[origin_of(xs)]]` nested), which `bind_call_result_origins`
  follows, or an associated result's explicit argument, which
  `bind_member_result_origins` (`call_inference.rs`) binds in a free call's
  result before the member resolves, at the whole-list index of the position
  the signature spells, settling the member's `mut=` argument beside it
  (`type_resolution.rs:settle_member_mutabilities`, which a receiver's
  `rebase_self_origins` and a loop's iterator origin settle through too), and
  `check_member_view_return` (`origins/sig.rs`) rejects the member shapes no
  call binds; a call's `replace_struct_origins` (`origins/subst.rs`) reaches
  an associated application's arguments as any struct's (an `ImmOrigin` binder
  binds as the `ImmOrigin(...)` value upstream passes), and
  `ConstructorOriginBindings::fix_declared_mutabilities`
  (`origins/construct.rs`) casts what an `ImmOrigin` binder is bound to), the
  annotation-demand verdict for locals (`check_storage_origin_demands`,
  replayed on reassignment from the per-binding `storage_origin_demand_scopes`
  table), interior and aggregate-origin tracking, capture-origin collection,
  a view result's slots (`origins/sig.rs::view_return_origins`, which name an
  argument by `origins/references.rs::{argument_slot, slot_argument}` and which
  `origins/subst.rs::at_arguments` puts a call's actuals in), the
  receiver's own origin put into a bound one (`instantiate_bound_origin`, for
  the iteration protocol and a delegated call), the
  projection rule a struct origin argument and a pointer's origin share:
  `{projected, reprojected}`
  (`mojito-dialect/src/lit/origin.rs`, upstream's `_get_owned_interior`,
  `_get_element` (`OriginElementAttr`, `#lit.origin.element`, a
  `PayloadIndex` read and bound as an interior's tag is), and `_subtree`, an
  interior's tag a `PayloadTag`: a closed string, or a `StringLiteral` parameter
  expression a replacement rewrites beside a cast's mutability, lowered by
  `ClauseScope::projection_segment` (`origins/clause.rs`)
  and bound by a call through `origins/subst.rs::bind_origin_operands`
  (`CallReferences::with_operands`, `MethodSig::references_at`,
  `MethodInstantiation::references`); a
  call result left at a parametric tag, `lit::origin::has_parametric_interior`, is
  rejected by `call_inference.rs::reject_parametric_interior`), read by
  `explicit_origin_argument` and, over a pointer's origin and `mut` arguments
  as they are, by `substitute_origin_params`, which the one origin substitution
  `origins/subst.rs::replace_struct_origins` applies to every struct origin
  argument, a pointer's included, over an `OriginBindings` (each binder's
  origin, whose type holds the `mut` its implicit value binder takes with it, as
  upstream infers `m`); a pointer's provenance readers ask the origin and the mutability
  of its `!lit.ref`: `{loan_origin, places, single_place, ends_in_subtree,
  is_specialized_within}` (the
  last upstream's `isSpecializedOriginWithin`: a field or element projection is
  within its base), `OriginMutSlot::known`, and `provenance_coerces`; a union
  origin argument is the `OriginUnionAttr` value,
  whose loans `mojito_emit::origin_loans::pointer_origin_loans` answers for a
  method's pointer result and `Emitter::construction_loans`
  (`mojito-emit/src/loans.rs`) for any construction, from the origins its result
  type names (`named_origins`, `origin_loans::construction_origin_places`);
  `single_place` is the one representation predicate for a pointer to
  one known place, which the emitter's `origin_bearing_pointer` reads,
  `Checker::lower_ref_clause`; `origins/sig.rs`'s `check_result_origins` is the
  one rule for which parameter or receiver a result may name the origin of,
  called once per struct method, trait requirement, and `def` signature), and
  the call-result
  aliasing rule (`origins/result_alias.rs`): `infer_assigned` infers an
  assigned value with its target as the call's `ResultSlot` when the target's
  type is not movable (`with_result_slot` for a walrus), and
  `check_argument_origin_exclusivity` (`origins/exclusivity.rs`), which judges
  every call's arguments, ends by judging them against that slot
  (`check_result_slot`) and records the interiors the origins its arguments'
  types name lose to it (`record_carried_invalidations`). A view-returning method
  call projects its carried origins through the tags
  `MethodSig::view_return_interior` lowers from its return annotation, kept per
  call in the checker's `view_result_interiors` table and handed to the emitter
  on `CheckedCallee::view_result`, where `aggregate_borrows` names them in an
  element receiver's loan. `check_mutable_receiver_carried_aliases`, called
  from `infer_method_call`, rejects a `mut self` call whose read argument
  carries a borrow of the receiver's storage (`s += s.rstrip()`).
- `checker/scopes.rs` owns lexical scope, binding declaration/mutability, and
  nested-def capture-access checks (a compile-time binding of a validated
  body — a `comptime for` variable or a value parameter — captures nothing).
  A `ref` binding is its declaration's fact, `Checker::ref_bindings` by
  owner: `declare_reference` (a `ref` local or destructuring leaf) and
  `declare_loop_binder` (a `BorrowReference` target) record it, and
  `declare_loop_binder` sorts a target into `reference_binders` (no
  transfer root) or `owned_value_binders` (an immutable owner `^` moves
  out of), and
  `ref_binding` / `owner_binds_reference` are how every reader asks
  whether a name reads through, never by its `RefType` type;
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
  upstream's `origin_of(o)`, `OriginOfAttr`
  (`Checker::origin_of_reference`; a bare `ref`'s implicit binder is
  already its argument's `origin_of(x)`). That term converts as `o`
  (`origin::reduced`, `coerces_to`, `storage_of`) but an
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
  consecutive identities from the cursor, a block of them to a package's
  bindings.
- `checker/emit.rs` owns `Emitter` (`Checker::emitter`), where the check
  keeps its nodes and facts, as upstream's emitters create each op when
  they emit it and set each decided fact on it: `enter_statement` (from the
  top of `Checker::within_statement`)
  allocates a statement node for each statement and an expression node for
  each expression of a statement's subtree the first time the check enters
  it, `enter_expression` a synthesized match test's or condition's
  (`checker/patterns.rs`), and `enter_construction` a spelled
  construction's (`Checker::{make_construction, record_spelled_construction}`),
  keeping its syntax in `constructions` by node for the check's own reads
  (`construction`, behind `Checker::spelled_construction`, through
  `construction_node`, the one its consumer makes or else its own check's); a
  node never holds two spellings; each returns
  the root's node, which the fact naming it holds, each node given its op once its subtree is allocated
  (the `Operations` walk over `checker/emit/ops.rs`'s `Ops`, which maps
  syntax to `CheckedOp`/`CheckedStmtOp`, the fields the check decides
  later left empty for the seal) and never changed; the index finds an
  occurrence's node, and an occurrence no node holds yet keeps a pending
  record, which moves onto the node allocated for it; a destructuring
  statement holds its declared leaves' bindings (`NodeFacts::declared_leaves`,
  `DeclaredLeaf`s in its target's pre-order, which `Seal::target` takes in
  turn) and a `case` condition's plan sits on its value. `record` is the write path,
  `get`/`get_mut`/`remove`/`iter` mirror a map's; it journals node
  writes by slot under a probe (`open_probe`/`roll_back`,
  which also truncate the arenas, ops and all, and their index entries),
  `roll_back` drops the constructions a probe
  entered, and `into_nodes` moves
  the nodes, each holding its facts (`EmittedExpr::facts`,
  `EmittedStmt::facts`), into `EmittedNodes`, less any record a cleared
  fact left empty, asserting nothing is pending, and drops the
  constructions' syntax (`--timings` counts `emit.node_records` and
  `emit.opless_nodes`). `Ops` also gives each
  `for` statement its written target's occurrence (`EmittedStmt::loop_target`)
  and each comprehension its clauses' (`EmittedExpr::loop_targets`) at
  allocation. An evaluation
  (`open_evaluation`/`close_evaluation`, opened by
  `checker/node_facts.rs`'s `Checker::evaluating`, or by its
  `Checker::open_evaluation`/`close_evaluation` pair and its `Evaluation`
  marks for a site holding the checker mutably, either of which also
  rolls the typing memos back) erases every pending record it created on syntax no
  node holds (`holds`), as upstream erases the ops its parameter evaluator
  emitted speculatively; `discard_unheld` erases them after the fact, for
  a `comptime match` condition the plan dropped or replaced by refreshed
  copies, so `into_nodes` finds nothing pending. `close` marks the nodes a seal
  read: a debug build asserts that no write outside a probe, and none a probe
  keeps, reaches one (`assert_open`). `end_statement` marks a statement's own
  where its check ends, and a debug build asserts that no kept write changes a
  fact of one (`assert_unchanged`, `NodeFacts::changed`).
  `checker/emit/checks.rs` holds an expression as final when its own check ends:
  `Checker::checking` (`checker/node_facts.rs`) opens and closes the check, from
  `infer`, a recording `infer_with_expected`, `infer_toward`, `infer_discarded`,
  `check_comprehension`, and `check_lambda`; `note_written` and `assert_final` stop a
  debug build on a later write of any fact; `reopen` is `close_evaluation`'s. It also writes a value's
  use (`use_value` and `use_mut`, behind `Checker::{use_at, use_mut}`, which record a
  conversion, a copy, or a borrow; `read_as`, behind `Checker::record_read_as`; and
  `load`), journaled with the records, which `Checker::value_use` reads, and erases it
  where the record is erased whole (`forget_use`); `Checker::type_at` reads a value's type,
  a spelled sugar's its construction's. A body
  that types another declaration's syntax again does it in `Checker::query`, a module constant's through
  `Checker::read_comptime_value` (`checker/reflection.rs`).
- `checker/open_body.rs` takes the body under check a statement at a time, as
  upstream's parser does (`Checker::open_body`, an `OpenBody`: its lift,
  `closure_uses::BodyLift`; its declarations, `mojito_emit::OpenEmission`; its ops,
  `mojito_emit::OpenUnit`; and the statements under check). `within_statement`
  (`checker/statements.rs`) calls `start_statement` and `finish_statement`, and
  `enter_suite` calls `open_suite`. `Place` says whether a statement checked is one of
  the suite being taken, which `in_suite` sets for a suite, a `with`'s desugar, and a
  sequence destructuring's. `enter_def` and `close_def` stand around the body of a
  nested `def`, whose statements are taken the same way, and `publish_captures` publishes
  an open `def`'s node again once its body names another capture.
  `take_part` seals a statement, lifts its closures
  (`closure_uses::ClosureLift`, over a `checked::SiteTypes`), and declares what it
  nests, `take_step` builds its ops, and `erase_open_bodies` drops what is built when
  the check finds an error.
- `checker/handoff.rs` opens and ends the check's bodies, and assembles the
  program. `Checker::sealed` (`SealedBodies`) holds the `emitted::Sealing`, the
  default wrappers, and the first closure no lift could type.
  `seal_declarations`, which `check_module_block` calls before the first body,
  seals each `def`, struct, and trait with empty bodies and sets each wrapper's
  signature. `open_root` and `seal_root` (`check_module_block`), `open_member` and
  `seal_member` (`check_struct_bodies`, `check_trait_members`), and `open_wrapper`
  and `seal_wrapper` (`check_default_wrappers`) stand around one body's check. The
  module initializer's body is set aside between its statements
  (`SealedBodies::initializer`) and ended by `seal_initializer`.
  `seal_with` lends the seal its `SealSource`, moves `statement_desugars` to
  emitted slots (`Emitter::hold_desugars`; a statement no node holds keeps the
  no-node slot, which the seal rejects), and closes the nodes it read
  (`Emitter::close`).
  `struct_tables` reads what the structs hand on beside their nodes.
  `Checker::into_program` builds the `CheckedProgram`
  (`CheckedProgram::new`) from the sealed tables, the `DeclarationSites`,
  the `OccurrenceIndex` (`OccurrenceIndex::recorded`), and the
  `DeclarationTables`. `check_program_in` returns it.
- `checker/emission.rs` holds the check's emission. `EmitInto` is what
  the driver lends, and `Emission` the state of it on the `Checker`.
  `open_emission` declares the signatures over the sealed declarations and opens
  the `ProgramEmitter`, unless the check has refused a declaration.
  `with_emitter` lends it to `open_body.rs` and `handoff.rs`, `emit_bodiless` hands it a struct's
  synthesized members and a trait's methods without a body, and `finish_emission` gives the module or the emitter's errors. A body
  that did not seal ends the emission, since the check reports it.
- `mojito-checked/src/steps.rs` owns how a body is taken a statement at a time:
  the parts of a compound statement in the order its nodes are built
  (`CheckedStmtOp::{is_compound, parts}`, `StmtPart`), its suites in the order they
  are entered and what is read before each (`Suite`, `CheckedStmtOp::{suites,
  header}`, `MatchEmission::cases`), and how a suite's next statement is reached
  (`Reach`, `Suites`). The seal, the lift, the declarations, the emitter, and
  `checker/open_body.rs`, which drives the four, read it.
- `mojito-checked/src/emitted.rs` owns the emitted nodes as the handoff carries
  them (`EmittedNodes`, `EmittedExpr`, `EmittedStmt`, `EmittedSlot`, the
  desugar table `EmittedNodes::desugars` of `EmittedDesugar`s;
  `EmittedNodes::records` yields every node's record, and no record sits on no
  node). `emitted/seal.rs`'s `Sealing` composes the checked tables from them,
  each node's facts read off the node: `declare` a declaration with empty
  bodies, `statement` a simple statement whole, and `open`, `expression`, and
  `close` a compound one by its parts, over an `OpenStmt` (between two, `reshape` gives
  it what has been checked since and `publish` puts it into the tables as far as it is
  sealed, a part not sealed yet `CheckedNodeId::MISSING`); `place_body` puts the
  statements of the body a `LoweringUnit` names (`body`) into its declaration
  (`CheckedTables::set_wrapper_root` for a wrapper's), and `statement` any other
  root, each through a `Seal`, the walk of one body. It shares the tables with
  the emitter of the body before, and a debug build asserts that none
  holds them when the next body seals. `take_closed` answers the
  nodes sealed since it was last asked. `finish` gives the tables
  (`CheckedTables::set_roots`) or `Unsealed`, the count and first location of
  the occurrences no emitted node or op holds, which `into_program` reports as
  an `InvariantViolation`. The seal's composition helpers live in `checked.rs`:
  `expression_node`, `statement_node`, `spelled_construction`,
  `implicit_ops` and `implicit_node` (each implicit operation the facts at a
  node and its consumer's `emitted::ValueUse` record, `checked::ImplicitOp`, sealed as a `CheckedOp::Implicit` node
  wrapping the node, innermost first, by `Seal::wrap`, an `@implicit`
  conversion as `ImplicitOp::Construct` over the `checked::ImplicitConstruct`
  the check records whole as `ValueUse::implicit_conversion`, an index
  normalization from `ValueUse::index_normalization`, a literal's
  materialization or a function's inflation as `ValueUse::implicit_operation`
  holds it, a `rebind` from `ValueUse::rebind_assertion`, a borrowed temporary's
  hidden slot as `ImplicitOp::MaterializeTemporary` over the
  `checked::MaterializedTemporary` `Checker::materialize_borrow_owner` records
  as `ValueUse::materialized_temporary`, which `CheckedTables::{held,
  materialized_temporary}` and the emitter's `Node::materialized` read, and a
  compile-time load, a copy, and a borrow as `ImplicitOp::{LoadNoCopy, Copy,
  Borrow}` from `ValueUse::{loaded, copied, borrowed}` (a consumed receiver's
  copy too, `Checker::check_consumed_receiver`), which `ImplicitOp::is_use` keeps at their operand's place and the emitter's handle
  folds onto its operand (`Node::uses`, read by `Node::{borrow_mutability,
  copies_place, loads_without_copy}`), and an argument's passing as
  `ImplicitOp::{Retain, Read { in_place, by_address }, Consume { by_address }}`
  from `ValueUse::{call_place_use, borrowed_read_call_place,
  register_passable_read, consumed_receiver, register_passable_consume}`
  (`argument_ops`; `Checker::take_as` records how a consumer takes a value, and
  `Checker::settle_use` decides by value or by address after each write of what it
  reads), read by `Node::{retains_place, reads_in_place,
  reads_by_value, consumes_by_value}`, and a reference result's read,
  innermost, as `ImplicitOp::ReadReference { reference }` from
  `NodeFacts::reference_result` (`Checker::record_reference_result`), but for a
  subscript a store writes (`ValueUse::subscript_store`), folded
  onto its call too and read by `Node::{read_reference, reference_result}`;
  `Seal::shape_expression` replaces a `reflect[T].field_ref[idx](s)` call by
  `CheckedOp::FieldRef { base, step }` from `NodeFacts::reflected_field`, and
  installs the op the check decided an occurrence is, `NodeFacts::operation` (a
  `DecidedOp`, recorded by `Checker::{record_mlir_op, record_address_op,
  record_variant_op}`, `checker/node_facts.rs`), over the syntax op's operands
  (`DecidedOp::{operands, install}`: a call's arguments, a member read's
  object, a storage method's receiver and arguments): `CheckedOp::Mlir { op:
  MlirOpKind, operands, result }`, a builtin MLIR op whose
  `MlirOpKind::attributes` the capture and binder analyses read
  (`closure_uses.rs`, the emitter's `EnclosingBinders::read_by`) and the emitter's
  `Emitter::mlir_op` (`mojito-emit/src/mlir_ops.rs`) lowers, and
  `CheckedOp::Address { op: AddressOp, operands, result }`, an address builtin
  (`__get_mvalue_as_litref`, `__get_litref_as_mvalue`,
  `__get_address_as_owned_value` and its discard,
  `__get_address_as_uninit_lvalue`), which the emitter's `Emitter::address_op`
  (`mojito-emit/src/address_ops.rs`) lowers and `Emitter::store_uninitialized`
  stores through, and `CheckedOp::Variant { op: VariantOp, operands, result }`,
  a `__VariantStorage` or `__EnumStorage` construction, method, or projection
  (`VariantOp::operands` takes an invocation's receiver from its callee's
  member read), whose `VariantOp::attributes` the capture and binder analyses
  read, which the emitter's `Emitter::variant_op`
  (`mojito-emit/src/variant_ops.rs`) lowers, and whose projection is a place
  (`expr_tree.rs`'s `ExprPlace::of`), and `CheckedOp::Reflected`, an operator its right operand's
  reflected dunder answers, a comparison's being its mirrored one
  (`InfixOp::right_operand_dunder`; `Checker::record_reflected_operator`, read
  back by `Checker::is_reflected_operator`; per chain link
  `CheckedCompareLink::reflected`), which the emitter's `Emitter::infix` and
  `Emitter::compare_chain` lower with the left operand first (the receiver and
  argument of the dunder call any operator is are `CheckedOp::operator_call`,
  which `CheckedOp::call_arguments`, `CheckedTables::method_receiver`, and the
  emitter's `Node::call_receiver` answer through), and
  `CheckedOp::ParamConstant { value, applications, lifted }`,
  upstream's `kgen.param.constant`: a compile-time value read at run time
  (`Checker::record_param_read`, `origins/actuals.rs`, read back through
  `NodeFacts::{param_constant, param_constant_mut}` and cleared as the
  occurrence's one operation record by `NodeFacts::clear_operation_record`),
  installed over no value operand but the outermost lifted applications under
  the syntax it replaces (`Seal::lifted_under`), a literal's conversion over
  it the `ImplicitOp::Materialize` any literal's is, which the emitter's
  `Emitter::constant` lowers as `Const::Param` (`param_constant`), its place
  only the slot a borrow holds it in (`Emitter::materialized_place`), a field
  off it read from its materialized temporary and a view borrowing that slot;
  before that, `Seal::respelled` re-spells a type-receiver instance call
  (`NodeFacts::receiver_from_first_argument`) as the call on its first argument
  and a callable field's method-call spelling (`NodeFacts::invocation`) as an
  `Invoke` of the field's read, allocating a member read no syntax spells by a
  placeholder slot (`Seal::{synthesize, synthesized_member}`,
  `SynthesizedMember`), which the emitter's `Emitter::invocation`
  (`mojito-emit/src/calls.rs`) calls through, from the field's own place
  (`Emitter::placed_callee`) when its object has one, and the emitter's
  `Emitter::invocation` (`callables.rs`); it sets `CheckedOp::Compare::links`
  from `NodeFacts::compare_links`, which `Emitter::compare_chain` reads;
  `expression_node` sets a fresh-value op's `result` field, a
  `ResultConvention`, from `NodeFacts::{indirect_result,
  register_passable_result}` (`result_convention`; the first is
  `Checker::settle_passing`'s), which `CheckedOp::{result,
  with_result}` and the emitter's `Node::{result_convention,
  register_passable_result, unconverted_indirect_result}` read, and a
  call-shaped op's `selected` field, the `checked::CheckedCallee` it applies,
  from `NodeFacts::{overload_target, selected_call, generic_instantiation,
  method_instantiation, bound_instantiation, parameterized_method_call,
  instantiated_callable_contract, call_conventions, call_capture_accesses,
  raise_conversion, borrowed_arguments, view_result, interior_reference}`
  (`node_callee`), which `CheckedOp::{callee, callee_slot, with_callee}`,
  `ClosureLift`, and the emitter reads through
  `CheckedOp::{selected_call, callable_target, resolved_callable}`; a variant
  projection's interior goes on its op (`CheckedOp::with_projected_interior`,
  `VariantOp::Project::interior`), and a node's
  `NodeFacts::interior_invalidations`, less those an accessor pair's getter holds
  in its contract (`own_invalidations`), then its consumer's `ValueUse::written`,
  become its `EffectFacts::invalidations`, which the emitter's
  `Node::interior_invalidations` reads; the checker records either by
  `origins::EndedBy`, `origins/interior.rs`),
  `parameter_layout`, `takes_parameter_index`, `subscript_argument`, `lifted` and `Outermost`,
  `map_params`, and `Signatures`' `function`, `method`, `function_symbol`,
  `method_symbol`, and `fields`. `NodeMap`, `CheckedOp::map_operands`,
  `CheckedStmtOp::map_operands`, and `MatchPlan::map_operands`
  (`checked.rs`) place each op's operands for the seal. A sugar's `NodeFacts::spelled_construction` names its
  construction's node, which the seal seals in the sugar's place
  (`checked::spelled_construction`, unless an operation record the check made
  of the sugar later replaced it), and a spelled sugar the seal does not
  replace (`emitted::substituted`) is `Unsealed`; a `MatchPlan`'s anchor,
  commands, reads, and conditions are emitted slots the seal takes as they are
  (`Seal::case_program`). A statement's node is the one
  `Emitter::enter_statement` gives: the seal finds no node by span, and a
  statement no node holds (`EmittedNodes::MISSING`) or a body the check never
  entered (`Sealing::miss_body`) is `Unsealed`.
- `checker/node_facts.rs` owns the checker's access to its per-occurrence
  records through the emitter: `record_at` is the write path (the record,
  created if absent), `fact`/`has_fact` read one fact, and
  `clear_fact` takes one out without creating a record. A
  guard on the emitter is never held across a call that writes a fact.
- `checker/probe.rs` owns `Checker::probe`: it runs a speculative check and
  rolls back every store `define_marks!` lists, in three groups: the facts
  (`FactMarks`, the emitter's `EmitProbe` among them), the lifted functions
  (`LiftMarks`, which `demand.rs` and `statements.rs` also open alone to type an
  item again), and the other names a type may hold (`NameMarks`). It also puts
  back the enclosing `try`'s raise sites and the innermost region
  `raise_observation_frames` observes. `Checker::query` is the probe for a check
  that answers with a type or a parameter value: it undoes the facts and keeps
  the other two groups. `Checker::attempt`
  keeps what the check wrote when it succeeds. `candidates.rs`,
  `call_inference.rs`'s loop over an overload set, and `generics.rs`'s
  overloaded callable-value branch re-run the selected candidate outside the
  probe, and `indexing.rs`'s `slice_literal_binding` only asks.
- `checker/candidates.rs` owns `Checker::select_candidate`, which selects a
  method's or an initializer's overload: a struct's or a bound's method
  (`method_calls/resolution.rs`), a static (`statics.rs`,
  `type_receivers.rs`), and a construction (`declarations.rs`'s
  `infer_construction_ranked`). The site's judge types the call at one
  candidate and answers a `Rejection` when it does not serve. It also owns
  `rank_candidate` and `type_shared_arguments`, which the free-call loop uses.
- `checker/argument_memo.rs` owns `Checker::with_argument_memo`: while a
  construction's `__init__` overloads are ranked
  (`declarations.rs`'s `infer_construction_of`), `Checker::infer` types
  each expression once per compile-time, lifting, and literal-probe
  position (`memoized_infer`), as upstream emits each argument once. A
  probe forgets the entries typed under it (`roll_back_argument_memo`),
  since it undid their facts. Each candidate's construction of a sugar has an
  identity of its own (`Checker::derived_construction`), and so an entry of its
  own.
- `checker/member_object_memo.rs` owns `Checker::with_member_object`:
  while `constraints.rs`'s `build_ct` builds a member read, the first
  silent build of its object, per compile-time, lifting, literal-probe,
  and application-strictness position, is kept (`keep_member_object`)
  and read by every later reader (`built_member_object`), as upstream
  emits the object once. A probe forgets the objects built under it
  (`roll_back_member_objects`).
- `checker/comptime_validation.rs` owns the check of compile-time control flow
  in the one check (and which callables a compile-time call applies:
  `ListedCallable::applicable` admits `read`, `var`, and `ref` parameters of
  any type, and a call applies the contract its check bound, which marks the
  slot `contract_selection` wraps in `mojito.store_to_mem`), over every
  function body with its declaration's parameters symbolic:
  `check_comptime_condition` types a `comptime if` condition (a generic
  constraint, a concrete `conforms_to`, or a `Bool` value;
  `fold_closed_constraint` folds a closed one to its verdict and
  `reject_dynamic_condition` is the pin's rejection of a runtime local,
  `expect_evaluated_bool` of a raising call in a leaf the elaborator runs;
  `ComptimeTest` words each for `comptime if`, `comptime assert`, and a
  `comptime match` subject), `check_comptime_for` checks a loop body under its
  element type, `bind_template_comptime` binds a local `comptime` binding over
  the body's binders (at module scope, a constant's lifted initializer as
  `$comptime$<name>$module`, `binderless_comptime_expression` over
  `module_lifted_application`, which `statements.rs:check_module_block` also
  runs ahead of the first body after which the initializer types, through
  `predeclare_lifted_constant`), `check_comptime_assert` types a `comptime
  assert` (its condition through `check_comptime_condition` under
  `ComptimeTest::Assert`, which words the diagnostics, and its message through
  `check_assert_message`), and `conformance_arm_assumptions` collects what a
  condition's `conforms_to` atoms prove when it holds, or when it fails (under
  `not`, through `or`). `constraints.rs:assume_condition` opens the one
  assumption level a condition's knowledge occupies — its `Bool` parameter
  value (the `CompiledCondition` the condition check returns, `x and y` read as
  `x & y` by `branch_assumption`, upstream's `deShortCircuitCond`), those
  atoms, and the conjuncts of its residual proposition over the binders in
  scope (`condition_residual`) — for the rest of a `comptime assert`'s block,
  which `statements.rs:check_block` pops at the block's end; `assume_arm` opens
  it for an arm of a chain (`statements.rs:check_conditional`, a
  parameter-valued `IfExpr`, a `comptime match` case), adding what each earlier
  condition's failure proves (its negated `conforms_to` atoms and its
  residual's negation), as upstream's `buildBranchAssumption`. A `DType`- or
  width-keyed body is validated with its lane symbolic:
  `annotations::dtype_from_arg` and `type_resolution::simd_width` resolve a
  binder in scope (bare, or `Self.x` through `constraints::self_param_value`)
  to a `SimdDtypeSlot::Expr`/ `SimdWidthSlot::Expr` slot, `annotations::simd_of`
  builds the type through `lit::application::vector`, and the SIMD sites in
  `operators.rs`, `indexing.rs`, and `builtins.rs` record each lane fact as its
  slots, known or symbolic (a slice's mask in the method's form until an
  instance closes it). The same page owns a pack that is still a parameter:
  `pack_reference`/`type_pack_named` resolve it (scopes in
  `Checker::pack_params`, `annotations::pack_scope`; a struct's `comptime`
  member reads its own `Self.Ts.length`, `len(Self.Ts)`, and `Self.Ts[i]` in
  `constraints::fold_ct_expr`, and an application binds the pack's element list
  by binder, in `bind_declared` and in `generics::SolvedValues`). A type pack is the bundled `TypeList`
  (`stdlib/std/builtin/variadics.mojo`): `type_pack_type_list` is its visible
  binder's declared `TypeList[Tr, Ts.values]`
  (`comptime_validation::type_pack_declared`), whose `Trait` argument
  `type_pack_trait` reads as an instance binds it,
  `constraints.rs:type_list_member` reads its `length` and `values` through
  `struct_value_member` (from `type_member_value`, so `Ts.length` in any
  position), and `type_pack_element` applies its `__getitem_param__` through
  `associated_type_from_base`, which `pack_element_type` and `fold_ct_expr`'s
  `Self.Ts[i]` arm call. The member is a type template
  (`MemberTemplate::Type`), upstream's bracketed `#kgen.param_list.get` over a
  `SIMDLength` index (`mlir_bracket_attribute`), which
  `lower_parameterized_member` evaluates through `body_template` once
  `applied_type` names the `__mlir_attr` head no type, and
  `resolve_parameterized_member` binds an `Int` argument at the `SIMDLength`
  binder as `simd_length_argument` converts it (`simd_length_of_lanes`); its
  value is the dependent element (`ParamListGetAttr::get`, which reads a
  `SIMDLength` index at its lane count). A subscript of a construction in type
  position (`TypeList[Ts.values]()[i]`) is `Type::Value` (`mojito-ast`, built by
  `parse_type`'s construction arm in `parser/types.rs`) under an
  `IndexedProjection`, which the builder's `compile_time_struct_value`
  subscript arm (`build_ct_rest`) reads through
  `parameterized_assoc_application`, the explicit `.__getitem_param__[i]`
  spelling's own path; as a member body it reaches that arm through the type
  attempt every parameterized body takes
  (`constraints.rs:lower_parameterized_member`, `body_type`), and as a bracket
  argument the builder reads it (`denoted_type`). A selection from a list whose
  `Trait` is closed is typed by a `TraitType` (`domain::{is_type, erased}`;
  built by `list::select` and `ParamListGetAttr::get`): the `#kgen.param_list.get` arm of
  `mlir_bracket_attribute`, `type_list_read` over
  `Checker::typed_typelist_receiver` (its `Trait` argument, `type_list_trait`),
  and `infer_enum_payload_projection` produce it, and it is the dialect's
  `lit.trait`. A list of types is typed by its trait too: a type pack's
  declaration and `Checker::type_pack_reference` (`constraints.rs`), from a use
  of it, type its list alike, `domain::is_type_list` asks for any list of types,
  and `list::list_at` types a list of plain types by the slot it binds.
  `Checker::param_list_argument_error` (`type_resolution.rs`) words a raw-list
  argument a closed slot rejects. `denoted_typed_type` / `typed_denotation`
  keep it for `resolve_param_arg`, which judges such an argument by
  `check_trait_typed_argument` (`type_resolution.rs`). `opaque_element` is the
  element's bounded type-parameter view, as a handle (a `TraitType` selection's
  bounds are its trait; `capable_type` is a type in that view), and
  `restore_pack_elements` the way back,
  `infer_pack_element_construction` types an element's `Ts[i]()` and, over a
  symbolic pack, records `CheckedConstruction::Initializer` on the call's
  callee (`Checker::record_default_construction`, whose
  `default_initializer_witness` picks the first bound with a nullary `__init__`
  requirement, else `Defaultable`; `T(copy=x)` records
  `CheckedInitializer::copy`, `Copyable`'s `TraitDeclaration::copy_initializer`
  requirement), which `mojito-emit/src/calls.rs:initializer_witness_call`
  lowers as a receiverless `kgen.call_param` over the witness
  (`initializer_witness_call`; a reflected field type's `types[i]()` or `FT()`,
  typed by `checker/reflection.rs:construct_dependent`, records the same over
  the type expression) and `initializer_construction`
  (`mojito-dialect/src/construction.rs`, over the witness's closed type and the
  `Declarations` whose `witness` names a struct's (a `SIMD`'s among them)
  member for the requirement and `lifecycle_member` its `__copyinit__`, the
  copy the emitter writes, and also writes for a struct-named `S(copy=x)`, the
  call naming the struct over the one operand of its own type the fill passes
  positionally; which the elaborator's `Instantiation::construct_at` and
  `inline-parametric`'s `construct_initializers` both write by
  `transforms::initializers::construct`) decides as the element's default
  construction (`Tuple.__init__(out self)` builds through upstream's
  `init_with` initializer, whose
  `Pointer(to=self[i]).unsafe_write(init_with[i]())` follows the
  `lit.ownership.mark_initialized` statement
  `method_calls/mlir_op.rs:infer_mlir_op` records as
  `MlirOpKind::MarkInitialized`, which `mojito-emit/src/mlir_ops.rs` lowers as
  `lit.ownership_mark_initialized` and `check_lifetimes/moves.rs` defines in
  the place-tree flow `destructors/stores.rs` replays; the consuming members
  (`reverse`, `concat`, `consume_elements`) move each element out with
  `Pointer(to=self[i]).unsafe_take_pointee()` and end the storage with
  `lit.ownership.mark_destroyed`, `MlirOpKind::MarkDestroyed` lowered as
  `lit.ownership_mark_destroyed`, which `check_lifetimes/moves.rs` moves, drop
  liveness counts as the part's end, and `lower-lit` erases, so no backend sees
  it), `forwarded_pack`/`forwarded_pack_argument` recognize a spread of it as
  one call argument (its placement through `call.rs:bind_spreads`, a
  `SpreadBinding::Whole` or `Concatenated`, and `bind_spread`;
  `comptime_validation.rs`'s `forwarded_pack_arguments`, `unpacked_at`, and
  `bind_unpacked_pack`, which sends a concatenated unpack to
  `bind_unpacked_segment`, both checking through `check_unpacked_pack` and
  recording the spread's type and the binding its name reads through
  `record_unpacked`, and `concatenation_into_bound_pack` for an explicitly
  bound pack; `declarations.rs`'s `concatenated_packs` binds the pack to the
  `param_list.concat` of the segments, an unpack's list from `constraints.rs`'s
  `pack_list_reference`; `Emitter::concatenated_pack`
  (`mojito-emit/src/collectors.rs`) builds the pack over the segments
  `mojito_emit::collector_rules::Concatenation` reads off the bound pack type,
  each unpack's `_value` from `unpacked_pack_value`, typed by
  `variadic_list::variadic_pack_type` over the spread list;
  `lit.ref_pack_concat`, verified by `verify_ref_pack_concat`, which
  `lower_ref_packs` makes a `kgen.struct_concat`, verified by
  `verify_struct_concat` and expanded by the elaborator's
  `transforms::pack_spreads::expand_pack_spreads`) and
  `bind_forwarded_pack` binds it whole to a callee's pack collector (bounds,
  ownership, and the recorded `owned_packs`), at the overflow loops of
  `call_inference.rs:infer_generic_call`,
  `generics.rs:instantiate_method_generics`, and
  `method_calls/selection.rs:score_method_call`, `SolvedTypes::of_instance`
  (`checker/generics/replace.rs`) and `positional_pack_binding` bind a callee's
  pack at a use
  (`generics.rs:expand_bound_pack` for a spread such as `other: Self`, over
  `replace.rs:bind_packs`),
  `infer_unbound_pack_construction` types the private `__RuntimeTuple` over a
  spread of an unbound pack and `infer_validated_variadic_construction` a
  public `Tuple` (every other variadic struct, and every construction spreading
  a forwarded pack, is matched against its declared constructor by
  `declarations.rs:infer_construction`), `reject_mixed_spread` refuses
  `Tuple[Int, *Self.Ts]`, and `symbolic_verdict` turns a
  `TypeError::SymbolicBoundary` into that one body's no-verdict.
  `variadic_list::pack_spread` owns the spread convention.
- `checker/reflection.rs` owns `reflect[T]` under the checker, the one answerer
  above `native::mono`: no reflection is evaluated above the check.
  `eval_reflection` answers a query from the struct table for a registered
  struct whose fields have resolved (`StructInfo::fields_resolved`), a `SIMD`
  application included (its `_mlir_value`, as `reflected_fields` reads it for
  `field_ref`), through `kgen::param::type_value::reflection_value`
  (`mojito-dialect`, the one closed-subject policy, which the elaborator asks
  too), and as
  the class of its query (`kgen::param::type_value::{reflect, reflection_of,
  ReflectionQuery}`) for a subject
  still a parameter or a struct whose own member reads it while its fields
  resolve (any other read of such a struct fails, so a module constant binds in
  the declaration pass). It builds the node and asks the `Checker`, its
  evaluation context, whose answer is `Checker::reflection_answer`;
  `spells_reflection_handle` keeps a module handle
  (`comptime R = reflect[P]`) out of the type-alias path
  (`register_module_alias`) and binds a handle with a bad selection lazily
  (`bind_compile_time_only_value`); `infer_reflection` types a query read as a
  value (hooked at the top of `inference.rs:infer_impl`) and records its answer
  as `CheckedOp::ParamConstant` (`record_reflection_value`), which the emitter
  lowers as `Const::Param`; a type-name query (`name()`,
  `name[qualified_builtins=…]()`, `base_name()`, `ReflectionQuery::TypeName`)
  answers upstream's `#kgen.get_type_name` `!kgen.string`, spelled by
  `mojito_dialect::reflected_names::reflected_type_name` over each struct's declaring
  module path (`StructInfo::module`, from
  `mojito_module::module::declaring_module_path`; the emitter's
  `StructDeclaration::module` through `CheckedProgram::struct_modules`, which
  the elaborator reads off the struct's op), and `static_string_of` wraps it
  in the application of `StringSpan`'s `_kgen` initializer the elaborator
  applies, as upstream's method constructs its `StaticString`.
  `reflected_static_name` answers `_unqualified_type_name[T]()`
  (`call_inference.rs`) the same way, over `TypeNameForm::Unqualified`, and a
  `field_names()` element read is the same application over the element's
  `!kgen.string` (`reflected_name_at`); `eval_reflection_expr` serves `constraints.rs:fold_ct_expr`
  and `compile_dependent_ct_expr`, and `reflected_type_operand` (and
  `reflected_type_element`, the builder's `type_application_value` arm) resolve
  `types[i]`, `r.field_at[i].T`, and `r.field["x"].T` behind
  `comptime_type_operand`, `type_resolution.rs:emit_expr_type`, a type binder's
  bracket argument (`resolve_param_arg`, where the operand is an `AnyType`
  value a bound asking more rejects), `type_param_argument`, and a local alias
  of one (`bind_template_comptime`) to the dependent element (a `ParamListGetAttr` over
  the `field_types()` node, viewed through `opaque_element`).
  `infer_reflected_field_ref` types `field_ref[idx](s)` as upstream's static
  method returning `ref[s]` the field: the argument binds through
  `argument_reference_actual` (an rvalue lent immutably), the result is a
  reference result with the argument's origin and mutability, and beside it
  `NodeFacts::reflected_field` (`ReflectedFieldStep`) records the field's name
  once `reflected_fields` gives the subject's fields and the index is closed,
  else the index; the seal replaces the call by `CheckedOp::FieldRef { base,
  step }` (`Seal::shape_expression`). The emitter's `Node::field_ref` reads it,
  and `mojito-emit/src/calls.rs:reflected_place` projects the argument's place
  by `Proj::Field` or the symbolic `Proj::FieldAt`, which the elaborator closes
  per instance (`Specializer::close_index`, over
  `mono/evaluator.rs:position`). Type-level pack algebra lives beside
  it: `constraints.rs:typelist_receiver` reads the compiler-known `TypeList`
  vocabulary (roadmap R1182) over a pack, a `TypeList` construction (bound
  through `applied_type` as the bundled struct, or through a member alias such
  as `TypeList.of` with `member_type`, read at its `values` slot by
  `type_list_construction`), a `.reverse()`, and a `TypeList._concat[A.values,
  B.values]()` as a `TypeListReceiver` (`Derived` for a list computed from
  packs still open), `type_list_operand` gives the `ParamKey` a spread's
  operand denotes, and `comptime_validation.rs:type_list_element` its `[i]`.
  The lists are `ParamListTabulateAttr` and `ParamListConcatAttr` (each built
  by its `get`, and `list::{reverse, elements, type_list}`), and a value pack's
  list holding a residual is `ParamListAttr`
  (`list::value_list`); a spread of one is the sole argument of its
  struct type (`variadic_list::pack_spread`), which
  `type_resolution.rs:tuple_element_types` and
  `declarations.rs:spread_pack_values` build, `generics.rs:expand_solved_packs`
  closes at a call, and `native::mono`'s `close_type` closes per instance.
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
  and nothing keeps a copy by span. It infers, composes, and rewrites nothing:
  `ClosureLift` has lifted each statement's closures. The seal reads each node's
  facts off the node
  (a record encodes as the list of the facts it holds). A declaration is its
  statement node, holding its binding and that binding's type, with a
  `def`'s function type its site's (`CheckedProgram::function_type`); a
  `def`'s explicit captures are its op's (`CheckedDef::captures`). The seal runs once per
  program: a package unit's
  tables are the program's subtree (`CheckedTables::extract`, with
  `StructShell` for a member's struct and the `NodeMap` that
  `CheckedOp::map_operands`/`CheckedStmtOp::map_operands` renumber
  operands through, in build order).
- `fact_store.rs` owns `FactMap`, `FactSet`, and `FactLog`: a `HashMap`,
  `HashSet`, or growing list read through `Deref`, and `ProbeMark` with
  `open_probe`/`roll_back`, which journal every write while a probe is open
  and undo it (a list is cut back to its length). Every checker fact store is one, and the emitter
  (`checker/emit.rs`), which holds the occurrence records on nodes,
  journals the same way (its pending records are a `FactMap`), so
  `checker/probe.rs` can undo what an overload candidate wrote.
- Whether a value owes explicit destruction is asked by `check-lifetimes` alone
  (`TypeDeclInfo::destructor_for_type`, upstream's `getDestructorForType`), which
  reports every abandoned value (`check_lifetimes/abandoned.rs`), off the deaths and
  faults its destructor insertion finds (`destructors::faults`), a value a store
  replaces among them. A `^` source is judged where
  the transfer is inferred by upstream's ordered `emitTransfer` rule
  (`places.rs`'s `transfer_verdict`, returning `mojito-checked`'s
  `TransferVerdict`; its rejections are `TypeError::ParameterTransfer`,
  `UntrackedTransfer`, `ImmutableTransfer`, and `IndirectTransfer`, the last
  naming a capture `scopes.rs`'s `capture_kind` reports held by reference). The
  verdict is the transfer node's `transfer_verdict` fact, which the seal makes
  the `verdict` field of `CheckedOp::Transfer` (`None` for a `^` bound to a
  read parameter, `TransferVerdict::Destroy` for an explicit destructor's
  receiver, `ValueUse::destroyed`, whose place the emitter's
  `Emitter::load_receiver` hands the call); the emitter's
  `Node::transfer_verdict` reads it, so `transfer` (`mojito-emit/src/exprs.rs`)
  and `eval` (`calls.rs`) copy a `TrivialCopy` source rather than move it.
- `AstType::is_symbolic` and `kgen::utils::is_parametric` answer whether a type
  still mentions something only an instantiation can resolve.
  `mojito-vm`'s abstract-call adapters use it where `vm_type_is_symbolic` used
  to, and `type_value::type_shape` folds a type it answers no of to a
  constant. A generic function or generator type binds the parameters it
  declares wherever its own type names them, a bound, a default, or a
  constraint among them (`kgen::utils::has_free_binders`), so `def[T](T) -> T`
  is closed and a concrete type argument (`OptionalReg[G]`).
- `rebind[Dest](value)` is the pin's two library overloads in
  `stdlib/std/builtin/rebind.mojo` (a name `stdlib/std/prelude.mojo` imports):
  an `@always_inline("builtin")` by-value one over `TrivialRegisterPassable`
  types, returning ``__mlir_op.`kgen.rebind`[_type=DestType](src)``, and an
  `@inline(.nodebug)` `ref[src]` one over `AnyType`, which rebinds the
  `!lit.ref` (`__get_mvalue_as_litref`). Ordinary overload resolution picks
  one, and the first `inline-parametric` run splices it. Its result is an
  assignment target only through the `ref` overload: a by-value call result is
  "expression must be mutable" (`TypeError::ImmutableExpression`, from
  `check_place_impl` in `checker/indexing.rs`; the in-place form is
  `ImmutableInPlaceExpression`, and a `mut self` call on it is the pin's
  "invalid use of mutating method on rvalue", `check_mutated_receiver`). The
  by-value body is `infer_kgen_rebind_op` (`checker/method_calls/mlir_op.rs`),
  recorded as `MlirOpKind::Rebind` and lowered by `Emitter::rebind_op` to
  `kgen.rebind`; as a compile-time expression it folds to `ParamOp::Rebind`
  (`builtin_fold.rs`'s `kgen_rebind_op`). A list it retypes
  (`VariadicPack._kgen_element_types`) is its operand's types:
  `list::rebound_list` is the rule `list::elements` and each list class's `get`
  and `Checker::param_list_tuple` read it by.
- `checker/rebind.rs` owns the refinement rebinds
  (`maybeEmitRefinementRebind`): `use_ty` (from `infer` for a name, field,
  call, method call, invoke, or subscript) retypes a use of a conditional type
  to the arm the scope's assumptions select (`refined_use`), recording a
  `RebindAssertion` (`record_rebind`), and a conversion to a conditional type
  through its selected arm (`checker.rs`'s `record_refined_conversion`, from
  `record_implicit_conversion` and `record_constructor_conversion`, with
  `value_coerces`'s `refined_conversion` the predicate, upstream's
  `canZeroCostConvertImpl`) records the rebind from the arm back
  (`record_conversion_rebind`, upstream's `emitZeroCostConvert`). The seal
  makes each assertion an `ImplicitOp::Rebind` node wrapping the use. The
  emitter reads a rebound operand through `Emitter::rebound_value`
  (`kgen.rebind`) or `Emitter::rebound_operand` (a `Proj::Rebind` step, which a
  rebound reference result's materialized place takes too,
  `reference_result_place`), both in `mojito-emit/src/exprs.rs`; every pass
  above the elaborator reads a place through `Place::steps` or
  `is_whole_root` (`mojito-dialect/src/place.rs`), which see through the step.
- The elaborator's `mojito_dialect::transforms::rebinds::discharge_rebinds`
  judges and erases every `kgen.rebind` per instance, each pair of types judged
  by `Specializer::rebind_types_agree` (`mono/rebind.rs`), as LLVM translation
  sees both types. `lower-memory` lowers a place step before the elaborator to
  a `kgen.rebind` of its `!kgen.pointer` (`lower_lit_types/places.rs`'s
  `rebind_address`), judged by the pointees (`rebound_types`), as is a value
  rebind of two references, by their referents, which the pass bitcasts where
  `LowerLIT` types them apart. A chain's root takes the type its rebinds read
  it at when rebinds alone read it, all at one type (`cse` may merge two packs'
  identical `kgen.struct_create`s), and a root a `kgen.struct_create` defines
  then passes each element reference as its `!kgen.pointer`, as `LowerLIT`
  lowers `lit.ref.pack.create`. No verifier rule judges a rebind above the
  elaborator, so a closed mismatch an `@always_inline` splice brings into a
  concrete caller fails that instance, as at the pin. The parser admits the
  call as an assignment and augmented-assignment target (`parser/stmts.rs`).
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
  declared `unsafe_take_pointee` body, which needs no admission.
  An owned argument is `ConsumeKind::Forward` (`checker/traits.rs`): a
  transfer into it runs no move and needs no `Movable`.
- `checker/constraints.rs` owns compile-time evaluation and generic-constraint
  compilation/evaluation. `compile_where_clause` compiles a clause, binding an
  operand that names a binder of an open scope; `in_param_scope` opens a
  declaration's binders, under which a struct's header conditions
  (`compile_condition`, once at its shell, stored compiled on `StructInfo` as a
  `HeaderCondition`, a condition naming a later trait or alias retried by
  `compile_pending_header_conditions`) and a predicate alias's body compile;
  `member_clauses` compiles a parameterized `comptime` member's clauses with
  its own binders open (`rebind_slots`, `checker/traits_support.rs`, restating
  a trait requirement's over a witness's); a pack receiver is its binder, read
  where the condition is emitted (`typelist_receiver` through
  `binder_in_scope`, `compile_declaration_proposition` through the
  declaration's pack list), and a bare enclosing-struct parameter is the
  builder's `UnqualifiedStructParam`; `Checker::conformance_availability`
  (`checker/traits.rs`) reads a stored header condition as the availability of
  a default wrapper (`DefaultWrapper::gate`) or a synthesized member
  (`MethodProvenance::SynthesizedDefault`, `Checker::method_gate`), and
  `method_clauses` compiles a method's own clauses once, at its signature; and
  `ConstraintEnvironment` is the identity-keyed argument environment every
  verdict reads. Its evaluators resolve names and delegate operator semantics
  to `kgen::param::scalar`; `compile_dependent_ct_expr` is the one builder of a
  compile-time expression (`build_ct`, its names through `build_ct_name` and
  `module_constant_entry`), and `fold_ct_expr` hands out its folded
  `ParamKey`, as upstream's sema hands out the attribute: build, then
  `kgen::parameter_evaluator::folded`, recording member reads and type
  applications at their spans (`Recording`). `Checker::get_and_fold` asks the
  check's declarations of a query as it is built, upstream's `getAndFold`. A
  caller that needs a closed value's kind reads `ParamKey::value`, and a type
  through `kgen::param::type_value::as_type`; a `PayloadTyArg::Val` holds the key
  itself. `Checker::callable_application` builds the application of a callable,
  upstream's `#pop.apply`, and a fact holds the key itself
  (`ast_type::TableParam`). A tuple or list display is its
  literal constructor's application (`display_application`,
  `checker/comptime_validation.rs`, at its contextual type or its natural one,
  then the slot's `@implicit` conversion) through `literal_application`, which selects the literal constructor
  (`literal_constructor`, `collector_constructor`) and binds a refined literal
  initializer's own parameters (`Array`'s `__literal_size__`) where its `out
  self` meets the display's type (`Checker::refined_self_binding`,
  `checker/inference.rs`). A run-time list display is its literal constructor's
  spelled call, whose `__list_literal__` marker binds that `__literal_size__`
  to the element count in `solve_refined_construction`
  (`checker/declarations.rs`). A module display constant is its lifted
  application at the initializer's own type (`module_lifted_application`), the
  `Array` its literal constructor builds, and each element, a construction
  included, is its own application: the checker freezes no construction to
  a struct constant. A type operand has that one reader too:
  `type_operand_expression` is the builder filtered to a type (`None` for a
  value), `denoted_type` the same filter with upstream's `emitType` rejection
  ("expected a type"), which reads a type parameter's value-spelled bracket
  argument (`resolve_param_arg`), a collection's type argument, and a `Named`
  annotation whose head names a compile-time value (`value_headed_type`,
  `type_resolution.rs`), and `type_of_operand` is the magic function `type_of`
  that both the builder and `Type::TypeOf` reach, typing its operand inside a
  probe; a compile-time struct value's subscript is its `__getitem_param__`
  (`build_ct_rest`, through `compile_time_struct_value`),
  `comptime_type_operand` (`comptime_validation.rs`) and `constraint_operand`
  adapt it (a bare name is the builder's reading or its error, which
  `check_ct_bool` routes to an evaluated leaf when it is `NotComptime`), and
  `infer_type_comparison` (hooked at the top of `inference.rs:infer_impl`)
  types a type comparison read as a value as a `Bool` and records its parameter
  expression as `CheckedOp::ParamConstant`, which the emitter's `constant`
  lowers as `Const::Param`; `reject_type_parameter_comparison` is its one
  diagnostic for ordering a type or comparing one with a value. A type
  comparison decides by `order::same_template` (a monomorphized instance is its
  template's spelling), in `kgen::param::scalar::fold_infix` and
  in mono's `constraint_holds`.
  `value_parameter_in_scope`/`push_param_scope` resolve a bare value parameter
  to its owned reference (the open scopes are the interior
  `Checker::param_scopes`, a `ParamScopes` of type, value, and pack levels that
  `push_param_scope`/`pop_param_scope` move together, so an annotation resolved
  through `&self` opens a list it spells) (`annotations.rs`:
  `Checker::method_binder_owner`, which reads the symbol the check recorded for
  an overloaded method, `value_parameter`, `params_as_args` over
  `DeclaredParam::own_argument`). A registered `MethodSig::overload` is that
  symbol's qualifier, the one a method-call record selects.
  `constraint_verdict`/`constraint_proposition` are the three-valued evaluator
  (an unknown conformance stays its `TypeConformsToTraitAttr` over
  `conformance_subject`, an archetype's unknown triviality its
  `TypeIsTrivialAttr`), whose answer is a
  `mojito_dialect::kgen::constraint::Verdict`. That module holds the algebra
  of a clause (`condition_and_message`, `conforms`, `canonical`,
  `map_operands`, and what a `PayloadOperand` names).
  `Checker::assumptions` is the one per-scope store of what
  enclosing scopes know (`push_assumptions`/`pop_assumptions`, filled by
  `declared_propositions`/`method_propositions` and the conformance atoms
  `guaranteed_facts` reads off a `where` clause), `assumptions_prove` its
  proof (`entailed_by`, upstream's function of that name: canonical identity
  of the leaves, through conjunctions, disjunctions, and negations), `implied` its three-valued reading (upstream's
  `isPropositionImplied`, a disproof proving the negation),
  `select_conditional_arm` the arm it selects of a conditional type (upstream's
  `selectCondTypeArm`, through nested conditionals), and
  `eval_generic_constraint` its `is_proven()` projection.
  `compile_where_clause` retains an optional source diagnostic around the
  semantic constraint compiled by `compile_generic_constraint`, which rejects a
  type compared with a value (`reject_type_parameter_comparison`) and leaves a
  comparison of struct values (`struct_valued_operand`) to its operator method;
  declarations compile one constraint per trailing `where` clause.
  `lower_parameterized_member` lowers the symbolic type template shared by
  parameterized associated members and generic comptime aliases, evaluating
  every body under its binders and keeping a type result, as upstream does; a
  value result is `MemberBodyError::NotAType`, and `check_struct_member` and
  `check_generic_comptime_alias` then lower the body as a value, reporting the
  type attempt's failure when the body evaluated to neither
  (`MemberTemplate::Type`, keeping the member's classified argument binders,
  which `type_resolution.rs:resolve_parameterized_member` binds by identity
  through `generics::Solutions`, and its whole declared list,
  `declared`, open while the body lowers, so an origin's `mut=` reads the
  member's own binder, which `resolve_parameterized_member` binds from the
  origin it supplies; `ParameterizedMember::checked_fact` lists every
  parameter, those binders included, and keeps their reads). An abstract base's
  application (`C.IteratorType[o]`) is the whole list
  `type_resolution.rs:member_application_arguments` builds, each `mut=`
  argument its governed origin's `origin_mutability_slot`, and
  `resolve_parameterized_member` takes no other arity. A member application
  read through a type (`S[Int].Of[Bool]`) is a bracket over a member in type
  position (the bracket node `parser/suffix.rs:parse_bracket_suffix` builds),
  which `type_resolution.rs:member_application` binds through
  `resolve_use_params`, and a subscript of the member in an expression (the
  ordinary bracket node `parser/suffix.rs:parse_bracket_suffix` builds, whose
  base `constraints.rs:spells_member_root` reads as a member read's base); the
  builder's member-type arm (`constraints.rs:spells_member_base`) reads that
  member through `member_type` on its base expression, and
  `ast::subscript_param_args` reads a type-valued index as a type argument. A
  bare parameterized struct as a member's base (`S.n`, `S.Of[Bool]`) is its
  generator, `type_resolution.rs:unbound_generator` (the struct at its own
  binders, no default filled), read by `member_base` and
  `constraints.rs:member_subject`; `reject_unbound_dependence` rejects a read
  naming one of those binders with the pin's "cannot access comptime member ...
  with unbound parameter" (`TypeError::UnboundParameterMember`).
  `lower_parametric_value` lowers a value body to its template
  (`MemberTemplate::Value`, `AliasBody::Value` in `checker.rs`), and
  `apply_parametric_value` binds an application through
  `resolve_partial_use_params` (`declarations.rs`, over
  `call::bracket_unbound_slots` and the shared `bind_bracket_params`): a list
  leaving slots unbound (`Add[10, _]`) binds the template's generator partially
  through `bind_generator`, as `generator_application_of` and
  `generator_application` do. `parametric_value_application` recognizes every
  application shape (`subscript_param_args` reads the brackets) and dispatches
  to `value_alias_application` or `parameterized_member_application` (a
  value-bodied member, whose `where` clauses `validate_member_availability`
  checks, or a type-bodied one applied through `member_application`, the
  annotation path's reader, so `Self.Get[0]` in a later member or a method
  reads as `var x: Self.Get[0]` does), else to `generator_application_of`,
  which binds the brackets against a generator value's type (`g[4]` over
  `comptime g = T.get`, `G[3]` over a `__generator_type` parameter, `f[4]` over
  a generic callable parameter `f: def[n: Int]() thin -> Int`, whose type
  `AstType::generic_func` reads as a generator over its own whole declared list)
  into `generator::bind_params`, which folds a bound function's symbol to
  its specialization's `FuncSymbolAttr` once the instance binds the
  parameter. `resolve_partial_use_params` returns its arguments over the whole
  declared list (`declared_partial_arguments`): an origin argument binds its
  binder's slot as an `Origin` struct value (`value::origin_value`, typed by
  `DeclaredParam::origin_argument_type`), its `mut=` binder takes the
  mutability that origin decides, and `bind_params` substitutes the bound
  origins into a function generator's result and
  a constant generator's type body (`ParameterEvaluator::set_origin_binding`), a
  struct member's value read at an instance takes the instance's origin
  arguments in place of the struct's own binders
  (`DeclaredParams::origin_bindings`, in `struct_member_at`, `struct_member_generator`,
  and `parameterized_member_application`), so `base_origin.
  _get_owned_interior[name]` names `base_origin`, which `member_subject` types
  at the binder (`origin_binder_subject`), and binds a
  type pack's list binder as the `RuntimePack` a spread of it (`Tuple[*Ts]`)
  expands to; the elaborator answers a member
  application's origin argument as an erased `PayloadTyArg::Origin`
  (`native/mono/symbolic.rs`). A generic alias, a struct's value member, and a
  trait's value requirement classify the whole list (`classify_param_list`). A
  generic function value's symbol binds its callee's whole list too
  (`Checker::declared_symbol_arguments`, `generics.rs`), which
  `Specializer::function_value_instance` binds, keying the instance by its
  `mut=` binders as a call's is. A parameterized declaration read unapplied is
  the generator it declares: `alias_generator` (a value or predicate alias, the
  latter's `Bool` body `ComptimeAlias::predicate_value`),
  `struct_member_generator` (a struct's member, type- or value-bodied, through
  `ParameterizedMember::generator_view`, over the member's whole declared list
  at the struct's arguments, symbolic or not; the builder's type-member-read arm leaves such
  an unapplied read to it, `reads_type_member_generator`), and
  `type_member_value` (a bound's requirement, a `GetWitnessAttr` typed by a
  `GeneratorType`); `bind_template_comptime` binds a local or module `comptime`
  of one as a compile-time-only value. A `__generator_type` annotation resolves
  in `type_resolution.rs: generator_type` (`GeneratorType`), its list classified
  by `classify_param_list` and opened over its result; a function type with its
  own `def[...]` list spelled inline resolves in `inline_callable_type`, which
  opens the list through `declarations.rs: lower_anonymous_callable_type` under
  an owner keyed by `Checker::inline_callable_depth`, and every signature lowers
  through `function_signature_type`; a parameter typed by one (or by an alias of
  one, `declarations.rs: generator_type_alias`) takes its argument through
  `resolve_generator_param_arg`, which checks `AstType::generator_converts` and
  converts a literal body (`converted_generator`); `compile_dependent_ct_expr`,
  `fold_ct_expr`, and `indexing.rs`'s `read_parametric_value` (a runtime read,
  recorded as `CheckedOp::ParamConstant`) all consult it. Predicate aliases
  live here too: `compile_predicate_alias_body` lowers a Bool body, and
  `predicate_alias_application`/`apply_predicate_alias` recognize and inline an
  application (shared by constraint compilation and `traits.rs`'s raw
  conformance-condition evaluator); a generic alias and a struct's
  parameterized value member are the check's alone, a runtime position read
  through `read_parametric_value`. The `TypeList` vocabulary is the check's
  too: `compile_typelist_proposition`/`typelist_receiver` lower the constraint
  forms (`PackPredicate`/`PackContains`/`PackLength` in `types.rs`). A run-time
  `len` of a type pack or of a `TypeList` binding is the library `len` over the
  spelled `TypeList` value. A construction through a struct's parameterized
  type member (`ParameterList.of[4, 5]()`, `S[Int].Of[Bool](3, 4)`, or a local
  alias of one) is the construction of the type the member names
  (`Checker::infer_type_member_construction`, `checker/initializer_list.rs`), a
  struct over a raw list spelling each parameter by keyword as a read off the
  applied member (`raw_list_spelling`), since a closed raw list has no source
  spelling. A construction through a type alias of the enclosing struct
  (`Self._Mask(mlir_value=v)`) calls the alias's recorded spelling
  (`Checker::infer_self_alias_construction`,
  `StructInfo::associated_spellings`), and a `SIMD`'s member alias resolves
  through `Checker::declared_associated_type` (`checker/type_resolution.rs`),
  as a struct's does.
- `checker/operators.rs` and `checker/iteration.rs` own operator/SIMD inference
  and iterator-protocol selection respectively. `iteration.rs` accepts only a
  `StopIteration`-raising `__next__` (upstream's `__has_next__` rejection for a
  nonraising one) and records the protocol at the loop
  (`NodeFacts::iteration_protocols`, a comprehension's one per `for` clause in
  order), which the seal makes the loop's own field
  (`CheckedStmtOp::For::protocol`, a comprehension clause's
  `CheckedComprehensionClause::For::protocol`), as upstream's `emitForStmt`
  calls what it selected. It records `IterationProtocol::source_retained`,
  which the emitter (`Emitter::open_for` and
  `mojito-emit/src/iteration.rs`) reads to decide whether
  a loop keeps its source alive and loaned, and `IterationProtocol::prepare`,
  the one `__iter__` the loop calls (an `__iter__` whose result is no iterator
  is rejected, as at the pin), and `prepare_raises`, the error type of a
  raising one, which the emitter's `Emitter::get_iter`
  (`mojito-emit/src/iteration.rs`) emits as an ordinary `mojito.call_method`,
  with its error region when it raises, as upstream's `emitForStmt` calls
  `__iter__`; every protocol names one. A transfer (`for var v in xs^`) of a
  type declaring no `__iter__(var self)` is iterated through its borrowed one
  (`loop_site_protocol`), and a checker without the linked library rejects
  iterating an abstract collection (`iteration_protocol`). Each trip's raising
  `__next__` is `Emitter::next_element` (`mojito-emit/src/iteration.rs`): a raising `mojito.call_method` on the iterator slot
  and its error region, inside the `try` whose handler leaves the loop, which
  `Emitter::open_for` builds for a statement and a comprehension's clause alike.
  It also records `IterationProtocol::iterator_ty`,
  the `__iter__` result those two sites type a split iterator slot with (every
  iterable with an `__iter__` step splits; an owned one's source is moved into
  the call's owned receiver): a conformer's from `struct_iteration_protocol`,
  which instantiates `__iter__` and `__next__` as ordinary calls are
  (`substitute_at`) and binds `__iter__`'s `origin_of(self)` to the
  named source (`rebase_self_struct_result`) before `__next__` is instantiated
  on it, so `attach_borrowed_iteration_origin` loans the place the yielded
  reference names; a bounded parameter's from its bound's own `__iter__`
  (`generic_iterator_ty`), its `origin_of(self)` resolved to the named source
  by `resolve_iterator_origin`. A homogeneous collector is the bundled
  `VariadicList` (`mojito_dialect::variadic_list::variadic_collector_type`, which the
  checker's body bindings and the emitter's `body_parameter_ty` share, and
  which types a heterogeneous `read` collector as a `VariadicPack`, either's
  origin the one the callee declares for it,
  `DeclaredParams::collector_origin`, named by `ast::collector_origin_name`;
  its field is
  upstream's `Span` of element pointers, which the list's `@implicit`
  constructor builds from the array every call builds through
  `Emitter::construct_list`), so a loop over one, a transfer of one included,
  is a nominal loop. Both of the emitter's loop sites normalize through
  `Emitter::get_iter`.
- `checker/calls.rs` adapts neutral call matching to `TypeError` and validates
  checker-only signature rules.
- `checker/places.rs` owns call-site place classification and alias rejection,
  and how a selected call's read
  parameters bind their arguments (`record_argument_borrows`: the borrowable
  place reads and the owned temporaries the caller destroys after the call,
  `read_temporary_arguments`; the arguments a read `*args` collector gathers
  bind the same way, a collector's positions and convention spelled `Gathered`
  by `Gathered::of_convention` over the callee type's
  `CallShape::variadic_convention`, `MethodCallResolution::gathered_arguments`,
  and `ConstructorBinding::of_signature`; a call that records no contract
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
  specialization. `bracket_callable` answers a bracket over a name that denotes
  a declared function or a compile-time callable parameter (upstream's overload
  set), never a runtime local holding a function value, which `infer`'s
  `Index`/`MultiIndex` arms and `infer_with_expected` bind in place
  (`bind_bracket_callable`, recording the specialization at the bracket itself,
  as upstream binds a `SubscriptNode` over an overload set;
  `infer_with_expected` and `callable_value_symbol` leave a compile-time
  binder's bracket to `generator_application_of`) and its `Invoke` arm spells
  as the `Call` it checks, all through `infer_specialized_callable_value`, which
  records what `selected_callable_value` answers (a callable parameter's argument
  asks that alone, `callable_value_symbol`), over
  a `CallableValueSource`: a binding, or a method read through its struct (an
  initializer's value returns its `out self` struct, a `@fieldwise_init`
  struct's is `fieldwise_initializer_sig`, and an instance method's takes its
  receiver first, `method_value_ty`'s `with_receiver_parameter`), which
  `type_receivers.rs`'s `infer_static_method_value` routes there from
  `infer_member`, `infer`'s bracket arm (`static_method_bracket`, over
  `Expr::bracket_operands`), and `infer_with_expected`, and which the emitter's
  `core` lowers to the same function constant through `callable_constant`; a
  generic function's value records its bound arguments as
  `GenericInstantiation`, which the emitter lowers to `Const::FunctionInstance`
  and `native::mono`'s `Specializer::function_value_instance` names as the
  instance. A parametric struct's static is read at the instance its receiver
  spells (`static_value_receiver`, over `statics.rs`'s
  `static_receiver_arguments`, `Self`'s own binders, or a generic alias
  application's instance, a `SIMD` one included), which the check records as
  the receiver's type and `callable_constant` carries as
  `Const::FunctionInstance::receiver` for `function_value_instance` to bind
  through `bind_static_receiver`; a bare parametric struct's static is rejected
  as an unbound parametric function, as at the pin. A call through an
  initializer's value constructs: the elaborator's devirtualized call binds its
  destination as the receiver, the VM's `kgen.call_indirect` (`VmBackend::indirect`)
  binds fresh `out self` storage, and Pliron's `invoke` thunk passes its
  out-pointer or scalar slot (`ThunkReceiver`, `lower/support.rs`). A call
  through an instance method's value passes the receiver as its first argument:
  the elaborator keeps it indirect, `call_defaults.rs`'s `Site` binds the rest
  of the declaration's slots past it, and the VM's `VmBackend::indirect` binds
  it as the first operand; `solve_value_args` solves value binders from
  argument types, a vector's width slot as a struct value argument: a
  `SIMDLength` binder binds to the actual's length (`domain::length_constant` of
  a known width), and an `Int` binder is solved by `solve_applied_args` from the
  `SIMDLength.__init__(Int)` construction that spelled the actual's width,
  never from a known width or an unspelled length (the elaborator binds both
  from the call's record alone, `mono/infer.rs`), and a `!kgen.simd` storage
  pattern solves a slot only where the actual's slot is still a binder, as the
  pin's unifier does (`solve_simd_slot_values`); `substitute_variadic_at` types
  a member's struct-pack collector (`*b: *Self.Ts`) at a receiver as the
  runtime pack of its elements, a forwarded caller pack retyped with the struct
  pack's bounds. `solving_argument_ty` types an argument before its callee's
  binders are solved: a display, initializer list, or leading-dot chain against
  a parameter type naming none of the callee's binders is checked against it; a
  display against `List[K]`/`Set[T]`/`Dict[K, V]` takes its open element binder
  from its own elements, the bracket bindings
  (`declarations.rs:explicit_type_args`) substituted first, each resolved
  argument kept for the call's binder (`resolve_explicit_use_params`), which
  reads it back rather than resolving it again; every generic call path then
  checks each argument against its solved parameter with `infer_with_expected`,
  last, so a display records that collection.
- `checker/declarations.rs` owns parameter classification and method/function
  signature and body checking.
- `checker/function_symbol.rs` holds a function read as a compile-time value,
  its symbol and the arguments its bracket bound, over `PayloadTyArg`s
  (`FunctionSymbol`, upstream's `#kgen.func.symbol`). The attribute of one is
  a `FuncSymbolAttr`, which `FunctionSymbol::{of_constant, constant}`
  read and make.
- `checker/annotations.rs` resolves AST annotations into `AstType`s.
- `checker/builtins.rs` owns built-in typing/coercion rules and the
  dtype-inferred scalar `range` family (`infer_scalar_range`). `len`,
  `range`, `abs`, `min`, `max`, and `input` are library functions only:
  with no binding the name is undefined, as at the pin.

### The Emitter

`crates/mojito-emit/src/`, upstream's `IREmitter`: a unit of the checked
program to `kgen.generator` ops. `src/emission.rs` is the driver's side of it
(`emit_declared_program`, for a program checked without an emitter, and
`emit_package_unit`), and `mojito-checker`'s `checker/emission.rs` the check's.

- `program.rs` emits a program into one module, a body at a time, or a statement at a
  time for the check (`ProgramEmitter::{open, start, take, enter_def, close_def, run}`, `EmittedProgram`); `emitter.rs` owns a body between two steps
  (`OpenBody`, `OpenUnit`) and the `Emitter` of one, the block builder
  (`define`, `enter_block`, `in_region`), a body's frame, slots and `ref` bindings,
  and the refusals (`EmitError`); `suites.rs` owns the steps and the stack of
  open compound statements, an open nested `def` among them (`OpenSuites::step_of`,
  `closures::OpenClosure`). `ProgramEmitter::close_def` tells the module again of what an
  open `def` declared (`GeneratorModule::redeclare`) and has its functions read it
  (`Redeclared`).
- `values.rs` owns what emitting an expression gives, upstream's `IRValues.h`:
  `AnyValue` over its classes (`PValue`, `SRValue`, `MRValue`, `SBValue`,
  `MBValue`, `MBPValue`, `MLValue`), the `Operand` pairing one with its
  expression, and the load of each (`emit_load`, `emit_pvalue`).
- `exprs.rs` dispatches on a node's op (`emit_expr`, `emitted_value`), applies
  the implicit operations around it (`apply_use`), and owns names, constants,
  member reads, and transfers. `Emitter::{value, operand}` load what it gives.
  `stmts.rs` owns statements,
  bindings, stores into places, raises, and terminators; `control_flow.rs`,
  `try_stmt.rs`, `patterns.rs`, and `comptime_flow.rs` what opens, enters, and
  closes each compound one; `destructuring.rs`, `iteration.rs`,
  `comprehensions.rs`, and `walruses.rs` their constructs.
- `arguments.rs` owns a call's operands in three phases (`write_arguments`,
  `convert_arguments`, `load_arguments` over `Argument`), an accessor's
  (`accessor_operands`), and what a collector takes of each (`element`),
  `arguments/held.rs` the indexes two accessors share (`SharedIndex`), and
  `receivers.rs` the
  receiver among them (`write_receiver`, `convert_receiver`, `load_receiver` over
  `Receiver`).
- `calls.rs` owns direct calls: result storage (`result_storage`), the error region (`raise_edge`), and the
  invalidations a call makes, placed right after its op (`CallInvalidation`,
  `call_boundary`, `invalidate_after_call`). `methods.rs` owns method, operator,
  witness, and `__bool__` calls; `callables.rs` a
  function value's; `subscripts.rs` accessor calls; `stores.rs` augmented
  assignments and subscript stores; `defaults.rs`, `collectors.rs`, and
  `keyword_collectors.rs` the operands a call leaves out or gathers.
- `places.rs`, `references.rs`, and `loans.rs` own a node's place, the
  reference it yields, and the loans a binding or a result takes;
  `dlvalues.rs` the lvalues an accessor pair loads and stores, and
  `pair_reads.rs` the ones it only loads.
- `conversions.rs` owns conversions, materialized temporaries, and
  literals; `operators.rs` prefix and infix operators and conditional
  expressions; `short_circuits.rs` `and` and `or`; `comparison_chains.rs` chained
  comparisons; `mlir_ops.rs`, `variant_ops.rs`,
  and `address_ops.rs` the `__mlir_op`, `Variant`, and address builtins.
- `closures.rs`, `closure_storage.rs`, and `storage_members.rs` own nested
  functions, their storage structs, and those structs' members;
  `synthesized.rs` a struct's synthesized members; `thunks.rs` the
  functions lifted for defaults and compile-time expressions.

### The rules the emitter and the passes read

- A pointer's loans (`aggregate_loans`) are its
  origin and only keep owners alive; its dereferences are calls of the
  declared `Pointer.__getitem__`s.
- `mojito_dialect::callable_contract` owns the contract a call of a generic
  callable value binds: `instantiate_generic_callable_contract`, which binds the
  contract's parameters by identity in a `ParameterEvaluator` and which the
  ops' verifier derives again to check a call, and `applied_callable_contract`,
  which `call_instantiation` (`mojito-emit/src/callables.rs`) reads for
  a call whose contract the check did not record.
- `mojito_emit::closure_analysis` owns the analysis of a body's closures
  (`NestedNode`, `NestedInfo`, `NestedCapture`, `ClosureStorage`,
  `analyze_node`, `register`, `inherited_registry`, `capture_parameters`,
  `storage_parameter`, `shadowed_captures`, `nested_callable_ty`), which
  the declaration pass and the walk of a body both read, and the captures of an
  open body (`BodyCapture`), after the entries of upstream's `captureValues`.
  `mojito_emit::storage_binders::StorageReplacement` owns the move of a storage's
  enclosing binders to its own, as the policy (`Replacement`) of the dialects'
  replacer: the declaration pass applies it to what is declared under a storage
  (`declare::nested`'s `own_storage_binders`, over a list and a clause too,
  `StorageReplacement::{list, constraint}`), and `Emitter::own_storage_binders`
  to the bodies (`attr_type_replacer::replace_generator`), where
  `StorageReplacement::lifting` also moves each capture's `provisional_origin`. The
  emitter's `closures.rs` owns nested-function lifting over it; each lifted
  declaration without storage names the declaration it is nested in
  (`FunctionDeclaration::enclosing`, set by `mojito_emit::declare::nested`'s
  `nested_declaration`), and the nested frame declares its enclosing callable
  and type binders' locals (`Enclosing`). A thunk lifted from a body
  (`mojito_emit::closure_analysis::thunk_callables`,
  `FunctionLowering::callables`) inherits the body's nested `def`s that have
  neither storage nor captures, so its call of one is the direct call of the
  generator over the binders the thunk declares, as the pin's compile-time
  expression names `outer::inner`. `register` gives a direct
  declaration the check declared a storage for (`CheckedDef::storage`, a
  `checked::CheckedClosureStorage` of `CheckedStorageField`s, a reference one's
  `StorageReference` naming the struct's origin parameter it refers through,
  the `origin_arguments` the closure's value applies them to, and a
  `StoragePassability`, that `Checker::closure_storage` derives at the
  closure's finalization, with its copyability, register passability, and
  triviality as the meet over the captures, which its checker struct's
  conformances read; `NestedNode::storage`) its storage struct
  (`NestedInfo::storage`, a `ClosureStorage` that `closure_storage` lowers from
  it, named as the check named it, `CheckedClosureStorage::name`, its reference
  fields `ref[o]` over its origin parameters, its `ty` the struct's own `Self`
  and its `instance_ty` the closure's value at those origin arguments, its
  parameters the enclosing binders the closure's fields, signature, and body
  name, which the check collected and declared as the struct's own,
  `CheckedClosureStorage::uses`), names its body the storage's method
  (`NestedInfo::mangled`, `symbol::closure_method_name`,
  `ClosureStorage::method`), reports a storage with no uses as an invariant
  failure, names each nested declaration by its checked symbol
  (`CheckedDef::symbol`), a lifted function's thunk lowering only the lambdas
  of its own expression (`CheckedTables::lifted_lambda_defs`). A body registers
  each where its walk reaches it (`ClosureScope::register`,
  `Emitter::{take_statement, take_expression}`). Before any body is lowered,
  `mojito_emit::declare::nested` declares everything a body nests
  (`BodyDeclaration::{statement, expression, close}`, a statement or a part of
  one at a time, with a frame for each open `def`, `BodyDeclaration::{enter_def,
  close_def}` through `ProgramEmitter::{enter_def, close_def}`, and the closure traits
  spelled once none is open, `spell_closure_traits`, `declare_nested`, and `declare_thunk`, over `nested_defaults`,
  which the lowering reads too): the lifted body, each
  `$default$` and `$comptime$` function, and the struct's declaration, with its
  `RegisterPassable`/`TrivialRegisterPassable` rows, its
  `Copyable`/`ImplicitlyCopyable`/`IsTrivially*` conformances, and synthesized
  `__init__`, `__deinit__`, `__moveinit__`, and `__copyinit__`
  (`declare_storage`, which declares each through
  `declare::{fieldwise_declaration, synthesized_declaration}` and records the
  lifecycle members in the struct's member table; their bodies are
  `storage_members.rs`'s `StorageReceiver::emit_members`, over
  `synthesized.rs`'s `fieldwise_frame` and `lifecycle_frame`, what they take
  read from `mojito_emit::closure_analysis`'
  `ClosureStorage::{initializer_parameters, lifecycle_members}`), and the
  storage's always-inline `__call__` witness forwarding to the method, a
  generic closure's taking the method's parameters as its own
  (`declare_call_witness`, recorded in the struct's member table, its body
  `emit_call_witness`'s, each slot forwarded as
  `ClosureStorage::forwarded_argument` says), and the declaration statement
  calls the `__init__` with the captures (`Emitter::closure_storage` over
  `Emitter::closure_storage`, `mojito-emit/src/stmts.rs`); a lambda builds it
  where it stands into a hidden slot (`Emitter::lambda_slot`), which an
  immediately invoked lambda passes to a direct call (`nested_call`, from
  `mojito-emit/src/calls.rs`); a lambda used as a value is that storage
  variable, as upstream's `emitClosure` returns it: a reading consumer lends
  the slot and an owning one takes it (`Emitter::lambda_slot`,
  `mojito-emit/src/calls.rs`, and `Emitter::lambda_value`,
  `mojito-emit/src/callables.rs`), and the check rejects an owning use whose
  storage is not `ImplicitlyCopyable` (`Checker::check_consuming_as`), as
  upstream copies the storage there; the parser rejects the removed `capturing`
  effect (`REMOVED_CAPTURING_EFFECT`) and the removed closure decorators
  (`reject_removed_closure_decorators`, called by `parse_def`, `parse_method`,
  and `parse_trait_method`), both in `mojito-parser/src/parser.rs`, so the
  storage is the value's only form. A capture-list `def`'s name read as a value
  is its declaration's slot (`Emitter::named_closure`). The check types such a
  value as its storage struct nested in the declaration
  (`symbol::nested_closure_storage_name`, `Checker::is_closure_storage`), which
  `Checker::register_closure_storage` (`checker/statements.rs`) registers as a
  checker struct from the recorded storage, with an origin slot per reference
  field and its fields (which a user's member access does not reach,
  `Checker::infer_member`), so argument exclusivity (`record_carried_places`),
  a closure's loans (`capture_origins_in_type`, which binds any struct's origin
  arguments in its fields), and a call's capture accesses
  (`concrete_callable_captures`, over `Checker::is_callable_struct`) read its
  origin arguments, at the closure's finalization: it declares the `__call__` method its
  closure's signature spells (`closure_call_method`), which an explicit
  `f.__call__(x)` and a call `f(x)` (`infer_call_method`,
  `infer_bracketed_call_method`) resolve and whose capture accesses
  `record_selected_method_call` records, and which the loan check charges
  through the receiver's storage (`check_lifetimes/loans.rs`); its
  `callable_conformance` is the closure trait
  (`CheckedClosureStorage::contract`, which a call binds against and
  `unify_through_callable_bounds` solves a bound from), its conformances the
  storage's copyability and passability, and it prints as the trait
  (`mojito_dialect::display::storage_closure_trait`, over the row that
  `Checker::printer` reads); the interface export
  leaves it out. The lift of the statement declaring the closure
  replaces it, there and in the body's later statements, by the lifted storage struct applied to its uses
  (`ClosureLift` in `closure_uses.rs`, over
  `ClosureStorageTypes`, a `ParameterReplacer` keeping each occurrence's origin
  arguments), pointing each call through a
  storage at its witness, a `__call__` method call on it, at explicit
  compile-time arguments or not, included (`ClosureLift::storage_calls`), so
  the emitter lowers struct-typed closure
  values and reads a call's signature from `NestedInfo::contract`. The lifted
  body is the storage's method, its declaration's receiver the storage
  (`has_receiver`, `FunctionDeclaration::is_closure_method`), its body's slot 0
  the storage (`storage_parameter`), its `__call__` witness's call writing that
  receiver (`recv_writes`) when it owns a moved capture; a body that is no
  method takes the storage as its one leading `read` parameter. Its captures
  are frame locals (`mojito_emit::closure_analysis::BodyCapture`), a listed one
  bound as the body opens and any other before the first step naming it
  (`Emitter::{bind_capture, bind_named_captures}`, `closure_storage.rs`), to
  references to their fields that the finished body makes at its head
  (`Emitter::lift_into_method` over the `StorageReceiver`, a `!lit.ref` field's
  reference read out of a borrow of its slot, `Emitter::store_handle`); a storage-less body's are
  leading reference parameters, whose closure `Emitter::made_closure` makes of
  reference captures (a path only the removed `@parameter` closure took,
  R1889). `Emitter::nested_call` (`mojito-emit/src/callables.rs`) lowers a call
  by name to a `method_call` of the storage's method on the storage
  (`capture_place`, by address when it is memory-only), a direct `call` of a
  lifted body that is no method passing the storage, or the captured places as
  leading arguments (`Emitter::nested_call`), or through the closure value
  otherwise, and `closure_value` makes a closure capturing the storage by
  reference at a converted first-class use, anchoring the storage to the
  statement's end, or a storage-less body's closure at each first-class use;
  the declaration statement passes the storage's parameters as its `__init__`'s
  compile-time arguments. `kgen::call::verify_closure` binds a closure's first
  capture to a method's receiver, and the VM's `VmBackend::indirect` binds the
  first environment address to it. `verify-parameters` (`function_scope`) walks
  that chain for the binders a body may name; `binder_scope` puts a closure
  method's struct parameters ahead of its chain, from the struct declarations
  it is given; the elaborator (`Specializer::{bind_region_call,
  name_nested_body, name_nested_callee}`, `nested_bindings`,
  `binder_scope`) instantiates a nested body under its enclosing instance, a
  direct call's `infer_call` binding the enclosing binders from the calling
  scope before the call's record, and a bracket's closure
  (`mojito.closure_make` with `arguments`, from the emitter's `nested_bracket`
  through `closure_value`) naming the full instance
  `Specializer::nested_value_instance` binds, its own parameters from the
  bracket; a call of a closure storage's method binds its struct's parameters
  from the receiver as any method call does. A declaration inside a kept
  `comptime for` also declares the loop indices
  (`FunctionTypes::region_binders`, from `CheckedTables::nested_defs`'s
  stack of loop statement ids and `NestedDefSite::loop_indices`, which
  reads the iterable through the statement's `CheckedStmtOp::ComptimeFor`);
  `mono/unroll.rs` (`Specializer::region_reference`, over
  `region_binders_up_to`, which reaches a body nested in a region body inlined
  into the template) points each region copy's closure at its instance, a
  generic one at the copy's generator (`Specializer::nested_generator`,
  recorded in `nested_generators`, which also names a generic body's value
  nested in an instance).

### VM and Comptime

- `native.rs` (un-gated; normative contract `docs/native-abi.md`) owns the
  shared native target, layout, and runtime ABI consumed by every native
  backend: `mojito-native-core/src/target.rs` (checked build configuration —
  `Triple` with the pinned data-layout string, `TargetCpu` over the generated
  pin CPU table `target/x86_cpus.rs`, `NativeTarget`, `BuildConfig`,
  `OptLevel`, `EmitKind`), `mojito-dialect/src/layout.rs` (the layout owner
  — `DataLayoutInterface`, which each type with a native layout implements,
  `LayoutCx`, `DeclaredFields` and its `StructFieldIndex`, which say a struct's
  fields and their names, `VariantLayout`, and `lane_layout`, over `Layout`,
  `StructLayout`, and `compose` of `mojito-native-core/src/layout.rs`),
  `mojito-dialect/src/materialize.rs` (the one constant
  materializer: `materialize` turns a constant, its `ParamKey`, at
  a type into an `Image`, its bytes at the native layout with their init mask,
  plus `Relocation`s whose `Target` is interned text, a function's code, fresh
  memory written from a nested image, or compile-time memory; `lane_shape` and
  `lane_bits` encode lanes; the VM realizes images (`VmBackend::realize`), and
  Pliron adopts it in R2864), `native/mangle.rs` (injective C-safe `mj_` symbol
  escaping; `exit`/`mjrt_*`/`mjstr.*`/`main` sit outside the mangle image), and
  `mojito-native-core/src/rt_abi.rs` (the runtime C ABI contract table —
  `MJRT_ABI_VERSION`, the `MjString` form flags and inline constants, trap
  categories, `RT_SYMBOLS`/`RT_DATA_SYMBOLS`/ `RT_TYPES`, `type_layout`).
- `crates/mojito-runtime` (workspace member, independently versioned,
  dependency-free) implements that contract as the linked `mjrt_*` C ABI:
  version symbols, `mjrt_alloc`/`mjrt_dealloc`, `mjrt_write_stdout`, the
  VM-display `mjrt_fmt_f64` formatter, and `mjrt_trap` (`mjrt_fmt_i64`,
  `mjrt_fmt_u64`, and `mjrt_repr_string` are dead rows awaiting the batched
  ABI bump: integer display and a String's `repr` are bundled Mojo now). It must never depend
  on the `mojito` crate (the VM emulates the ABI over its own address
  space rather than linking it);
  `tests/native_abi_test.rs` pins the Rust-side agreement.
- `crates/mojito-pliron/src/lib.rs` (feature `backend-pliron`) owns the
  supported native backend: `compile_staged` orchestration (the dialects' final
  passes, the lowering, verify, mem2reg/DCE, canonical text), `NativeModule`
  emission/JIT entry points, `runtime_declarations` (the contract table's LLVM
  rendering), `JitValue`, and the `TrapCategory` exit-code/VM-message contract
  (`OptLevel`/ `EmitKind`/`NativeTarget` re-export from `native::target`). Its
  submodules: `mojito-pliron/src/kgen_to_llvm.rs` (the lowering of the
  elaborator's `kgen.func` ops to the LLVM dialect, one upstream pass per
  `kgen_to_llvm/` submodule), `mojito-pliron/src/lower.rs` (what that lowering
  shares, split across the `mojito-pliron/src/lower/` submodules: native
  signatures and the contract ABI, lowered types, callable-value thunks, string
  and static-image globals, atomic-ordering and foreign-call helpers, and the
  exe wrapper that references `mjrt_version` and consumes a raising entry's
  outcome), `lower/module_env.rs`'s `stamp_target_attributes` (`"target-cpu"`/
  `"target-features"` on every defined function), `lower/release.rs`'s
  nominal-String reader (`emit_nominal_string_parts`, the branch-free
  inline-aware `(data, size)` reader the exe wrapper's unhandled-error report
  uses), `mojito-pliron/src/emit.rs` (target stamping onto every LLVM module,
  LLVM IR/bitcode/object/exe via clang `--target`, runtime-archive discovery
  and linking, plus the `opt`-subprocess release pipeline),
  `mojito-pliron/src/pipeline.rs` (the profile-to-pipeline table owning
  optimization policy: the shared pliron cleanup stage, the private
  `PinPunnedSlots` that keeps a slot its loads and stores access at more than
  one type in memory before pliron-llvm 0.20.0's mem2reg would forward its
  stored value regardless, and types a slot only ever loaded and stored at one
  type by that type, since mem2reg types its joins by the allocated type,
  mem2reg, the private `EraseDeadBlockArgs` that clears dead block arguments
  before DCE around pliron 0.20.0's double erasure (R1265), and DCE, and each
  profile's LLVM pipeline selection, snapshot-pinned),
  `mojito-pliron/src/toolchain.rs` (`ResolvedToolchain`: PATH-resolved absolute
  clang/`opt` paths version-checked against the LLVM 23.1 pin, ordered
  runtime-archive discovery — `--runtime-lib` via `set_runtime_override`,
  `MOJITO_RUNTIME_LIB`, installation bundle, development tree — with
  provenance/sha256/embedded-ABI-version validation, the `toolchain_report`
  behind `--print-toolchain`, and the fail-fast `check_toolchain` CLI front
  door), `mojito-pliron/src/artifact.rs` (`write_atomic`: failure-atomic
  temp-and-rename artifact writes that preserve existing outputs),
  `mojito-pliron/src/debug.rs` (`debug_options`: the pliron-llvm
  `DebugInfoOptions` the conversion emits line tables with, from op locations,
  `inlinedAt` frames included; `dwarf_file_label`, the `DIFile` name a source
  registers under; `inlined_location`, the call-site chain the lowering gives
  inlined code), `mojito-pliron/src/inspect.rs` (pure-Rust `object`-crate ELF
  inspection: per-section digests and diffs for reproducibility failures,
  symbol surfaces, machine/PIE/exec-stack/DT_NEEDED facts, byte scans),
  `mojito-pliron/src/jit.rs` (host-only ORC LLJIT execution typed by
  `RetKind`), and `mojito-pliron/src/capability.rs` (the generated capability
  matrix behind `conformance/pliron-capability.tsv`, `OP_CAPABILITIES` one row
  per op of `mojito_dialect::inventory::DIALECT_OPS`).
- `crates/mojito-dialect` (required, re-exported as `mojito::dialect`;
  LLVM-free) owns the Pliron dialects shaped like upstream's, which hold the
  concrete program the VM runs (`docs/notes/hlcf-dialect.md`): `register` adds
  the `hlcf`, `kgen`, `lit`, `pop`, `index`, `interp`, and `mojito` dialects
  (`DIALECTS`, one `&str` constant each) to a Pliron `Context`, and the crate
  re-exports `pliron`. `kgen::attr_interfaces::ParameterAttr` is
  the interface of a parameter expression's class, upstream's, over
  `TypedAttrInterface`. `kgen::param::ParamKey` is the uniqued handle of one,
  `kgen::param::attrs` and `mojito::param` hold the classes.
  `kgen::param::type_attrs::TypeParamAttr` is a type or a trait,
  `kgen::param::callable` holds a function's symbol and a generator, and `interp`
  the constants that are memory. `kgen::param::aggregate` holds the constants of a storage and a
  variant (`StructAttr`, `VariantAttr`), what an aggregate's readers ask
  (`ParamKey::{as_list, as_storage, as_sequence, as_array, as_struct, is_aggregate,
  parts, over_parts}`), and the check of its parts.
  `kgen::param::operator::{get, rebuild}` is upstream's
  `ParamOperatorAttr::get`: it folds an operator over keys. The integer
  operators fold through `kgen::param::polynomial::Polynomial`, the `Bool`
  ones, `cond`, and the `i1` casts in `kgen::param::boolean`, the comparisons
  and mask reductions in `kgen::param::comparison` (`simd_cmp` and
  `simd_reduce` those of a vector's `Bool`, `lane_comparison` the lane compare a
  parameter is), the literal conversions,
  the splat, `pop.cast`, and the attributes over literals in
  `kgen::param::literal`, a negation and a difference (`SIMDNegAttr::get`,
  `SIMDSubAttr::get`) beside the integer operators, the conversions of a dtype's code in
  `kgen::param::dtype`, the string operators in `kgen::param::string`, the
  target reads and `get_env` in `kgen::param::target`, `StoreToMemAttr::get` and
  `load_from_mem` in `kgen::param::memory`, `VariadicToArrayAttr::get` in
  `kgen::param::list`, the casts between a storage and a builtin value in
  `kgen::param::builtin_cast`, and constants in `kgen::param::scalar`
  (`fold_source_operator` folds an operator as source spells it, whose
  comparison of vectors is one `Bool`).
  `kgen::param::operator::closed_value` is the constant a closed operator is.
  The other nodes have constructors of their own.
  `kgen::param::list::{select, list_at, elements, known_types, listed,
  selection, type_list, type_list_at, type_list_like, value_list, rebound_list}` and the `get` of each list
  class (`kgen/param/list.rs`, `mojito/param.rs`) build a parameter list and
  what reads one, `ParamListAttr::{constant, of_types}` a constant list, whose
  elements all have the list's type (`mojito/param.rs` verifies it), `{lane_count, length_of_lanes, array_size}` a vector's length and an
  array's size,
  `kgen::param::proposition::{identical, conforms, trivial}` the propositions,
  `kgen::param::type_value::{type_shape, reflect, type_member}` a type and what
  reads one (`resolve` is the type a parameter denotes),
  `kgen::param::target::{current_target, layout_query}` the operators that
  read the target, and
  `kgen::param::struct_value::{field, struct_value, construction}` the
  `StructExtractAttr` and `LITStructAttr` nodes, with `{int_of_index, bool_of_i1, i1_of_bool,
  scalar_from_storage}` between a scalar and its storage.
  `kgen::param::list::{tabulate, reverse, pointer_map, pointer_remove}` map a
  list, `kgen::param::type_value::type_expr` is the inverse of `resolve`,
  `kgen::param::generator::{bind_params, generator_type, generator_converts}`
  apply a generator to its parameters (upstream's `BindParamsAttr::get`), own
  its signature's slots by position, and say whether one generator type converts
  to another (`body_of` and `yielded` stand between a generator and the function
  type it yields), and `kgen::param::conversion::{constant_as, bool_at,
  materialized}` give a constant at a declared type.
  `kgen::param::value::{origin_value, typed_constant}` build an origin and a
  constant, and a leaf's class its own (`ParamDeclRefAttr::get`).
  `kgen::parameter_replacer::{ParameterReplacer, Replacing}` is upstream's
  `ParameterReplacer`: the one walk of a type's and a parameter's parts, whose
  client answers for a parameter, closed or not
  (`try_replace_param`), a type binder, and an origin binder, and which hides a nested signature's own parameters.
  `kgen::parameter_evaluator::ParameterEvaluator` is its client that binds a
  declared parameter by identity, a signature's slot by position, and an
  origin binder (`set_decl_binding`, `append_index_binding`,
  `set_origin_binding`, `rebound_type`, `rebound_param`, `rebound_signature`),
  and `raised` is upstream's `IndexDepthAdjuster`. The folds of a parameter
  read them, and so do the passes (`attr_type_replacer::Replacement`).
  `parameter_references` is upstream's `collectParameterReferences`.
  An evaluator asks its `kgen::parameter_evaluation_context::
  ParameterEvaluationContext` (upstream's; `set_evaluation_context`) of each
  parameter and type whose parts it replaced (`evaluate_expression`,
  `evaluate_type`). A `KgenModule` is the symbol table's context, which closes
  an associated type; `CallEvaluation` gives an operation over constants its
  value (`ParameterEvaluator::evaluated_param`); and `QueryEvaluationContext` answers
  reflections, propositions, type members, and applications. The `Checker` asks
  it for a member of a type (`Checker::struct_member_at`), and answers its
  propositions and reflections. A list of field types that names a parameter
  is a list of types (`list::type_list`), and any other answer a constant of
  the query's own type.
  `kgen::parameter_evaluator::folded` is the form of
  `parameter_evaluator::folded`. Both forms replace only the arm of a `cond`
  that is taken (`narrowed_cond`, upstream's `narrowCondOp`).
  `kgen::declared_params::{DeclaredParams, DeclaredParam}` pairs a generator's
  declared parameters with an application's arguments (`aligned`, `instance`,
  `origins`) and says what each is (`is_origin`, `is_mutability`,
  `is_argument`), for the check's rules of a bracket and a call too, and
  `StructDeclOp::associated_type` (`lit::structs`) reads a struct's associated
  type at an instance through it.
  `lit::application::application` is the canonical application of a struct,
  whose `SIMD`, `Pointer`, and literal slots are known once closed, as
  `lit::application::application` makes it, and `simd`, `scalar`,
  `untracked_pointer`, and `static_pointer`, beside it, are a known vector's and
  a pointer's. `named_types` holds the types a rule names (`int`, `bool`,
  `dtype`, `simd_length`, `address_space`, `none_type`, a literal's, `i1`,
  `ui8`), which `AstType`'s own constructors call, and
  `kgen::types::SimdType::scalar` is a `!kgen.scalar`. `source_expr` is the
  syntax a closed type or constant reads back as (`type_expr`, `type_operand`,
  `type_call_head`, `value_expr`), for the check and `mojito-comptime`.
  `kgen::param::domain` answers what a fold asks of a type (`int_domain`,
  `bool_domain`, `vector`, `storage`, `declared_struct`, `same_kind`, `is_trait`,
  `is_function`).
  `kgen::utils` is upstream's `KGENUtils`: whether an instantiation still
  resolves something in a type (`is_parametric`, the check's `is_symbolic`),
  whether any type within one is of a kind (`mentions`), and a type's elements
  (`elements`, `positional_elements`).
  `kgen::param::canonical_operation` checks an operator node by `rebuild`, and an
  operation with a class of its own by `fold_over`, for `verify-parameters`.
  `kgen::param::order::{compare, same, same_lowered_param, same_value, ordered}` is the canonical
  operand order
  and parameter identity over keys. `kgen::param::domain::{IntDomain,
  BoolDomain}` name the machine and truth encodings a fold serves, and
  `kgen::param::arithmetic` computes over them
  (`fold_int_literal` gives an `ExactNumber`, `CtLane::converted` a host
  scalar's lane, and `mojito_native_core::kgen_target::KgenTarget::field` a
  `TargetField`); `types::{dyn_cast, isa}` borrow a type handle as one Pliron
  type, as upstream's do;
  each type is named after its upstream one and defined in `kgen::types` (`kgen.simd`,
  `kgen.pointer`, `kgen.param`, `kgen.struct`, …), `lit::types` (`lit.struct`,
  `lit.ref`, `lit.ref_pack`, `lit.meta`, …), `pop::types` (`pop.array` and the
  literal types), and the `mojito` module's gap types, with the shared leaves
  (`PayloadTyArg`, `PayloadDtype`, `PayloadAddressSpace`) in `types`;
  `lit::origin::{AnyOriginAttr, StaticOriginAttr, OriginUnionAttr, OriginSetAttr,
  OriginMutCastAttr, OriginFieldAttr, OriginElementAttr, InteriorOriginAttr,
  OriginSubtreeAttr, ImplicitOriginRefAttr}` (`lit/origin_attrs.rs`) are upstream's
  origin attributes and `mojito::origin::{LocalOriginAttr, SelfOriginAttr,
  OriginOfAttr, AnyIndexOriginAttr}` the ones upstream has no class for, each a
  parameter (`ParamKey`) with its own `!lit.origin<m>` type and verifier
  (`ParamKey::{ty, mutability}`), a reference's mutability being its origin's, and
  a declared origin is a `ParamDeclRefAttr`; `lit::origin::{mut_cast, cast_to}` casts an origin and
  `ParamKey::uncast` reads the place below, `lit::origin::union` casts its members
  to the `and` of their mutabilities and `union_operands` reads them back, with
  `path_display` of a place's interior path and `holds_loan`,
  which `pop::memory::PointerStruct::lent_mutability` asks;
  `lit::types::RefType::untracked` is the reference a place lends;
  a callable type is a `kgen.func` (`kgen::func::FuncSignature::build`) or a
  `kgen.generator` (`kgen::param_list::ParamList::over`), over
  `kgen::pog` (`#kgen.pog_list`, its pogs, the uniqued constraint and
  callable-default payloads, and a declaration's `DeclExtra`) and
  `lit::signature` (`#lit.fn_origin_metadata`, a signature's implicit-origin
  count and its captures), whose `ref` types `call_contract::{value_types,
  reference_contracts}` reads. A program crosses as a `builtin.module`:
  `import::{GeneratorModule, MODULE_NAME, STD_PACKAGE, register_name}`
  (`register_name` interns each register's spelling) builds one and
  `kgen::module::KgenModule` reads its declarations, each trait declaration a
  `lit.trait_decl`, each struct declaration a `lit.struct_decl`, each body a
  `kgen.generator`, and each bodiless declaration a `kgen.extern_generator` (`kgen::ops::{GeneratorOp,
  ExternGeneratorOp, Signature, signature_func, function_type,
  body_function_type}`), the imported package named by
  `kgen::module::LinkDependenciesAttr`. `import::GeneratorModule` is that
  module as the elaboration builds it: `GeneratorModule::materialize` clones a
  package's finished generator (`PackageBodies::clone_into`) at the module's
  end the first time it is reached, a `kgen.generator` carrying the package's
  declaration, `function` finds the op a symbol
  names, and `declare_structs` replaces the module's `lit.struct_decl` ops with
  the elaboration's struct instances, each made by `StructDeclOp::instantiate`
  and holding the members `record_member` files. `import::fragment_module`
  builds the module the elaborator clones a fragment's members into: the
  source's traits, and a clone of each struct instance whose member table names
  those members alone (`StructDeclOp::retain_members`). `GeneratorModule::of_module` takes a
  module, placing each function for a reader as it takes it
  (`lowering_detail::{Placement, PlacementFor}`): one location per op and each
  call's site, the register names the elaborator counts by kept, and for the VM
  (`PlacementFor::Interpreter`, `Placement::for_interpreter`) each named
  allocation's `NameLoc` too. An instance is a `kgen.func`
  (`kgen::ops::{FuncOp, concrete_signature}`) carrying its source declaration's
  signature under `mojito::ATTR_KEY_MOJITO_DECLARATION`, which
  `kgen::module::Callee::of` reads and `verify_symbol_uses` types its callers
  by. What a declared function's signature holds is
  `kgen::declared_signature::{verify_declaration, verify_declared_signature}`,
  which the verifier of each op carrying one asks: a generator, an extern
  generator, a `kgen.func`'s declaration, and a trait's `lit.fn`; `GeneratorModule::instance_symbol` names an instance's
  `kgen.func` by its own legalized name. `lowering_detail::place_for_lowering`
  readies a concrete module for `mojito_pliron::kgen_to_llvm`: one location per
  op and no given name but the error slots' (`rewriter::error_slots`). It skips
  each op already placed (`location::is_placed`) but to unname it, and a pass
  that replaces a call passes its site on
  (`mojito::constant::SourceSitesAttr::pass_call_site`).
  `lowering_detail::place_for_interpreter` readies one for the VM instead: what
  elaboration made placed, every name kept. `transforms` holds the passes over
  a module's `kgen.func` ops, upstream's `lib/Transforms`:
  `transforms::{pass_named, pass_names, RegisteredPass}` register them by name
  for `mojito opt` and the golden cases in dialect text under
  `tests/dialect_passes` (`tests/dialect_pass_test.rs`), which
  `print::{parse_module, named_text}` read and print, as a unit test reads a
  clean case of `tests/dialect_verifier` (`print::tests::verifier_case`, and
  `effects::tests::case_declares` for its ops' effects) or a pass case's input
  (`print::tests::pass_case`), `transforms::on_each_function` nests one on each
  `kgen.generator` and `kgen.func`, `cse::CsePass` is MLIR's `CSE` on one of
  them, `trivial_types::TrivialTypes` is the analysis of which types' values it
  may merge (`lit::type_decl_info::TypeDeclInfo::copy_is_identity`),
  `unused_arguments::identify_unused_arguments` is upstream's
  `identifyUnusedArguments` over a `kgen.generator` or `kgen.func`: the
  candidates `mojito_dialect::parameter_rules::argument_candidates` reads off
  the declaration, less each whose entry argument has a use other than its dead
  spill, with each callee's removals at hand (a `transforms::callees::Callees`
  declaration's): the operands a `kgen.call`, a resolved `mojito.call_method`,
  or a resolved `mojito.operator_call` passes for them and what only computed
  one are no use, and a self-recursive call's forwards are assumed removed
  until that holds, as `remove-unused-params` asks before elaboration,
  `unused_parameters::ReducedBody` is the body the census of upstream's
  `RemoveUnusedParams` reads, a `kgen.generator`'s or `kgen.func`'s ops without
  its own removed arguments and without each call's forwards to its callee's
  (`ReducedBody::of`): `ReducedBody::unread_parameters` answers
  `parameter_rules::ForwardedParameters` with each callee's removals at hand,
  each op read by the parts of its attributes
  (`attr_type_walker::held_parts`) and the types of its values through
  `mojito_dialect::parameter_reads::ParameterReads`, whole where the op may run
  a member, the self-recursion assumption narrowed until it holds
  (`parameter_rules::RecursiveCall`), and `ReducedBody::{argument_callees,
  named_bodies}` the callees and the nested and lifted bodies it names,
  `callee_reads::{followed_callees, direct_callers, direct_callee, call_target,
  function_value, LifecycleRuns}` read off a body's ops the callees a
  call-graph pass follows, a call's callee, and the lifecycle members its
  drops, copies, and moves run, the private `forward_view::{Body, View}` are
  the view of a body both censuses read once each call passes nothing for its
  callee's removals, with the emitter's `erase_forward_chains` erasures (a
  function's own error slot read only when a `lit.error_return` stands in its
  body, counted once per error return), and `forward_view::erase_unread`
  applies those erasures to a whole function, keeping the destroy indexes
  `Body::destroy_indexes` names; `callees::ProgramGraph` is the call graph both
  call-graph passes over generators walk, the emitter's `CallGraphWalk` (the
  module's function ops by row, the rows a pass follows, and `bottom_up`'s
  walk); `callees::{PackageSeam, PackageGenerators, PackageCycles,
  PackageCallee}` are the package seam both read a callee the module does not
  define across: `PackageGenerators` is what a pass asks of a package (whether
  it holds a callee, its cycles, its removals, and its generator added to the
  module), which the pipeline's private `pre_elaboration::StagedGenerators`
  answers from the package's staged bodies (`import::import_package_callee`),
  read by the private `callees::PackageCallees`, which answers a callee through
  `KgenModule::insert`, names it apart from the module's symbols by
  `callees::unique_identifier`, as a clone is named, and erases it when the run
  ends; `export::body_removals` reads the arguments and parameters a function
  op's `mojito.body` records it removed,
  `remove_unused_params::{RemoveUnusedParamsPass, remove_unused_params}` is
  upstream's `RemoveUnusedParams` over a module of `kgen.generator`s: callees
  first (`mojito_dialect::call_order::bottom_up`), it records both censuses'
  answers on each generator's `mojito.body`, adds the `_REMOVED_ARG` clone
  (`mojito_symbol::symbol::removed_argument_symbol`), and rewrites each direct
  call of the generator to call it, erasing what only computed a dropped
  operand, and before each generator's run rewrites its calls of a package
  callee whose own run removed an argument to the package's clone; it reads the
  declarations of the program and its package
  (`RemoveUnusedParamsPass::reading`), as no module analysis holds a
  function's, and `RegisteredPass::concrete` says it runs over no `kgen.func`,
  `inline_parametric::{InlineParametricPass, inline_parametric,
  InlineParametricRun, Unported}` is upstream's `InlineParametric` over a
  module of `kgen.generator`s for the calls that bind nothing or their callee's
  own compile-time parameters or its owner's: callees first along always-inline
  calls, reading a package callee across `callees::PackageSeam`, it walks each
  caller as the emitter's `inline_in_block` does (regions first, a `comptime
  for`'s binder in scope over its body, a splice resuming at its scope), admits
  a callee by the generator's price with the records of the splices the run
  made into it (`InlineParametricRun::fresh`, a
  `mojito_dialect::inline_cost::FreshSplice<Value>` per splice, built by
  `inline_cost::fresh_splice` from `inlining_utils::FreshContext`, the callee's
  records and the caller's pointer conversions as the walk found them, and
  returned in `inlining_utils::InlinedScope::fresh`; an instance's records are
  the generator's read through `instantiation::Instanced::Bound`'s clone
  mapping), decides what a call binds by
  `mojito_dialect::instantiation::{call_owner, owner_instance, binding_of,
  Arguments, Owner, OwnerInstance}` and its scope by
  `mojito_dialect::splice::scoped_declaration`, tries a resolved
  `mojito.call_method` of a member taking its receiver as the member's
  `kgen.call` (`method_calls::method_as_call`, restored when the call stays)
  and never a `kgen.call_indirect`, splices with
  `inlining_utils::inline_region` in `Splicing::Generator` mode, numbered past
  the count of each callee's registers, a call binding its callee's own
  parameters from the callee's instance (`instantiation::{instance,
  Instanced}`: the generator cloned and the binding,
  `mojito_dialect::instantiation::Instantiation`, replaced through every value
  type and attribute of the clone by `attr_type_replacer::{replace_regions,
  Replacement}`, upstream's `AttrTypeReplacer`, which the emitter's move of a
  storage's binders shares, a `kgen.param_constant`'s value retyped by its
  replaced result, a `kgen.struct_gep`'s index closed as the emitter's field
  index visit closes it, each `mojito.converted_pointer` whose types closed to
  a reference and its own pointer picked again by
  `import::repick_pointer_conversion`, which the elaborator calls too, then the
  binding's reads in the ops' `instantiated` order as op rewrites:
  `witness_folds::record_selecting_bounds`; each initializer witness call
  constructed (`transforms::initializers::construct_initializers`, by
  `mojito_dialect::construction::initializer_construction`); each closed destroy
  witness call (`lifecycle_calls::destroy_witness`) given its index constant
  (`lifecycle_calls::fold_destroy_witness`; the sweep keeps those the run
  minted, picked by `lifecycle_calls::is_destroy_index`, as the emitter's
  transient destroy reads them); `parameter_constant`, `fold_closed_value`, and
  `closed_comptime_condition`; each witness lookup folded by
  `witness_folds::fold_witnesses`, and each folded call's contract by
  `witness_folds::settle_contracts`; `Instanced::Bound` hands the splice the
  emitter's register count past the folds, and `inlining_utils::Instance` the
  template and the instance's declaration), and then sweeps the caller
  (`forward_view::erase_unread`, a dropped `hlcf` result, even one no exit
  carries, removed after the ops reading it, `forward_view::{apply_exits,
  erase_dead, drop_results}`), records its callees
  (`inlining_utils::record_lowered_callees`), makes each resolved method call
  direct in source order (a call through a bound its witness's
  `kgen.call_param` by `method_calls::call_witness`; any other its method's
  `kgen.call` by `method_calls::call_resolved_method`, binding its compile-time
  arguments, a `ref self` receiver it does not write through lent by
  `method_calls::lend_immutably`, and a result adapter's reference read and
  copied by `method_calls::read_reference_result`), names and lowers each
  lifecycle site a splice made concrete
  (`spliced_lifecycles::name_spliced_lifecycles`, in the steps and order of the
  emitter's former pass: a variant payload's and a result adapter's constructor
  named, each `drop_reg` naming a destructor `lifecycle_calls::lower_drop`,
  each closed destroy witness call `lifecycle_calls::lower_destroy` as
  `mojito_dialect::consumes::destroy_lowering` decides it outside an instance,
  each copy or move naming a constructor `lifecycle_calls::{copy_source,
  lower_copy, lower_move}` with the struct arguments
  `mojito_dialect::lifecycle_rules::constructor_call_arguments` restates, each
  `kgen.call`'s slot `lower_arg_conventions::pass_result_slot`, and each
  trivial site `lifecycle_calls::forward` by
  `mojito_dialect::lifecycle_rules::forwards_trivially`; a member typed by
  `KgenModule::function_type`), and folds each single-exit scope
  (`simplify_cf::fold_inlined_scopes`); each call it keeps that the emitter's
  copy might splice is recorded as an `Unported` reason (`RemovedArguments`),
  `dead_argument_elimination::DeadArgumentEliminationPass` is upstream's
  `DeadArgumentElimination`, reducing an op in place through
  `kgen::ops::FuncOp::drop_parameters` and
  `kgen::call::CallOp::drop_arguments`,
  `eliminate_dead_symbols::EliminateDeadSymbolsPass` is upstream's
  `EliminateDeadSymbols` after elaboration, and over a module of
  `kgen.generator`s before it by the walk of the private
  `generator_liveness::live_symbols`, and
  `eliminate_dead_symbols::erase_dead_functions` the erase upstream's
  `AutomaticInline` ends its walk with, both reading what each op names through
  the private `symbol_uses::{ModuleSymbols, SymbolUses}`,
  `eliminate_duplicate_functions::EliminateDuplicateFunctionsPass` is
  upstream's `EliminateDuplicateFunctions`, comparing bodies by Pliron's
  `region_eq` and merging through the private
  `symbol_uses::replace_symbol_uses` (the references the emitter's
  `replace_symbol_uses` reaches, which `SymbolUses::referenced` reads), and
  `canonicalize::CanonicalizePass` is MLIR's `Canonicalizer`, over
  `callees::Callees`, the analysis of the functions a module itself holds, whose
  table (`kgen::module::FunctionTable`) it shares with the module's
  `KgenModule`.
  `sccp::SccpPass` is upstream's `SCCP`, and `fold_utils::OperationFolder`
  (MLIR's `FoldUtils`) leaves the constants both fold to once each.
  `mem_2_reg::Mem2RegPass` is upstream's `Mem2Reg`, over
  `pointer_uses::{pointer_uses, PointerUse}` (how each user uses an address,
  the use lists `SROA`, `Mem2Reg`, and `StackReuse` walk) and
  `control_flow_utils::user_crosses_function_cfg` (upstream's
  `TransformUtils/ControlFlowUtils`). `sroa::SroaPass` is upstream's `SROA`,
  which splits by `mojito_dialect::aggregate_parts`, and makes each part's op
  through `rewriter::PatternRewriter::define_unspanned`, which names a value in
  register order before the pass places its op.
  `lower_arg_conventions::LowerArgConventionsPass` is the caller half of
  upstream's `LowerArgConventions` at each `kgen.call` and
  `kgen.call_indirect`, picking the arguments it loads and spills by the
  emitter's rule (`mojito_dialect::call_bindings::{loaded_call_operands,
  spilled_call_operands}` by a direct callee's declaration,
  `mojito_dialect::call_bindings::{loaded_indirect_call_operands,
  spilled_indirect_call_operands}` by a callee value's function type) and
  making each op through `rewriter::PatternRewriter::{define_like, locate_at}`,
  which give a value the whole span of the argument it stands in for and an op
  the call's location. `lower_arg_conventions::pass_result_slot` is its rewrite
  of one call by the concrete callee's declaration: a callee passing its result
  in a slot is given one, a stack allocation the call writes and the caller
  loads, and a callee returning its value takes the slot's store back; the
  elaborator runs it on each call it binds. `lifecycle_calls` lowers a
  lifecycle op to its member's call as drop elaboration and the specializer's
  `address_copied_values` do, naming each value through
  `rewriter::PatternRewriter::define_standing` (`PatternRewriter` is
  re-exported at the crate's root for the elaborator's use). `rebinds` judges
  and erases an instance's `kgen.rebind`s as `mono`'s `discharge_rebinds` does,
  for the elaborator only: an alias, a retyped chain root, and a bitcast
  address or reference. `simplify_cf::SimplifyCfPass` is upstream's
  `SimplifyCF` and `hoist_trivial_invariants::HoistTrivialInvariantsPass` its
  `HoistTrivialInvariants`, the two passes of `AutomaticInline`'s nested
  pipeline that only it runs. In a module for the lowering, a `lit.try`
  `simplify-cf` removes takes its slot's name with it
  (`rewriter::forget_removed_slots`, when
  `rewriter::PatternRewriter::names_values` says the function names no value),
  so the passes after it still read the function as one that names its error
  slots alone. `stack_reuse::StackReusePass` is upstream's `StackReuse`, the
  third, which clones a view chain onto the allocation it reuses with Pliron's
  `irbuild::cloning::clone_operation` and asks
  `mojito_dialect::read_only_memory::promotable` which constant to make a
  global. `inline_cost::inline_cost` is the inliners' price of a `kgen.func`,
  once elaborated, and of a `kgen.generator`, before elaboration, upstream's
  `getNumOperations` as calibrated against the pin for each form; both ask
  `mojito_dialect::inline_cost` (the price constants,
  `AUTOMATIC_INLINE_SIZE_BOUND`, `INLINE_SIZE_BOUND`, `constant_key`,
  `struct_create_cost`, `owned_temporary_cost`, `exits_cost`,
  the `comptime assert` predicates `open_condition`, `closed_condition`, and
  `verifier_assert`, the type predicates, and a fresh splice's record and price:
  `fresh_surcharge`, `fresh_splice` over `SpliceFacts`, and
  `SymbolicReads::rebinds`, beside `FreshSplice::filter_map_registers`, which
  reads a callee's records in its caller) and read a call's owned operands by
  position through `mojito_dialect::call_bindings::{owned_operand_positions,
  owned_signature_operand_positions, owned_method_operand_positions,
  owned_witness_operand_positions}`, a package callee's by the declarations
  beside the program's own, and a generator's call through a witness or a
  method by the last two. A generator is priced with its fresh splices' records
  (`inline_cost::fresh_splice`, `SplicedCallee`), whose op walks
  (`pointer_traffic`, `result_uses`, `terminator_reads`, `untouched_slots`,
  `register_results`, and the binder walk `Pricing::symbolic_reads`) restate
  the emitter's over blocks. `automatic_inline::{AutomaticInlinePass,
  AUTOMATIC_INLINE_PIPELINE}` is upstream's `AutomaticInline` over the module's
  `kgen.func` ops, at an optimization level (`AutomaticInlinePass::at_level`),
  keeping the exports its registration passes it
  (`AutomaticInlinePass::exporting`) when it erases each function its walk left
  dead: registered as `automatic-inline` at the optimizing level and as
  `always-inline` at 0, where its threshold admits always-inline callees alone,
  its graph follows only their calls, and it nests no pipeline; its private
  `CallGraph` is `CallGraphBase` (a `kgen.call`, a function constant, and a
  `mojito.closure_make` are edges), walked bottom-up by
  `mojito_dialect::call_order::bottom_up` as the emitter's call-graph passes
  walk theirs, and each admitted callsite is spliced by
  `inlining_utils::{inline_region, fold_trivial_loop, InlinedScope}`,
  upstream's `inlineRegion` and `foldTrivialLoop` over any callee, nested
  regions, early returns, and raises included (the emitter's raise rule: the
  call's error region taken in place, else the flag carried; the error region a
  splice erases is `InlinedScope::erased`, which the walk skips), in
  `inlining_utils::Splicing::Elaborated` mode, where `inline-parametric`
  splices in `Splicing::Generator` mode (an initializer's `out self` passed by
  value bound to a fresh allocation loaded past the scope, and the clones
  numbered past the emitter's register count), and
  `inlining_utils::record_lowered_callees` records what both leave a caller
  calling, which bind a callee's entry through
  `mojito_dialect::splice::{entry_bindings, caller_instances, CallerInstances,
  stored_ty}`, the rules the emitter's splice reads, name each clone from
  `rewriter::named_register_bound` (a cloned `lit.try`'s slots in a module for
  the lowering from `rewriter::any_register_bound`, read once per caller and
  moved past each splice's clones), relocate it by
  `location::inlined_location`, and convert a pointer by
  `import::pointer_conversion`, the import's choice. The canonicalizer's
  patterns over region ops are lists a private `canonicalize::regions` walks:
  `hlcf::canonicalizers` (upstream's `HLCFOpsCanonicalizers.cpp`),
  `lit::canonicalizers` (`lit.try`'s), and `canonicalize::patterns` (the ones
  upstream's `Canonicalizer.cpp` adds), each a `rewriter::Pattern` over the
  private `rewriter::PatternRewriter`. `fold::{FoldInterface, Canonicalize,
  FoldResult, FoldAdaptor, fold, materialize_constant}` is an op's own fold and
  rewrite, over the rules the emitter's ops also ask
  (`mojito_dialect::fold::rules`). A `rules::Operand` is a value's type handle
  and its constant, a `ParamKey`, as a folded one is. `kgen::param::domain::{held_vector,
  is_host_scalar, is_bool_or_i1}` and `type_facts::held_alike` say how a type's
  values are held, and `kgen::aggregate::is_pointer_struct` whether a struct's
  copies share what it points to.
  `kgen::constant::Constant::{closed, folded, function, index}` read what an op
  holds with no `Const` built, `closed` its constant as a `ParamKey`, and `kgen::constant::resolve_source_loc` the
  constants a `kgen.source_loc` no fold resolved converts to.
  `hlcf::interfaces::is_branch_input` answers whether a control-flow edge
  carries a value, and `hlcf::interfaces::alike_along_edge` whether two types
  are one along an edge (identity once origins are erased, upstream's
  `verifyTypesAlongEdge` over the types `LowerLIT` leaves), which both the
  verifier and `canonicalize`'s held folds ask. `hlcf::ops::enclosing_function`
  finds the generator or `kgen.func` a return sits in, and `inventory::{Shadow,
  shadow_refusal}` words a refusal for the shadow it is in. A body's structured
  regions are `hlcf::ops` (`IfOp`, `LoopOp`, `MatchOp`, `ComptimeIfOp`,
  `ComptimeForOp` with its `ComptimeForSequence`, and the terminators `YieldOp`,
  `IfElifCondYieldOp`, `BreakOp`, `ContinueOp`, `MatchNextOp`,
  `MatchCompleteOp`, `ComptimeYieldOp`, `ComptimeForBreakOp`,
  `ComptimeForContinueOp`, `ReturnOp`, `UnreachableOp`; `loop_label`,
  `loop_label_name`, `is_condition`) and `lit::ops` (`TryOp`, `TryYieldOp`,
  `TryRaiseOp`, `ErrorReturnOp`; `try_label`, `try_label_name`), checked by
  `hlcf::interfaces::{ControlFlowNode, ControlFlowTerminator,
  ReturnLikeInterface, ControlFlowTarget, verify_control_flow, alike_along_edge,
  parent_node}` (upstream's `HLCFInterfaces`; `entry_targets` and
  `branch_targets` take the constants the operands hold, and `insert_variants`
  and `insert_argument_to_region` add what `mem-2-reg` carries along an edge),
  whose edges `hlcf::cfg::CfgAnalysis` (upstream's `CFGAnalysis`) lists, and
  resolved per root by `hlcf::control_flow_tree::ControlFlowTree` (upstream's
  `ControlFlowTree` analysis), which `kgen::ops::FunctionLikeInterface`
  (upstream's `KGEN::FunctionLike`) runs on each generator.
  `kgen::constant::condition` makes a compile-time test's `Bool` its `i1`
  parameter expression, whose value `constant_bool` reads; a body's
  constants are `kgen::constant::{ParamConstantOp, IsRunInComptimeInterpreterOp,
  SourceLocOp}` (`kgen.param_constant`, `kgen.is_run_in_comptime_interpreter`,
  `kgen.source_loc`), whose `Constant`/`ConstantAttr` value `Constant::{of,
  of_param, of_value}` makes of a `Const`, a parameter, or a closed value (a parameter expression or
  `interp::UninitMemAttr`, `#interp.uninitmem`), and
  `mojito::constant::{StoreToMemOp, LiteralMaterializeOp, ConstFormAttr,
  SourceSitesAttr}` hold the `mojito.store_to_mem` and
  `mojito.literal_materialize` gaps, the form a constant's value alone does not
  say (with a compile-time string list's meta-type where its value is typed at
  the `Array` it materializes as, `PayloadConstForm::NameList`), and a source
  location's call sites (`ATTR_KEY_MOJITO_SOURCE_SITES`), and, in a module
  imported for the lowering, a `kgen.call`'s own site, which its splice gives a
  `kgen.source_loc` of the callee (`ATTR_KEY_MOJITO_CALL_SITE`); and
  `kgen::param::ParamDeclAttr` is `#kgen.param.decl`.
  `kgen::decl::import_declaration` maps a
  `DeclaredFunction` to its generator's signature
  (`funcTypeGenerator`, `inlineLevel`) and the `mojito.fn_decl` gap, a `ref`
  result's `!lit.ref` (`FunctionTypes::result`) under `refresult`;
  `kgen::pog::ArgDefaultPayload`
  holds an argument default and `ConstraintOwner` a function-level `where`
  clause. `lit::structs::{StructDeclOp, StructFieldOp, AliasDeclOp,
  TypeConventionAttr, import_struct}` maps a
  `DeclaredStruct` to its `lit.struct_decl`, whose conformance tables are
  `kgen::conformance::{ConformanceOp, WitnessOp}`. `lit::traits::{TraitDeclOp,
  FnOp, import_trait}` maps a `DeclaredTrait` to its
  `lit.trait_decl`, its parents a `kgen::conformance::TraitSymbolsAttr` and
  each requirement a bodiless `lit.fn` over the signature `kgen::decl` builds.
  A body's calls are `kgen::call::{CallOp, CallIndirectOp}` (`kgen.call`,
  `kgen.call_indirect`), the first naming its callee by
  `kgen::param::callable::FuncSymbolAttr` (`kgen.func_symbol`, typed by the callee's
  declared `!kgen.generator`), `kgen::call::CallParamOp` (`kgen.call_param`),
  naming the requirement it calls by `kgen::param::type_attrs::GetWitnessAttr`
  (`kgen.get_witness`, typed by the requirement's `!kgen.generator`, which
  `lit::traits::requirement_declaration` signs), and
  `mojito::call::CallMethodOp` (`mojito.call_method`), any of the four carrying
  `mojito::call::CapturesAttr` (`mojito_captures`, `mojito::call::{captures,
  set_captures}`) when it records captured-owner accesses, each root slot a
  trailing operand (`CallOperands::captures`); `kgen::call::CallOpInterface` is
  upstream's `KGEN_CallOpInterface`, `kgen::call::RaiseEdgeInterface` splits a
  call's operands (`CallOperands`) and ports the emitter's
  `verify_error_region`, and `kgen::call::verify_symbol_uses`, which a reader
  runs after the op verifiers, checks each `kgen.call`'s callee against the
  module's generators or, for a symbol the module does not define, the
  op that declares it in the package the module links, as the context has
  loaded it
  (`kgen::module::{load_package, loaded_package, view_package}`, the first of
  which `GeneratorModule`'s build calls for the package a program links, and
  which imports each struct, trait, and function the package declares as a
  `lit.struct_decl`, a `lit.trait_decl`, and a `kgen.extern_generator` in a
  module of its own; `declare_package_function` adds a `_REMOVED_ARG` clone
  made since). `kgen::module::KgenModule` is upstream's `KGENModule`:
  `lookup_struct`, `lookup_trait`, and `lookup_function` find the op a symbol
  names, the module's own or its linked package's; `callee`, `declaration`,
  `function_type`, and `signature` read a function's declaration, once per
  op; `witness` and `callable_witness` read a struct's conformance tables
  (`StructDeclOp::{witness, callable_witness}`); and `witness_signature` and
  `call_requirement` find a trait's requirement (`TraitDeclOp::requirement`),
  its parents' included. `KgenModule::of_package` reads a loaded package alone.
  `TrivialTypes::{module, struct_member}` give a pass the one of its module,
  and `GeneratorModule::symbols` the elaborator.
  `lit::type_decl_info::TypeDeclInfo` is upstream's `TypeDeclInfo`: a
  `KgenModule` asked of a type handle. `struct_instance`, `field_types`,
  `struct_gep_fields`, `struct_member`, and `field_position` read a struct type's declaration at
  its arguments, through `kgen::declared_params::DeclaredParams::application`,
  and `copy_is_identity`, `register_passable`, `borrowed_in_register`,
  `drop_runs_no_code`, `copy_runs_no_code`, `flattened_singleton`, and
  `transparent_wrapper` classify a type, each answer kept. `translated_type` is the type LLVM translation sees
  (`translated_intrinsic_type` for an intrinsic's result, element by element),
  and the free `builtin_copy_is_value_read` says whether a `copy()` has no
  callee. `TrivialTypes::type_decl_info` gives a pass its
  module's, `FoldAdaptor::type_decl_info` a fold, and `KgenVerifier` holds its
  own. The elaborator asks the source module's, and the emitter's declaration
  pass one of the program's structs and traits
  (`GeneratorModule::declaring_types`).
  `TypeDeclInfo::owned_in_memory` reads the type's own native layout, over each
  struct's fields as its declaration spells them.
  `mojito::call::{CallAttr, CallIndirectAttr, CallParamAttr, MethodCallAttr,
  PayloadParamArg}` hold what a call
  keeps beyond upstream's slots. A body's memory ops are
  `pop::memory::{StackAllocationOp, StackAllocLifetimeStartOp,
  StackAllocLifetimeEndOp, LoadOp, StoreOp, ArrayGepOp, PointerBitcastOp,
  GlobalConstantOp}` (`pop.stack_allocation`, whose variable name rides a
  `Location::Named`, `pop.stack_alloc_lifetime_start`,
  `pop.stack_alloc_lifetime_end`, `pop.load`, `pop.store`, `pop.array_gep`,
  `pop.pointer_bitcast`, `pop.global_constant`, its `value` a
  `kgen::constant::Constant` at the result's element, with the address helpers
  `address_element`, `address_space`, and `pointer_struct`),
  `kgen::memory::{StructGepOp, GepIndex}` (`kgen.struct_gep`, its index known
  or a parameter expression, set and read through `set_gep_index` and
  `gep_index`), `lit::pointer::{RefToPointerOp, is_reference_pointer}`
  (`lit.ref_to_pointer`), and the `mojito::memory::PointerConvertOp` gap; each
  declares its effects through `effects::MemoryEffectsInterface`. A body's
  variant ops are `pop::variant::{VariantBitcastOp, VariantDiscrGepOp}`
  (`pop.variant_bitcast`, its index a `GepIndex`, and `pop.variant_discr_gep`),
  `kgen::variant::{VariantCreateOp, VariantIsOp, VariantGetOp}`
  (`kgen.variant_create`, `kgen.variant_is`, `kgen.variant_get`, checked by
  `verify_selected` and `selected`), and the `mojito::variant::{VariantTagOp,
  VariantTakeOp, VariantCopyOp}` gaps (`mojito.variant_tag`, R1408;
  `mojito.variant_take` and `mojito.variant_copy`, R3206), a construction's or
  a copy's member the `mojito_constructor` key (`mojito::variant::{constructor,
  set_constructor, constructor_effects}`), a symbol use
  `kgen::call::verify_symbol_uses` checks. Each declares its
  effects. A body's array ops are `pop::array::{ArrayCreateOp, ArrayRepeatOp,
  ArrayGetOp, ArrayReplaceOp}` (`pop.array_create`, `pop.array_repeat`,
  `pop.array_get`, `pop.array_replace`), each declaring its effects;
  a read's or a replace's index is checked as a `kgen.struct_extract`'s
  (`kgen::aggregate::index_value`). A body's SIMD ops are `pop::simd::{SplatOp,
  CastOp, BitcastOp, ShuffleOp, SimdSelectOp, ExtractElementOp,
  InsertElementOp, ReduceAndOp, ReduceOrOp}` (`pop.simd_splat`, `pop.cast`,
  `pop.bitcast`, `pop.simd_shuffle`, `pop.simd_select`,
  `pop.simd_extractelement`, `pop.simd_insertelement`, `pop.simd_reduce_and`,
  `pop.simd_reduce_or`), each declaring its effects; a shuffle's
  known mask is `pop::simd::known_mask`. A body's
  atomics are `pop::atomic::{AtomicRmwOp, AtomicCmpxchgOp, FenceOp}`
  (`pop.atomic_rmw`, `pop.atomic_cmpxchg`, `pop.fence`) and a `pop.load` or
  `pop.store` carrying an ordering (`pop::atomic::{is_atomic_access,
  verify_access_ordering}`), each ordering a `pop::atomic::Ordering` (a closed
  `AtomicOrderingAttr`, `#pop.atomic_ordering`, or a template's constant) and
  an rmw's combination an `AtomicBinOpAttr` (`#pop.bin_op`); its external and
  intrinsic calls are `pop::call::{ExternalCallOp, CallLlvmIntrinsicOp}`
  (`pop.external_call`, `pop.call_llvm_intrinsic`); one that yields nothing has
  no result. The attribute constants' form gaps are `mojito::foreign`'s keys;
  each op declares its effects, an atomic load's or store's by its ordering. A body's compile-time ops are
  `kgen::comptime::{RebindOp, ParamAssertOp}` (`kgen.rebind`,
  `kgen.param_assert`) and the `mojito::construct::{TypeConstructOp,
  TypeConstructExprOp, TypeConstructAttr}` gaps (`mojito.type_construct`,
  `mojito.type_construct_expr`). A body's aggregate ops are
  `kgen::aggregate::{StructCreateOp, StructExtractOp, StructConcatOp,
  StructLoadIndirectOp, LiteralStruct, literal_struct}` (`kgen.struct_create`,
  `kgen.struct_extract`, `kgen.struct_concat`, `kgen.struct_load_indirect`) and
  the `mojito::aggregate::{FieldGetOp, ClosureMakeOp}` gaps
  (`mojito.field_get`, `mojito.closure_make`); a closure's function is a symbol
  use `kgen::call::verify_symbol_uses` checks, and a nominal creation's fields
  are checked against its `lit.struct_decl`, or else its linked package's
  struct declaration, by `kgen::aggregate::verify_struct_creations`, which it
  runs, resolving the declaration through `TypeDeclInfo::struct_instance`. A
  body's scalar ops are `pop::scalar` (the lane ops `AddOp` through `TruncOp`,
  `CmpOp` with `CmpPredAttr`, `SelectOp`, `CastToBuiltinOp`,
  `CastFromBuiltinOp`, `StringSizeOp`, `StringAddressOp`, `DTypeToUi8Op`,
  `DTypeFromUi8Op`, `PointerToIndexOp`, `OffsetOp`; the `ScalarEffects`
  interface and the `fastmath`/`set_fastmath`, `simd_lanes`, `builtin_of`, and
  `index_scalar` helpers), MLIR's `index` dialect in `index` (`AddOp`, `SubOp`,
  `MulOp`, `DivSOp`, `FloorDivSOp`, `AndOp`, `ShrSOp`, `CmpOp` with
  `CmpPredicateAttr`), and
  the `mojito::scalar::{NotOp, OperatorCallOp, OperatorCallAttr,
  ScalarTruthOp}` gaps (`mojito.not`, `mojito.operator_call`, and
  `mojito.scalar_truth`, a scalar's truthiness test before `lower-lit`). A
  body's copies, moves, and register drops are the
  `mojito::lifecycle::{ValueCopyOp, ValueMoveOp, DropRegOp}` gaps
  (`mojito.value_copy`, `mojito.value_move`, `mojito.drop_reg`). Before
  `lower-lit` each names the member the emitter's site names, a copy's or
  move's as `mojito_constructor` and a death's as `mojito_destructor`
  (`mojito::lifecycle::destructor`), each a symbol use
  `kgen::call::verify_symbol_uses` checks (`kgen::call::callee_symbol`); one in
  a lowered body (`mojito::lifecycle::in_lowered_body`) names none
  (`verify_unnamed`), as drop elaboration calls each named site. A body holds
  no subscript: the emitter writes each as its accessor's call, and the import
  refuses one. A generator body keeping its variable slots, before `lower-lit`,
  holds `lit::var::{VarDeclOp, RefLoadOp, LoadConsumeOp, RefStoreOp,
  RefStructGerOp}` (`lit.var_decl`, `lit.ref_load`, `lit.load_consume`,
  `lit.ref_store`, `lit.ref_struct_ger`), which carry the form each is
  (`lit::var::Access`) and declare that form's effects through
  `effects::MemoryEffectsInterface`, and the `mojito::slot::{VarDeclareOp,
  RefProjectOp, StorageGetOp}` gaps (`mojito.var_declare`,
  `mojito.ref_project`, `mojito.storage_get`); its parameter slots are the
  generator's `mojito::slot::SlotsAttr`, a slot's type
  `mojito::slot::slot_type`, and a tuple's construction a `kgen.struct_create`
  carrying `mojito::slot::TupleMakeAttr`. Its references and loans are
  `lit::var::{RefLoadOp, RefStoreOp}` carrying no access,
  `lit::ownership::OwnershipUseOp` (`lit.ownership_use`),
  `lit::pack::{RefPackCreateOp, RefPackConcatOp}` (`lit.ref_pack_create`,
  `lit.ref_pack_concat`), the `mojito::slot::RefMakeOp` gap (`mojito.ref_make`,
  over a place's reference, `mojito::slot::is_place_reference`), and the
  `mojito::loan::{LoansEstablishOp, InteriorsInvalidateOp}` gaps
  (`mojito.loans_establish`, `mojito.interiors_invalidate`, carrying
  `LoansAttr` and `InvalidateAttr`, each slot they name an operand). Its
  destructions and ownership markers, before and after drop elaboration, are
  `lit::ownership::{MarkInitializedOp, MarkDestroyedOp}`
  (`lit.ownership_mark_initialized`, `lit.ownership_mark_destroyed`, over a
  place's reference carrying its `mojito::slot::PlaceAttr`
  (`mojito::slot::carried_place`), the latter of a slot carrying none for
  `consume.var`), and the `mojito::lifecycle::{DestroyOp, PointerTakeOp,
  PointerDestroyOp}` gaps (`mojito.destroy` for `mojito.destroy` and
  `mojito.destroy`, `mojito.pointer_take`, `mojito.pointer_destroy`, carrying
  their element as `mojito_element`). The `mojito` module holds the body,
  declaration, struct, trait, and region gaps (`BodyAttr`, `FnDeclAttr`,
  `StructDeclAttr`, `ConditionsAttr`, `TraitFnAttr`, `SpanAttr`,
  `UniquedLocAttr`, `TryErrorSlotsAttr`, `ATTR_KEY_MOJITO_NEXT_VALUE`),
  `location::{span_location, location_span, arguments_location,
  argument_spans}` maps source spans to and from locations,
  `location::{LocationUniquer, uniqued, uniqued_copy}` holds each location of
  the lowering's import once in the context, `inventory::{DIALECT_OPS,
  DialectOp}` lists every op with the tests of its rules, and
  `print::canonical_text` prints the verified module the elaborator reads, its
  given names erased, behind `mojito emit-dialect` (`src/main.rs`
  `stage_emit_dialect`). `mojito::cast::UnrealizedConversionCastOp`
  (`mojito.unrealized_conversion_cast`) is MLIR's builtin cast, the gap step
  3's split lowering passes need, and
  `reconcile_unrealized_casts::{ReconcileUnrealizedCastsPass,
  reconcile_unrealized_casts, PASS_NAME}` is MLIR's
  `reconcile-unrealized-casts`, a Pliron `Pass` that refuses a surviving cast
  by name (`docs/notes/dialect-lowering.md`, decision 5).
  `dialect_legality::{DialectLegality, AttrContainer, DialectLegalityErr,
  check_dialect_legality, LegalityCheckPass}` ports pliron#337's legality check
  until a release carries it (R3199). `mojito-pliron`'s `kgen_to_llvm` is the lowering through the
  dialects, the only native lowering (`docs/notes/dialect-lowering.md`):
  `lower_to_llvm` runs the pipeline over a concrete module; `finish_staged`
  places the elaborator's module for the lowering
  (`lowering_detail::place_for_lowering`) and runs the final passes over its
  `kgen.func` ops through `mojito-dialect`'s
  `transforms::finish::{finish_concrete, FinishPlan, FinishError, Timed, timed,
  run_named}`, which the VM's `run` shares (`run_named` runs a fragment's
  interpreter passes), ending the optimizing pipeline with
  `mojito_dialect::transforms::translation_check:: {TranslationCheckPass,
  PASS_NAME, Untranslatable}`, what LLVM and its verifier refuse of the module
  (a type, an intrinsic's index, an atomic read-modify-write's or
  compare-exchange's ordering), whose `Untranslatable` the lowering's `refusal`
  reads as `PlironErrorKind::Instantiation`; `lower_native` lowers the module
  `finish_staged` leaves. `mojito_pliron::lower_staged_to_llvm`, the half of
  `mojito_pliron::compile_staged` before the cleanup passes (`LoweredModule`),
  runs both, as its two steps `finish_staged_program` and
  `lower_finished_to_llvm`, exporting every entry but the `main` and
  `__toplevel__` the executable wrapper calls, and
  `tests/heavy/dialect_path.rs` runs the parity manifest's fixtures through it,
  under the `DIALECT_RUNS` ratchet, the `REFUSALS` causes, and the
  `DIVERGENCES` fixtures, each owned by an open entry;
  `lower_kgen_to_llvm::{LowerKgenToLlvmPass, PASS_NAME}` is upstream's
  `lower-kgen-to-llvm`, `lower_global_pop_to_llvm::{LowerGlobalPopToLlvmPass,
  PASS_NAME}` its `lower-global-pop-to-llvm`, which lowers
  `pop.global_constant` and the pointer and aggregate `kgen.param_constant` ops
  from interned globals (`lower::{string_global, image_global, StaticImage}`,
  `store_image`), over `constants::{ConstantData, lowers_to_data, is_constant,
  materialized, scalar_constant, spelled_constant}`, which read a constant op's
  closed value and materialize it by `mojito_dialect::materialize`, and `pop.external_call`
  as a C call of its libc callee, over `lower::{c_function_type,
  c_result_signed}` (`lower_global_pop_to_llvm/externs.rs`), declaring each
  callee once in the module by `llvm_lowering_utils::declare_function`, with
  `mjrt_trap` when a check the next pass writes calls it
  (`lower_pop_to_llvm::traps`), and then, as one group `on_each_function` nests
  on each `llvm.func`, `lower_pop_to_llvm::{LowerPopToLlvmPass, PASS_NAME}` its
  `lower-pop-to-llvm`, which lowers the scalar and zero-sized constants, the
  scalar `pop` ops, the `index` ops, and `mojito.not` by the `lower::ScalarTy`
  of their operands (`lower_pop_to_llvm/arith.rs`), trapping a zero divisor by
  a `mojito.trap_if`, and the memory, address, and `pop.array` ops
  (`lower_pop_to_llvm/memory.rs`), and the `pop.simd` ops, `pop.bitcast`, and
  the lane ops over multi-lane lanes as LLVM vectors loaded from and stored to
  the values' storage (`lower_pop_to_llvm/simd.rs`, beside
  `pop.call_llvm_intrinsic`, by `lower_llvm_intrinsic`), the atomic ops as
  LLVM's atomics, over `lower::{sync_scope, llvm_ordering, rmw_kind,
  scalar_bytes, atomic_element}` (`lower_pop_to_llvm/atomics.rs`);
  every pass loads and stores a value through an address by
  `llvm_lowering_utils::{load_value, store_value}`, which copy it by
  `llvm_lowering_utils::copy_value` (a multi-lane SIMD value by
  `lower::multi_lane_simd` one vector load and store), and
  `lower_control_flow::{LowerControlFlowPass, PASS_NAME}` its
  `lower-control-flow`, which lowers the structured region ops and `lit.try` to
  blocks and branches by `hlcf::control_flow_tree`, copying an aggregate along
  each edge, and then each `mojito.trap_if` (`mojito::trap::TrapIfOp`) to a
  branch into the function's one block for its category (`lower_traps`), and
  `reconcile-unrealized-casts`. `lowering_detail::place_for_lowering` gives
  each op its source location, and `debug_info_to_llvm::{DebugInfoToLlvmPass,
  PASS_NAME}`, upstream's `convert-debuginfo-to-llvm`, run last, turns it into
  the location the debug information comes from.
  `guard_pointer_offsets::{GuardPointerOffsetsPass, PASS_NAME}`, run first,
  checks each address a `pop.offset` derives by `mjrt_pointer_status` before
  its first access. Its unit tests lower modules in dialect text
  (`kgen_to_llvm/tests/*.mlir`). They share one
  `type_converter::{TypeConverter, is_empty, is_llvm_type}`, which reads the
  module's `lit.struct_decl` and `lit.trait_decl` ops through a `TypeDeclInfo`
  as it converts a type's handle, so
  `erase_type_symbols::{EraseTypeSymbolsPass, PASS_NAME}` erases them after the
  last pass that converts one, and the builders of `llvm_lowering_utils` (upstream's
  `LLVMLoweringUtils`: `insert`, `cast`, `pointer`, `integer`, `byte_offset`,
  `entry_storage`, `mem_copy`, `load_value`, `store_value`, `entry_block`,
  `yielding_block`, `enclosing_function`, `symbol_name`, `runtime_type`,
  `declare_runtime`), and one `thunks::Thunks`, the native signature
  `lower-kgen-to-llvm` records for each function and the `invoke` thunks the
  passes intern by `lower::thunk_function`; `lower::lane_suffix` names an
  intrinsic's lane; `legality::LlvmLegality` is the check of the finished
  module, and `legality::LeftoverOpFirst` has a refusing pass name the op no
  pass converted. Its signatures come from `lower::native_signature`, fed by
  `mojito_dialect::call_bindings::{parameter_bindings_of, slot_types}`. Its calls (`lower_kgen_to_llvm/calls.rs`) convert
  `kgen.call` by the callee's signature and `kgen.call_indirect` by
  `lower::contract_abi`, the callable-value ABI;
  `tests/dialect_lowering_test.rs` pins it on whole programs. Its returns: an
  aggregate result copied into the sret pointer, a raising function's ok payload
  and tag written into its outcome, and `lit.error_return` copying the error
  slot, the value `mojito.body` names (found by `export::value_register`), into
  the outcome under the error tag. A fieldless typed error's slot
  (`StopIteration`) holds no `MjError`: its error return writes the static
  message `Name()` over a `mjstr_<n>` global (`lower::string_global`), and a
  raise edge into it releases the outcome's `MjError` by the drop glue of
  `lower_kgen_to_llvm/drops.rs`. Its struct ops and the `mojito.field_get` and
  `mojito.closure_make` gaps (`lower_kgen_to_llvm/aggregates.rs`) check a
  closure's target by `lower::contract_target_disagreement`. Its `kgen` variant
  ops and the `mojito.variant_tag`, `mojito.variant_take`, and
  `mojito.variant_copy` gaps (`lower_kgen_to_llvm/variants.rs`) move or copy a
  payload by the `__moveinit__` or `__copyinit__` it names when the module
  defines it; `pop.variant_bitcast` is the payload's address
  (`lower_pop_to_llvm/memory.rs`). `llvm_lowering_utils::trap_if` writes the
  `mojito.trap_if` each pass checks by; `llvm_lowering_utils::cast` finds the
  value an operand was cast from, as MLIR's `ConversionValueMapping` does, or
  its cast to the type, before it writes one where the value is defined;
  `llvm_lowering_utils::{replace_converted, replace_uses}` give a converted
  value to its readers, cast back only for those yet to convert that
  `awaits_setup_read::reads_uncast` says need it, by how much of an operand's
  type each op's lowering reads, and `erase_converted` erases a converted op
  with each cast it read last; and `type_converter::TypeConverter` caches each
  type it converts or lowers (`lower_ty`) and each struct's fields
  (`struct_fields`, a `StructFields`). `CompiledProgram::source_point` places a
  span for the locations.
- `machine/` owns the register VM, `backend::VmBackend`
  (`docs/vm-memory-plan.md`): the elaborator's finished `kgen.func` ops over an
  emulated byte address space at the native layout, for programs and
  compile-time applications alike. `runtime.rs` holds its vocabulary
  (`RuntimeError`, the `UNINIT_READ` trap,
  `integer_dtype_bits`, and the host text `strerror_text`/`float_display`), and
  `crossing.rs` what compile-time evaluation shares (`CTFE_FUEL`,
  `literal_value`, `is_nominal_tuple`). `machine/memory.rs` owns
  `AddressSpace`, the allocation table (an address is `allocation_id << 32 |
  byte_offset`, id 0 null, ids never reused; each allocation its bytes, a
  per-byte init mask, an `AllocationKind` (`Stack`, `Heap`, `Constant`,
  `Comptime`, `Code`; `Constant` and `Code` read-only, `AddressSpace::constant`
  writing a `Constant` once), and a liveness flag) and `Held`, a value's bytes
  with their init mask, which an aggregate load, a store, a call operand, a
  result, and a region transfer carry. `machine/registers.rs` owns `Block`, a
  frame's register block: its bytes and per-byte init mask, which only an op
  whose result may hold no value in some byte writes. `machine/load.rs` owns
  `LoadedProgram`/`LoadedFunction`, upstream's `FunctionIRBytecode`: each
  register's `Slot` in the frame's register block (by `LayoutCx`), each
  `pop.stack_allocation`'s and each by-address parameter's storage offset in
  the frame's one stack allocation (`FrameLayout`), each function's parameter
  `Binding`s (`call_bindings::entry_parameter_bindings_of`: by value, by
  address, or an initializer's `out self`) and entry registers
  (`Param`), each call's callee index and `Operand`s, each field's, element's,
  and payload's byte offset (an aggregate op loading as `Op::Assemble`,
  `Replace`, `Extract`, or a `Variant*` op, and a constructor a
  `mojito.value_copy`, `kgen.variant_create`, or `mojito.variant_copy` names as
  a `Call` writing the `Variant`'s tag first), and each op decoded to an `Op`,
  in program order, with an op the engine does not run loading as
  `Op::Unsupported("vm: <op>…")`. The VM runs concrete `kgen.func` ops, which
  hold no slot or place. Each op kind has one decoder over registers
  (`Loader::decode_const`, `decode_call`, `decode_load`, `decode_pop`,
  `decode_make_variant`, …), which `machine/dialect.rs`'s `try_decode_op`
  dispatches to over a `kgen.func`'s op (`LoadedProgram::load_module`,
  upstream's `FunctionIRBytecode::compile`): a value is the register its name
  `r<N>` gives it, its type the value's `TypeHandle`, and the
  frame and bindings come from `Loader::frame` and
  `entry_parameter_bindings_of` over the declaration read at its op and its
  entry block: each parameter as the callee's entry block takes it, before
  `lower-arg-conventions` and after. `operand_form` (`machine/load.rs`) decides
  how `decode_call` and `VmBackend::indirect` bind each operand against that
  entry. The loader lays out the function's blocks (`LoadedFunction::{blocks,
  place_block}`, a `LoadedBlock` each: its first op, its length, and its
  `Term`, the VM's own terminator, a compile-time one loading as
  `Term::Unsupported`) and its region ops: a region op the cursor runs
  (`hlcf.if`, `hlcf.loop`, `hlcf.match`, `lit.try`) loads as
  `Op::Region(RegionOp)`, naming each region's block and arguments
  (`dialect.rs`'s `region_op`), its regions laid out after its block in source
  order (`cursor_regions`, a `lit.try`'s stub `else` left out), and
  `dialect.rs`'s `decode_terminator` reads each terminator as `export` does. A
  `kgen.source_loc` loads as the point `SourceLocOp::reported` gives, as the
  lowering materializes it (`lower_kgen_to_llvm.rs`'s `convert_source_loc`). A
  SIMD op or an LLVM intrinsic call goes through `vector.rs`'s shared decoders
  (`decode_splat`, `decode_shuffle`, `decode_intrinsic`, …). `LoadedProgram`
  owns each called signature (`Contract`) and each `LoadedFunction` its name and
  parameter count, so the engine, the compile-time evaluation, and the freezer
  read no op once a program is loaded. `VmBackend::load_fragment`
  (`Backend::load_fragment`) loads a fragment module's `kgen.func` ops into a
  `ConcreteProgram`, laid out by the structs the module declares, each `kgen.source_loc` the placeholder
  (`SourceLocations::Placeholder`). `VmBackend::run_module`
  (`Backend::run_module`) loads a finished concrete module's `kgen.func` ops
  and runs them through `run_loaded`, the entries found by the instances the
  elaborator mapped them to. `machine/access.rs` runs the memory ops
  (`pop.stack_allocation`, `pop.load`/`pop.store` as `Op::Load`/ `Op::Store`,
  the GEPs `Loader::{decode_struct_gep, decode_variant_bitcast, gep}` decode to
  `Op::Gep`, `mojito.store_to_mem`, `pop.offset`/`pop.array_gep`, `atomic`, and
  `mjrt_alloc`/`mjrt_free`) over the address space; each `pop.stack_allocation`
  op owns storage in its frame (`Loader::allocation_sites`, `FrameLayout`),
  reused each time it runs. `machine/lanes.rs` owns `Shape`, a lane register's
  bytes read into and written from the shared evaluators' `Lane`s.
  `machine/mod.rs` owns the frames, the driver (`VmBackend::drive`, stepping
  each frame's `RegionCursor`, a call a pushed frame bound by its operands),
  and `execute`, which runs `const`, `binary`, `unary`, `pop`, and `select`
  through `mojito_dialect::mlir`'s lane evaluators, and the aggregate ops over
  the register block, a tag's read trapping on a byte holding no value.
  `machine/vector.rs` decodes and runs (`vector::execute`) the lane ops:
  `simd.*` by lane through `splat_lane` and `cast_lane`, `pop.bitcast` as a
  copy of the operand's bits (a `bool` vector packing one bit per lane),
  `pop.call_llvm_intrinsic` through `llvm_intrinsic::evaluate`, and
  `pop.cast_to_builtin` as a byte copy. `machine/constants.rs` decodes a
  `const` the lane encoder does not cover through the materializer
  (`Op::Materialize`, an `Image` whose relocations `VmBackend::realize`
  resolves when it runs: a text interned once into a `Constant` allocation with
  a trailing NUL, `VmBackend::intern`; a function's `Code` address; fresh
  `Heap` or `Comptime` memory), `pop.string.size`/`pop.string.address` as the
  `MjStrDesc`'s `len`/`data` words, `pop.global_constant` as
  `Op::ConstantAddress` (`Loader::decode_global_constant`, a `Constant`
  allocation written on first run), and `mojito.closure_make` as
  `Op::MakeClosure` (`{invoke, env}`, `env` a per-frame `Stack` record of one
  address per captured place, freed with the frame). `kgen.call_indirect` is
  `Op::CallIndirect`, run by `VmBackend::indirect`: the callee is the function
  whose code `invoke` addresses, bound its `out self`, each `env` address, then
  each operand. `machine/host.rs` owns `Callee` and `Host`: `pop.external_call`
  of the libc allowlist and of `mjrt_fmt_f64`/`mjrt_abort`
  (`Loader::decode_external`, checked against `rt_abi::RT_SYMBOLS` or
  `ffi::callee`), run over the address space by `VmBackend::external`,
  descriptors 1 and 2 appending to the captured output. `machine/mod.rs`'s
  `poisoned` is LLVM's poison rule: an op computing over a register byte that
  holds no value leaves its result holding none instead of running, while an
  integer division by one, an access through an undefined address, and an
  undefined heap or host operand trap; an extraction carries the mask. A call's
  raise edge loads as `load::Edge` and a raising function's error slot as
  `load::ErrorSlot`. On `lit.error_return`, `VmBackend::error_of` reads the
  slot. `VmBackend::raised` sets the caller's flag and writes its error slot,
  and `VmBackend::returned` clears the flag on a return. An error no call
  catches is `VmBackend::unhandled`'s `unhandled error:` report, an `Error`'s
  `String` read by `VmBackend::string_text` (`load::Report`). The `Error`
  message field's name is `runtime::ERROR_MESSAGE_FIELD`. `machine/comptime.rs`
  owns compile-time evaluation on the VM, upstream's
  `IREvaluator::evaluateApplyLike`: `VmBackend::evaluate` loads a
  `ConcreteProgram` fragment's ops once (`ConcreteProgram::loaded`, a
  `LoadedFragment`), thaws each argument through the materializer (`thaw`; a
  by-address or `ref` argument into fresh `Comptime` memory), runs the call
  under fuel (`burn`, per frame, op, and transfer), and freezes the result from
  its typed bytes (`Freezer`, a struct named by its static type, a pointer
  walking the allocation it addresses, an erased pointee read at the type
  `record_held` recorded for its `mjrt_alloc` or `mojito.store_to_mem`).
  `gated` runs the ops whose meaning depends on evaluation
  (`is_run_in_comptime_interpreter`, and the atomics, intrinsics, and
  out-of-range float-to-integer casts the interpreter refuses). A register of a
  type with no native layout (`LoadedFunction::attributes`) holds its value in
  the frame's attribute table (`Op::Attribute`, a call's `attribute`
  destination), legal only under evaluation. `kgen.source_loc` loads as the
  materialized `SourcePoint::parameter_context()`, and `mojito.literal_materialize` as
  the materialized literal. `Backend::compile_time` makes the elaborator's VM,
  and `Backend::evaluate` runs an application on it. A run keeps
  `__toplevel__`'s variables as the bytes its frame held when it returned
  (`VmBackend::capture`) and freezes them by name (`freeze_bindings`), which
  `compiler::final_bindings` turns into the `Binding`s the CLI's snippet dump
  and the evaluator tests read: a name and the constant's text.
  `machine/load.rs`'s `Trace` marks each error slot holding an `Error` or
  `String`, the function's own and each `try`'s, so the test-only lifecycle log
  (`enable_lifecycle_log`/`lifecycle_log`) records a raise when a
  `lit.ref_store` writes one and a catch when a raise edge or a `try` slot
  takes one, the sequence Pliron's `mjrt_trace` lane compares against;
  `set_input_override` serves standard input from a buffer (`Host::set_input`).
- `machine/regions.rs` owns `RegionCursor`, a frame's position through the
  region ops it is inside, upstream's interpreter `pc`, each level holding its
  region's `BlockId` and the index of the op it is at: `enter` is each
  `RegionOp`'s `interpret`, `transfer` each `Term`'s (a region exit resolving
  by `RegionFrame::names`, `lit.try.yield` moving to `else` or past the `try`),
  and `catch` unwinds a `lit.try_raise` naming a `TryLabel` to that `try`'s
  handler the raise indexes (`RegionRef::TryHandler(index)`), the error already
  in its slot. It reads and binds registers through `RegisterFile` (whose
  `holds_true` fails on a condition holding no value), which the VM implements
  over its register block (`machine/mod.rs` `Registers`).
- The VM answers no call by name: a `call` names a program function, and
  concrete ops hold no `mojito.call_method` and no subscript naming its
  accessor, which `ensure-no-parameters` and the ops' verifiers enforce.
- A one-field struct declaring register-passability unconditionally is
  held as its field's value. On the VM that is the struct's native
  layout, one field at offset 0. Pliron's type translation holds it so
  too: `lower_ty` (`lower/types.rs`) classifies every type through
  `TypeDeclInfo::translated_type`, so every op of the dialect lowering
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
  package's (`comptime::Imported`, its interfaces with the compile's context)
  elaborated SIMD, `!kgen.type`, and `!kgen.string` aliases, reading no package declaration; `elaborate_prepared`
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
  `comptimes`, `module_values`, then `comptime_literals`, each holding module
  constants alone, and
  `Checker::module_constant_value`); a local
  binding of an application, or of a field chain of one, is read the same
  way (`Checker::local_comptime_application`). A closed local binding is
  bound to its parameter expression, a constant one through
  `Checker::closed_constant_expression`; `conforms_to(T, Tr)` is a `Bool`
  parameter value (`Checker::conformance_query`, closed for a closed
  type, a `Conforms` node `native::mono` decides per instance, with every
  other proposition of a parameter constant and the operators above it,
  through `QueryEvaluationContext` in `Specializer::param_constant`; a predicate
  alias read as a value binds every in-scope type binder, the enclosing struct's
  included, through `Checker::in_scope_type_binders`, and
  `Checker::constraint_proposition` states a type identity over an open binder
  as `proposition::identical` for the instance to decide); and a
  vector-annotated scalar is its splat (`Checker::splat_at_annotation` for a
  module constant, the materialized slot for a local, `comptime_binding`). A
  crossing (`materialize[X]()`, `comptime(e)`) is the check's alone
  (`infer_template_materialize`, `infer_template_comptime`), which owns
  every crossing rejection (`Checker::reject_display_crossing`).
- No method or `def` is cloned, per call or per instance: a `comptime
  if`/`comptime for` over a method's own binders or its struct's stays in its
  template (`comptime/elab.rs:def_body`). Every generic `def` keeps its
  template at every call; a `DType`- or lane-keyed `def`, overloaded or not, is
  an ordinary generic `def`. An associated type its body names is solved below
  the waist, from `StructTypes::associated`, or for a parameterized
  member (`C.IteratorType[o]`) from `StructTypes::parameterized`
  (`PayloadAssociatedType`, `PayloadAssociatedParameter` in
  `mojito-dialect/src/mojito.rs`, a value parameter keyed by its binder,
  built by `ParameterizedMember::checked_fact`)
  (`StructInstance::associated_type` over `struct_instance`,
  `native/mono/evaluator.rs`, reading the row through
  `StructDeclOp::associated_member`, which pairs the member's type and value parameters with the application's
  arguments; the template's origins, the struct's own included, bind through
  `checker::origins::subst::substitute_origin_params`, and a deferred `mut=`
  argument stays its own reference). A struct's origin binders, in place in its
  `param_decls`, key an instance's origin
  arguments, so `StructDeclOp::associated_type` binds a member template's
  `Self.o` with the member's own origins. A struct instance's layout is owned by
  `kgen::declared_params::DeclaredParams`: an instance holds one argument per
  declared parameter, each origin and each origin's `mut=` value in place;
  `Checker::place_origins` (`origins/construct.rs`) is the one builder from an
  argument view and origins, writing each `mut=` slot through a callback
  (`Checker::origin_mutability_slot`, via `Checker::place_struct_origins` and
  `place_struct_bracket`, an explicit `mut=` keyword's value kept in
  `StructBracket::mutabilities`);
  `DeclaredParams::governed_origin_position` finds the origin binder a
  `mut=` binder's value follows, the first naming it that is no raw
  `_mlir_origin` binder (`is_raw_origin_binder`), for every phase (the
  checker's AST-level `Checker::governing_origin_at`, over
  `TypeParam::is_raw_origin_binder`, before classification);
  `DeclaredParams::aligned` pairs a list of binders with an instance's
  arguments by kind, a struct's whole declared list with an instance of any
  shape, an erased one or an argument view without its `mut=` slots included;
  `DeclaredParams::{instance_params, instance_view}` are the binders an
  elaborated instance holds by position, every one but an
  origin; `DeclaredParams::applied_view` the binders a compile-time
  application's arguments bind, a lifted function's origins among them, each
  the value `DeclaredParam::applied` spells; `DeclaredParams::view` is an instance's arguments for its argument
  binders, which the checker reads through `StructInfo::view_arguments` and the
  passes and the elaborator through `StructReads::view_arguments`. The
  checker's comparisons leave a `mut=` value both origins bind to them
  (`Checker::converts_by_origins`, `defer_bound_mutability`, `checker.rs`); a
  layout ignores every one (`TypeDeclInfo::translated_type`, over the declared
  list or an elaborated instance's binders, so by `discharge_rebinds` and the
  verifier's rebound-place terminal type, and by the checker's rebind check); the
  elaborator keys an instance on each closed one
  (`StructCatalog::closed_mutability`, in `close_type`, which reads a slot
  over a binder the instance binds before an erased origin), erasing one no
  binding decides to `_REMOVED_ARG`, spells a member's owner arguments with
  them (`unify::owner_argument`, `owner_instance_ty`, `Specializer::enqueue`,
  `bind_static_receiver`), and binds a member's read of one from its owner
  instance (`unify::bind_mutability_args`, an erased slot left removed), and
  `inline-parametric` binds a callee's (`Arguments::mutabilities`, with each
  origin, a collector's included, by `Arguments::origins`). A member's
  receiver and every own-type spelling in its body are upstream's `Self`, the
  struct at every declared parameter (`DeclaredParams::own_arguments`, read by
  the emitter's `own_type` and the checker's `StructInfo::self_instance`); the ops' verifiers
  check a member call at the owner instance its `Self`-typed operand carries
  (`kgen/call/verify.rs`, over `TypeDeclInfo::struct_instance`), and the
  elaborator lets an erased `_REMOVED_ARG` solution bind nothing
  (`unify::bind_value`).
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
  or parametric alias's as its checked `DeclaredParams`, as upstream reads
  the resolved struct type: `auto_parameterize/
  parameters.rs`'s `Parameter::{of_source, of_checked}` give each
  parameter its role (`Role`: an origin binder, its `mut=` `Bool`, its raw
  `_mlir_origin` binder, from `DeclaredParams::raw_origin_source` and
  `DeclaredParam::mutability_binder` for a package struct), its keyword-only flag
  (`PassingKind::Kw`), the siblings it reads, and a binder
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
  a conformance compares a requirement's own origin binders renamed to its
  witness's, in its types and its view result alike. A struct's unbound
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
  `conversion::bool_at` converts to and from;
  `ref_binder_display` gives the pin's `x_is_mut` spelling, which
  `param_lists::first_unbound` and the method overload rank read, and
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
  `ParameterEvaluator::set_decl_binding`.
- `comptime/synth.rs` also owns the vector-alias bound fold.
- `crates/mojito-symbol/src/type_key.rs` owns the walk that spells a type's
  key and an instance's name. It is one walk over the trait `KeyForm`, whose
  form over the dialects' handles (`mojito_dialect::mangling::HandleForm`) only
  opens their nodes for it and spells no key of its own. `crates/mojito-dialect/src/display.rs` prints a type, a
  parameter, or a value from its handle. It
  prints with a `PrinterContext`, upstream's `ASTTypePrinterContext`: a pass's
  (`source`) shows a closure's storage by its symbol, and a diagnostic's
  (`Checker::printer`) as its closure trait. A diagnostic's reads its
  declarations through `PrinterDeclarations`, which the `Checker` answers from
  its tables: the closure's trait, a struct's infer-only parameters
  (`eliding_infer_only`), and the names of the origins in scope
  (`naming_origins`). `Checker::printed_type_with_origins`
  prints a type by its handle, and `printed_origin_key` prints an origin.
  `reflected_names::unqualified_type_name` is a diagnostic's unqualified name.
- `mojito_dialect::mangling` owns `member_table_name` below the check, the one
  mapping from a type to the concrete declaration whose member table a
  backend or `SymbolTable::type_uses` reads: a struct's own name, a closed
  `SIMD` type's `SIMD` instance, a string literal of known text its
  `StringLiteral` instance (declared by
  `Specializer::declare_table_instance`). An instance argument
  that is a string literal type spells its text byte-escaped
  (`KeyMode::Instance`), so `f[StringLiteral["a(b".value]]` and
  `f[StringLiteral["a)b".value]]` are two instances.
- A `DType`, a vector, and a `Bool` hash through their declared
  `__hash__` (`std.builtin.dtype`, `std.simd`, `std.builtin.bool`), and a
  `Variant` through its library `__hash__`, which calls each alternative's
  requirement.
- `crates/mojito-symbol/src/symbol.rs` owns the string identities
  (`is_stdlib_string_struct`/`is_stdlib_string_span_struct`;
  `LangMethod::StringFromStringLiteral`, the literal→`String`
  wrap the emitter emits), the list-literal initializer predicate
  `is_list_literal_constructor` (the checker's display construction and mono's
  `Array` parameter-value construction), its set counterpart
  `is_set_literal_constructor` (the checker's `set_literal_constructs` and
  `display_construction`, which spells a set display as that constructor's
  call; `record_comprehension_construction` records the empty constructor and
  the insertion method on a comprehension's `CollectionConstruction`), its dict
  counterpart `is_dict_literal_constructor` (the checker's
  `dict_literal_constructs` and `display_construction`, which spells a
  dictionary display at any struct type, and an empty `{}` whose initializer's
  `where` clause holds, as that constructor's call over two list displays), and
  `materialized_pack_element` (`checker/generics.rs`), the type a type pack's inferred element
  takes, its origins kept (`Specializer::witness` reads the member a call or
  subscript through a bound names from the receiver template's witness table,
  failing where the struct records none, as upstream's `#kgen.get_witness` fold
  does; `mono/infer.rs:bind_static_receiver` binds a struct's parameters from
  the receiver type a static call records, which
  `checker/method_calls/statics.rs:record_static_receiver` types from the
  selected static's one binding of its struct application (`StaticReceiver`,
  which `infer_struct_static_call` returns) and the emitter copies into the
  call's static receiver (a static method's `Self.n` is a parameter constant of
  the struct's binder, which the checker records as
  `CheckedOp::ParamConstant`), and `infer_call` binds a `def`'s own type
  parameters from the arguments the checker solved, which the call op's
  `CheckedCallee::instantiated_args` carries into the `kgen.call`, and a
  method's own from the call's `NodeFacts::method_instantiation`, sealed into
  the same field, into the `mojito.call_method`, inferred value parameters
  included, which take no slot; a construction's record,
  `Checker::record_construction_instantiation` (`checker/declarations.rs`),
  holds the struct's arguments then the constructor's own, value binders
  included, which `Checker::solve_constructor_own_params` binds from an
  explicit `T.__init__[ks]` list and solves from the arguments against the
  parameter types, both at the struct's binders, its own origin binders in the
  same solve (`resolve_call_params`), as a method's are (`OwnParameters`, whose
  `declared` is the own whole list the record takes), and solves an `@implicit`
  conversion's own from the source type, and a `ref[o]` parameter's own origin
  binder and its `mut=` binder from the source expression's place, as the
  initializer's call on it (`Checker::conversion_constructor_parameter` under
  `source_conversion_constructor`, `lent_reference_solve_pair` in
  `checker/call_inference.rs`), which `record_selected_conversion` records
  after the struct's prefix in the conversion's instantiation, the prefix of
  the instance the constructor builds (`Checker::conversion_constructed`, a
  view source's place placed by `Checker::instance_with_origin`, `checker.rs`), and a
  converted default carries that record as
  `ArgDefaultPayload::Construct`'s `arguments`, which
  `mojito_emit::call_defaults`' private `omitted_argument` substitutes at each
  call — a construction's own bracket is the type's alone, so the own arguments
  reach the ops only in this record — and `infer_call` binds a construction's
  from its declaration's first parameter); the checker closes a method's own
  value binders, and its member reads on concrete subjects, in its result
  (`Checker::close_method_values`, through the bound-receiver path too);
  `split_method_symbol` splits a lowered method symbol from its receiver at the
  last `.` outside brackets (an instance's baked `SIMD[DType.float32, 2]` keeps
  its `.`; the ops' verifiers and the monomorphizer parse method symbols
  through it), and `lifecycle_constructor` recognizes a construction through an
  overload or an owner-less instance (`Box.__init__$mono`).
- A closed bracket argument is compile-time data on its call: the checker's
  `folded_parameter_attributes` (`checker/call_inference.rs`, over
  `bracket_argument_slots`, over `call::match_parameter_slots`) makes each
  value-shaped argument solved to a `PayloadTyArg::is_parameter_attribute` value (a
  string, a closed scalar, vector, or aggregate, or a
  function-valued residual: a forwarded callable binder
  `g[f]()` or a `#kgen.bind_params` over one) the call's bracket attribute,
  keyed by declaration (`DeclaredAttributes`), merged into the recorded ones by
  `Checker::record_folded_bracket_attributes` (a generic call's, a method's, a
  static's, a construction's over the struct's whole declared list), so the
  checked call carries it as `CheckedParamArg::Attribute`;
  `Emitter::unnamed_param_args` lowers no code for any bracket argument of a
  call, that attribute or an argument over the caller's binders alike: each
  slot names its declaration and holds no register, the call's
  `instantiated_args` carrying the value (an indirect call through a generic
  callable always carries them), as `kgen.call`'s callee attribute does. The
  calls' verifiers (`kgen/call/verify.rs`) check an operand against its
  declared type closed under those arguments and the receiver struct's, bound
  by `ParameterEvaluator::set_decl_binding`
  (`mojito-dialect/src/kgen/parameter_evaluator.rs`).

## Change Routing

| If you change… | Start at… | Also inspect… |
|---|---|---|
| Syntax or AST shape | [`grammar.md`](grammar.md), `parser.rs`, `ast.rs` | Parser tests, `frontend.md`, feature matrix. |
| A `case` pattern, a destructuring target, or a `case` condition | `parser/patterns.rs` (`parse_match`, `parse_condition`, `parse_guard`, `parse_target_display`, `parse_loop_target` for `for` and comprehension targets, `expr_to_target`), `ast.rs` (`MatchPattern`, `DestructureTarget`, `Condition`, `MatchCase`) | `visit.rs` (`walk_pattern`, `walk_target`, `walk_condition`), `checked.rs` (`CheckedCommand`, `CheckedTarget`, `CheckedCondition`; no pattern crosses the check), every AST walker (`module.rs`, `comptime/rewrite.rs`, `explicit_destroy.rs`), `docs/notes/pattern-matching-evidence.md`. |
| Argument binding | `call.rs` | Checker adapters, the VM's parameter `Binding`s, and call-parity tests. |
| Whether a struct method constructs a vector at a lane its own parameters spell | `mojito-ast/simd_width.rs` (`method_constructs_at_own_lane`) | No caller in the workspace. |
| An AST walk (read-only `Visitor`, in-place `MutVisitor`; patterns and targets have their own hooks) | `mojito-ast/visit.rs` | `comptime/pack_qualification.rs`, `ast::stamp_source`, `checker/rebind.rs`. |
| Overload identity | `symbol.rs` | Checker selection, declarations, symbol/rejection tests. |
| Type rules | `checker.rs` or focused checker child | `CheckedProgram`, negative checker tests. |
| Ownership/destruction | `crates/mojito-dialect/src/transforms/check_lifetimes.rs` and its `check_lifetimes/` submodules, with the shared rules in `mojito_dialect::{move_lattice, loan_lattice, interior_lattice, value_set, destructor_rules, register_loan_lattice}` | The slot and place ops, `tests/dialect_passes/check-lifetimes/`, ownership and drop tests. |
| Runtime behavior | `crates/mojito-vm/src/machine/` or `runtime.rs` | VM tests and file fixtures. |
| Pipeline ordering | `compiler.rs` | CLI, architecture doc, compiler tests. |
| Support status | `docs/features.md` | Roadmap/todo only if future work changes. |

## The compile-time loop (2026-10-03)

- `hlcf.comptime_for` (`mojito-dialect/src/hlcf/ops.rs`) is the `comptime for`
  region op, whose loop variable has no slot: it is an alias, as upstream's is.
  `Emitter::enter_comptime_for` (`mojito-emit/src/comptime_flow.rs`) builds it from
  the statement's
  `CheckedStmtOp::ComptimeFor::iteration` (recorded by
  `Checker::check_comptime_iterator_for`, which `check_comptime_for`,
  `checker/comptime_validation.rs`, calls for every iterable; a compile-time
  `Tuple` has no `__iter__`, and `comptime_iterator_protocol` spells its
  rejection through `iterable_spelling`). A local `comptime` binding of a
  collection display over the binders is typed by
  `Checker::evaluated_display_binding` (its element by
  `display_listed_element`, admitted by `evaluated_display`) from
  `bind_template_comptime`, which declares the name at the display's type,
  records on the statement the sequence the binding denotes, the alias op's
  attribute `CheckedStmtOp::Comptime::display` (`record_display_binding`,
  `display_sequence` over `binders_in_scope`), and keeps a `BoundDisplay` in
  `local_comptime_displays` (source validation notes one too,
  `note_validated_display`); an element or the length in a type or a parameter
  argument is a parameter expression over that sequence
  (`Checker::display_read`, `checker/constraints.rs`, from `fold_ct_expr` and
  `compile_dependent_ct_expr`; `BoundDisplay::element` and `length` over
  `ParamListGetAttr::get` and `ParamListSizeAttr::get`); a name bound to a
  compile-time application has no runtime form (`comptime_binding`, over the
  statement's `CheckedStmtOp::Comptime::denotes`; a runtime read of a
  collection is rejected by `reject_display_crossing`), a condition naming an
  evaluated binding is the builder's `NotComptime`, evaluated as a leaf
  (`check_ct_bool`), and a runtime read is rejected (`reject_display_crossing`,
  from `inference.rs`). Every iterable — a collection display, a display
  binding, a module constant, an application, `range(...)`, a value pack, a
  reflected field-name list — is iterated by upstream's iterator protocol:
  `Checker::check_comptime_iterator_for` (`checker/comptime_iteration.rs`)
  types the spelled `iterable.__iter__()` call and the three stub calls
  (`comptime_iterator_protocol`, the stubs in a `Checker::query` once per
  iterator type's handle, `Checker::comptime_iterator_elements`, named by the `LangItem`
  stub rows (`mojito_ast::lang_items`) over `std.builtin._stubs`, the bundled
  `stdlib/std/builtin/_stubs.mojo` the linker loads beside the prelude by path
  (`Linker::ensure_prelude`), which also holds the list-pattern
  `list_length_matches` and `check_list_length`), admits an iterable that reads
  compile-time bindings alone (`reads_compile_time_alone`, where a collector's
  `args.__len__()` is its pack's length and a value's `dtype`/`length`, or a
  struct value's declared parameter (`a.size`), is its type's parameter,
  `type_only_receivers` over `Checker::is_parameter_member`, and a name under a
  `type_of` operand is no read, `value_names_read`), records the call as the
  iterable's spelled construction and a `ComptimeIteration` in the iterable's
  `comptime_iteration` fact (the seal installs it as the loop op's
  `iteration`), binds the iterator binder among the value binders in scope (so
  a function lifted in the body takes it), and binds the variable as a local
  alias of the `paramfor_next_value` application (`next_value`). `comptime_for`
  makes the header's `ComptimeForSequence`, its `initial` the check's
  `ComptimeIteration::initial` (the application of the function
  `Checker::named_application` names for the iterable, over the binders it
  reads, typed as the iterator), and records the variable's alias
  (`ComptimeThunks::bound_value`) for the thunks and bracket arguments that
  read it; `Specializer::trip_elements` (`native/mono/unroll.rs`) steps it,
  binding each copy to its iterator, and `Specializer::answer_element` runs
  each copy's element once. `Specializer::demand_application` runs every
  compile-time application in a fragment built and verified once per instance
  (`native/elaborate/fragments.rs`'s `Instantiation::compile_fragment`, loaded
  as a `mojito_vm::backend::ConcreteProgram` by `Specializer::load_fragment`),
  and once per set of function instances its run-time arguments name (`ap(inc,
  4)` enqueues `inc` through `enqueue_function_value`, and
  `materialize_closure` walks it beside the callee); a generic struct's
  `__init__` takes its restated struct parameters from the instance
  (`owner_covered_prefix`), an origin-only generic struct's
  (`StringSpan[ImmStaticOrigin]`, the `StaticString` a literal converts to)
  leads with its instance too (`names_instance_of`), and `VmBackend::evaluate`
  runs an `__init__` on fresh `out self` storage, which its result freezes
  from. `Specializer::argument_value` is the one rule valuing an application's
  arguments, compile-time and runtime alike: an argument's own applications, a
  lifted `$comptime$…` thunk's included, are demanded first, and
  `Specializer::type_argument` those nested in a type argument
  (`bitcast[_unsigned_integral_type_of[dt](), 1]` inlined) before the instance
  is keyed, `Specializer::attempted` setting the caller's pending entries
  aside.
  `Emitter::comptime_binding` (`mojito-emit/src/stmts.rs`) emits nothing for a
  binding of a raw parameter list, which has no run-time form, or of a display,
  whose value's node and sequence `mojito_emit::comptime_thunks` holds
  (`DisplayBinding`, `ComptimeThunks::display`), lifting the display under the
  name and over the binders the check's sequence spells, and an alias of the
  binding is found by `Emitter::type_name`. A bracket argument that reads a
  display rides the call's instantiated arguments as its application; a
  subscript's index reads one through `display_read`. An `Int` or a `Bool` such
  an argument, or a local `comptime` value, computes some way the parameter
  domain does not express (`h(L[0])`, `n > 2`) is lifted by
  `Checker::lifted_application` (`checker/comptime_validation.rs`), reached
  from `fold_ct_expr` and `compile_dependent_ct_expr`
  (`positioned_application`) inside a `Checker::lifting_position`
  (`checker/scopes.rs`), which a value parameter argument, a SIMD width
  (`simd_width`), and a local `comptime` value (`comptime_value_expression`,
  which compiles a tuple display as its literal constructor's application
  through `display_application` and leaves only a list display to
  `record_display_binding`) open: it names the function, applies it to the
  binders the expression reads (`binders_read`; every binder in scope for a
  call of a nested `def` that captures nothing, which
  `Checker::compile_time_callee` finds among `Checker::nested_function_owners`,
  while `calls_run_time_callee` makes a call of any other local callee a
  dynamic value, rejected by a local `comptime`), shares it between equal
  occurrences (`LiftedApplication`), and records the application as the use of the
  expression's value (`Checker::record_read_as`, `ValueUse::constant`); the seal,
  unless the expression is that constant already (`Seal::read_as`), makes it a
  `CheckedOp::ParamConstant` over the expression (`lifted_node`, its `lifted`
  operand) under its consumer's uses (`ImplicitOp::is_consumer_use`,
  `Seal::wrap`), which the emitter's `Node::new` reads as any operand's, the
  constant read as its value wherever one is taken (`constant`,
  `Node::lifted_application`; a raw id resolves through `CheckedTables::core`
  and `CheckedTables::unlifted`). A speculative build at run time
  (`record_folded_builtin_call`, `record_folded_simd_operation`,
  `exact_literal_value`, `ct_expression_rejection`) runs in a `Checker::probe`,
  so a discarded one records no lift. The emitter lists such an expression
  inside an annotation or bracket among its candidates
  (`EmittedExpr::applications`, `EmittedStmt::applications`), and the seal
  keeps the outermost (`Outermost`, `checked.rs`). A call of a module `def`, a
  static method, or a struct's `__init__` (a construction, the synthesized
  fieldwise one included, listed under the struct's name with
  `ApplicableFunction::constructs`, its result the instance it constructs) over
  compile-time arguments of any type a parameter expression holds
  (`parameter_value_type`: a scalar, a `DType`, a `String` slot taken as the
  domain's `StringLiteral`, a struct, a SIMD value; a slot typed by the
  struct's own parameters typed at the instance; a generic construction spelled
  without brackets constructing the instance its run-time typing infers,
  `run_time_type`) is instead the application of the callable itself
  (`Checker::called_application`, tried first by `lifted_application` and alone
  in a signature or a field type): `applicable_functions`
  (`checker/comptime_validation.rs`, run by `check_program`) collects every
  overload under the name a call spells (`ApplicableFunction`, built by
  `ListedCallable::applicable`: the record of what an application reads beside
  the call's contract — its slot owner, its symbol, which its registration
  publishes once its signature names it (`Checker::{publish_def_symbol,
  publish_method_symbol}`), its defaults, its collector's position, and its
  folded builtin body) before any declaration is checked. A package callable's
  entry is built on first use from its lowered `FunctionDeclaration` and its
  `FunctionTypes` in the check's context
  (`ApplicableFunction::imported`, `Checker::{imported_applicable,
  listed_overloads}` over `InstalledInterfaces::{function_declaration,
  function_types, family_symbols}`), with its builtin body's packaged fold: the package keeps
  only `comptime_validation::FoldedBuiltin` records, by symbol
  (`ApplicableFunction::packaged`, the `FoldedBuiltins` interface table,
  attached as `Checker::folded_builtins`); and
  `Checker::list_nested_application` lists a nested `def` as it is bound
  (`nested_applications`, under the body symbol and binder scope its
  `NestedScope` tracks; its `enclosing` binders lead the application, bound by
  `nested_application_scope` (with `trait_owner_binders`; the specializer's
  methods of those names pass it its catalogs; `nested_application_params` is
  its form over the module's generators) over `application_scope`, which
  adds each enclosing declaration's own origin `mut=` binders,
  `application_binders`, to `binder_scope`'s; an application binds every
  binder its callee declares but an origin, in declared order), and `selected_application` applies a method call's, a static
  call's through a type, a direct call's, a construction's, or a subscript's
  `CheckedCallContract` when the call check recorded one (`contract_selection`,
  its target, solved compile-time arguments, argument sources, and result, read
  off the call's run-time typing by `checked_contract`, a construction applied
  at the instance its contract constructs, its callee found by its symbol
  through `listed_callee`, a capture-free nested `def`'s included, and a
  collector over the callee's own type pack applying each argument at its
  element of the pack the call bound, and a result whose origin names a place
  of the call site naming compile-time memory's static origin instead
  (`names_place`), since the application's arguments live there; no `where`
  clause is checked again; a static call's, a direct call's, and a
  construction's are recorded only in a compile-time position, by
  `record_static_call_contract` and `record_direct_call_contract` in
  `checker/method_calls/call_contract.rs` over the `BoundCall` that
  `infer_callable_ty` and `infer_generic_call` stash in `bound_direct_calls`
  for `infer_call` to name, and by `record_construction_contract` in
  `checker/declarations.rs`, which `record_constructor_call` runs for every
  selected initializer, a fieldwise construction's keywords named by the call's
  own slots, `ConstructedInstance::call_slots`). A call its check bound no
  contract for applies nothing. `applied_owner` resolves a static call's struct
  and instance (`S.f(n)`, `G[n].f()`, `Self.f()`); a positional collector's run
  stands flat at its position, which `Specializer::demand_application` regroups
  into the one list the callee's collector slot takes, imaged at a
  `VariadicList` slot by the materializer (`mojito_dialect::materialize`)
  as `Emitter::construct_list` builds it; an initializer called by name
  (`S[2].__init__[3, 0]()`) is applied as its contract, with `applied_default`
  for an omitted argument (an initializer-list argument compiled as the
  construction its run-time typing spelled), a SIMD instance's constructor that
  does not fold applying nothing, and a vector alias's construction (`U256(0)`,
  `Int32(n)`, `V(5, 6)`) in the builder is the application of the `SIMD`
  initializer its contract resolves (`Checker::names_vector_alias`,
  `checker/constraints.rs`); `calls_raising_application` backs the
  raising-callee rejection in `fold_ct_expr`, `solve_applied_args`
  (`checker/generics.rs`, from `solve_value_args`) solves a value parameter
  through one, and `mojito_emit::comptime_thunks` lifts nothing for it. A value
  parameter's argument (or default) not of its struct type is the application
  of the `@implicit` `__init__` the run-time conversion's
  `implicit_conversion_constructor` selects, read off the `SelectedConversion`
  it returns (`Checker::implicit_parameter_application`, called by
  `resolve_param_arg` and `Checker::converted_parameter_value`, which converts
  a parameter default and a `comptime` member's value, and, through
  `Checker::annotated_comptime_conversion`, an annotated `comptime` binding's:
  a module constant's in the declarations pre-pass, which withdraws its folded
  literal, and a local's in `bind_template_comptime`), which
  `resolve_param_arg` answers as the argument's attribute
  (`BoundArgument::bracket_attribute`). The constructor's own parameters the
  conversion solved lead its arguments (`Checker::own_parameter_arguments`,
  shared with `contract_selection`: `Span`'s `length` of `Array[Self.T, _]`),
  and a `ref` source is its `mojito.store_to_mem`. A call of an
  `@always_inline("builtin")` callable whose body folds is that body instead
  (`ApplicableFunction::folded_body`, a `FoldedBody`, replaced over the call's
  arguments, a type parameter's slot a type binder `registered_slots` declares
  and the call binds to its argument's type): an `__init__`'s is the field list
  its body stores (`FoldedBody::Fields`, from `folded_construction`, which
  binds `self` to the fields stored so far so a body reads one back through
  `struct_value_field`), which a call builds into the struct value
  `struct_value::struct_value` spelled by the call's application (one built
  from a value's own fields is that value; a builtin body's struct-typed slot
  keeps its construction, `struct_value::construction`), and
  `solve_applied_args` matches a struct value through that spelling. A local
  `comptime` binding of a struct value holds its fields under the binding's
  lifted application (`Checker::alias_value`, `comptime_validation.rs`),
  upstream's alias reference, so no binder is solved through the construction
  it hides; `Checker::open_builtin_folds` (`checker/builtin_fold.rs`, run by
  `check_program` before the module-constant folds) makes each builtin body of
  `applicable_declarations` pending (`builtin_fold::BuiltinFolds`), so a call
  applying one records `Demand::Fold` and `Checker::serve_fold` folds it, a
  fold demanded before the builtin-folds phase scanning its own body for
  ordinary calls first (`scan_demanded_fold`), callee first by demand, over
  `annotations::builtin_body_binder` slots built from its registered signature
  (`builtin_fold`'s `registered_slots`, over `GenericSite`'s
  `generic_parameters` and each parameter's `declaration_types` entry, through
  `comptime_validation::binder_slots`), which the fold, its judgment, and its
  scan demand, each attempt under `Checker::query_mut`; a `return {…}` is typed
  against the declared result (`display_construction`,
  `infer_initializer_list`) and folds as that construction's contract;
  `Checker::fold_builtin_bodies` then folds what no call demanded, retrying a
  body that waits on a cycle; `Checker::prepare_builtin_folds` (run as
  `declarations.builtin_folds`, after the shells and before any signature)
  rejects builtin receivers, scans each body no demanded fold scanned, and
  marks each whose body, or a builtin it calls, holds a `comptime assert`
  (`ApplicableFunction::assertions`, through `spells_asserting_builtin`), so
  `Checker::record_folded_builtin_call` records a run-time call of one over
  compile-time arguments as its folded parameter value, as upstream's parser
  folds the call (one of a numeric literal type stays a call, R1970), and
  returns the pin's rejection of a body construct its fold refuses
  (`builtin_body_rejection`), deferring a body whose calls `body_operations`
  flags as non-builtin by name (`Checker::builtin_ordinary_calls`) to
  `Checker::builtin_call_rejection`, which `check_def` and
  `bind_and_check_method` run after the body check: it walks the body's calls
  in evaluation order and rejects one whose resolved callee's positional
  collector takes an argument (`passes_by_reference`, over
  `declared_collector`) with `lit.ref.immut`, then a flagged one. A static
  method's body is folded and judged in its struct's scope (`in_owner_scope`,
  over `ApplicableDeclaration::owner`), so `Self.k` is the struct's own binder,
  which `called_application` binds from the instance through
  `Checker::bind_declared` (a `Tuple`'s element-wise arguments regrouped by
  `declared_params::declared_pack_arguments`), keeping the application when the
  fold still reads a rebound binder (`reads_rebound_binder`). A builtin method
  with `self` is listed with `ApplicableFunction::takes_self`, its `self` and
  `Self` parameter slots typed by its registered signature, the template in its
  struct's scope and the instance at a call; the fold binds each such slot to
  the struct value of its fields read off it (`Checker::bind_struct_slots`,
  over `declared_fields`), and `selected_application` selects a call on a
  compile-time struct value (`applied_receiver`, after `applied_owner`) and
  maps `Self(...)` to the construction of the instance `Self` is bound to. A
  folded struct result is respelled as the method's call
  (`boolean::respelled`). `build_ct_rest` folds any call of a builtin with
  a folded body (`Checker::folded_builtin_application`), so a `where` clause's
  `l.small()` is its body, and `compile_generic_constraint` builds any other
  proposition in a lifting position, so an ordinary method's call is its kept
  application. `build_ct`'s operators (`Checker::infix_value`, `negated_value`,
  `checker/constraints.rs`) call an operand's builtin dunder through
  `struct_operator_value`; a symbolic `SIMD` operand's infix operator is its
  dunder's call too (`dunder_call`, `Checker::operator_application`,
  `comptime_validation.rs`), the shared folder's node standing for a builtin
  dunder whose body has not folded yet (R2052). The spelled call is the one the
  operator's check bound, forward or reflected (`Checker::bound_operator`,
  `comptime_validation.rs`, which types an unchecked occurrence in place), and
  keeps the occurrence's syntax id so its application reads that contract; a
  `where` comparison of struct values compiles through it `where` comparison of
  struct values compiles through it (`struct_comparison`);
  `display::write_operator_application` shows such a call in operator form.
  `builtin_convention_rejection` (`checker/builtin_fold.rs`) rejects a builtin
  receiver the pin refuses, and `body_operations` a call of a non-builtin
  method of a `Self` operand or an operator whose `SIMD` dunder is not builtin
  (`//`, read through `simd_dunder_is_builtin`). `builtin_signature_rejection`,
  run by `check_def` and `bind_and_check_method` over the resolved parameter
  types (and by `applicable_signature_rejection` before an applicable body is
  judged), rejects a builtin argument or result the fold cannot take by value
  in a register. The elaborator's `Specializer::demand_application` passes a
  method's receiver as its first runtime argument. `build_ct` reads the body's
  ``__mlir_op`` arithmetic through `builtin_fold::mlir_op_operator` (over
  `MlirOp::lowering`), a vector's or scalar's `_mlir_value` (a
  `StructExtractAttr` at its `!kgen.simd` storage; a `Bool`'s through
  `struct_value::field`), and `Int(mlir_value=)` (`struct_value::int_of_index`
  over an `index`, `struct_value::scalar_from_storage` over a storage);
  `Bool(mlir_value=)` is its initializer's application, which
  `struct_value::struct_value` creates. A `Bool` and its `!kgen.scalar<bool>`
  storage share one canonical form (`domain::BoolDomain`): `operator::get`
  builds `&`/`|` over either with `boolean::lattice` and `^` (with `~` and
  `not`) with `boolean::xor`, and `boolean::image` maps it
  node by node between them as `struct.extract` and `struct.create`. The `Bool` of
  one lane's `!=` is `not` the `Bool` of its `==`, which is spelled as the negation
  of the call, so `boolean::construction_spelling` still gives the call. A symbolic
  `Bool` operand's operator applies its builtin dunder (`Checker::infix_value`,
  `Checker::inverted_value`), and `builtin_fold`'s `builtin_value` converts a
  body's returned storage through the result type's `@implicit` initializer.
  `constraint_operand` takes a folded call as a `where` operand. The typed
  ``__mlir_op.`pop.simd.splat` `` and ``__mlir_op.`pop.cast` ``
  (`builtin_fold::typed_lane_op`) build `SIMDSplatAttr` and
  `CastAttr` at the storage their `_type=` names
  (`Checker::lane_op_storage`), which `mlir::{splat_lane, cast_lane}` fold at
  the vector the storage holds. ``__mlir_op.`kgen.rebind` ``
  (`builtin_fold::kgen_rebind_op`, read by `scalar_storage_expression`'s first
  arm) builds `ParamOp::Rebind` at the type its `_type=` names, upstream's
  `#kgen.param.expr<rebind, x>`: `operator::rebind` returns `x` once it is a
  value of the result type, and otherwise keeps the node, which `native::mono`'s
  evaluator judges per instance (`InstanceContext::judge_rebind`, by the rule
  `discharge_rebinds` asks, `StructCatalog::rebind_types_agree`). A local
  `comptime` binding of such a node is an attribute its reads materialize
  (`local_comptime_application`), and a struct `comptime` member bound to a
  call is typed by the call's result (`Checker::call_result_type` over
  `run_time_result_type`), a read of a parameter-list member by its declaration
  (`Checker::declared_member_value_ty`). A function-local `comptime` binding of
  a raw parameter list is typed likewise (`Checker::local_comptime_list_type`
  over the scoped `local_comptime_list_types`, filled by
  `bind_template_comptime` through `check_raw_list_annotation`), and
  `member_value_type` and the `raw_list_named` read in `infer` read it at that
  type. ``__mlir_op.`pop.cmp` `` and `pop.simd.reduce_and`/`reduce_or`
  (`builtin_fold::mask_op`, read by `scalar_storage_expression`'s first arm)
  build `comparison::simd_cmp` and `simd_reduce`, the `ParamOp::{Eq, Lt, Le}`
  operators over two storages (`comparison::lane_compare`, which `operator::get`
  tells from a comparison of two values by the operands' types) and the
  `SIMDReduceAndAttr` and `SIMDReduceOrAttr` `SIMD`'s
  comparison members fold to: `gt`/`ge` swap to `lt`/`le`, `ne` is the
  `ParamOp::BitXor` of an `eq` with `True` in every lane, `eq` orders its
  operands, `comparison::lane_comparison` reads any of the four back, a closed compare or reduction folds through
  `scalar::{fold_lane_compare, fold_mask_reduction}`, and
  `comparison::simd_reduce`'s `reduced_comparison` reads `__eq__`'s
  `reduce_and(x.eq(y))` and `__lt__`'s `reduce_or(x.lt(y).ne(0))` as
  `Eq`/`Lt`/`Le` over the values whose storage
  they read (`storage_owner`), and over one lane either reduction of `x.eq(y)`
  as `Eq`, of any other `x.ne(y)` as `not Eq`, and of anything else as
  `reduce_and`. `builtin_fold::mlir_op_operator` reads a `pop` lane-arithmetic
  op over two storages as the infix operator, which `operator::get` admits over
  a `!kgen.simd` storage for the ops `ParamOp::is_lane_arithmetic`
  names, and `struct_value::struct_value` turns `SIMD(mlir_value=)` of one over
  storages into the operator over the values owning them (`storage_owner`), so
  `SIMD`'s arithmetic dunders fold to the infix nodes; `operator::get`
  builds an integer `Sub` as the sum `a + -1 * b` (`operator::difference`), and
  `operator::opaque` converts a literal beside a `SIMD` operand (`literal_at`).
  A builtin method returning a `comptime` member type of `Self` (`Self._Mask`)
  is applicable, the member registered on demand as the signature classifies
  (`Demand::Member`), as is a member a field or a method parameter is typed by
  (`Self._mlir_type`), so `DType`'s keyword initializer classifies and folds
  and a struct's own `comptime` constructions apply it; a construction through
  it is `type_member_construction`'s, whose spelled instance
  `called_application` passes to `selected_application_at`; a `!kgen.simd`
  storage is a `parameter_value_type`, so `SIMD(mlir_value=s)` applies; and
  `applied_receiver` applies a `SIMD` receiver's builtin members. A substituted
  `StructExtractAttr` takes its type at the bound base
  (`ParameterEvaluator::rebound_param`). A builtin `SIMD` initializer folds to
  its `_mlir_value`: `folded_construction` reads `self = e` as every field of
  `e`, `builtin_value` takes a `!kgen.simd` field's value only at that storage,
  a refined initializer (`out self: Int`) folds at its instance's fields
  (`constructed_fields`), `folded_leading_statement` drops a call of a builtin
  function with no result (`Checker::builtin_procedures`), a non-`Self` struct
  argument's field read registers its struct's fields on demand
  (`Demand::Fields`), and a fold-time conversion is the `@implicit` initializer
  its conversion selects (`Checker::implicit_parameter_application`).
  `selected_call` binds a `SIMD` instance through its `StructType`, and a
  refined initializer's `out self` (`ApplicableFunction::refined_self`) is the
  instance its fold stores its fields in. Any other `SIMD` initializer is an
  application the elaborator runs (`Specializer` binds the instance through its
  `StructType`, and `VmBackend::evaluate` binds its `out self` to fresh
  storage), and `Checker::closed_module_constant` folds a module constant's
  builtin call. A callable's `where` clauses are compiled once, by its
  registered signature at its emission, and its call check judges them: a call
  applies the contract that check bound, so no application judges them again.
  Each entry is found by its declaration (`ApplicableFunction::site`, a
  `GenericSite`), not its key, which overloads may share. No call selects an
  application before its callee registers, so a struct shell whose parameter
  default calls a function (`_mlir_value: _TargetType = _current_target()`)
  registers without that default (`Checker::deferred_defaults` in
  `checker/traits.rs`, `Checker::shells_awaiting_defaults`), and
  `Checker::complete_shell_defaults` reclassifies its parameters after the
  builtin folds. A default reading a member another struct has not registered
  (`n: K = K.ONE`, or `.generic` against an `AddressSpace` parameter) defers
  the same way (`Checker::reads_unregistered_struct_member`). A module alias
  constructing a struct of the program whose `__init__` has yet to register
  (`comptime DefaultHasher = AHasher[SIMD[DType.uint64, 4](0)]`) demands the
  initializers where its body is typed, and a module value constant whose body
  neither builds nor types as a value reports its typing's rejection
  (`Checker::register_module_alias`, `Checker::value_typing` in
  `checker/statements.rs`); nothing waits for the method signatures. The
  signatures phase completes the shells whose default names an alias (`S:
  HasherBuilder = DefaultHashBuilder[DefaultHasher]`, deferred by
  `deferred_defaults` while `Checker::declared_aliases` holds it unregistered);
  a struct member reading another struct's member demands that struct's member
  types, so no struct waits for another's in the types phase
  (`Checker::check_struct_types_demanded`). `not` and a conditional are
  compiled by `build_ct`'s arms (`checker/constraints.rs`). A static call
  through `Self` in a body is typed by `infer_type_receiver_call`
  (`checker/method_calls/type_receivers.rs`) as the call on the enclosing
  struct applied to its own parameters. The parser spells `Self.w()` in
  `parse_param_arg` (`parser/types.rs`); every other bracket operand,
  `G[n].w()` and a capitalized `L[0] * 2` included, is the one expression the
  bracket suffix parses, which the checker classifies as a type or a value by
  what it denotes (`Checker::denoted_type`). An annotation other than a `*`
  pack parses as one whole expression at ternary level in
  `Parser::parse_annotation` (a `*` pack is the `ExprKind::Spread` of the
  pack), which every annotation slot stores. A result's leading `ref[...]` is
  the slot's convention, parsed by `Parser::parse_result` /
  `Parser::parse_reference_slot` into `ret_reference` (`StmtKind::Def`,
  `Method`, `TraitMethod`, `FunctionTypeExpr`), never a type, and the checker
  lowers it through `Checker::lower_ref_clause`; a field's is parsed only to
  reject it with the pin's words (`REF_FIELD`). The checker reads an
  annotation's shape off the expression, and `emit_expr_type` maps the `None`
  value to the none type in the type context. `Checker::emit_expr_type`,
  upstream's `emitExprType`, types an annotation with
  `Checker::annotation_type` (`denoted_type` over `build_ct`), so a conditional
  of types is a type and a value is "expected a type, found a value";
  `build_ct` types an `ExprKind::FunctionType` (`FunctionTypeExpr`, built by
  `parse_function_type_tail`) and an `ExprKind::GeneratorType` through
  `Checker::callable_type` (`function_type`, `generator_type`). In the type
  context `denoted_type` reads a type alias applied with holes or a predicate
  alias through the alias application (`constraints.rs::holed_alias_type`) and
  reports a member read through a type that declares no type member of its name
  as that type's failure (`missing_type_member`); `build_ct` reads a type
  member through a type with `member_through_type` and through `Self` with
  `self_type_member`. `Expr::is_type_expression` asks whether an expression is
  a type spelled in expression position. `traits.rs:trait_value` reads an
  associated member's stored annotation as the trait value its `&` composition
  denotes (`constraints.rs:ct_member_req_from_anno`), as it reads a generator
  type's result (`type_resolution.rs:generator_type`). The parser never
  converts an annotation: it keeps the expression and rejects only a sentinel
  (`parser/types.rs:reject_sentinel`, and `reject_sentinel_member` for an `&`
  member of a generator result or a trait `comptime` member).
  `parse_type_params` reads a type-parameter bound as one expression and
  classifies it by its expression shape (`type_param_bound`: an identifier, an
  empty application `Name[]`, an `Origin[mut=e]` binder, a function type, or
  otherwise a value type) into bounds, a callable bound, an origin mutability,
  or a value type. `TypeParam::bounds` keeps every `&` member as its
  expression, read through `TypeParam::{bound_names, lone_bound, spelled_head}`
  (`ast.rs`; `spelled_head` is a value type's head, else the lone name); the
  linker's `module.rs::rewrite_type_param` rewrites the members and turns a
  lone value type it resolves to a declaration's identity (`T: m.Greet`) into
  that name bound, and the check's `Checker::composition_member_error`
  (`declarations.rs`) rejects a member that is no name with the pin's missing
  `__and__`. A struct's conformance list and a trait's refinement list keep
  each `&` member of an entry as its expression too (`Struct::{conforms,
  conformance_conditions}`, `Trait::refines`), parsed by
  `items.rs::parse_trait_composition` and read through
  `ast::trait_entry_names`; the linker rewrites each entry as an expression,
  and `Checker::trait_entries` (`traits.rs`) rejects an entry that is still no
  name. The elaborator matches expression shapes too
  (`comptime.rs:applied_name`, `Expr::{is_sentinel, spread_pack_name}`), never
  the `Type` view. A callable bound (`F: def[width: SIMDLength](...) -> ...`)
  keys as its checked contract displays (`write_callable`),
  its own binders included; no overload key embeds a span or source path.
  `mojito-emit`'s `comptime_thunks.rs` owns what a body's compile-time
  expressions denote and lift, a rule the declaration pass and the walk of a
  body (`thunks.rs`'s `emit_thunks`) both read:
  `ComptimeThunks::take_statement` binds a statement's local `comptime` names and
  `ComptimeThunks::take_expression` walks an expression's checked nodes
  (`CheckedTables::walk`, skipping a nested `def`'s, struct's, or trait's bodies),
  each requesting the functions it names (`ThunkRequest`), a loop's
  `ComptimeIteration::initial` among them (requested at the core of the loop
  op's iterable), over the narrowest scope (`enter_loop`, `leave_loop`) that
  declares its binders. The emitter calls them where its walk reaches the
  statement or the expression, and `ComptimeThunks::declared` does for a whole
  body, past what no path reaches. The lowering builds the requests by `emit_thunks`,
  skipping a name another owner already lifted, and the emitter by
  `emit_thunks`; `ComptimeThunks::application` reads the expression back as its
  application, and `denotation` a compile-time name as its value.
  `Emitter::display_read` (`mojito-emit/src/thunks.rs`) lowers an expression
  the check compiled to a parameter expression that applies a function
  (`Checker::record_compiled_expression`, from `resolve_param_arg`,
  `comptime_value_expression`, and `record_crossing_operand`, beside
  `lifted_application`'s own records) as the parameter constant of that
  expression, and a compile-time expression that reads a display
  (`ComptimeThunks::displays_read`) of any type but `Int` or `Bool` in place
  after `build_display`; an `Int` or `Bool` one with no record is an explicit
  `EmitError`. A local `comptime` binding or a `comptime(e)` operand that
  applies a callable at a type no parameter expression spells (a `String`, a
  tuple, a struct) is lifted by name at its own type
  (`Checker::requested_binding`, `checker/comptime_validation.rs`), in any
  body, and each read of the binding materializes that application (a
  `CheckedOp::ParamConstant`, `Checker::local_comptime_application`) where no
  slot holds it, a reference result of a temporary it builds loaded as the
  thunk's `return` operand, upstream's `load_from_mem`
  (`Checker::load_compile_time_result`, `ImplicitOp::LoadNoCopy`, read by
  `apply_use` in `mojito-emit/src/exprs.rs`); `Emitter::crossing_operand`
  (`mojito-emit/src/subscripts.rs`) is the operand of a kept `materialize[X]()`
  or `comptime(e)` (`Checker::infer_template_materialize`,
  `infer_template_comptime`, which rejects an operand that is not
  `ImplicitlyCopyable` as a crossing), a whole display through `crossing`.
  Every thunk begins with the local `comptime` bindings its expression reads
  that denote no parameter expression (`ThunkRequest::prologue`, their
  statement nodes in order, over `CheckedTables::walk_expression` from the
  request's node; lowered by `emit_thunks`, whose `BodySource::Expression` names the request's node
  as the returned value, under `EnclosingBinders::lifted`). The elaborator
  evaluates an application wherever it meets one: its evaluator's context
  (`InstanceContext::application`, `mono/evaluator.rs`) reads
  `Bindings::applications` (`Applications`, `mono.rs`), which records one it
  has no value for and stops the evaluation there; the application is demanded
  and the evaluation repeated (`Specializer::attempted`, over
  `answer_pending`, `mono/specializer.rs`). `Specializer::evaluated` is that of
  a value the instance reaches (a constant, a condition, a message, a loop's
  header, a bracket argument), and `Specializer::substituting`
  (`mono/seam.rs`) that of a closer over a type or an argument. A thunk
  reads an enclosing local `comptime` value (`comptime k = n + 1`, or an
  application the statement op `denotes`) as its parameter expression:
  `mojito_emit::comptime_thunks` records it (`ComptimeThunks::bound_value`),
  each request carries the bindings so far
  (`EnclosingBinders::comptime_bindings`), and `Emitter::named_value`
  (`mojito-emit/src/exprs.rs`) answers the read, which declares no slot and is
  no place for a call's setup to read. The same holds for such a binding as a
  method receiver (`lane.is_floating_point()` over `comptime lane = dt`):
  `Emitter::receiver` (`mojito-emit/src/calls.rs`) reads it as a value, not a
  place, and `comptime_name` takes a receiver for a type only when its node is
  a name the check bound to nothing and typed as no value. The header's
  `source` is the `mojito_checked::checked::ComptimeIteration`, whose `binder_meta` (the iterator's type)
  types the binder; the header has no slot. `Emitter::enter_comptime_for` puts each loop's
  index among the `EnclosingBinders` of its body region, with its checked
  binding (`EnclosingBinders::with_loops`, `loop_bindings`), so a bracket
  argument built from it (`g[i]()`) resolves. A loop binder's owner starts
  `kgen::param::binder::COMPTIME_FOR_OWNER`, which the checker mints
  (`comptime_for_owner`). `verify-parameters` (`GeneratorVerifier::op`)
  brings the binder into scope and checks the sequence, and no concrete body
  holds one. The op's body opens with a `hlcf.comptime_if` on the sequence's
  `has_next` value (`ComptimeIteration::has_next`, `checked.rs`), the arm the
  suite and the else arm an `hlcf.comptime_for_break`, which the op's verifier requires. A `Bool` loop binder is a `comptime if`
  condition of its own (`is_bool_loop_binder`, `check_ct_bool`).
- Reflection in a served loop: `Checker::eval_reflection_expr`
  (`checker/reflection.rs`) answers a reflected list's length (`len(names)`,
  through `reflection_list_count`) for a loop bound;
  `bind_template_comptime` inlines a bound reflected list;
  `infer_template_materialize` (`checker/comptime_validation.rs`) types
  `materialize[X]()` over a binder, which `Emitter::value`
  (`mojito-emit/src/exprs.rs`) lowers as its operand, a whole field-name list
  (`materialize[names]()`) being the `Array` `materialized_reflection_list`
  (`checker/reflection.rs`) types and records as a parameter value that
  mono constructs per instance; `check_ct_bool` compiles
  `conforms_to` over a dependent element to `TypeConformsToTraitAttr`
  propositions, which `Specializer::decides`
  (`mono/availability.rs`) decides through `type_conforms`; and
  `close_type` (`mono/closing.rs`) closes a reflected field type by
  evaluating its expression. A runtime read through a bound name list
  (`print(names[i])`) is `TypeError::ComptimeCrossing`
  (`reject_bound_list_crossing`), outside the compile-time positions
  `Checker::comptime_position` opens (`checker/scopes.rs`): a `comptime`
  binding's value, a `comptime if` condition, a `comptime for` iterable, a
  `materialize` operand. `substitute_identifiers`
  (`checker/comptime_validation.rs`) keeps each rebuilt node's syntax id, so
  a fact recorded on an inlined local `comptime` value is the original
  occurrence's.
- A copied region is Pliron's `clone_region_into` (`native/elaborate.rs`,
  `elaborate/unroll.rs`), and `rewriter::PatternRewriter::numbered_from` names
  what a pattern adds from the function's next register.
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
  thunk's application through `Specializer::evaluated`, whose
  result the VM's `Freezer` (`machine/comptime.rs`) freezes as
  nominal fields, `MemRefAttr` memory, and an inline `!pop.array` as
  a `pop.array` constant (a pointer to one of its elements,
  `Array.unsafe_ptr()` offset or not, as `MemRefAttr` memory over the
  array). `comptime_iteration.rs` reads the frozen `Array`'s
  `_array` elements and the `List`, `Set`, or `Dict` storage; a nominal
  `Tuple` (`is_nominal_tuple`) freezes to its elements — and each clone,
  inside a loop labeled `param_for_outer`, decides its `has_next` test
  under its iterator's binding (`Specializer::iteration_bindings`;
  `Specializer::decide_comptime_test`, `mono/specializer.rs`, from the
  test's value, the sequence's `has_next`, through `Specializer::evaluated`,
  which decides `and`/`or` left to right and stops once the left side
  decides), answers the suite's element
  (`Specializer::answer_comptime_for_element`), and makes each
  `comptime.for.continue` a break of the clone's unlabeled loop and each
  `comptime.for.break` one of the outer loop. `simplify_param_for_loop`
  folds each iteration loop and then the outer one (`Simplified`).
- A type parameter has no frame slot, as Mojo gives it no storage, and neither
  has a value binder, a callable one or a pack of them included
  (`EnclosingBinders::callable` for a call by name), whose read is the
  `Const::Param` of its declaration reference (`Checker::value_binder_read`,
  `checker/constraints.rs`; `Emitter::named_value`, `mojito-emit/src/exprs.rs`).
  The comptime elaborator keeps a `comptime for`'s index symbolic
  (`comptime/elab.rs:elaborated_stmt`), so a struct applied over it
  (`Lanes[i]`) reaches the check as a parameter expression.
- Every `comptime for` of every function body is kept to the ops
  (`comptime/elab.rs:elaborated_stmt`); no top-level `def` is keyed on one and
  nothing is unrolled above the check. A named collection in a kept header or
  condition is the check's, which reads it as its application, and so is every
  `comptime(e)`.
- Every type pack is template-served: a whole-pack spread is the call's spread
  attribute (`mojito::call::spread_position`), the position of the collector
  operand a call passes, and the elaborator
  (`Instantiation::expand_pack_spreads`, `native/elaborate/spreads.rs`, over
  `mojito_dialect::transforms::pack_spreads::expand_pack_spreads`; each site's
  case decided by `mojito_dialect::pack_spreads::{spread_expansion,
  SpreadExpansion, SpreadRead, concat_operand_elements}`) checks the pack is
  bound and leaves the caller's pack the call's operand, an LLVM intrinsic call
  taking its element places as its arguments; the VM's `Loader::decode_call`
  (`machine/load.rs`) and Pliron's `lower_kgen_to_llvm/calls.rs` take the
  collector operand whole; `Checker::pack_length_binder`/`pack_length_query`
  (`checker/constraints.rs`) read a collector's `args.__len__()` as
  `ParamListSizeAttr` (a compile-time `len(Ts)` is the library `len`'s
  application over the visible binder, `Checker::pack_visible_binder`) for the
  loop bound and as a `PayloadOperand::PackLength` in a `comptime if`, while
  `Ts.length` is the `TypeList` member `type_list_member` folds to the same
  query; a pack element's literal argument converts to the element the call
  solved (`call_inference.rs`);
  `bind_pack` (`mono/unify.rs`) binds the pack from the call's list value or
  forwarded `RuntimePack`, and `InstanceContext::evaluator`
  (`mono/evaluator.rs`) carries the solution, value binders'
  constants and closed type binders' types, into `evaluate` and `close_type`
  (a `Dependent` element closes through `ParameterEvaluator`; a `VariadicPack`
  over a bound pack is the elements' `Tuple`), and
  `ParameterEvaluator::rebound_param` (`mojito-dialect`) answers a bound pack's
  length.

## Struct generators (P3d, 2026-10-05)

- No struct is cloned above the check: every struct — keyed on a
  `DType`, a lane width, a vector or struct value, or a type pack — is a
  generator `native::mono` instantiates.
- `Variant` is a generator (2026-10-06). Its storage operations carry
  upstream's `_get_type_index[T, *Ts]()` as `kgen::memory::GepIndex`
  (`mojito-dialect`; `ParamListIndexOfAttr`): the checker records it
  (`inference.rs:variant_index`), `mojito-checked`'s Variant adjustments,
  and `Proj::Variant` carry it, `mono/seam.rs:variant_position` closes
  it per instance (failing a non-member), the check of lifetimes keys it
  as `Key::Variant(None)`, and Pliron
  (`kgen_to_llvm/lower_kgen_to_llvm/variants.rs`) reads only a known one.
- A field at a symbolic index (`reflect[T].field_ref[i](s)`) is the place step
  `Proj::FieldAt` (text `field_at(ct_expr(…))`), upstream's index-form
  `lit.ref.struct.ger`: `MutTypeVisitor::visit_field_step` hands it to each
  visitor with its base type, `mojito-dialect/src/instantiation.rs` substitutes
  its index, the elaborator names the field per instance
  (`Specializer::close_index`, over `mono/evaluator.rs:position`)
  (failing an index past the struct's fields), the place ops' verifier
  (`mojito/slot/verify.rs`) wants a struct or a parameter base,
  `ensure-no-parameters` rejects one left, the check of lifetimes keys it as
  `Key::FieldAt` (overlapping every field) and its loan check overlaps it with
  every field step, and the VM and Pliron never see one.
- `Tuple` and `TString` are generators (2026-10-06). The checker spells a
  tuple's type as the nominal application (`tuple_type`, `type_resolution.rs`),
  reads an unpacked element through `Tuple.__getitem_param__`
  (`statements.rs:tuple_unpack_plan`, `CheckedTupleUnpackElement::{param_decls,
  temporary}`), assumes a conformance's `where` clause for a pack field
  (`overload_support.rs:binder_conformance_assumed`), and binds an open
  computed index as its parameter expression
  (`type_resolution.rs:resolve_param_arg`), which the subscript call carries
  among its callee's compile-time arguments. The
  elaborator folds it in each loop copy, binds the index before the receiver is
  inferred, and names the accessor's reduced generator when it removed an
  argument (`mono/infer.rs`'s `ReceiverCall::reduced`).
  `mono/unify.rs:owner_instance_ty` and `close_type` name an instance
  element by element, the empty tuple included. The checker builds a `t"…"`
  occurrence's `__make_tstring` call itself (`checker/template_string.rs`); the
  driver derives no t-string request.
- `Constant::uninit_mem` (`mojito-dialect/src/kgen/constant.rs`, text `uninitmem`) is
  upstream's `#interp.uninitmem`: the value `mem-2-reg` carries where a promoted
  slot holds nothing, typed by its register. The VM loads it as `Op::Uninit`,
  its register's bytes holding no value, as an `!pop.array` element no store has
  written holds none (the allocation's init mask), which an op computing over
  them carries and a branch or an address use traps on (`poisoned`,
  `machine/mod.rs`), and Pliron's constant lowering
  (`kgen_to_llvm/constants.rs`) an `llvm.undef` scalar, an unwritten aggregate
  temporary, or nothing for a zero-sized type.
- A read of a closed vector, struct, or tuple binder folds to
  `Const::Value(ParamKey)` (`mojito-dialect/src/value.rs`, text `value(...)`):
  `Specializer::value_param_constant` (`mono/instances.rs`) and
  `Constant::of_param` (shared with `inline-parametric`) build it, a
  whole place read and the field-projection loads folding through the bound
  value, each typed by the read's register; a bare string is one only at the
  nominal `String` (`AstType::is_nominal_string`). A value with a `String` leaf
  (a `#pop.array`'s elements included) is the same constant, read through no
  slot. A display constant is the frozen `Array` its CTFE built, its inline
  `#pop.array` holding the elements, materialized the same way. The VM images a
  folded one through the materializer (`mojito_dialect::materialize`,
  `machine/constants.rs`), a tuple at any depth as the nominal `Tuple` its
  checked type names and a `#pop.array` element at its element type, and Pliron
  stores the same image (`store_image`,
  `kgen_to_llvm/lower_global_pop_to_llvm.rs`). A `comptime for` element is the
  same constant at each read of its binder
  (`Specializer::answer_comptime_for_element`). A borrow of a compile-time
  value (a value parameter, a `comptime for` variable) is a temporary the
  checker materializes (`materialized_reference_actual`, and for a read of a
  tuple or struct that is not trivially register-passable, any place read,
  `materialize_parameter_read`, both `checker/origins/actuals.rs`), which the
  emitter roots any place read at (`Emitter::materialized_place`,
  `mojito-emit/src/calls.rs`); a consumed read hands the value over instead
  (`consume_parameter_read`). A field chain off a compile-time binding
  (`Checker::is_parameter_read`, `checker/places.rs`) is a
  `CheckedOp::ParamConstant` that `Checker::infer_member` records, its root
  kept from materializing (`consumed_parameter_reads`, which an owned
  consumer's operand and a consumed receiver join); a borrowed one materializes through its
  `ValueUse::materialized_temporary`, as a collection display's does. Only a pack's
  or a raw list's read takes a slot (`AstType::binder_read_takes_slot`, shared
  with `Checker::value_binder_read`).
- A type's compile-time value member (`T.K`, `Self.T.K`, `A.K`, `B[4].K`,
  `Self.K`) is `Checker::type_member_value` (`checker/constraints.rs`, over
  `member_subject` and `struct_member_at`): a
  `kgen::param::type_attrs::GetWitnessAttr` (`type_value::type_member`, text
  `kgen.get_witness`) through a type parameter, typed by the bound's requirement
  and naming the trait that declares it
  (`Checker::lookup_trait_value_member`, `traits.rs`, over
  `TraitMember::declared_by` of each trait's `comptime_members`; a trait's own
  `Self` asks `trait_self_value_member`), and the struct's member
  at the application's arguments on a struct; a member no bound requires is
  `TypeError::NoTraitAttribute`. `infer_member` (`indexing.rs`) records a
  runtime read through `read_type_member` as `CheckedOp::ParamConstant`,
  and `fold_ct_expr` reads one in a compile-time position. Each
  struct's value members cross the waist as
  `ConformanceFacts::associated_values` → `StructTypes::associated_values`
  (`Checker::state_struct_conformances`, `traits.rs`), and `native::mono` answers
  the node per instance (`InstanceContext::type_member`,
  `mono/evaluator.rs`, over the declaration's `associated_values`); a member
  whose value is an application is run like any compile-time application. A
  trait's parameterized value requirement is a value requirement of generator type,
  a `CtMemberReq::Value` of a `GeneratorType` (`checker/overload_support.rs`,
  built by `Checker::generator_requirement` in `traits.rs`, merged by
  `same_requirement_type` in `traits_support.rs`, witnessed by
  `generator_witnesses` in `traits.rs` or, for a generator-valued member,
  `generator_converts` in `ct_member_satisfies`); a read through a
  bound (`T.get[0]`) is `Checker::generator_application`
  (`constraints.rs`, from `parameterized_member_application` over
  `lookup_trait_value_member`), a `BindParamsAttr` of the arguments over the
  witness. The conformer's member crosses the waist as
  `PayloadAssociatedValue` (`mojito-dialect/src/mojito.rs`,
  built by `ParameterizedMember::checked_value_fact` from its
  `generator_view`, so every type member is listed too and the
  elaborator answers a symbolic `g[1]` of `comptime g = S[*Ts].B`) in
  `ConformanceFacts::parameterized_values` →
  `StructTypes::parameterized_values`, and `member_body`
  (`mono/evaluator.rs`) answers the witness with its constant generator, or
  with the one a generator-valued member (`comptime get = K.k`) evaluates to,
  which the binding folds (`generator::generator_as` reads its body at the
  type the requirement yields). A read's declared type is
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
  `type_member_value`'s `ParamType` arm reads a trait's own value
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
  `ParameterEvaluator::rebound_type` replaces the binders a struct's value
  argument names (`Box[T.K]`). Bracket binding (`resolve_param_arg`,
  `param_arg_value_ty`) types a member argument by it, so a raw-list
  member solves `TypeList`'s infer-only `Trait`, and
  `check_struct_member` checks a body against its value annotation
  (`declared_member_value`: a raw-list body through
  `check_raw_list_member`, any other converting or rejected as at the
  pin), and `check_trait` checks a requirement's default that evaluates
  at the trait the same way (`check_requirement_default`). A raw-list member read through a
  bound has a length (`list::length`), which `Specializer::evaluated` answers
  per instance in a `comptime if`. A requirement's default (`comptime K: Int =
  3`, `TraitComptime::default`) is kept in its `TraitInfo` as the member an
  omitting conformer declares (`traits::comptime_defaults`, a package
  exports it), a parameterized one keeping the requirement's parameters
  and `where` clauses; `Checker::collect_comptime_defaults` gathers a conformer's
  through its traits' refinements, `struct_comptime_members` takes them
  after the struct's own members with `Self` the conformer.
- `Self.e.rows` in a compile-time position is a `StructExtractAttr`
  (`struct_value::field`, `mojito-dialect/src/kgen/param/struct_value.rs`),
  built by `Checker::struct_value_field` (`checker/constraints.rs`) for
  `compile_dependent_ct_expr`, `fold_ct_expr`, and a `SIMD` width spelled
  `Self.e.rows` (`simd_width`, `type_resolution.rs`); `infer_member`
  (`indexing.rs`) types every `Self.x` value-parameter read at its declared type
  and records it as the binder's parameter constant, never a projection of
  `self`.
- `Checker::called_application` binds a struct-valued argument, a
  construction (`Extent(2, 3)`, `G[2](n)`) or a call (`Extent.square(4)`),
  as an application `native::mono` evaluates (`VmBackend::evaluate`), and a
  struct parameter's default as one (`default_argument`,
  `checker/declarations.rs`), and a display element's construction is
  one too: a struct constant is built only by an inline-builtin fold, a
  `#lit.struct` attribute, or the interpreter's result. A run-time read of
  a whole value parameter whose type is not `ImplicitlyCopyable` (a
  receiver, a subscript's base, an argument) is upstream's materialization
  error (`Checker::reject_display_crossing`). The parameter's display spells an
  `__init__` application as its struct or instance (`symbol_ref::member_owner`,
  which `mojito_symbol::symbol::lifecycle_constructor` reads too).
- `bind_ty_args` (`mono/unify.rs`) binds a struct's pack element by element,
  whole (a constant `ParamListAttr`), or forwarded (`RuntimePackType`) through
  `bind_pack`.
- An instance's solutions (`native::mono::Bindings`) are type handles and
  parameter attributes, and `mono/{equiv,unify,infer,indirect}.rs` compare and
  bind them as such (R3557). `bind_application` binds a struct's parameters
  to an application's arguments. A solution is spelled for its instance by
  `type_facts::erase_captures` and
  `instantiation::materialize_nested_literals`, and an argument
  is held as `kgen::param::value::elaborated_argument`. `kgen::declared_params::DeclaredParams` pairs a declared list with an
  application's arguments.

## The function instance constant (2026-10-27)

- `Const::FunctionInstance { function, arguments, receiver }`
  (`mojito-dialect/src/value.rs`, text `function_instance { ... }`) is a generic
  function's value at the compile-time arguments its bracket bound (`twice[4]`,
  `ident[Point]`), upstream's symbol reference to a specialization, and for a
  static of a parametric struct the struct instance it is read through
  (`P[Int].st`). The emitter lowers it from a checked `Index`/`MultiIndex`
  bracket over the function whose callee records `instantiated_args` (`core`,
  `mojito-emit/src/exprs.rs`; a nested `def`'s loads its closure instead);
  `Specializer::function_value_instance` (`mono/specializer.rs`) closes the
  arguments under the instance being specialized, binds them through
  `bind_instantiated_arguments` (`mono/infer.rs`), and rewrites the constant to
  the instance's `Const::Function`, so concrete ops hold none
  (`ensure-no-parameters`). The elaborator names every one where its walk
  reaches it (`Instantiation::set_function_value`,
  `native/elaborate/function_values.rs`), so a call through the value is the
  instance's direct call, as any known function value's is (R2831).

## The parameter constant (2026-10-04)

- `Const::Param(ParamKey)` (`mojito-dialect/src/value.rs`) is a parameter
  expression read as a runtime value, the text form `param(...)`. The checker
  records it as `CheckedOp::ParamConstant { value }` (`mojito-checked`,
  `checked.rs`) through `Checker::record_pack_length`
  (`checker/comptime_validation.rs`) from `infer_member` (`Ts.length`,
  `indexing.rs`), and through `record_pack_proposition_value` from the `Invoke`
  arm of `infer` (`Ts.contains[X]()`, `Ts.all_conforms_to[T]()`,
  `inference.rs`), whose value is the condition emitter's
  `pack_proposition_value` (`checker/constraints.rs`). A value pack that is
  still a parameter (`*values: Int`) declares two binders
  (`ParamList::place_pack`, `mojito-dialect`, `kgen/param_list.rs`): the implicit
  infer-only `values.values` typed with the raw list it binds,
  `ParamListType(Int)`, as a raw-list binder (`values: KGENParamList[T]`)
  is, after the leading infer-only binders, and the visible `*values` typed
  `ParameterList[Int, values.values]` (`LangItem::ParameterList`), always bound
  to its `{}` (`DeclaredParam::visible_pack`). A callable pack whose contract is
  lowered after later binders were declared (`*fs: def() thin -> None, n: Int`)
  is declared at its source position by the same rule, which takes the position.
  `DeclaredParams::{list_of, list_pack}` relate the two, `is_pack_list` tells
  the list binder, `DeclaredParams::source_argument` reads a pack's list from an
  argument list,
  and the checker's `bind_pack` (`declarations.rs`) and the elaborator's
  `bind_instantiated_arguments` bind the list
  binder from the pack's arguments. A type pack (`*Ts: Tr`) declares the same
  two binders (`ParamList::place_pack`, over the `Tr` argument the checker
  computes): its list
  binder is the `DeclExtra::Type { variadic: true }` renamed `Ts.values` and
  made infer-only, whose declaration still spells `*Ts` and `Ts`, and the
  visible `*Ts` is a `DeclExtra::Value` typed `TypeList[Tr, Ts]`
  (`LangItem::TypeList`), bound to its `{}`. `is_type_pack`/`is_value_pack` tell
  the visible binders apart, `pack_value` answers either's `{}` (`is_pack_value`
  recognizes one in an argument list), `DeclaredParams::type_pack_list` finds a
  type pack's list binder by the pack's name, and `sole_type_pack` recognizes a
  struct keyed on its lone pack (`Tuple`, `Variant`).
  `declared_pack_arguments` and `lone_pack_arguments`
  (`kgen/declared_params.rs`) regroup an elementwise argument list into
  the list and its `{}`, and a rewrite expands a spread beside the `{}`. Every
  binder's type is its declared type, read by
  `annotations::value_parameter_expr` and `verify-parameters`.
  `DeclaredParam::element_type` reads the type each bound value has (a bracket
  argument is checked against it). `Checker::pack_scope` maps the pack's
  name to its list binder, and `value_scope`
  maps a value or type pack's to its visible binder, which
  `declare_value_parameters` (`scopes.rs`) declares at its `ParameterList[T,
  vs.values]` or `TypeList[Tr, Ts.values]` type (a struct's `Self.vs`/`Self.Ts`
  through `self_pack_visible`). `Checker::value_pack_named` and
  `type_pack_named` resolve a pack to its list — the bare name through
  `value_pack_in_scope` or `type_pack_in_scope` (`constraints.rs`), which read
  the list off the visible binder's type (`visible_pack_list`), a struct's own
  `Self.values` through `self_value_pack`. `type_pack_subscripted` is the
  subject of a type pack's element read in `build_ct`: the pack itself or its
  `TypeList` member spelled out (`Self.Ts.__getitem_param__[0]`, the read
  `Self.Ts[0]` is sugar for). Only a parameter position reads the list itself:
  `compile_dependent_ct_expr`'s `Index` arm makes `values[i]` a `ParamListGetAttr`
  (upstream's `__getitem_param__`, roadmap R800), while a `comptime for` over
  it steps its `ParameterList` iterator. Its length is the bundled
  `ParameterList.size` member, read through the value (`values.size`) by the
  instance arm of `infer_member` (`indexing.rs`, any struct's value member) or,
  at run time, by `ParameterList.__len__`; a parameter-position `len(values)`
  is a lifted application of that call. `size` is upstream's bracketed
  `#kgen.param_list.size` body (`Checker::mlir_bracket_attribute`, below). A
  pack's `values.values` is its raw list, `ParameterList`'s own value parameter
  read through the application (`Checker::struct_value_member` /
  `struct_parameter_at`, `constraints.rs`, which also serve `S[7].n`); a
  compile-time position reads a raw list as `KGENParamList[T]`, a runtime one
  is rejected (`comptime_validation::raw_list_runtime_read`). Any other pack
  read (`for v in values`, any runtime index, a whole binding, `Self.values`)
  reads the visible binder, a value of the bundled `ParameterList[T,
  values.values]` (`stdlib/std/builtin/variadics.mojo`, over
  `_MLIR.KGENParamListType`, with `_ParameterListIter`), as any value parameter
  is read: a `CheckedOp::ParamConstant` the elaborator substitutes with the
  binder's `{}` constant (`infer_member`'s `Self.n` arm for `Self.values`,
  which `places::is_parameter_read` treats as a parameter read and the
  emitter's `place_chain` ends at). A type pack read as a value (`var l = Ts`,
  `len(Ts)` at run time, `Self.Ts`) reads its visible `TypeList[Tr, Ts.values]`
  binder the same way, its `{}` bound by the elaborator wherever the list is
  (`mono::unify::bind_pack_values`), and a run-time read of a `comptime`
  binding of a `TypeList` value spells its initializer again under the read's
  derived identities (`Checker::infer_type_list_binding_read`, the `Identifier`
  fallback of `infer_impl`). The checked arena and the emitter (the read's operand is
  that construction's node) lower it in the read's place, and `origin_place` /
  `materialize_borrow_owner` treat the read as that temporary. A spread
  construction binds a variadic value parameter to its raw list
  (`_ParameterListIter[*ParameterList[Self.values]()]`,
  `Checker::parameter_list_spread`, `resolve_use_params`). The checker resolves
  upstream's `__mlir_type[`!kgen.param_list<`, T, `>`]` body
  (`Checker::mlir_applied_type`, which reads a bracketed spelling as text with
  operand holes through `mlir_spelling::mlir_type_spelling`, then
  `mlir_param_list_type`, `type_resolution.rs`). The same reader resolves
  `SIMD`'s ``!kgen.simd<length, dtype>`` storage type to `SimdType`
  (`mlir_spelling::mlir_value_operand` reads each operand, `mlir_index_operand`
  the length slot: a `SIMDLength`'s `_mlir_value`, whose length the slot holds).
  `SimdType` is the storage, a type apart from the `SIMD` application
  it stores, with its slots: `type_facts::simd_storage` gives a vector's,
  `domain::held_vector` a storage's vector, and
  `AstType::mlir_named` reads `` `!kgen.scalar<dtype>` `` by
  `Dtype::kgen_mnemonic`. `Checker::member_type` gives a vector's `_mlir_type`,
  `infer_storage_construction` (`call_inference.rs`) demands it of
  `mlir_value=`, and `method_calls/pop_ops.rs` types `pop` operands and results
  by it. Inference solves it as its vector (`generics::solve_value_args`;
  mono's `close_type` substitutes it). The same reader resolves
  ``!kgen.simd<length, address>`` to `SimdType`, a vector of
  addresses whose only slot is the width, which those same arms solve and close
  as an `int` vector's; `AstType::mlir_named` reads its literal-width
  spelling, and `LayoutCx::layout_of` lays it out as `width` pointers.
  `symbol::ty_raw` keys it `__KgenSimd$…` from the resolved type, so an
  overload over either keys alike at its declaration and its call.
  `v._mlir_value` is the declared struct's field read (`Checker::member_type`'s
  struct-field lookup), a `Proj::Field` or `field.get` in the ops, and
  `self._mlir_value = s` a field initialization of `out self`.
  `TypeDeclInfo::field_types` answers a `SIMD`'s one field through
  `TypeDeclInfo::struct_instance` (the instance the elaborator declares for
  every closed `SIMD` a discovered body holds, in `discover_instance_structs`
  through `declare_table_instance`, or else the `SIMD` template at its
  arguments, where an application to the template's own binders is its declared
  fields), so `sroa` splits a `SIMD` slot into
  that field, and `canonicalize` folds a `SIMD`'s `struct.create`/`field.get`
  pair (`StructFolds::extracted`) and, through `mojito_dialect::fold::rules`, a
  `struct.create` of a constant storage and the storage of a constant `SIMD`,
  upstream's `kgen.struct` folds. The constant folder (`const_ct_value`,
  `ct_const`) reads a `!kgen.simd` register as holding its vector's constants
  (`domain::held_vector`), as upstream folds `pop` ops over `!pop.simd`
  attributes, so a builtin op's storage result stays storage and its `SIMD` a
  `struct.create` of it. The checker types a literal conversion
  (`#pop.int_literal_convert<…> : Self._mlir_type`) at the storage it names
  (`IntLiteralConvertAttr::get`), as it does a typed
  `#kgen.simd<…> : !kgen.scalar<…>` attribute (`value::typed_constant`),
  `struct_value::struct_value` folds a `SIMD` created from a constant storage
  to that constant, and `struct_value::field` reads a constant `SIMD`'s
  storage. A `Bool`'s `_mlir_value` is its `!kgen.scalar<bool>` storage
  (`bool_storage`). The elaborator's `rebind` judge (`verify::types_agree`)
  takes a `SIMD` and its storage across, as the pin's `rebind` does. The
  verifier's `verify_struct_creation`, `canonicalize`'s
  `StructFolds::position`, the VM's loader (the instance's native layout), and
  Pliron's struct ops (`kgen_to_llvm/lower_kgen_to_llvm/aggregates.rs`) read a
  closed `SIMD` as its declared instance (`TypeDeclInfo::struct_instance`).
  Below the check a vector lowers to its storage, as upstream's
  `LowerKGENToLLVM` lowers the `SIMD` struct to its field:
  `TypeDeclInfo::translated_type` unwraps a `SIMD` to its instance's one
  `!kgen.simd` field as it does any one-field register-passable struct, layout
  (`LayoutCx::layout_of`) lays a vector out as its storage, and Pliron's
  `lower_ty` (through `translated_type`) and `simd_dims` classify the storage,
  so a one-lane storage stays an SSA scalar. The storage is never read back as
  a vector; the elaborator's `discharge_rebinds` gives a `Self(mlir_value=s)`
  rebind chain's root, read only by the chain, the vector it is rebound to, so
  a display reads the `SIMD`. The bundled struct conforms to `Writable` where
  its element type does (`_write_elements`, `write_to`, `write_repr_to`,
  upstream's members). `ParameterList.get_span` is upstream's body: the list's
  `#pop.variadic_to_array` (`Checker::mlir_bracket_attribute`,
  `VariadicToArrayAttr::get`) passed to
  `stdlib/std/builtin/globals.mojo`'s `global_constant`, whose
  ``__mlir_op.`pop.global_constant`[value=value]()``
  (`Checker::infer_global_constant_op`, `method_calls/mlir_op.rs`;
  `MlirOpKind::GlobalConstant`) the emitter lowers to `pop.global_constant`
  over the `Const::Param` value, the elaborator closes
  (`Instantiation::process_global_constant`), the VM writes once into a
  `Constant` allocation (`Loader::decode_global_constant`,
  `Op::ConstantAddress`), and the native backend interns as a private constant
  global holding the value's image (`intern_image`,
  `kgen_to_llvm/lower_global_pop_to_llvm.rs`). A pack of callables' array holds
  each bound function's symbol (`conversion::constant_as` at a `ParamList` of
  a function type): the VM images each as its `{invoke, env}` value, the native
  backend's constant holds each `invoke` as a symbol address (`intern_image`),
  the elaborator enqueues each function
  (`Specializer::enqueue_function_value`), and
  `SymbolTable` (`mojito-dialect`) counts each as a use. A
  call through an element (`fs[i]()`) is spelled as the invocation of the
  subscript (`Checker::infer_pack_element_call`, `comptime_validation.rs`). A
  reference the VM reaches through a heap pointer is an address into the heap
  allocation, so it outlives the slot that held the pointer. A pack spread
  whole into brackets (`Pack[*vs]`, `total[*vs]()`) binds the callee's pack to
  it (`Checker::value_pack_spread`, read by the bracket binding in
  `checker/declarations.rs`); the call carries the list in its instantiated
  arguments alone, the caller's `vs.values` reference or a list of the
  elements, and mono binds the pack from them (`bind_instantiated_arguments`,
  `mono/infer.rs`, a list of constructions element by element through
  `closed_list`) and folds the constants in each unrolled copy too
  (`Instantiation::process_comptime_for`). `Emitter::constant` and
  `param_constant` (`mojito-emit/src/subscripts.rs`) lower it; the pack operand
  is never lowered. `verify-parameters` checks its binders and
  `ensure-no-parameters` rejects a survivor.
- `Specializer::param_constant`
  (`mono/specializer.rs`) folds it per instance to the constant typed by
  its register — a display application's answer is the frozen `Array`
  `QueryEvaluationContext` keeps, and so is a reflected field-name list
  read at an `Array` (`kgen::param::aggregate::in_struct`): a length by its fold,
  a membership or conformance as a `ConstraintPayload` through
  `declared_holds` (`mono/availability.rs`). `evaluate`
  (`mono/evaluator.rs`) answers a reflection query through
  `InstanceContext::reflection`, which reads the bound struct's fields off its
  op (`StructInstance::fields`)
  (`declared_struct_instance`, `mono/evaluator.rs`, which reads `SIMD`'s
  declaration too, as a field index does; `struct_instance` keeps
  `SIMD` out for its compiler-owned member rules) and applies
  `kgen::param::type_value::reflection_value`; an unanswerable query
  (`ParamError::Reflect`) is a `MonoErrorKind::Instantiation` error that
  `param_constant` propagates. The evaluator's own folds answer a builtin
  application: a `DType` float-format
  query at a float dtype is its `Int`, and at any other is
  `ParamError::Constraint`, the same instantiation error.
  `ParameterEvaluator::evaluated_param` answers them too;
  `ParameterEvaluator::rebound_param` does not, since an application stays
  symbolic in a type. The checker's producer is
  `record_reflection_value` (`checker/reflection.rs`).

## Trait-valued parameters (2026-10-20)

- A trait used as a value is a `TypeParamAttr`, its type the trait metatype
  `MetaType` (`lit/types.rs`, upstream's `AnyTraitType`, displayed
  `AnyTrait[...]`), each over the canonical trait
  set `conformance::trait_set` builds. `PayloadTyArg::is_trait_valued` answers a
  trait or a parameter expression over a trait-valued binder, which
  `is_parameter_attribute` counts as having no run-time form.
- A type binder or a trait read as an expression is typed by its metatype
  (`Checker::type_name_metatype`, `checker/inference.rs`; a `&` composition in
  `infer_impl`'s `Infix` arm): `TraitType` over the binder's bound
  (`binder_metatype_traits`), or `MetaType`. `AstType::is_metatype` answers such
  a type; the emitter builds nothing for a discard or statement of one
  (`Discard::Nothing`, `CheckedTables::discard`), the `VarDecl` check rejects binding one,
  `infer_infix` reports its missing operator method, and the concrete ops
  verifier rejects a register of one.
- A struct type read as an expression (a name or an application) is typed
  by its struct metatype `MetaType` (`types.rs`, displayed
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
  classifies as an ordinary `DeclExtra::Value`; its default goes through
  `trait_param_default` (`declarations.rs`).
- `Checker::resolve_trait_param_arg` (`type_resolution.rs`) binds a trait, a
  composition, or a trait-valued binder in scope, accepts it when
  `traits_satisfy` its bound, records it as the argument's attribute, and
  otherwise reports `TypeError::ParamValueType`. The call passes no operand for
  it, as for any call's bracket argument (`Emitter::unnamed_param_args`), and
  `ensure-no-parameters` rejects a value of the metatype.
- `mojito-comptime` classifies no binder. It asks only whether a pack binds
  values, of the pack's spelling (`binds_value`, `comptime/params.rs`).
- A trait constant (`comptime MyTr = Copyable & Movable`) is a
  binderless `comptime` value in `Checker::local_comptime_parameters`: a
  constant `TypeParamAttr` typed `AnyTrait[declared]`, its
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
  `DeclExtra::Origin` (`kgen/pog.rs`) declared in place, its
  `mut=` binder an infer-only `DeclExtra::Value`.
  `Checker::classify_param_list` (`declarations.rs`, through
  `origin_binder_decl`, which resolves the binder's annotation to
  `std.origin`'s `Origin`) classifies the whole list, which a struct keeps
  (`StructInfo::params`, its `GenericSite::Struct`), and so do a function's or
  callable type's generator, a method's `MethodSig::declared`, and a function's
  or method's `GenericSite` row (`def_signature_in_scope`, `statements.rs`;
  `method_signature_owned_by`, `traits.rs`; `lower_anonymous_callable_type`,
  `declarations.rs`, which scopes a callable type's own list over its signature
  through `Checker::callable_params`, read first by
  `enclosing_origin_type_param`, `origins/binders.rs`). A function whose only
  binders are origins stays a `FuncType`. `origin_binder_decl` also rejects a
  `mut` argument that is not a `Bool`. The checker's `enclosing_params`
  (`checker.rs`) mirrors `enclosing_type_params` classified, list by list, each
  parameter by its declaration; it is set wherever that list is
  (`enter_struct_scope`/`exit_struct_scope`, `method_signature_owned_by`,
  `traits.rs`; `check_method`, `declarations.rs`; `in_def_context`,
  `statements.rs`; `lower_parameterized_member`, `constraints.rs`). Origin
  signatures read their binders from a classified list only, through
  `DeclaredParams::origin`: the clause lowering of
  `origins/clause.rs` (`Checker::reference_types`, the `!lit.ref` type of each
  argument passed by address and of a `ref` result, from a declaration's
  `SignatureClauses` and `ReferentTypes`; `Checker::lower_ref_clause`, one
  clause as a `RefType`, whose operand `Checker::clause_operand` reads in a
  `ClauseScope`; `ImplicitOrigins`), `view_return_origins` (`origins/sig.rs`,
  over `ClauseScope::of_view_result`), `delegated_call_origin`
  (`origins/binders.rs`), and `function_signature_type` (`type_resolution.rs`),
  whose context `lower_anonymous_callable_type` builds. A clause over a
  callable's own origin binder names the binder (its `ParamDeclRefAttr`),
  and `CallReferences::body_result` puts the parameters of the `ref` arguments
  naming it in it, for a body's return check (`ReturnRefContract`,
  `checker.rs`). A function type and a method's signature hold each clause as a
  `!lit.ref` type, which `Checker::bind_bracket_origins` (`generics.rs`) binds
  as any other and a call substitutes its operands into, as upstream's
  `substituteImplicitOriginsIntoValues` does: `CallReferences`
  (`origins/references.rs`, from `CallReferences::{of, of_method}`,
  `MethodSig::references`, and `MethodInstantiation::references`, and carried by
  `MethodCallResolution::references`) holds the types and which `CalleeArgument`
  each implicit origin is the own one of, and `Checker::{solve_call_origins,
  check_receiver_ref, call_reference_result}` (`origins/solve.rs`) take the
  operands (`CallArguments`, `CallReceiver`), judge them, and type the result,
  over the dialects' origins (`substitute_implicit`, `replace_origins`, and
  `try_replace_origins`, `mojito-dialect/src/lit/origin.rs`). Every
  origin the checker holds of a value, a place, a clause, an access path, or a
  fact is that attribute.
  `Checker::with_reference_types` (`traits.rs`) types a
  method's signature, `MethodSig::{arguments, result, receiver_ref}`, whose
  values' types are `MethodSig::{value_types, param_handles, result_ty}` and
  whose argument over a struct's binder is `MethodSig::owner_origin_binder`. A checker site holding a
  declared AST list (`enclosing_type_params`, a parameterized member's or
  generic alias's `params`) looks an origin binder up through
  `Checker::origin_parameter_named`/`origin_binder_at` (`param_lists.rs`,
  `generics.rs`), which classify it through `origin_binder_decl` with its siblings in scope, and
  `Checker::is_origin_metadata`/`declares_origin_metadata` add the `mut=`
  binder one names; `Checker::declared_origin_mutability`
  (`origins/construct.rs`) gives a reference's mutability through it, the
  `mut=` binder its declared type names, one its list classified by spelling
  alone resolved to the binder in scope. The classification reads an origin
  binder's mutability from its built `Origin[mut=…]` type's `mut` argument
  (`Checker::origin_annotation_mutability`, `declarations.rs`): a sibling
  binder by its name, an enclosing struct's binder (`Origin[mut=Self.mut]`) by
  its identity. A bracket's `mut=` argument is built by the one builder as any
  `Bool` argument (`Checker::origin_mutability_argument_value`, `generics.rs`),
  and an origin's `mut=` binder reads the enclosing struct's own binder through
  `Checker::own_struct_binder_read` before any bare name
  (`Checker::mutability_binder_read`, `origins/construct.rs`), which types each
  use of the origin. `Checker::classify_params` returns the argument view
  (`DeclaredParams::argument_view`), which every
  consumer aligning binders with arguments reads, while a body's value scope
  binds the whole list's value binders, each `mut=` binder
  (`DeclaredParams::mutability_params`) included, and each origin binder as a value
  of its `Origin[mut=m, _mlir_origin=o]` type (read by the origin arms of
  `annotations::value_scope`, `Checker::self_param_ct_value`, and
  `Checker::infer_member`'s `Self.o`); a function's or method's signature
  resolves under its whole list, `mut=` binders included
  (`def_signature_owned_by` and the struct method signature in `traits.rs`), so
  `where o.mut` reads the binder and an instance slot the binder decides holds
  its read (`Checker::origin_mutability_slot`, `origins/construct.rs`), which
  every call path binds over the callee's whole list (`Checker::call_values`,
  `Checker::resolve_call_dependent_ty`) and defers where the call leaves it
  open (`Checker::defer_mutability_reads`). A struct's `Self` holds its `mut=` binder
  (`DeclaredParams::own_arguments`; a member reads it through
  `Checker::own_struct_binder_read` and `Checker::self_struct_params`), and
  every substitution of an instance into a member or field type binds it: the
  checker's receiver substitution (`Checker::substitute_at`,
  `substitute_at`, one step over every parameter of the instance,
  `generics.rs`), a parameterized member's application (`type_resolution.rs`),
  a fieldwise construction (`Checker::own_mutability_values`),
  inline-parametric's owner instance (`Instantiation::new`), the emitter's
  `TypeDeclInfo::field_types` (`lit/type_decl_info.rs`), and
  the elaborator's owner bindings (`unify::bind_mutability_args`, which erases
  an undecided one) (`Checker::declare_value_parameters`, `scopes.rs`;
  `check_def_inner`, `statements.rs`; `check_method`, `bind_and_check_method`,
  `declarations.rs`). The elaborator keys an instance on the read ones
  (`Specializer::mutability_arguments`, `nested_bindings`,
  `native/mono/specializer.rs`). Readers of the argument view:
  `DeclaredParams::{argument_view, view}`, `FuncGeneratorTy::{argument_view,
  argument_binders}`, and `CheckedSignature::argument_binders` (`checked.rs`).
  A `where` clause attaches to the last argument binder
  (`ParamList::declare_clause`); a function's attaches to its whole list's
  last type or value binder, an origin's `mut=` binder included
  (`ParamList::declare_generator_clause`), whose clauses a call checks over
  its solved whole-list arguments (`Checker::validate_mutability_clauses`,
  `call_inference.rs`) and a signature compiles in its whole-list scope. A
  method's `where` clause reads its struct's whole list
  (`Checker::method_constraint_result`, `generics.rs`), so `where Self.mut`
  reads the receiver's `mut=` argument. The emitter lowers the whole lists
  (`CheckedSignature::parameters`, a struct row, an initializer's struct
  prefix); code below the check that aligns a declaration's binders with
  arguments reads `DeclaredParams::argument_view` too. A package's struct row and
  its methods' and functions' lists are the lowered declarations' own handles
  (`DeclarationInterface::project`, `join`, `interface.rs`;
  `TableParams::of_declared`). A lowered call's
  `param_decls` and a selected contract's `CheckedCallContract::param_decls`
  are the generator of the callee's whole list (`MethodSig::declared`, a
  function type's own), as every list a fact holds is (`TableParams::recorded`),
  an explicit origin argument an erased `PayloadParamArg` named by its binder
  (`Emitter::unnamed_param_args`); the call's `instantiated_args` hold a value
  for every declared parameter (schema 1.205): the check's
  `Checker::declared_call_arguments` (`checker/origins/construct.rs`) places
  each origin binder's solved origin and each `mut=` binder's mutability (a raw
  binder no bracket or place binds takes the binding of the sibling naming it as
  its `_mlir_origin`, `DeclaredParams::raw_origin_source`), for a free call
  (`record_generic_application`), a method call
  (`MethodInstantiation::declared`, `method_declared_arguments`), a construction
  (`record_construction_instantiation`, `bind_constructed_origins`,
  `construction_arguments`, whose struct prefix `Checker::constructed_prefix`
  takes from the constructed instance's own arguments wherever it decides them,
  its `mut=` slots included), and a conversion (`conversion_instantiation`, its
  constructor's own `mut=` binders from the origins the source binds,
  `Checker::own_origin_mutabilities`);
  `lifecycle_rules::constructor_call_arguments` takes an instance type's
  arguments, one per struct parameter, before a constructor's own for the calls
  the emitter synthesizes (`struct_arguments`, `restated_arguments`,
  `constructed_arguments`, `list_constructor_args`), and
  `DeclaredParams::whole_view` takes the view's solutions for a nested body's
  generator scope.
- A type binder bounded by a trait-valued sibling (`T: Tr`, `*Ts: Tr`) is a
  `DeclExtra::Type` whose `trait_param` names that sibling (upstream's
  `ParamType`) and whose `bounds` hold the sibling's declared set, the
  body's view. The checker classifies it in `classify_params_in_scope`
  through `Checker::sibling_trait_binder` (`declarations.rs`) and records it in
  `Checker::trait_bounded_binders`, which `archetype_conformance`
  (`traits.rs`) reads to destroy such a value by the generic default.
  `Checker::validate_trait_parameter_bounds` (`checker.rs`), beside
  `validate_callable_parameter_bounds`, checks each argument against the
  trait the sibling received and reports `TypeError::ParamValueType`.
- A trait used as a type is `TraitType` (upstream's `TraitType`,
  displayed `A & B`), a raw list's element in `KGENParamList[AnyType]`.
  `type_value::resolve` maps a trait constant to it, and a value of a trait type
  (or of a trait-valued binder's dependent type) is read as a type.
  `Checker::trait_type_arg` (`type_resolution.rs`) resolves a trait, a
  composition, or a trait-valued binder where a trait is a type: a raw list's
  element (`mlir_param_list_type`) and a `!kgen.type` binder's argument
  (`resolve_param_arg`, `lower_assoc_application_arg`).
- A type pack's `Ts.values` is the pack itself, `TypeList`'s own `values`
  parameter read through `type_list_member`, typed by `Checker::type_pack_list_ty`
  (`comptime_validation.rs`) as a list of the pack's bound or of `Tr`;
  `PayloadTyArg::is_metatype_valued` gives it no run-time form. An infer-only
  trait binder solves from such a list in `solve_trait_binders_from_lists`
  (`declarations.rs`), a later parameter's type sees the bound trait
  through `with_trait_arguments`, and `Checker::param_list_converts`
  (`traits.rs`) accepts a list of a refining trait or reports
  `TypeError::ParamListConversion`. `domain::is_trait_metatype` lets a
  trait-valued binder forward to one of a weaker bound.
- Upstream's KGEN metatype `` __mlir_type.`!kgen.type` `` is
  `TypeType` (displayed `__TypeOfAllTypes`), the value of a
  `comptime` alias of it (`Checker::fold_ct_expr`, `constraints.rs`)
  and of the annotation (`build_ct`'s `mlir_member`), each through
  `AstType::mlir_named`. A parameter it types is a type binder:
  `fold_kgen_type_parameters` (`comptime/synth.rs`, run by
  `prepare_importing` over a new `MutVisitor::visit_type_param_mut` hook)
  rewrites one spelled directly, through a module alias (the program's own
  or the package's elaborated one), or through one of the program's own
  structs' member aliases to the bound `conformance::TYPE_OF_ALL_TYPES`, which
  `Checker::conforms_to` grants every type and `trait_implies` lets imply
  no other trait.
- Upstream's `` __mlir_type.`!pop.int_literal` `` and
  `` __mlir_type.`!pop.float_literal` `` are `IntLiteralType` and
  `FloatLiteralType` (displayed
  `display::POP_INT_LITERAL_TYPE_SPELLING`/`POP_FLOAT_LITERAL_TYPE_SPELLING`,
  named by `AstType::mlir_named`), the types of the `value` parameters
  of `IntLiteral` and `FloatLiteral` (`stdlib/std/builtin/int_literal.mojo`,
  `float_literal.mojo`, exported by the prelude through
  `implicit_public_identity` and its import). Their values are
  `pop::literal::{IntLiteralAttr, FloatLiteralAttr}`, which a literal's `.value`
  reads (`(4).value`, `Checker::literal_operand` and
  `reads_literal_value`, `constraints.rs`); like a KGEN string they are
  compile-time only (`PayloadTyArg::is_compile_time_only`,
  `type_facts::has_no_llvm_type`). `mlir_bracket_attribute` reads the structs'
  attributes as `IntLiteralConvertAttr` (under `#kgen.cast_to_builtin`, for
  `IntLiteral.__mlir_index__`), `IntToFloatLiteralAttr`,
  `FloatToIntLiteralAttr`, and the `FloatLiteralIsaAttr` predicates
  (`literal_attribute`), and `IntLiteralBinAttr`, `IntLiteralCmpAttr`,
  `FloatLiteralBinAttr`, and `FloatLiteralCmpAttr` (`literal_binary_attribute`),
  built and folded by `kgen::param::literal`. A bare `IntLiteral` or
  `FloatLiteral` parameter is auto-parameterized like any bare struct
  (`auto_parameterize.rs`), and the checker's unifier (`generics.rs`'s
  `solve_value_args`) binds a `FloatLiteral[v]` binder from an integer
  literal through `IntToFloatLiteralAttr`; the elaborator binds it
  from the call's record.
- Upstream's `` __mlir_type.`!kgen.string` `` is `StringType`
  (displayed `display::KGEN_STRING_TYPE_SPELLING`), the type of a
  `StringLiteral`'s `value` parameter, and its values are
  `mojito::string::StringAttr`s (`ParamKey::as_kgen_string`). A compile-time string's `value` is read by every
  evaluator: `Checker::fold_ct_expr` and
  `compile_dependent_ct_expr` (`constraints.rs`), and the member typing in
  `indexing.rs`, which types it in a compile-time position and rejects it
  at run time (`comptime_validation::kgen_string_runtime_read`, also for a
  binder read in `inference.rs`). `fold_kgen_type_parameters` spells a
  parameter typed by an alias of it as a value binder of the direct
  spelling, and a local `comptime` of one is compile-time only
  (`Checker::reads_literal_value`, `bind_compile_time_only_value`, which
  also binds a `TypeList` value and checks its annotation through
  `check_type_list_annotation`).
  `PayloadTyArg::is_compile_time_only` makes a bracket argument of one, or of
  a closed raw list of types, an attribute with no run-time form (`bracket_attribute`,
  `is_parameter_attribute`).
  `kgen::param::scalar::fold_infix` gives it no operator, and
  `conformance::reflects_no_conformance` makes a closed `conforms_to` over
  it `False` (`check_ct_bool`, `Checker::conformance_query`).
- Upstream's `` __mlir_type.`!kgen.deferred` `` is `DeferredType`
  (displayed `display::KGEN_DEFERRED_TYPE_SPELLING`), the type of an untyped ``
  __mlir_attr.`#…` `` and of a function result returning one, and its values
  are `DeferredAttr`s (`kgen/param/constants.rs`), each its text. An attribute has no native
  layout, so the VM holds it in the frame's attribute table (`Op::Attribute`),
  which no op inspects, and a read of one is `Const::Value`
  (`Constant::of_param`), so a function returning one runs as an
  elaborator request. `type_facts::has_no_llvm_type` names the types whose
  values are attributes only: `ensure-no-parameters` admits them, and
  `check-llvm-translation` (`transforms/translation_check.rs`) rejects a
  signature, call result, or value of one that survives the pipeline.
  `Checker::infer_member` (`indexing.rs`) and `build_ct` (`constraints.rs`)
  read an attribute through `comptime_validation::mlir_attribute_expr`, which
  gives a typed `X : T` one the constant of the type `T`: an `` `N : index` `` a
  `mojito::integer::IntegerAttr`, and a `` `#kgen.simd<…> : !kgen.scalar<dt>` `` (or
  `!kgen.simd<n, dt>`) a `kgen::param::simd::SIMDAttr` at its storage type, its lanes
  parsed by `lane::CtLane::parse_attribute`; a typed constant reads at run time
  too. The parser makes every bracketed `__mlir_attr[…]` one subscript node
  (`parser/suffix.rs`), which `Expr::bracket_application` reads as one
  application of its pieces, and `mlir_spelling::mlir_attribute_spelling` joins
  its pieces verbatim, a `{}` hole per operand, beside `mlir_type_spelling` over
  the same piece walk (a backtick-stropped piece is told from a bare name by
  its span). `Checker::mlir_bracket_attribute` (`constraints.rs`, reached from
  `build_ct`, and at run time from `infer_impl` through
  `Checker::read_attribute`, `indexing.rs`, which the dotted form shares) reads
  an operand-free one as the dotted form, and over a raw list
  `#kgen.param_list.size` as `ParamListSizeAttr` cast to `index` and
  `#kgen.param_list.get` as `ParamListGetAttr`, and over a `StringSpan`
  and a list of them `#kgen.param.expr<data_to_str, …>` (upstream's
  `_get_kgen_string`, `stdlib/std/collections/string/ string_span.mojo`) as
  `ParamOp::DataToStr`, which `string::fold_data_to_str`
  (`mojito-dialect/src/kgen/param/string.rs`) folds to a
  `!kgen.string` constant by reading each frozen view's pointer slots and
  length (`Checker::bracket_operand` reads a `+` operand as KGEN's splice,
  `Checker::bracket_raw_list` checks the list type), and over two
  `!kgen.string`s `#pop.string_concat` (`StringLiteral.__add__`'s result type)
  as `StringConcatAttr`, which `string::fold_concat` folds once both
  texts are known, and over a raw list `#pop.variadic_to_array`
  (`ParameterList.get_span`'s constant) as `VariadicToArrayAttr`, whose
  `get` folds to a `pop.array` constant once the list is
  closed; any other is rejected. The VM holds a `!kgen.string` as the
  `MjStrDesc` over its interned text, and `check-llvm-translation` refuses one
  that survives the pipeline. A body whose result is `!kgen.deferred` runs only
  at compile time (`Checker::deferred_result_bodies`): elsewhere a run-time read
  is `kgen_deferred_runtime_read` and a run-time call
  `kgen_deferred_runtime_call` (`Checker::reject_runtime_deferred_call`,
  `inference.rs`). `ListedCallable::applicable` admits such a result, even on a
  non-builtin `self` method (`FastMathFlag._mlir_attr`), so its call is an
  application;
  `Checker::builds_attribute` makes a local `comptime` of one compile-time
  only, and `is_module_constant_attribute` folds a module one. `fastmathFlags=`
  takes any compile-time one (`Checker::fastmath_flags`,
  `method_calls/pop_ops.rs`), checking a closed attribute with
  `mlir::is_fastmath_attribute` and recording it on the op
  (`comptime_validation::mlir_attribute` rejects a misspelled `#pop.fmf<…>`
  where it is written). Concrete dead-symbol elimination
  (`eliminate_dead_concrete_symbols`) keeps a method only where something names
  it, so such a method, which only the comptime interpreter ran, leaves the
  concrete program (R1939).
- Upstream's `` __mlir_type.`!kgen.target` `` is `TargetType`
  (displayed `display::KGEN_TARGET_TYPE_SPELLING`, listed in
  `type_facts::has_no_llvm_type`), and its values are `TargetParamAttr`s
  over `mojito_native_core::kgen_target::KgenTarget`, whose `parse` reads a
  `#kgen.target<…>` body and whose `field`/`has_feature` answer KGEN's reads.
  `comptime_validation::typed_mlir_attribute` reads a closed `#kgen.target<…> :
  !kgen.target` (upstream's `_empty_target`), and
  `comptime_validation::mlir_attribute_expr` makes
  `#kgen.param.expr<current_target>` the operator
  `target::current_target` builds, which the check keeps symbolic. `Checker::mlir_bracket_attribute` reads
  `target_has_feature` and `target_get_field` (`target_field_read`,
  `Checker::bracket_target`) as `ParamOp::TargetHasFeature`/
  `ParamOp::TargetGetField`, folded by `target::fold_target_read`. The
  elaborator answers the operator from `NativeTarget::kgen_target`
  (`mojito-native-core/src/target.rs`): in `InstanceContext::target`
  (`mono/evaluator.rs`), beside the layout queries, through `LayoutOracle`. The
  library side is `stdlib/std/sys/info.mojo`'s `CompilationTarget`, whose
  string getters (`__triple`, `__triple_arch`, `__arch`, `_os`) read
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
  (`closed_subject`, `mono/evaluator.rs`, which closes the subject first).
- Upstream's MLIR builtin `__mlir_type.index` is `IndexType`
  (`IndexType()`, displayed `display::MLIR_INDEX_TYPE_SPELLING`), resolved by
  `AstType::mlir_named`, which also reads ``
  __mlir_type.`!kgen.scalar<index>` `` as an `Int`'s `SimdType`
  storage. It is what `Indexer.__mlir_index__` returns (`mc_infer.rs` types
  `Int`/`UInt`/literal receivers; `Checker::index_normalization_target`,
  `indexing.rs`, selects a struct's or bound's witness by that return), a
  run-time type both backends hold as `Int` (`lower_ty` in Pliron's
  `lower/types.rs`, `LayoutCx::layout_of` in `mojito-dialect`). Its
  compile-time value is `mojito::integer::IntegerAttr` (text `mojito.integer <3: index>`), which the VM
  images as an `Int` and its `Freezer` freezes back by type; the parameter
  domain's `IntDomain::Index` polynomial and `CastToBuiltinAttr`/
  `CastFromBuiltinAttr` (`kgen::param::builtin_cast`) carry the casts
  between `index` and `Int`'s storage, `IntDomain::{IntStorage, UIntStorage}`,
  which `struct_value::field` (`struct.extract`) and
  `struct_value::struct_value` (`struct.create`, `scalar_from_storage`,
  `int_of_index`) map to and from the scalar term by term (`map_polynomial`); a
  created atom is spelled `SCALAR_FROM_STORAGE_FUNCTION`.
  `Checker::scalar_storage_expression` (`constraints.rs`) builds from
  `__mlir_index__` and `Int(mlir_value=)` and `builtin_fold::mlir_op_operator`
  from the explicit ops; `ListedCallable::applicable`
  (`comptime_validation.rs`) admits any slot and result type.
  `pop.cast_from_builtin` and `pop.cast_to_builtin` are upstream's: the
  checker's `builtin_cast_result` (`method_calls/pop_ops.rs`) types the
  explicit ops, `Int(mlir_value=i)` over an `index` is `std.simd`'s declared
  overload whose body spells one, and the emitter's `Emitter::scalar_truth`
  (`mojito-emit/src/operators.rs`) emits one for those, for `__mlir_index__`
  (`methods.rs`), and after an `Indexer` normalization's call (`calls.rs`,
  `exprs.rs`); its verifier (`pop/scalar.rs`) checks it, the VM copies the
  register, and Pliron aliases the i64. `reflects_no_conformance` answers for
  it as for `!kgen.string`.
- Upstream's MLIR builtin `__mlir_type.i1` is `named_types::i1`
  (`named_types::i1()`, displayed `display::MLIR_I1_TYPE_SPELLING`, text `i1`),
  resolved by `AstType::mlir_named`. `Bool.__mlir_i1__()` (`mc_infer.rs`) and
  `index.cmp` (`index_op_result`, `method_calls/pop_ops.rs`) give one;
  `Bool(i)`, `Bool(value=i)` (`infer_unbound_call`), and
  `Checker::record_implicit_conversion`'s stand-in
  for upstream's `@implicit Bool.__init__(value: i1)` take one;
  `Checker::condition_truthiness` rejects it as a condition.
  `builtin_cast_result` admits the casts between it and a `Bool`'s
  `!kgen.scalar<bool>` storage, which `builtin_fold::mlir_op_operator` folds as
  `Bool(mlir_value=s).__mlir_i1__()` and `Bool(i).__mlir_bool__()`. An op holds
  it as a type of its own: the verifier's `types_compatible` gives it no `Bool`
  counterpart, the casts' verifiers admit it only beside `!kgen.scalar<bool>`,
  and `LlvmIntrinsic::signature_error` translates it as the `Bool` storage,
  both `i1` in LLVM. `hlcf`'s `verify_condition` (`hlcf/ops.rs`) takes it as a
  condition, which an inlined `-> Bool` body returning `index.cmp` leaves. The
  VM holds an `i1`, a `!kgen.scalar<bool>`, and a one-lane mask in one byte, so
  its `pop.cast_to_builtin` is a byte copy. A `Bool`'s `_mlir_value` is its
  declared field, read and stored as any held struct's.

## The compile-time branch and the request path (2026-10-03)

- `hlcf.comptime_if` (`mojito-dialect/src/hlcf/ops.rs`) is a `comptime if`
  (built by `Emitter::open_comptime_if`, `mojito-emit/src/comptime_flow.rs`), each value
  upstream's `i1` attribute, a `Bool` constant or a `Bool` parameter
  expression; each condition is lowered from the op's value
  (`CheckedStmtOp::ComptimeIf::values`, `CheckedMatchCase::condition`,
  `CheckedStmtOp::ComptimeAssert::value`) through `Emitter::comptime_test`,
  which respells a binder no enclosing declaration is by name (recorded in the
  whole condition's `ValueUse::comptime_condition`, which the seal installs,
  the value composed leaf by leaf in `Checker::check_ct_bool` with `and`/`or`
  as `POC::Cond` (`boolean::short_circuit`), by
  `Checker::check_comptime_condition`, `checker/comptime_validation.rs`, per
  leaf under `not`/`and`/`or`; a leaf the constraint compiler does not close
  composes through `Checker::evaluated_condition`, a converting one's function
  returning its truthiness through `Emitter::return_value`'s `condition_hir`);
  a leaf the one builder does not read is a checker error, and a condition with
  no record an explicit `EmitError` (`Emitter::comptime_test`). A lifted
  function is lowered by `emit_thunks` over its binders
  (`mojito-emit/src/thunks.rs`, shared with `emit_defaults`, which reads a
  default's node off its declaration's op through the unit's `root`
  (`CheckedFnParam::default`); a nested `def`'s through
  `NestedNode::defaults`); the thunk reads an enclosing loop's index as a
  parameter reference (from `EnclosingBinders::loop_bindings`).
  `verify-parameters` checks each value's binders and the op's verifier that it
  is a `Bool`, and no concrete body holds one. The elaborator decides each
  value (`Specializer::decide_comptime_if`, over `decide_comptime_test`, then
  `Specializer::evaluated`, which folds a `Cond` lazily and answers a
  proposition leaf through `Specializer::decides`, the `where`-clause
  oracle).
- `kgen.param_assert` (`mojito-dialect/src/kgen/comptime.rs`) is a `comptime
  assert`, upstream's `kgen.param.assert`: `StmtKind::ComptimeAssert` (parsed
  by `Parser::parse_comptime` over `Parser::parse_assert_operands`;
  `driver.rs:reject_comptime_statement_outside_function` and the struct/trait
  member parsers reject it outside a function), or the op itself as an
  expression statement (`Expr::kgen_param_assert`, which
  `statements.rs:check_stmt` checks through `check_comptime_assert` and
  `checked.rs` records as the same `CheckedStmtOp`),
  `CheckedStmtOp::ComptimeAssert`, then
  `Emitter::comptime_assert`, its value from `Emitter::comptime_test` and its
  message the `Const` of the parameter expression
  `Checker::check_assert_message` recorded (`CheckedStmtOp::ComptimeAssert`'s
  `denotes`). The elaborator decides and erases it where its walk reaches it
  (`Instantiation::process_assert`, over `Specializer::decide_assertion` and
  `decide_comptime_test`), erasing a holding one and failing the instance at a
  failing one with its message (`Specializer::assertion_message`);
  `verify-parameters` checks its binders. A builtin `SIMD` dunder's or `pop`
  op's per-instance assertion is the checker's `ImplicitOp::ParamAssert {
  value, message }`, upstream's `kgen.param.assert`, wrapped innermost over the
  node (`Checker::record_instance_constraint`, `checker/operators.rs`, records
  it; `implicit_ops` seals it), which the emitter's `Node::new` folds onto its
  operand's handle and `Emitter::core` emits as a `kgen.param_assert` ahead of
  the op (`Node::assertions`); a `pop` op's carries
  `display::operand_verification_message`, which
  `display::is_operand_verification_message` recognizes so `inline_cost` prices
  it as the verifier it stands for.
- `mojito_vm::crossing` owns `CTFE_FUEL` and `literal_value`, a literal type's
  constant;
  `VmBackend::evaluate` (`machine/comptime.rs`) runs a verified fragment for
  the elaborator (`Backend::evaluate`). Its result freezes at the function's
  static result type (an initializer's `out self` type), so a struct held as
  its one field freezes nominal, a function value as the `FuncSymbolAttr`
  its `invoke` addresses, and a result of a type with no native layout is the
  attribute the frame's attribute table holds. `thaw` images each compile-time
  argument through the materializer, a by-address or `ref` one into fresh
  `Comptime` memory. The `Freezer` rejects a pointer into a dead allocation and
  cyclic pointer memory, and freezes a reference into compile-time memory
  (`mojito.store_to_mem`'s) or into the heap (a reference result such as
  `List.__getitem__`'s) as a `StoreToMemAttr`, which `thaw` stores again; a
  reference to frame storage is rejected. `mojito.store_to_mem` is emitted by
  `comptime_memory` (`mojito-emit/src/calls.rs`) in a lifted function's own
  body, for a local `comptime` binding (`bind_comptime_register`) and a lifted
  `$mat_r` borrow slot (`temporary_slot`, `mojito-emit/src/places.rs`);
  `hidden_slot` reads such a slot through its reference. Pliron stores the
  shared materializer's image (`store_image`,
  `kgen_to_llvm/lower_global_pop_to_llvm.rs`): a frozen pointer's memory is a
  fresh allocation the image writes, and a `StoreToMemAttr`'s referent a
  private `mjcomptime_<n>` global (`comptime_image`).
- `native::mono`: `Specializer::demand_application` (the demand edge: the
  instance's reference closure — `Specializer::materialize_closure` over the
  instances the bodies demanded and the lifecycle members of the structs its
  types name, a member the elaborator has not built blocking the demand and a
  path into an instance being built the parameter-domain cycle — loaded as the
  fragment the elaborator compiles and verifies
  (`Instantiation::compile_fragment`), refusing the library `input`
  (`LangItem::Input`) reached through any reference edge (`effectful_member`; a
  `print` runs, its output `Elaborated::compile_time_output`), burn fuel, run,
  freeze, cache by instance name and runtime argument attributes; the arguments past the
  callee's compile-time parameters are its runtime ones, for a `def` the check
  applied by name), `LayoutOracle` (`Bindings::layout`, read by
  `InstanceContext::layout` for `get_sizeof`/`get_alignof`), over
  `mono::layout_query_answer`,
  which records each declared struct a queried type reaches through
  `mono::InstanceLayouts` (a generic instance's fields at its arguments, under
  its spelling), and `FunctionFrame` around a suspended build
  (`Specializer::{suspend, resume}`). No `def` is keyed on its compile-time
  control flow; types a value parameter's slot at its declared type, which
  the elaborator closes under the application's bindings; an applied constant,
  a layout constant among them, stays its `apply` or its layout query through
  elaboration.
