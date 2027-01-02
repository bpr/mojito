//! The emitter: a body's ops built straight from the checked program, as
//! upstream's `IREmitter` (`lib/MojoParser/IREmitter.cpp`, with
//! `ParserStmts.cpp` and `ParserExprs.cpp`) builds `lit`, `hlcf`, and
//! `kgen` ops as it parses.
//!
//! It takes a body a step at a time ([`suites`]), a compound statement opened,
//! entered a suite at a time, and closed, and between two steps holds nothing
//! of the checked program. It builds the body's `kgen.generator`: each slot an entry argument or a `lit.var.decl`, made where its
//! statement is emitted ([`emitter`]), and each value named `r<N>`, its
//! register.
//! [`ProgramEmitter`] takes a program's bodies one at a time, each from the
//! check where its own ends, and builds its module.
//!
//! Every signature is declared before any body is emitted, as upstream's
//! emitter declares it ([`declare_signatures`]): the program's structs and
//! frames. What a body nests ([`closure_analysis`], [`comptime_thunks`]) is
//! declared before that body alone, each closure's storage over binders of its
//! own ([`storage_binders`]).
//!
//! The frame is a lowering unit's ([`emit_unit`]): a top-level
//! `def`'s, a struct's method's or initializer's, a trait default's, or
//! the wrapper of one a struct inherits, each with its receiver and its
//! named result, an `out` parameter or an initializer's `out self`; a
//! member the compiler synthesizes for a struct ([`synthesized`]), built
//! field by field; or the module initializer's
//! ([`emitter::open_module_initializer`]). Beside a body stand the functions lifted
//! for its parameters' evaluated defaults and its compile-time
//! expressions ([`thunks`]), each returning one checked expression.
//!
//! It builds the loops and the conditionals ([`control_flow`]), a `try`
//! ([`try_stmt`]), a `match` and the commands of a `case` ([`patterns`]), the
//! compile-time `if`, `for`, `match`, and `assert` ([`comptime_flow`]), and the
//! other statements ([`stmts`]): bindings, `ref` declarations over a place, stores into a
//! field place, raises, `comptime` bindings, a value
//! stored to its slot and a display built where it crosses to run time, a
//! `with`'s keep-alive, and a `for` loop's iteration protocol, built as
//! upstream's `emitForStmt` ([`iteration`]); the places ([`places`]): a name's slot, the place a
//! `ref` binding aliases, and field steps, with the loans a `ref` binding
//! or a copy of one holds; the leaf expressions ([`exprs`]): literals,
//! parameter constants, a literal's materialization, a read of a whole
//! slot, through a reference parameter or a `ref` binding included, a move
//! or forward of one, a member read of a place and its copy, a pointer's
//! `_mlir_value`, a function read as a value, a parameter read through a
//! value, a transfer out of a reference parameter or a field, and a
//! reference result's referent; a call's reference result
//! ([`references`]): its handle, held in a hidden `$call_ref_r<N>` slot
//! with its loans where a place below it is wanted, read as a value,
//! returned, discarded, or bound by a `ref` declaration; and the
//! operators ([`operators`]): built-in
//! prefix and infix operators, `and` and `or` of a `Bool` result, a
//! scalar's truthiness test, and conditional expressions; and the calls
//! ([`calls`]): a direct call of the function the check selected, its
//! operands as the parameters they bind take them, its result held in a
//! call-result slot when it returns through memory, its loan-carrying
//! temporary arguments anchored for the call, and its error region when
//! it raises, an expression statement's call, a `copy=` construction, and
//! an `external_call`; the method calls ([`methods`]): a call of the method
//! the check resolved, its operator dunders included, a reflected one with
//! its right operand as the receiver, built as the member's `kgen.call`, the
//! receiver a place's read, its reference where the method takes it by
//! address, or a temporary held in its call-result or `$view_recv_r<N>`
//! slot; the subscript reads ([`subscripts`]): the call of the accessor
//! the check selected, as the method call `a.__getitem__(i)` is, a
//! compile-time index carried as its parameter; the stores through an
//! accessor or an in-place dunder ([`stores`]), built as upstream's
//! `emitAugAssign` and `SubscriptDLValue` build them: an augmented
//! assignment's in-place dunder called on its place, and a subscript
//! store, plain or augmented, through its getter's reference or a value
//! getter and its setter, the setter's call numbered after the body's
//! values; the written-back subscripts ([`write_backs`]): a value getter's
//! result used as a mutable place, loaded into a slot the operation works
//! on and stored through the setter once the operation returns; the destructuring assignments ([`destructuring`]), built as
//! upstream's tuple unpacking, each element read through the tuple's
//! accessor and copied, taken, or bound by reference; the comprehensions
//! ([`comprehensions`]), built as upstream's `emitComprehension`: the
//! collection built empty in a hidden slot, each clause a `for` loop or an
//! `hlcf.if` around the ones after it, and the element inserted inside
//! them all; the loans a value carries into its storage ([`loans`]): a construction's, a view's, an origin-bearing pointer's,
//! a method's, and any other call's; and the `@implicit` conversions
//! ([`conversions`]): an owned, read, or borrowed source's constructor
//! call, a view's result held with its loan, and the hidden slot a
//! temporary takes where its reference is wanted; and each argument a
//! call leaves out ([`defaults`]), its default built right before the call
//! op, and the `VariadicPack` a direct, method, or witness
//! call or a conversion's constructor passes its callee's `read` `*args`
//! ([`collectors`]) and the `StringDict` its `**kwargs`
//! ([`keyword_collectors`]); and the closures a body declares ([`closures`]),
//! each nested `def` or lambda emitted where its declaration stands, as
//! upstream's `ClosureEmitter` emits it, its lifted body's generator built
//! beside the body's; a capturing one's storage built there over its
//! captures ([`closure_storage`]), its members and `__call__` witness
//! synthesized beside its method ([`storage_members`]), and called or read
//! from its slot, any other called by name or read as its
//! `mojito.closure_make`. Each value is typed where it is built. An inline `__mlir_op` ([`mlir_ops`]) is the op
//! it names over its operands' values, and so are the address builtins
//! ([`address_ops`]) and the variant storage ops ([`variant_ops`]); a
//! walrus ([`walruses`]) stores where it is written and yields the value
//! stored or its destination. Each expression gives a value in upstream's
//! classes ([`values`]), which its consumer loads: a call's run-time arguments
//! are written, converted, and loaded in three phases ([`arguments`]). The
//! rules those calls follow, which nothing below the emitter reads, are `call_shape` (where each written argument goes),
//! `call_defaults` (what an omitted one takes), `collector_rules` (which
//! operands a collector takes, and its type), and `origin_loans` (the loans a
//! value takes on the storage its type names). Every other construct is refused by
//! a stable label ([`EmitError::Refused`]), which fails the compile.

mod address_ops;
mod arguments;
mod binders;
mod call_defaults;
mod call_shape;
mod callables;
mod calls;
mod closure_analysis;
mod closure_storage;
mod closures;
mod collector_rules;
mod collectors;
mod comparison_chains;
mod comprehensions;
mod comptime_flow;
mod comptime_thunks;
mod control_flow;
mod conversions;
mod declare;
mod defaults;
mod destructuring;
mod emitter;
mod expr_tree;
mod exprs;
mod iteration;
mod keyword_collectors;
mod loans;
mod methods;
mod mlir_ops;
mod operand_bindings;
mod operators;
mod origin_loans;
mod patterns;
mod places;
mod program;
mod receivers;
mod references;
mod short_circuits;
mod stmts;
mod storage_binders;
mod storage_members;
mod stores;
mod subscripts;
mod suites;
mod synthesized;
mod thunks;
mod try_stmt;
mod values;
mod variant_ops;
mod walruses;
mod write_backs;

pub use declare::{DeclaredPart, Signatures, declare_signatures};
pub use emitter::{EmitError, EmitInput, Emitted, OpenUnit, emit_unit};
pub use program::{EmittedProgram, OpenEmission, ProgramEmitter};
pub use suites::BodyStep;
