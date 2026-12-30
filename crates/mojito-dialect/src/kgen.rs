//! Upstream KGEN's attributes and types.
//!
//! The parameter expression ([`param`]) is upstream's family of
//! `KGEN_ExprAttr` classes (`#kgen.param.expr`, `#kgen.param.decl.ref`,
//! `#kgen.param_list`, …), carried as one uniqued attribute over one payload;
//! a compile-time test's constant is one ([`constant`]). Parameters are
//! replaced in a type or a parameter by a [`parameter_replacer`], and by their
//! bound values by the [`parameter_evaluator`], which asks a
//! [`parameter_evaluation_context`] the queries among them. The types ([`types`])
//! are `KGENTypes.td`'s; a callable type is a `!kgen.func` or a
//! `!kgen.generator` ([`func`]), over the argument and parameter lists
//! ([`pog`]), a parameter list built one parameter at a time
//! ([`param_list`]). A function body is a `kgen.generator`, a concrete one a
//! `kgen.func`, and a bodiless declaration a `kgen.extern.generator`
//! ([`ops`]), whose signatures [`decl`] builds from the program's
//! declarations; a program's module names its imported package ([`module`]). A
//! struct's conformance tables are `kgen.conformance` and `kgen.witness`
//! ([`conformance`]). A struct field's address is `kgen.struct_gep`
//! ([`memory`]), and a literal struct's values are built and read by
//! `kgen.struct_create`, `kgen.struct_extract`, `kgen.struct_concat`, and
//! `kgen.struct_load_indirect` ([`aggregate`]). A variant's values are built,
//! tested, and read by `kgen.variant_create`, `kgen.variant_is`, and
//! `kgen.variant_get` ([`variant`]). A value is rebound to another type by
//! `kgen.rebind`, and a compile-time assertion is `kgen.param_assert`
//! ([`comptime`]). What a type mentions is [`utils`]'s to answer.

pub mod aggregate;
pub mod argument;
pub mod attr_interfaces;
pub(crate) mod bytecode;
pub mod call;
pub mod comptime;
pub mod conformance;
pub mod constant;
pub mod constraint;
pub mod decl;
pub mod declared_params;
pub(crate) mod declared_signature;
pub mod func;
pub mod memory;
pub mod module;
pub mod ops;
pub mod param;
pub mod param_list;
pub mod parameter_evaluation_context;
pub mod parameter_evaluator;
pub mod parameter_replacer;
pub mod pog;
pub mod types;
pub mod utils;
pub mod variant;
