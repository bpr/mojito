//! A program's declarations: its signatures before any body is emitted, as
//! upstream's emitter declares each function's symbol and type before it
//! emits a body, then what each body declares as that body is emitted.
//!
//! [`declare_signatures`] declares every struct the program spells, every
//! frame a lowering unit lowers to, every `$default$` function a frame's
//! parameter default lifts, and every struct a function outside a body
//! inflates to, from the declarations the check lends before its first
//! body. It links an imported
//! package's declarations, adopts each trait default wrapper's member
//! defaults, and records each struct's lifecycle members.
//! [`Signatures::open_body`] then opens what one body nests ([`nested`]), and
//! [`Signatures::declare`] declares what one statement of it, or one part of a
//! compound statement, does: the functions its compile-time expressions lift,
//! and its nested `def`s and lambdas, with each closure storage and its
//! members, and the struct of each function it inflates. The walk of a body
//! reads every declaration from the result and makes none.

use mojito_ast::ast::{ArgConvention, DeclaredParam, ParamKind, PrefixOp};
use mojito_ast::call::{effective_keyword_only_index, regular_marker_index};
use mojito_ast::lang_items::LangItem;
use mojito_checked::ast_type::{AstType, TableParams};
use mojito_checked::checked::{
    CheckedDef, CheckedFnParam, CheckedNodeId, CheckedOp, CheckedSignature, CheckedStmt,
    CheckedStmtId, CheckedStmtOp, CheckedStruct, CheckedTables, CheckedTraitMethod,
    DeclarationEffect, GenericSite, ImplicitOp, SignatureParam, WalkResult, Walked,
};
use mojito_checked::steps::Reach;
use mojito_checked::unit::{CheckedBody, LoweringUnit, MemberOwner, ProgramDeclarations, UnitId};
use mojito_common::token::SourceSpan;
use mojito_dialect::declaration::{
    CheckedConst, DeclaredCollector, DeclaredFunction, DeclaredStruct, FunctionDeclaration,
    FunctionProvenance, FunctionTypes, InlineLevel, ReceiverPassing, ResultConvention,
    StructConformance, StructDeclaration, StructTypes, TraitDeclaration,
};
use mojito_dialect::declarations::{Declarations, link_declarations};
use mojito_dialect::kgen::declared_params::DeclaredParams;
use mojito_dialect::kgen::param::binder::{ParamId, ParamRef};
use mojito_dialect::kgen::param_list::{ParamList, Parameter};
use mojito_dialect::kgen::pog::{
    ArgDefaultKey, ArgDefaultPayload, ConstraintKey, ConstraintPayload, OptionalType, always,
};
use mojito_dialect::kgen::types::NoneType;
use mojito_dialect::lit::application::application;
use mojito_dialect::lit::origin::behind_implicit;
use mojito_dialect::lit::type_decl_info::TypeDeclInfo;
use mojito_dialect::lit::types::{OriginMutSlot, RefType, StructType};
use mojito_dialect::package_declarations::PackageDeclarations;
use mojito_dialect::slots::returns_out_self;
use mojito_dialect::struct_reads::LIFECYCLE_MEMBERS;
use mojito_dialect::type_facts::replace_abstract_self;
use mojito_dialect::types::PayloadTyArg;
use mojito_dialect::variadic_list::variadic_collector_type;
use mojito_symbol::symbol::MODULE_INITIALIZER;
use pliron::context::Context;
use pliron::input_error_noloc;
use pliron::r#type::TypeHandle;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

pub mod nested;

pub use nested::ClosedDef;
use nested::{BodyDeclaration, Declaring, declare_thunk, spell_closure_traits};

use crate::binders::EnclosingBinders;
use mojito_checked::closure_uses::LiftedReferences;

/// A program's declarations as they are made: its signatures, then what each
/// body declares, in the order the bodies are emitted in, each with its place
/// among the program's whole ones ([`Self::ordered`]).
#[derive(Debug)]
pub struct Signatures {
    declarations: Declarations,
    /// The place of each function declared, in the declarations' order.
    functions: Vec<(BodyPlace, Part)>,
    /// The place of each struct declared, in the declarations' order.
    structs: Vec<StructPlace>,
    /// The position of each lowering unit but the constants.
    units: HashMap<UnitId, usize>,
}

impl Signatures {
    /// The place of the lowering `unit`; `None` for one that is not among the
    /// program's, a member a trait only requires.
    pub fn place_of(&self, unit: LoweringUnit<'_>) -> Option<BodyPlace> {
        self.units.get(&unit.id()).copied().map(BodyPlace::Unit)
    }

    /// What is declared so far.
    pub const fn declarations(&self) -> &Declarations {
        &self.declarations
    }

    /// The functions declared from `start` on.
    pub fn functions_from(&mut self, start: usize) -> &mut [DeclaredFunction] {
        &mut self.declarations.functions[start..]
    }

    /// Open the body of the lowering `unit`, at `place`, none of whose
    /// statements is declared. `checked` holds its declaration.
    pub fn open_body(
        ctx: &Context,
        place: BodyPlace,
        checked: CheckedBody<'_>,
        unit: LoweringUnit<'_>,
    ) -> OpenDeclaration {
        let body = match UnitFrame::of(unit, checked) {
            Some(UnitFrame::Function(def)) => {
                Some((&*def.symbol, function_binders(ctx, &def.signature)))
            }
            Some(UnitFrame::Member(owner, member)) => Some((
                member.lowered,
                member_binders(ctx, checked, owner, member.signature),
            )),
            Some(UnitFrame::Wrapper(owner, member)) => Some((
                member.lowered,
                member_binders(ctx, checked, owner, member.signature),
            )),
            _ => None,
        };
        OpenDeclaration {
            place,
            body: body.map(|(name, binders)| BodyDeclaration::new(name, binders, HashMap::new())),
            nested: Vec::new(),
        }
    }

    /// Open the module initializer or a module constant, at `place`.
    pub fn open_module(ctx: &Context, place: BodyPlace) -> OpenDeclaration {
        let binders = EnclosingBinders::new(ctx);
        OpenDeclaration {
            place,
            body: Some(BodyDeclaration::new(
                MODULE_INITIALIZER,
                binders,
                HashMap::new(),
            )),
            nested: Vec::new(),
        }
    }

    /// Open the nested `def` at statement `id`, the next of `open`, which `def` is.
    /// What is answered is its declaration until it closes, unless it is dead
    /// (`live`).
    pub fn enter_def(
        &self,
        ctx: &Context,
        checked: CheckedBody<'_>,
        open: &mut OpenDeclaration,
        (id, def, live): (CheckedStmtId, &CheckedDef, bool),
    ) -> Option<DeclaredFunction> {
        let around = open.nested.last().or(open.body.as_ref())?;
        let inner = around.enter_def(ctx, def, &self.declarations);
        let declared = live.then(|| around.provisional(ctx, checked, (id, def)));
        open.nested.push(inner);
        declared
    }

    /// Declare the nested `def` at statement `id`, the innermost open one of
    /// `open`, whose node is closed, unless it is dead (`live`): its storage's
    /// structs before those its body declared, which `references` names.
    ///
    /// # Errors
    ///
    /// As [`Self::declare`].
    pub fn close_def(
        &mut self,
        ctx: &Context,
        checked: CheckedBody<'_>,
        open: &mut OpenDeclaration,
        (id, references, live): (CheckedStmtId, &LiftedReferences, bool),
    ) -> Result<Option<ClosedDef>, Vec<String>> {
        let Some(inner) = open.nested.pop().filter(|_| live) else {
            return Ok(None);
        };
        let mut closed = None;
        let mut errors = Vec::new();
        if let Some(around) = open.nested.last_mut().or(open.body.as_mut()) {
            let held = self.declarations.structs.len();
            let into = &mut Declaring {
                ctx,
                checked,
                declarations: &mut self.declarations,
                invariant_errors: &mut errors,
            };
            let ended = around.close_def(into, (id, inner), references);
            let (at, added) = (ended.structs, self.declarations.structs.len() - held);
            let places = std::iter::repeat_n(StructPlace::Storage(open.place), added);
            self.structs.splice(at..at, places);
            closed = Some(ended);
        }
        open.spell_closure_traits(ctx, &mut self.declarations);
        self.place(open.place, Part::Body);
        if errors.is_empty() {
            Ok(closed)
        } else {
            Err(errors)
        }
    }

    /// Declare what `part` of the body `open`, reached as `reach`, nests: the
    /// struct of each function it inflates, the functions lifted from it, and
    /// its closures.
    ///
    /// # Errors
    ///
    /// Each violation of the checked-program contract found declaring them.
    pub fn declare(
        &mut self,
        ctx: &Context,
        checked: CheckedBody<'_>,
        open: &mut OpenDeclaration,
        (part, reach): (DeclaredPart<'_>, Reach),
    ) -> Result<Added, Vec<String>> {
        let added = self.added();
        let tables = checked.tables();
        self.inflate(ctx, |visit| match part {
            DeclaredPart::Statement(id) => tables.walk(&[id], visit),
            DeclaredPart::Expression(_, id) => tables.walk_expression(id, visit),
        });
        let mut errors = Vec::new();
        if let Some(body) = open.nested.last_mut().or(open.body.as_mut()) {
            let into = &mut Declaring {
                ctx,
                checked,
                declarations: &mut self.declarations,
                invariant_errors: &mut errors,
            };
            match part {
                DeclaredPart::Statement(id) => body.statement(into, id, reach),
                DeclaredPart::Expression(statement, id) => {
                    body.expression(into, statement, id, reach);
                }
            }
        }
        open.spell_closure_traits(ctx, &mut self.declarations);
        self.place(open.place, Part::Body);
        if errors.is_empty() {
            Ok(added)
        } else {
            Err(errors)
        }
    }

    /// The program's whole declarations, in its order whatever order its
    /// bodies were declared in: the structs it spells, those its functions
    /// inflate to by name, and each body's closure storages; and each lowering
    /// unit's function before those its body declares.
    pub fn ordered(self) -> Declarations {
        let Self {
            declarations,
            functions,
            structs,
            units: _,
        } = self;
        Declarations {
            structs: placed(structs, declarations.structs),
            functions: placed(functions, declarations.functions),
            ..declarations
        }
    }

    /// How many functions and structs are declared so far.
    pub const fn added(&self) -> Added {
        Added {
            functions: self.declarations.functions.len(),
            structs: self.declarations.structs.len(),
        }
    }

    /// Declare the struct of each function `statements`, but for those of
    /// `bodies` under them, inflate, unless it is declared.
    fn declare_inflated(
        &mut self,
        ctx: &Context,
        tables: &CheckedTables,
        statements: &[CheckedStmtId],
        bodies: &HashSet<CheckedStmtId>,
    ) {
        self.inflate(ctx, |visit| {
            tables.walk(statements, &mut |node| match node {
                Walked::Statement(statement) if bodies.contains(&statement.id) => WalkResult::Skip,
                _ => visit(node),
            });
        });
    }

    /// Declare the struct of each function the nodes `walk` visits inflate,
    /// unless it is declared.
    fn inflate(
        &mut self,
        ctx: &Context,
        walk: impl FnOnce(&mut dyn FnMut(Walked<'_>) -> WalkResult),
    ) {
        for (name, signature) in inflated_functions(ctx, walk) {
            let structs = &mut self.declarations.structs;
            if !structs.iter().any(|held| held.declaration.name == name) {
                structs.push(inflated_function_declaration(ctx, &name, signature));
                self.structs.push(StructPlace::Inflated(name));
            }
        }
    }

    /// Place what was declared since the last placement in `part` of the body
    /// at `place`.
    fn place(&mut self, place: BodyPlace, part: Part) {
        let functions = self.declarations.functions.len();
        self.functions.resize(functions, (place, part));
        let structs = self.declarations.structs.len();
        self.structs.resize(structs, StructPlace::Storage(place));
    }
}

/// A body some of whose statements are declared ([`Signatures::open_body`]).
pub struct OpenDeclaration {
    place: BodyPlace,
    /// What its statements declare; `None` for a body the compiler
    /// synthesizes and for a bodiless requirement.
    body: Option<BodyDeclaration>,
    /// Each open nested `def`'s, outermost first.
    nested: Vec<BodyDeclaration>,
}

impl OpenDeclaration {
    /// Whether a nested `def` is open.
    pub const fn is_nested(&self) -> bool {
        !self.nested.is_empty()
    }

    /// Its place in the program's module.
    pub const fn place(&self) -> BodyPlace {
        self.place
    }

    /// Spell the closure trait of each storage the innermost open body declared so
    /// far. The close of a `def` around it spells it again.
    fn spell_closure_traits(&mut self, ctx: &Context, declarations: &mut Declarations) {
        let ended = self.nested.is_empty();
        if let Some(body) = self.nested.last_mut().or(self.body.as_mut()) {
            body.spell_closure_traits(ctx, declarations, ended);
        }
    }

    /// Close the compound statement `statement`, each of whose parts is
    /// declared.
    pub fn close(&mut self, statement: &CheckedStmt) {
        if let Some(body) = self.nested.last_mut().or(self.body.as_mut()) {
            body.close(statement);
        }
    }
}

/// What of a body is declared at once.
#[derive(Clone, Copy)]
pub enum DeclaredPart<'a> {
    /// A statement whose node is closed.
    Statement(CheckedStmtId),
    /// An expression of an open compound statement.
    Expression(&'a CheckedStmt, CheckedNodeId),
}

/// Where in a program's declarations those one part of a body makes begin
/// ([`Signatures::declare`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Added {
    pub functions: usize,
    pub structs: usize,
}

/// A body's place in its program's module, whatever order the bodies are
/// emitted in: each lowering unit's in unit order, what the module
/// initializer lifts before the module's constants, and the initializer
/// last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BodyPlace {
    /// The lowering unit at this position, no constant.
    Unit(usize),
    /// What the module initializer lifts.
    Lifted,
    /// The module constant declared at this position among the program's
    /// statements.
    Constant(usize),
    /// The module initializer's own.
    Initializer,
}

/// Declare the signatures of `checked` before any of its bodies is emitted,
/// linking the declarations of the `package` it imports, if any.
///
/// `ctx` holds the types the check recorded, and every type of the program's
/// own declarations.
///
/// # Errors
///
/// Each violation of the checked-program contract found declaring them.
pub fn declare_signatures(
    ctx: &mut Context,
    checked: ProgramDeclarations<'_>,
    package: Option<&Arc<PackageDeclarations>>,
) -> Result<Signatures, Vec<String>> {
    if let Some(section) = package.and_then(|package| package.section()) {
        section.attach(ctx);
    }
    let mut errors = Vec::new();
    let body = checked.body;
    let roots = checked.roots;
    let structs: Vec<DeclaredStruct> = roots
        .iter()
        .filter_map(|root| struct_declaration(ctx, &checked, *root, &mut errors))
        .collect();
    let mut signatures = Signatures {
        structs: vec![StructPlace::Spelled; structs.len()],
        functions: Vec::new(),
        units: HashMap::new(),
        declarations: Declarations {
            traits: checked.conformances.traits.clone(),
            structs,
            ..Declarations::default()
        },
    };
    let units: Vec<LoweringUnit<'_>> = (checked.lowering_units(ctx).into_iter())
        .filter(|unit| !matches!(unit, LoweringUnit::Constant { .. }))
        .collect();
    let bodies: HashSet<CheckedStmtId> = units
        .iter()
        .filter_map(|unit| UnitFrame::of(*unit, body))
        .flat_map(|frame| frame.statements().to_vec())
        .collect();
    let declared: Vec<CheckedStmtId> = (roots.iter().copied())
        .filter(|root| {
            (body.tables().statement(*root)).is_some_and(|node| {
                matches!(
                    node.op,
                    CheckedStmtOp::Def(_) | CheckedStmtOp::Struct(_) | CheckedStmtOp::Trait(_)
                )
            })
        })
        .collect();
    signatures.declare_inflated(ctx, body.tables(), &declared, &bodies);
    signatures.declarations.decide_register_passability(ctx);
    for (position, unit) in units.into_iter().enumerate() {
        let declarations = &mut signatures.declarations;
        declare_signature(ctx, unit, &checked, declarations, &mut errors);
        signatures.place(BodyPlace::Unit(position), Part::Signature);
        signatures.units.insert(unit.id(), position);
    }
    let declarations = &mut signatures.declarations;
    if let Some(package) = package {
        link_declarations(declarations, package);
    }
    adopt_member_defaults(ctx, &checked, declarations, &mut errors);
    record_lifecycle_members(declarations);
    if errors.is_empty() {
        Ok(signatures)
    } else {
        Err(errors)
    }
}

/// Type the by-address arguments of `functions` no check typed over their
/// implicit origins, as [`DeclarationEffect::ref_arguments`] types a source
/// declaration's: a synthesized member's memory-only ones, its receiver's
/// among them, and a closure method's receiver, a `read` of its storage,
/// which the implicit origins of the arguments its `def` spells follow.
///
/// How a type is passed is asked of the declared types as ops, `types`, which
/// no signature of `functions` is declared beside yet.
///
/// # Errors
///
/// A type `types` does not answer for.
pub fn address_unchecked_arguments(
    ctx: &Context,
    types: &TypeDeclInfo,
    functions: &mut [DeclaredFunction],
) -> pliron::result::Result<()> {
    for function in functions {
        let consumes = function.declaration.receiver_convention == Some(ArgConvention::Deinit);
        if function.declaration.is_closure_method() && !consumes {
            address_closure_receiver(ctx, types, function)?;
        } else if function.declaration.is_synthesized() {
            address_arguments(ctx, types, function)?;
        }
    }
    Ok(())
}

/// Declare the frame the lowering `unit` of `checked` lowers to.
///
/// The `$default$` function of each of its parameter defaults that is not
/// a constant is declared first. A bodiless trait requirement's defaults
/// are written onto its trait's declaration instead, and a module
/// constant declares only what its value lifts.
fn declare_signature(
    ctx: &Context,
    unit: LoweringUnit<'_>,
    program: &ProgramDeclarations<'_>,
    declarations: &mut Declarations,
    invariant_errors: &mut Vec<String>,
) {
    let checked = program.body;
    match UnitFrame::of(unit, checked) {
        None | Some(UnitFrame::Constant(_)) => {}
        Some(UnitFrame::Function(def)) => {
            declare_function(ctx, def, checked, declarations, invariant_errors);
        }
        Some(UnitFrame::Member(owner, member)) => {
            declare_member(
                ctx,
                (checked, owner),
                &member,
                declarations,
                invariant_errors,
            );
        }
        Some(UnitFrame::Wrapper(owner, member)) => {
            declare_member(
                ctx,
                (checked, owner),
                &member,
                declarations,
                invariant_errors,
            );
        }
        Some(UnitFrame::Requirement {
            trait_name,
            index,
            method,
        }) => declare_requirement_defaults(
            ctx,
            (checked, trait_name, index),
            method,
            declarations,
            invariant_errors,
        ),
        Some(UnitFrame::Fieldwise(structure)) => {
            let byref_result =
                declarations.initializer_byref_result(&structure.declaration.name, false);
            declarations.functions.push(fieldwise_declaration(
                ctx,
                (&structure.declaration.name, structure.param_list(ctx)),
                &structure.fieldwise_parameters(),
                byref_result,
            ));
        }
        Some(UnitFrame::Lifecycle(structure, member)) => {
            let byref_result = member.is_initializer()
                && declarations.initializer_byref_result(&structure.declaration.name, false);
            let mut declared = synthesized_declaration(
                ctx,
                (&structure.declaration.name, structure.param_list(ctx)),
                member,
                byref_result,
            );
            if member == SynthesizedMember::Destroy {
                declared.types.availability =
                    destructor_conditions(ctx, program, &structure.declaration.name);
            }
            declarations.functions.push(declared);
        }
    }
}

/// What one lowering unit lowers, resolved from its checked nodes.
pub enum UnitFrame<'a> {
    /// A module `def`.
    Function(&'a CheckedDef),
    /// A method a struct spells, or a trait default's body, its trait's
    /// member, whose receiver is its `_Self` binder's.
    Member(MemberOwner<'a>, StructMember<'a, CheckedFnParam>),
    /// The wrapper of a trait default a struct inherits.
    Wrapper(MemberOwner<'a>, StructMember<'a, SignatureParam>),
    /// The bodiless `index`-th method of the trait `trait_name`, whose
    /// parameter defaults are its requirement's attributes.
    Requirement {
        trait_name: &'a str,
        index: usize,
        method: &'a CheckedTraitMethod,
    },
    /// A struct's synthesized fieldwise `__init__`.
    Fieldwise(SynthesizedStruct<'a>),
    /// A struct's synthesized copy or move constructor or destructor.
    Lifecycle(SynthesizedStruct<'a>, SynthesizedMember),
    /// A module `comptime` declaration, which has no runtime form.
    Constant(CheckedStmtId),
}

impl<'a> UnitFrame<'a> {
    /// The statements of its body; none for a frame without one, or whose body
    /// the compiler synthesizes.
    pub const fn statements(&self) -> &'a [CheckedStmtId] {
        match self {
            Self::Function(def) => def.body.as_slice(),
            Self::Member(_, member) => member.statements,
            Self::Wrapper(_, member) => member.statements,
            Self::Requirement { .. }
            | Self::Fieldwise(_)
            | Self::Lifecycle(..)
            | Self::Constant(_) => &[],
        }
    }

    /// What `unit` lowers; `None` when its nodes are not of its kind.
    pub fn of(unit: LoweringUnit<'a>, checked: CheckedBody<'a>) -> Option<Self> {
        let statement = |root| checked.tables().statement(root);
        let structure = |root| match &statement(root)?.op {
            CheckedStmtOp::Struct(declaration) => Some(&**declaration),
            _ => None,
        };
        let synthesized = |root| {
            let node = statement(root)?;
            let declaration = structure(root)?;
            Some(SynthesizedStruct {
                declaration,
                parameters: checked.generic_parameters_at(&GenericSite::Struct {
                    module: node.module.clone(),
                    declaration: declaration.name.clone(),
                }),
                location: node.location().without_syntax(),
            })
        };
        Some(match unit {
            LoweringUnit::Function { root } => match &statement(root)?.op {
                CheckedStmtOp::Def(def) => Self::Function(def),
                _ => return None,
            },
            LoweringUnit::Method { root, member, .. } => {
                let node = statement(root)?;
                let declaration = structure(root)?;
                let m = declaration.methods.get(member)?;
                Self::Member(
                    MemberOwner::Struct {
                        module: node.module.as_ref(),
                        name: &declaration.name,
                    },
                    StructMember {
                        name: &m.registered,
                        lowered: &m.symbol,
                        signature: &m.signature,
                        params: &m.params,
                        has_self: m.has_self,
                        self_convention: m.self_convention,
                        positional_only: m.positional_only,
                        keyword_only: m.keyword_only,
                        statements: &m.body,
                        defaults: m.params.iter().map(|param| param.default).collect(),
                        inline: m.inline,
                    },
                )
            }
            LoweringUnit::Wrapper { wrapper, index, .. } => Self::Wrapper(
                MemberOwner::Struct {
                    module: wrapper.module.as_ref(),
                    name: &wrapper.declaration,
                },
                StructMember {
                    name: &wrapper.method,
                    lowered: &wrapper.lowered_name,
                    signature: &wrapper.signature,
                    params: &wrapper.params,
                    has_self: true,
                    self_convention: wrapper.self_convention,
                    positional_only: wrapper.positional_only,
                    keyword_only: wrapper.keyword_only,
                    statements: checked.tables().wrapper_roots(index),
                    defaults: Vec::new(),
                    inline: mojito_checked::checked::CheckedDefaultWrapper::INLINE,
                },
            ),
            LoweringUnit::TraitMember {
                index,
                root,
                member,
            } => {
                let node = statement(root)?;
                let CheckedStmtOp::Trait(declaration) = &node.op else {
                    return None;
                };
                let m = declaration.methods.get(member)?;
                let Some(default) = &m.default else {
                    return Some(Self::Requirement {
                        trait_name: &declaration.name,
                        index,
                        method: m,
                    });
                };
                Self::Member(
                    MemberOwner::Trait {
                        module: node.module.as_ref(),
                        name: &declaration.name,
                    },
                    StructMember {
                        name: &m.name,
                        lowered: &m.symbol,
                        signature: &m.signature,
                        params: &m.params,
                        has_self: true,
                        self_convention: m.self_convention,
                        positional_only: m.positional_only,
                        keyword_only: m.keyword_only,
                        statements: &default.body,
                        defaults: m.params.iter().map(|param| param.default).collect(),
                        inline: default.inline,
                    },
                )
            }
            LoweringUnit::FieldwiseConstructor { root } => Self::Fieldwise(synthesized(root)?),
            LoweringUnit::CopyConstructor { root } => {
                Self::Lifecycle(synthesized(root)?, SynthesizedMember::Copy)
            }
            LoweringUnit::MoveConstructor { root } => {
                Self::Lifecycle(synthesized(root)?, SynthesizedMember::Move)
            }
            LoweringUnit::Destructor { root } => {
                Self::Lifecycle(synthesized(root)?, SynthesizedMember::Destroy)
            }
            LoweringUnit::Constant { root } => Self::Constant(root),
        })
    }
}

/// A struct or trait member as a frame.
///
/// It is a method the struct spells, a trait default's body, or the
/// wrapper of a trait default a struct inherits, whose parameters are a
/// resolved signature's ([`mojito_checked::checked::CheckedDefaultWrapper`]).
pub struct StructMember<'a, P> {
    /// The name it is registered and counted under.
    pub name: &'a str,
    /// The symbol it lowers to.
    pub lowered: &'a str,
    /// Its checked signature, at its position among the struct's members.
    pub signature: &'a CheckedSignature,
    pub params: &'a [P],
    pub has_self: bool,
    pub self_convention: Option<ArgConvention>,
    pub positional_only: Option<usize>,
    pub keyword_only: Option<usize>,
    /// Its body's statement nodes.
    pub statements: &'a [CheckedStmtId],
    /// Each parameter's checked default node.
    pub defaults: Vec<Option<CheckedNodeId>>,
    pub inline: InlineLevel,
}

impl<P> StructMember<'_, P> {
    /// Whether its result is an initializer's `out self`, as upstream's
    /// `out` argument is the signature's result argument.
    pub fn out_self(&self) -> bool {
        self.has_self && self.self_convention == Some(ArgConvention::Out)
    }
}

/// A struct whose member the compiler synthesizes: its checked
/// declaration, its compile-time parameters, and its location.
pub struct SynthesizedStruct<'a> {
    pub declaration: &'a CheckedStruct,
    pub parameters: Option<AstType>,
    pub location: SourceSpan,
}

impl<'a> SynthesizedStruct<'a> {
    /// The list of its compile-time parameters, as a declaration holds one
    /// ([`StructTypes::param_list`]).
    pub fn param_list(&self, ctx: &Context) -> TypeHandle {
        TableParams::of_recorded(ctx, self.parameters).handle().0
    }

    /// Each field the check typed, with its type.
    pub fn fields(&self) -> Vec<(String, AstType)> {
        self.declaration
            .fields
            .iter()
            .filter_map(|field| Some((field.name.clone(), field.ty?)))
            .collect()
    }

    /// The parameters of its fieldwise `__init__`: one per typed field,
    /// named after it, with the convention the check recorded.
    pub fn fieldwise_parameters(&self) -> Vec<FieldwiseParameter<'a>> {
        self.declaration
            .fields
            .iter()
            .filter_map(|field| {
                Some(FieldwiseParameter {
                    field: field.name.as_str(),
                    parameter: field.name.as_str(),
                    ty: field.ty?,
                    convention: field.fieldwise_convention,
                })
            })
            .collect()
    }
}

/// A lifecycle member the compiler synthesizes for a struct that declares
/// none, as upstream synthesizes a fieldwise `__copyinit__`, `__moveinit__`,
/// and `__del__`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SynthesizedMember {
    /// `{name}.__copyinit__(out self, *, copy: Self)`, copying each field of
    /// `copy` into `self`'s.
    Copy,
    /// `{name}.__moveinit__(out self, deinit existing: Self)`, moving each
    /// field of `existing` into `self`'s.
    Move,
    /// `{name}.__deinit__(deinit self)` with an empty body, which drop
    /// elaboration refines into one named drop per field at entry.
    Destroy,
}

impl SynthesizedMember {
    /// The member's name in its struct's member table.
    pub const fn member(self) -> &'static str {
        match self {
            Self::Copy => "__copyinit__",
            Self::Move => "__moveinit__",
            Self::Destroy => "__deinit__",
        }
    }

    /// The symbol it lowers to for the struct `name`.
    pub fn symbol(self, name: &str) -> String {
        format!("{name}.{}", self.member())
    }

    /// Whether it initializes an `out self`, its result, rather than
    /// taking `deinit self` as its receiver.
    pub fn is_initializer(self) -> bool {
        self != Self::Destroy
    }

    /// Its one source parameter, after `self`: its name and convention.
    pub const fn source_parameter(self) -> Option<(&'static str, Option<ArgConvention>)> {
        match self {
            Self::Copy => Some(("copy", None)),
            Self::Move => Some(("existing", Some(ArgConvention::Deinit))),
            Self::Destroy => None,
        }
    }
}

/// One parameter of a synthesized fieldwise `__init__`: the field it
/// initializes, its own name, the field's type, and its convention.
pub struct FieldwiseParameter<'a> {
    pub field: &'a str,
    pub parameter: &'a str,
    pub ty: AstType,
    pub convention: Option<ArgConvention>,
}

impl FieldwiseParameter<'_> {
    /// The referent a `ref` parameter binds, as a closure storage's
    /// by-reference capture takes its `!lit.ref` field; `None` for any
    /// other parameter.
    pub fn referent(&self, ctx: &Context) -> Option<AstType> {
        self.ty
            .referent(ctx)
            .filter(|_| self.convention == Some(ArgConvention::Ref))
    }

    /// The reference a `ref` parameter stores into its field, one to its
    /// referent, immutable where the field's is, so that an immutable
    /// argument can lend it; `None` for any other parameter.
    pub fn stored_reference(&self, ctx: &Context) -> Option<AstType> {
        let referent = self.referent(ctx)?;
        let held = self.ty.dyn_cast::<RefType>(ctx)?.origin.mutability(ctx)?;
        let mutability = OriginMutSlot::Known(held != OriginMutSlot::Known(false));
        Some(AstType(RefType::untracked(ctx, referent.0, mutability)))
    }

    /// The type of its slot in the body: a `ref` parameter's referent,
    /// any other's field type.
    pub fn slot_ty(&self, ctx: &Context) -> AstType {
        self.referent(ctx).unwrap_or(self.ty)
    }
}

/// Where a parameter default is declared.
///
/// That is the frame `owner` whose `parameter` it is, its checked node
/// `default`, the binders in scope at the frame, which the lifted function
/// lacks, and the parameter's checked type `ty`.
#[derive(Clone, Copy)]
pub struct DefaultSite<'a> {
    pub checked: CheckedBody<'a>,
    pub owner: &'a str,
    pub parameter: &'a str,
    pub default: Option<CheckedNodeId>,
    pub binders: &'a EnclosingBinders,
    pub ty: Option<AstType>,
}

/// A parameter default as its frame's declaration holds it.
pub enum ParameterDefault {
    /// A folded literal, or a recorded conversion of one.
    Constant(ArgDefaultKey),
    /// Any other default: the zero-parameter function lifted from it.
    Evaluated(Box<LiftedThunk>),
}

impl ParameterDefault {
    /// The default at `site`, `None` when the parameter has none or the
    /// check typed it at none.
    pub fn of(ctx: &Context, site: DefaultSite<'_>) -> Option<Self> {
        let node = site.default?;
        default_constant(ctx, site.checked, node)
            .map(Self::Constant)
            .or_else(|| {
                let ty = site.ty?;
                Some(Self::Evaluated(Box::new(LiftedThunk {
                    name: mojito_symbol::symbol::lifted_default_name(site.owner, site.parameter),
                    node,
                    binders: (site.binders).read_by(ctx, site.checked.tables(), (node, ty)),
                    ty,
                })))
            })
    }

    /// The default's declaration attribute: the constant, or the
    /// compile-time application of the lifted function a call leaving the
    /// slot out materializes.
    pub fn constant(&self, ctx: &Context) -> ArgDefaultKey {
        match self {
            Self::Constant(constant) => *constant,
            Self::Evaluated(thunk) => {
                let applied = ArgDefaultPayload::Evaluate {
                    function: thunk.name.clone(),
                    arguments: Vec::new(),
                };
                ArgDefaultKey::new(ctx, applied)
            }
        }
    }
}

/// A zero-parameter function lifted for one checked expression.
///
/// It is an evaluated parameter default's (`$default$<owner>$<parameter>`),
/// or a compile-time expression's (`$comptime$…`,
/// [`crate::comptime_thunks::ComptimeThunks::declared`]). It holds its name,
/// the node of the expression it returns at `ty`, and the binders the
/// expression reads, which it declares as its own and the elaborator
/// instantiates with its owner instance's arguments.
pub struct LiftedThunk {
    pub name: String,
    pub node: CheckedNodeId,
    pub binders: EnclosingBinders,
    pub ty: AstType,
}

impl LiftedThunk {
    /// Its declaration, whose compile-time parameters are the binders it
    /// reads.
    pub fn declaration(&self, ctx: &Context) -> DeclaredFunction {
        DeclaredFunction {
            declaration: FunctionDeclaration::positional(&self.name, Vec::new()),
            types: FunctionTypes {
                param_list: self.binders.declarations.clone().finish(ctx),
                ..FunctionTypes::positional(ctx, Vec::new(), self.ty.0)
            },
        }
    }
}

/// The binders in scope of a module `def` with `signature`.
pub fn function_binders(ctx: &Context, signature: &CheckedSignature) -> EnclosingBinders {
    EnclosingBinders::of(ctx, &signature.param_list(ctx))
}

/// The binders in scope of a member with `signature` of `owner`: `Self`'s,
/// then the member's own.
pub fn member_binders(
    ctx: &Context,
    checked: CheckedBody<'_>,
    owner: MemberOwner<'_>,
    signature: &CheckedSignature,
) -> EnclosingBinders {
    EnclosingBinders::of(ctx, &owner.binders(ctx, checked)).with(ctx, &signature.param_list(ctx))
}

/// The binders in scope of the requirement `method` of the trait
/// `trait_name`: its trait's `_Self` (a default's `Self`) and the
/// requirement's own.
pub fn requirement_binders(
    ctx: &Context,
    trait_name: &str,
    method: &CheckedTraitMethod,
) -> EnclosingBinders {
    EnclosingBinders::of(ctx, &TraitDeclaration::self_list(ctx, trait_name))
        .with(ctx, &method.signature.param_list(ctx))
}

/// The declaration of the fieldwise `__init__` the compiler synthesizes
/// for the struct `name` over `fields`.
///
/// Upstream's `StructEmitter::synthesizeFieldwiseInit` declares it so: marked `nodebug`
/// and synthesized, its compile-time interface the struct's `parameters`
/// as a written constructor's is, one positional-or-keyword parameter per
/// field, and an `out self` result, passed in memory when `byref_result`.
/// A `ref` parameter is declared at its field's `!lit.ref` type.
pub fn fieldwise_declaration(
    ctx: &Context,
    (name, parameters): (&str, TypeHandle),
    fields: &[FieldwiseParameter<'_>],
    byref_result: bool,
) -> DeclaredFunction {
    let own = own_type(ctx, name, parameters);
    let declared = fields
        .iter()
        .map(|field| (field.parameter.to_string(), field.ty.0));
    let positional = DeclaredFunction::positional(ctx, &format!("{name}.__init__"), declared, own);
    DeclaredFunction {
        declaration: FunctionDeclaration {
            param_conventions: fields.iter().map(|field| field.convention).collect(),
            result_convention: ResultConvention::slot_if(byref_result),
            inline: InlineLevel::NoDebug,
            provenance: FunctionProvenance::Synthesized,
            ..positional.declaration
        },
        types: FunctionTypes {
            param_list: parameters,
            ..positional.types
        },
    }
}

/// The declaration of the lifecycle `member` the compiler synthesizes for
/// the struct `name`.
///
/// It is marked `nodebug` and synthesized. The copy and move
/// constructors restate the struct's `parameters` as a written one does,
/// each an `__init__` overload upstream, and pass their result in memory
/// when `byref_result`.
pub fn synthesized_declaration(
    ctx: &Context,
    (name, parameters): (&str, TypeHandle),
    member: SynthesizedMember,
    byref_result: bool,
) -> DeclaredFunction {
    let own = own_type(ctx, name, parameters);
    let (source, source_convention) = member.source_parameter().unzip();
    let sources = source.map(|source| (source.to_string(), own));
    let initializer = member.is_initializer();
    let result = if initializer {
        own
    } else {
        NoneType::get(ctx).into()
    };
    let positional = DeclaredFunction::positional(ctx, &member.symbol(name), sources, result);
    DeclaredFunction {
        declaration: FunctionDeclaration {
            keyword_only: (member == SynthesizedMember::Copy).then_some(0),
            has_receiver: !initializer,
            receiver_convention: (!initializer).then_some(ArgConvention::Deinit),
            param_conventions: source_convention.into_iter().collect(),
            result_convention: ResultConvention::slot_if(byref_result),
            inline: InlineLevel::NoDebug,
            provenance: FunctionProvenance::Synthesized,
            ..positional.declaration
        },
        types: FunctionTypes {
            param_list: if initializer {
                parameters
            } else {
                positional.types.param_list
            },
            receiver: (!initializer).then(|| AstType::self_type(ctx).0),
            ..positional.types
        },
    }
}

/// The type a declaration declares a runtime argument or its result, of
/// checked type `ty`, at: a by-address argument's or a `ref` result's
/// `!lit.ref` type `reference` over it, as upstream types it, every other
/// one's `ty`.
pub fn declared_ty(ctx: &Context, ty: AstType, reference: Option<RefType>) -> AstType {
    reference.map_or(ty, |reference| {
        let reference = RefType {
            referent: ty.0,
            ..reference
        };
        AstType(reference.handle(ctx))
    })
}

/// The type of the one slot `parameter`, declared `ty`, binds in its
/// callee's body.
///
/// A collector's declared type is its element's, which a call binds per
/// supplied argument, and the body binds one aggregate: a positional
/// collector's [`variadic_collector_type`] over the element, a keyword one's
/// owning `StringDict` of it. Every other parameter's slot has its declared
/// type. `declared` is the callee's own parameters, a positional collector's
/// origin among them.
///
/// The collectors' own declarations are ops of the module `types` reads.
pub fn body_parameter_ty<P: DeclaredParam>(
    ctx: &Context,
    parameter: &P,
    ty: AstType,
    (declared, types): (&DeclaredParams<'_>, &TypeDeclInfo),
) -> AstType {
    match parameter.kind() {
        ParamKind::Variadic => {
            let collectors = |collector: LangItem| {
                let declaration = types.module().lookup_struct(collector.linked())?;
                declaration.generator(ctx)
            };
            let convention = parameter.convention();
            let origin = declared.collector_origin(ctx, parameter.name());
            AstType(variadic_collector_type(
                ctx, collectors, ty.0, convention, origin,
            ))
        }
        ParamKind::KwVariadic => AstType(application(
            ctx,
            LangItem::StringDict.linked(),
            vec![PayloadTyArg::Ty(ty.0)],
        )),
        ParamKind::Regular => ty,
    }
}

/// The position among a declaration's runtime arguments where `*args`,
/// the parameter at `marker`, is inserted before its collector is
/// materialized: after each preceding non-`out` regular parameter.
pub fn runtime_variadic_index<P: DeclaredParam>(
    params: &[P],
    marker: Option<usize>,
) -> Option<usize> {
    let index = marker?;
    Some(
        params[..index]
            .iter()
            .filter(|parameter| {
                parameter.kind() == ParamKind::Regular
                    && !matches!(parameter.convention(), Some(ArgConvention::Out))
            })
            .count(),
    )
}

/// Which of a body's declarations a function is: its signature's, a default's
/// lifted function among them, or one its statements nest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Signature,
    Body,
}

/// A struct's place among a program's: those it spells, those its functions
/// inflate to, by name, then the closure storages of each body.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum StructPlace {
    Spelled,
    Inflated(String),
    Storage(BodyPlace),
}

/// `items` in the order of their `places`, those of one place as they stood.
fn placed<P: Ord, T>(places: Vec<P>, items: Vec<T>) -> Vec<T> {
    let mut placed: Vec<(P, T)> = places.into_iter().zip(items).collect();
    placed.sort_by(|(left, _), (right, _)| left.cmp(right));
    placed.into_iter().map(|(_, item)| item).collect()
}

/// `ty`, a declaration's checked type for `description`; when the check
/// recorded none, an invariant error and no type.
fn checked_or_record(
    ctx: &Context,
    ty: Option<AstType>,
    description: &str,
    invariant_errors: &mut Vec<String>,
) -> TypeHandle {
    ty.map_or_else(
        || {
            invariant_errors.push(format!("missing checked type for {description}"));
            NoneType::get(ctx).into()
        },
        |ty| ty.0,
    )
}

/// What a declaration says of the collector `parameter`.
fn declared_collector(parameter: &impl DeclaredParam) -> DeclaredCollector {
    DeclaredCollector {
        convention: parameter.convention(),
    }
}

/// The struct `name` applied to its own `parameters`, upstream's `Self`.
fn own_type(ctx: &Context, name: &str, parameters: TypeHandle) -> TypeHandle {
    let list = ParamList::held(ctx, parameters);
    let arguments = list.params(ctx).own_arguments(ctx);
    StructType::get(ctx, name.to_string(), arguments).into()
}

/// Type the receiver of the closure method `function`, unless its storage is
/// passed in a register, or its receiver is taken whole.
fn address_closure_receiver(
    ctx: &Context,
    types: &TypeDeclInfo,
    function: &mut DeclaredFunction,
) -> pliron::result::Result<()> {
    let DeclaredFunction {
        declaration,
        types: signature,
    } = function;
    let reads = matches!(
        declaration.receiver_convention,
        None | Some(ArgConvention::Imm)
    );
    let Some(storage) = owner_type(ctx, types, declaration).filter(|_| reads) else {
        return Ok(());
    };
    if types.borrowed_in_register(ctx, storage)? {
        return Ok(());
    }
    if !types.register_passable(ctx, storage)? {
        address_receiver(ctx, (declaration, signature), false);
    }
    let result = std::iter::once(&mut signature.result);
    for ty in signature.parameters.iter_mut().chain(result) {
        *ty = behind_implicit(ctx, *ty, 1).map_err(|error| input_error_noloc!("{error}"))?;
    }
    declaration.implicit_origins += 1;
    Ok(())
}

/// Type the memory-only arguments of the synthesized member `function`.
fn address_arguments(
    ctx: &Context,
    types: &TypeDeclInfo,
    function: &mut DeclaredFunction,
) -> pliron::result::Result<()> {
    let DeclaredFunction {
        declaration,
        types: signature,
    } = function;
    // The one receiver a synthesized member takes is `deinit self`.
    let receiver_addressed = match owner_type(ctx, types, declaration) {
        Some(owner) if declaration.has_receiver => !types.register_passable(ctx, owner)?,
        _ => false,
    };
    if receiver_addressed {
        address_receiver(ctx, (declaration, signature), true);
    }
    let mut implicit = u32::from(receiver_addressed);
    for (ty, convention) in signature
        .parameters
        .iter_mut()
        .zip(&declaration.param_conventions)
    {
        let memory_only = !types.register_passable(ctx, *ty)?;
        let (declares, mutable) = match convention {
            None | Some(ArgConvention::Imm) => (
                !types.borrowed_in_register(ctx, *ty)?,
                memory_only.then_some(false),
            ),
            Some(ArgConvention::Var | ArgConvention::Deinit) => {
                (memory_only, memory_only.then_some(true))
            }
            Some(ArgConvention::Mut) => (true, None),
            Some(ArgConvention::Ref | ArgConvention::Out) => (false, None),
        };
        if let Some(mutable) = mutable {
            *ty = RefType::implicit(ctx, *ty, implicit, mutable);
        }
        implicit += u32::from(declares);
    }
    declaration.implicit_origins = implicit;
    Ok(())
}

/// Type the receiver `types` declares as the `!lit.ref` to it over its implicit
/// origin, the signature's first.
fn address_receiver(
    ctx: &Context,
    (declaration, types): (&mut FunctionDeclaration, &mut FunctionTypes),
    mutable: bool,
) {
    declaration.receiver_passing = ReceiverPassing::Address;
    types.receiver = (types.receiver).map(|own| RefType::implicit(ctx, own, 0, mutable));
}

/// The `Self` of the struct whose member `declaration` declares.
fn owner_type(
    ctx: &Context,
    types: &TypeDeclInfo,
    declaration: &FunctionDeclaration,
) -> Option<TypeHandle> {
    let (owner, _) = mojito_symbol::symbol::split_method_symbol(&declaration.lowered_name)?;
    types.module().lookup_struct(owner)?.self_type(ctx)
}

/// The declaration attribute of the default at `site`, declaring the
/// function an evaluated one is lifted to.
fn declare_default(
    ctx: &Context,
    site: DefaultSite<'_>,
    declarations: &mut Declarations,
    invariant_errors: &mut Vec<String>,
) -> Option<ArgDefaultKey> {
    let default = ParameterDefault::of(ctx, site)?;
    if let ParameterDefault::Evaluated(thunk) = &default {
        let into = &mut Declaring {
            ctx,
            checked: site.checked,
            declarations,
            invariant_errors,
        };
        let traits = declare_thunk(into, thunk, &HashMap::new());
        spell_closure_traits(ctx, &traits, into.declarations);
    }
    Some(default.constant(ctx))
}

/// The checked effect `signature` holds for the declaration `description`;
/// when the check recorded none, an invariant error and no effect.
fn effect_or_record(
    signature: &CheckedSignature,
    description: &str,
    invariant_errors: &mut Vec<String>,
) -> DeclarationEffect {
    signature.effect.clone().unwrap_or_else(|| {
        invariant_errors.push(format!("missing checked effect for {description}"));
        DeclarationEffect::default()
    })
}

/// Declare the module `def` `def` and its parameter defaults.
fn declare_function(
    ctx: &Context,
    def: &CheckedDef,
    checked: CheckedBody<'_>,
    declarations: &mut Declarations,
    invariant_errors: &mut Vec<String>,
) {
    let CheckedDef {
        name,
        symbol: lowered_name,
        signature,
        params,
        positional_only,
        keyword_only,
        inline,
        ..
    } = def;
    let binders = function_binders(ctx, signature);
    let position = |p: &CheckedFnParam| {
        params
            .iter()
            .position(|candidate| std::ptr::eq(candidate, p))
            .unwrap_or(params.len())
    };
    let variadic_idx = params.iter().position(|p| p.kind == ParamKind::Variadic);
    let kw_variadic_idx = params.iter().position(|p| p.kind == ParamKind::KwVariadic);
    let regular: Vec<&CheckedFnParam> = params
        .iter()
        .filter(|p| {
            p.kind == ParamKind::Regular && !matches!(p.convention, Some(ArgConvention::Out))
        })
        .collect();
    let effect = effect_or_record(signature, &format!("function '{name}'"), invariant_errors);
    let result = checked_or_record(
        ctx,
        (signature.result).map(|ty| declared_ty(ctx, ty, effect.ref_result.clone())),
        &format!("return type of function '{name}'"),
        invariant_errors,
    );
    let ref_argument = |index: usize| effect.ref_arguments.get(index).cloned().flatten();
    let defaults = regular
        .iter()
        .map(|p| {
            declare_default(
                ctx,
                DefaultSite {
                    checked,
                    owner: lowered_name,
                    parameter: &p.name,
                    default: p.default,
                    binders: &binders,
                    ty: signature.default_param(position(p)).copied(),
                },
                declarations,
                invariant_errors,
            )
        })
        .collect();
    let parameters = regular
        .iter()
        .enumerate()
        .map(|(index, p)| {
            checked_or_record(
                ctx,
                (signature.param(position(p))).map(|ty| declared_ty(ctx, *ty, ref_argument(index))),
                &format!("parameter '{}' of function '{name}'", p.name),
                invariant_errors,
            )
        })
        .collect();
    let mut collector = |index: usize, kind: &str| {
        checked_or_record(
            ctx,
            signature.param(index).copied(),
            &format!("{kind} parameter of function '{name}'"),
            invariant_errors,
        )
    };
    let variadic = variadic_idx.map(|index| collector(index, "variadic"));
    let kw_variadic = kw_variadic_idx.map(|index| collector(index, "keyword variadic"));
    declarations.functions.push(DeclaredFunction {
        declaration: FunctionDeclaration {
            required: regular.iter().map(|p| p.default.is_none()).collect(),
            variadic: variadic_idx.map(|index| declared_collector(&params[index])),
            variadic_index: runtime_variadic_index(params, variadic_idx),
            kw_variadic: kw_variadic_idx.map(|index| declared_collector(&params[index])),
            positional_only: regular_marker_index(params, *positional_only),
            keyword_only: effective_keyword_only_index(params, *keyword_only, variadic_idx),
            param_conventions: regular.iter().map(|p| p.convention).collect(),
            implicit_origins: effect.implicit_origins,
            returns_reference: effect.ref_result.is_some(),
            raises: effect.raises,
            inline: *inline,
            ..FunctionDeclaration::positional(
                lowered_name,
                regular.iter().map(|p| p.name.clone()).collect(),
            )
        },
        types: FunctionTypes {
            parameters,
            variadic,
            kw_variadic,
            error: effect.error.map(|error| error.0),
            defaults,
            param_list: signature.param_list(ctx).finish(ctx),
            ..FunctionTypes::positional(ctx, Vec::new(), result)
        },
    });
}

/// Declare the member `m` of the struct or trait `owner` and its parameter
/// defaults.
fn declare_member<P: DeclaredParam>(
    ctx: &Context,
    (checked, owner): (CheckedBody<'_>, MemberOwner<'_>),
    m: &StructMember<'_, P>,
    declarations: &mut Declarations,
    invariant_errors: &mut Vec<String>,
) {
    let name = owner.name();
    let source_mangled = format!("{name}.{}", m.name);
    let position = |param: &P| {
        m.params
            .iter()
            .position(|candidate| std::ptr::eq(candidate, param))
            .unwrap_or(m.params.len())
    };
    let variadic_idx = m
        .params
        .iter()
        .position(|param| param.kind() == ParamKind::Variadic);
    let kw_variadic_idx = m
        .params
        .iter()
        .position(|param| param.kind() == ParamKind::KwVariadic);
    let regular: Vec<&P> = m
        .params
        .iter()
        .filter(|param| {
            param.kind() == ParamKind::Regular
                && !matches!(param.convention(), Some(ArgConvention::Out))
        })
        .collect();
    let signature = m.signature;
    let effect = effect_or_record(
        signature,
        &format!("method '{source_mangled}'"),
        invariant_errors,
    );
    let result = checked_or_record(
        ctx,
        (signature.result).map(|ty| declared_ty(ctx, ty, effect.ref_result.clone())),
        &format!("return type of method '{source_mangled}'"),
        invariant_errors,
    );
    let ref_argument = |index: usize| effect.ref_arguments.get(index).cloned().flatten();
    let binders = member_binders(ctx, checked, owner, signature);
    let mut param_list = signature.param_list(ctx);
    if mojito_symbol::symbol::is_initializer_member(m.name) {
        // A constructor's compile-time interface is the struct's
        // parameter list, a copy or move constructor's too, as each is
        // an `__init__` overload upstream: an explicit
        // `Array[Int, 3](fill=7)` call supplies the struct arguments,
        // and the VM reifies the constructed value's `value_params` in
        // this declaration order.
        let of_struct = checked.generic_parameters_at(&GenericSite::Struct {
            module: owner.module().cloned(),
            declaration: name.to_string(),
        });
        let own = param_list;
        param_list = TableParams::of_recorded(ctx, of_struct).list(ctx);
        param_list.extend(own.generator());
    }
    let defaults = regular
        .iter()
        .map(|param| {
            let position = position(param);
            declare_default(
                ctx,
                DefaultSite {
                    checked,
                    owner: m.lowered,
                    parameter: param.name(),
                    default: m.defaults.get(position).copied().flatten(),
                    binders: &binders,
                    ty: signature.default_param(position).copied(),
                },
                declarations,
                invariant_errors,
            )
        })
        .collect();
    // An initializer's `out self` is its result, as upstream's `out`
    // argument is the signature's result argument: no receiver slot leads
    // its body, and its struct is the declared result, passed in memory
    // ([`Declarations::initializer_byref_result`]) or returned as the value.
    let out_self = m.out_self();
    let byref_result = out_self && declarations.initializer_byref_result(name, effect.raises);
    let self_type = owner.self_type(ctx, &owner.binders(ctx, checked));
    let receiver = signature.receiver;
    let result = if out_self {
        receiver.unwrap_or(self_type).0
    } else {
        result
    };
    let has_receiver = m.has_self && !out_self;
    let receiver_ref = has_receiver.then(|| ref_argument(0)).flatten();
    let parameters = regular
        .iter()
        .enumerate()
        .map(|(index, param)| {
            let reference = ref_argument(usize::from(m.has_self) + index);
            checked_or_record(
                ctx,
                (signature.param(position(param))).map(|ty| declared_ty(ctx, *ty, reference)),
                &format!("parameter '{}' of method '{source_mangled}'", param.name()),
                invariant_errors,
            )
        })
        .collect();
    let mut collector = |index: usize, kind: &str| {
        checked_or_record(
            ctx,
            signature.param(index).copied(),
            &format!("{kind} parameter of method '{source_mangled}'"),
            invariant_errors,
        )
    };
    let variadic = variadic_idx.map(|index| collector(index, "variadic"));
    let kw_variadic = kw_variadic_idx.map(|index| collector(index, "keyword variadic"));
    declarations.functions.push(DeclaredFunction {
        declaration: FunctionDeclaration {
            required: regular.iter().map(|param| !param.has_default()).collect(),
            variadic: variadic_idx.map(|index| declared_collector(&m.params[index])),
            variadic_index: runtime_variadic_index(m.params, variadic_idx),
            kw_variadic: kw_variadic_idx.map(|index| declared_collector(&m.params[index])),
            positional_only: regular_marker_index(m.params, m.positional_only),
            keyword_only: effective_keyword_only_index(m.params, m.keyword_only, variadic_idx),
            has_receiver,
            receiver_convention: m.self_convention.filter(|_| has_receiver),
            param_conventions: regular.iter().map(|param| P::convention(param)).collect(),
            implicit_origins: effect.implicit_origins,
            returns_reference: effect.ref_result.is_some(),
            result_convention: ResultConvention::slot_if(byref_result),
            raises: effect.raises,
            receiver_passing: ReceiverPassing::address_if(receiver_ref.is_some()),
            inline: m.inline,
            ..FunctionDeclaration::positional(
                m.lowered,
                regular
                    .iter()
                    .map(|param| param.name().to_string())
                    .collect(),
            )
        },
        types: FunctionTypes {
            param_list: param_list.finish(ctx),
            availability: effect.availability.to_vec(),
            parameters,
            variadic,
            kw_variadic,
            error: effect.error.map(|error| error.0),
            receiver: has_receiver.then(|| {
                let receiver = receiver
                    .filter(|receiver| !receiver.is_equal_canon(ctx, self_type))
                    .unwrap_or_else(|| AstType::self_type(ctx));
                declared_ty(ctx, receiver, receiver_ref).0
            }),
            defaults,
            ..FunctionTypes::positional(ctx, Vec::new(), result)
        },
    });
}

/// The clauses under which the synthesized destructor of the struct `name`
/// exists: the condition of its conformance to `Deinitable`, as upstream's
/// `synthesizeEmptyDtorStub` constrains the one it makes.
fn destructor_conditions(
    ctx: &Context,
    checked: &ProgramDeclarations<'_>,
    name: &str,
) -> Vec<ConstraintKey> {
    let rows = checked.conformances.declared.get(name);
    rows.into_iter()
        .flatten()
        .filter(|row| row.trait_name == "Deinitable")
        .flat_map(|row| row.conditions.iter().copied())
        .filter(|condition| *condition.get(ctx) != ConstraintPayload::Bool(true))
        .collect()
}

/// Declare the parameter defaults of `m`, the bodiless `index`-th method of
/// the trait `name`, onto its requirement's declaration
/// ([`FunctionTypes::defaults`]), as
/// upstream's requirement function type carries each default attribute: a
/// literal or a conversion of one as its constant, any other default as
/// the lifted `$default$Trait.method$param` function over the binders it
/// reads ([`requirement_binders`]), which a call through the bound leaving
/// the slot out applies.
fn declare_requirement_defaults(
    ctx: &Context,
    (checked, name, index): (CheckedBody<'_>, &str, usize),
    m: &CheckedTraitMethod,
    declarations: &mut Declarations,
    invariant_errors: &mut Vec<String>,
) {
    let binders = requirement_binders(ctx, name, m);
    let regular: Vec<(usize, &CheckedFnParam)> = m
        .params
        .iter()
        .enumerate()
        .filter(|(_, param)| {
            param.kind == ParamKind::Regular
                && !matches!(param.convention, Some(ArgConvention::Out))
        })
        .collect();
    let self_type = AstType(TraitDeclaration::self_handle(ctx, name));
    let defaults: Vec<Option<ArgDefaultKey>> = regular
        .iter()
        .map(|(position, param)| {
            let ty = m
                .signature
                .default_param(*position)
                .map(|ty| AstType(replace_abstract_self(ctx, ty.0, self_type.0)));
            declare_default(
                ctx,
                DefaultSite {
                    checked,
                    owner: &m.symbol,
                    parameter: &param.name,
                    default: param.default,
                    binders: &binders,
                    ty,
                },
                declarations,
                invariant_errors,
            )
        })
        .collect();
    // A package's unit is declared apart from its trait's declaration,
    // which already holds the defaults the package's declaration gave it.
    let Some(declared) = declarations
        .traits
        .iter_mut()
        .find(|declared| declared.declaration.name == name)
    else {
        return;
    };
    let requirement = (declared.declaration.requirements.get(index))
        .zip(declared.requirements.get_mut(index))
        .filter(|(requirement, _)| {
            requirement.name == m.name
                && requirement
                    .param_names
                    .iter()
                    .eq(regular.iter().map(|(_, param)| &param.name))
        });
    match requirement {
        Some((_, types)) => types.defaults = defaults,
        None => invariant_errors.push(format!(
            "trait '{name}' declares no requirement '{}' at method {index} for its defaults",
            m.name
        )),
    }
}

/// The declaration of the struct the statement node `root` declares, if
/// it declares one.
fn struct_declaration(
    ctx: &Context,
    checked: &ProgramDeclarations<'_>,
    root: CheckedStmtId,
    invariant_errors: &mut Vec<String>,
) -> Option<DeclaredStruct> {
    let s = checked.body.tables().statement(root)?;
    let CheckedStmtOp::Struct(declaration) = &s.op else {
        return None;
    };
    let CheckedStruct {
        name,
        fields,
        transparent_wrapper,
        ..
    } = &**declaration;
    let conformances = checked.conformances;
    let mut held = |member: &str, ty| {
        let description = format!("{member} of struct '{name}'");
        checked_or_record(ctx, ty, &description, invariant_errors)
    };
    let parameters = checked.body.generic_parameters_at(&GenericSite::Struct {
        module: s.module.clone(),
        declaration: name.clone(),
    });
    let types = StructTypes {
        param_list: TableParams::of_recorded(ctx, parameters).handle().0,
        fields: fields
            .iter()
            .map(|field| {
                let ty = held(&format!("field '{}'", field.name), field.ty);
                (field.name.clone(), ty)
            })
            .collect(),
        associated: conformances
            .associated
            .get(name)
            .into_iter()
            .flatten()
            .map(|(member, ty)| (member.clone(), held(&format!("`{member}`"), Some(*ty))))
            .collect(),
        parameterized: conformances
            .parameterized_associated
            .get(name)
            .cloned()
            .unwrap_or_default(),
        conformances: conformances.structs.get(name).cloned().unwrap_or_default(),
        declared: conformances.declared.get(name).cloned().unwrap_or_default(),
        associated_values: conformances
            .associated_values
            .get(name)
            .into_iter()
            .flatten()
            .map(|(member, value)| (member.clone(), value.key()))
            .collect(),
        parameterized_values: conformances
            .parameterized_values
            .get(name)
            .cloned()
            .unwrap_or_default(),
    };
    let declaration = StructDeclaration {
        name: name.clone(),
        module: checked
            .struct_modules
            .get(name)
            .cloned()
            .unwrap_or_default(),
        explicit_destructors: checked
            .struct_destructors
            .get(name)
            .cloned()
            .unwrap_or_default(),
        provided_defaults: checked
            .provided_defaults
            .get(name)
            .cloned()
            .unwrap_or_default(),
        explicit_destroy: checked.explicit_destroy_types.get(name).cloned(),
        register_passable: false,
        transparent_wrapper: *transparent_wrapper,
        members: Vec::new(),
        witness_tables: conformances
            .witness_tables
            .get(name)
            .cloned()
            .unwrap_or_default(),
    };
    Some(DeclaredStruct { declaration, types })
}

/// The name of the type each function inflates to where a node `walk` visits
/// binds a `def(...)` bound with it ([`ImplicitOp::Inflate`]), with the
/// signature it stands for, sorted by name. Every signature recorded under one
/// name is equal up to its own binders
/// (`mojito_dialect::mangling::inflated_function_name`), so any one of them
/// declares it.
fn inflated_functions(
    ctx: &Context,
    walk: impl FnOnce(&mut dyn FnMut(Walked<'_>) -> WalkResult),
) -> BTreeMap<String, AstType> {
    let mut signatures = BTreeMap::new();
    walk(&mut |node| {
        if let Walked::Expression(expression) = node
            && let CheckedOp::Implicit {
                op: ImplicitOp::Inflate { ty, signature },
                ..
            } = &expression.op
            && let Some(inflated) = ty.non_simd_struct(ctx)
        {
            signatures.insert(inflated.symbol.clone(), *signature);
        }
        WalkResult::Advance
    });
    signatures
}

/// The declaration of `name`, the type a function of `signature` inflates to,
/// as upstream declares `inflated$<signature>`: one value parameter naming
/// the callee, which is its `__call__` witness, no field, no member, and
/// trivial lifecycles.
fn inflated_function_declaration(ctx: &Context, name: &str, signature: AstType) -> DeclaredStruct {
    let holds = |trait_name: &str| StructConformance {
        trait_name: trait_name.to_string(),
        conditions: vec![always(ctx)],
    };
    let callee = ParamRef {
        id: ParamId::new(name, 0),
        name: mojito_symbol::symbol::INFLATED_CALLEE.into(),
    };
    let mut parameters = ParamList::new(ctx);
    parameters.declare(Parameter::of_value(&callee, signature.0));
    let types = StructTypes {
        param_list: parameters.finish(ctx),
        conformances: [
            "Copyable",
            "ImplicitlyCopyable",
            "Movable",
            "Deinitable",
            "IsTriviallyCopyable",
            "IsTriviallyMovable",
            "IsTriviallyDeinitable",
        ]
        .into_iter()
        .map(holds)
        .collect(),
        declared: mojito_symbol::symbol::INFLATED_FUNCTION_CONFORMANCES
            .into_iter()
            .chain(["Deinitable"])
            .map(holds)
            .collect(),
        ..StructTypes::empty(ctx)
    };
    let declaration = StructDeclaration {
        name: name.to_string(),
        module: String::new(),
        explicit_destructors: HashMap::new(),
        provided_defaults: Vec::new(),
        explicit_destroy: None,
        register_passable: true,
        transparent_wrapper: false,
        members: Vec::new(),
        witness_tables: Vec::new(),
    };
    DeclaredStruct { declaration, types }
}

/// Give each trait default wrapper's declaration its member's parameter
/// defaults, as upstream's wrapper takes its trait function's signature
/// (`getTraitFunctionSignature`): the member's declaration holds each
/// default once, for every conformer. An evaluated default is applied to
/// the wrapper's instantiation of the member, so the default's function binds
/// its binders from the wrapper's.
fn adopt_member_defaults(
    ctx: &Context,
    checked: &ProgramDeclarations<'_>,
    declarations: &mut Declarations,
    invariant_errors: &mut Vec<String>,
) {
    for wrapper in checked.default_wrappers {
        match member_defaults(ctx, declarations, wrapper) {
            Ok((defaults, required)) => {
                if let Some(declared) = declarations
                    .functions
                    .iter_mut()
                    .find(|declared| declared.declaration.lowered_name == wrapper.lowered_name)
                {
                    declared.types.defaults = defaults;
                    declared.declaration.required = required;
                }
            }
            Err(error) => invariant_errors.push(format!(
                "trait default wrapper '{}' of member '{}': {error}",
                wrapper.lowered_name, wrapper.member
            )),
        }
    }
}

/// The defaults and required flags `wrapper` adopts from its member's
/// declaration, its trait's method over the same parameters. The wrapper's
/// parameters are the member's under its own owner, and its forwarding call
/// passes each on, so the member's instantiation is the wrapper's own
/// parameters as arguments.
fn member_defaults(
    ctx: &Context,
    declarations: &Declarations,
    wrapper: &mojito_checked::checked::CheckedDefaultWrapper,
) -> Result<(Vec<Option<ArgDefaultKey>>, Vec<bool>), String> {
    let own = declarations
        .function(&wrapper.lowered_name)
        .ok_or("its declaration was not declared")?;
    let member = declarations
        .function(&wrapper.member)
        .ok_or("the member's declaration is not reached")?;
    let member_types = declarations
        .function_types(ctx, &wrapper.member)?
        .ok_or("the member's types are not reached")?;
    if !member.has_receiver && !returns_out_self(&wrapper.member, member) {
        return Err("the member takes no receiver".into());
    }
    if member.param_names != own.param_names {
        return Err(format!(
            "parameters {:?} differ from the member's {:?}",
            own.param_names, member.param_names
        ));
    }
    let own_types = declarations
        .function_types(ctx, &wrapper.lowered_name)?
        .ok_or("its types were not declared")?;
    let instantiation = ParamList::held(ctx, own_types.param_list)
        .params(ctx)
        .own_arguments(ctx);
    // The trait's `_Self` is the wrapper's struct, whose `Self` its
    // receiver is.
    let trait_self = mojito_symbol::symbol::split_method_symbol(&wrapper.member)
        .map(|(trait_name, _)| TraitDeclaration::self_binder(trait_name));
    let wrapped = declarations
        .struct_types(ctx, &wrapper.declaration)?
        .ok_or("its struct's declaration is not reached")?;
    let wrapper_self = PayloadTyArg::Ty(own_type(ctx, &wrapper.declaration, wrapped.param_list));
    let member_params = ParamList::held(ctx, member_types.param_list);
    let member_params = member_params.params(ctx);
    let defaults = member_types
        .defaults
        .iter()
        .map(
            |default| match default.as_ref().map(|default| default.get(ctx)) {
                Some(ArgDefaultPayload::Evaluate {
                    function,
                    arguments,
                }) if arguments.is_empty() => {
                    let binders = declarations.function_types(ctx, function)?.map_or_else(
                        || ParamList::new(ctx),
                        |thunk| ParamList::held(ctx, thunk.param_list),
                    );
                    let arguments = (binders.params(ctx).params().iter())
                        .map(|binder| {
                            if (trait_self.as_ref()).is_some_and(|own| binder.has_id(&own.id)) {
                                return Ok(wrapper_self.clone());
                            }
                            member_params
                                .params()
                                .iter()
                                .position(|own| own.id() == binder.id())
                                .and_then(|position| instantiation.get(position).cloned())
                                .ok_or_else(|| {
                                    format!(
                                        "the wrapper binds no argument for `{}` of `{function}`",
                                        binder.pog.name
                                    )
                                })
                        })
                        .collect::<Result<_, _>>()?;
                    let applied = ArgDefaultPayload::Evaluate {
                        function: function.clone(),
                        arguments,
                    };
                    Ok(Some(ArgDefaultKey::new(ctx, applied)))
                }
                _ => Ok(*default),
            },
        )
        .collect::<Result<_, String>>()?;
    Ok((defaults, member.required.clone()))
}

/// Record in each struct declaration's member table the lifecycle members
/// it declares: the functions declared `{struct}.{member}`.
fn record_lifecycle_members(declarations: &mut Declarations) {
    let declared: HashSet<&str> = declarations
        .functions
        .iter()
        .map(|declared| declared.declaration.lowered_name.as_str())
        .collect();
    let mut found = Vec::new();
    for (position, structure) in declarations.structs.iter().enumerate() {
        for member in LIFECYCLE_MEMBERS {
            let symbol = format!("{}.{member}", structure.declaration.name);
            if declared.contains(symbol.as_str()) {
                found.push((position, member, symbol));
            }
        }
    }
    for (position, member, symbol) in found {
        declarations.structs[position]
            .declaration
            .record_member(member, &symbol);
    }
}

/// A parameter's default as a constant: a folded literal, or a `Construct`
/// when the checker recorded an `@implicit` conversion at the default's
/// node (so the omitted-arg slot materializes by running the converting
/// constructor, e.g. a `None` default for `Optional[T]`). Any other
/// default is `None` here; it is lifted to a function
/// ([`ParameterDefault::Evaluated`]).
fn default_constant(
    ctx: &Context,
    checked: CheckedBody<'_>,
    default: CheckedNodeId,
) -> Option<ArgDefaultKey> {
    let constant = |payload| ArgDefaultKey::new(ctx, payload);
    let tables = checked.tables();
    // An index normalization of the default is a construction through its
    // `__mlir_index__`, as a converting constructor's is.
    let payload = match &checked.expression(default)?.op {
        CheckedOp::Implicit {
            op: ImplicitOp::IndexOf { method },
            operand,
        } => ArgDefaultPayload::Construct {
            target: method.clone(),
            arg: constant(literal_node(tables, *operand)?),
            parameter: OptionalType::Absent,
            arguments: Vec::new(),
        },
        CheckedOp::Implicit {
            op: ImplicitOp::Construct(conversion),
            operand,
        } => ArgDefaultPayload::Construct {
            target: conversion.constructor.to_string(),
            arg: constant(literal_node(tables, *operand)?),
            parameter: (conversion.source_literal).map_or(OptionalType::Absent, |literal| {
                OptionalType::Some(literal.0)
            }),
            arguments: conversion.instantiated_args.clone(),
        },
        _ => literal_node(tables, default)?,
    };
    Some(constant(payload))
}

/// The literal the node `id` of `tables` folds to
/// ([`CheckedConst::from_expr`] is an expression's), through the uses that take
/// its value where it lies ([`CheckedTables::held`]).
fn literal_node(tables: &CheckedTables, id: CheckedNodeId) -> Option<ArgDefaultPayload> {
    literal(tables, id).as_ref().map(ArgDefaultPayload::from)
}

fn literal(tables: &CheckedTables, id: CheckedNodeId) -> Option<CheckedConst> {
    match &tables.expression(tables.held(id))?.op {
        CheckedOp::Int(value) => Some(CheckedConst::Int(value.clone())),
        CheckedOp::Float(value) => Some(CheckedConst::Float(value.clone())),
        CheckedOp::Bool(value) => Some(CheckedConst::Bool(*value)),
        CheckedOp::Str(value) => Some(CheckedConst::String(value.clone())),
        CheckedOp::None => Some(CheckedConst::None),
        CheckedOp::Prefix(PrefixOp::Neg, inner, ..) => match literal(tables, *inner)? {
            CheckedConst::Int(value) => Some(CheckedConst::Int(value.neg())),
            CheckedConst::Float(value) => Some(CheckedConst::Float(value.neg())),
            _ => None,
        },
        CheckedOp::Prefix(PrefixOp::Pos, inner, ..) => match literal(tables, *inner)? {
            value @ (CheckedConst::Int(_) | CheckedConst::Float(_)) => Some(value),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Param(ParamKind);

    impl DeclaredParam for Param {
        fn name(&self) -> &'static str {
            "xs"
        }

        fn kind(&self) -> ParamKind {
            self.0
        }

        fn convention(&self) -> Option<ArgConvention> {
            None
        }

        fn has_default(&self) -> bool {
            false
        }
    }

    #[test]
    fn body_parameter_ty_binds_each_collector_as_one_aggregate() {
        let ctx = &mojito_dialect::registered_context();
        let int = AstType::int(ctx);
        let types = TypeDeclInfo::default();
        let declared = DeclaredParams::default();
        let body_ty = |kind| body_parameter_ty(ctx, &Param(kind), int, (&declared, &types));
        let applied = |ty: AstType| {
            let applied = ty.non_pointer_struct(ctx).expect("an aggregate's struct");
            (applied.symbol.as_str().to_string(), applied.args.clone())
        };
        let list = AstType(variadic_collector_type(
            ctx,
            |_| None,
            int.0,
            None,
            declared.collector_origin(ctx, "xs"),
        ));
        assert!(body_ty(ParamKind::Variadic).is_equal_canon(ctx, list));
        assert_eq!(
            applied(body_ty(ParamKind::Variadic)).0,
            mojito_ast::lang_items::LangItem::VariadicList.linked()
        );
        assert_eq!(
            applied(body_ty(ParamKind::KwVariadic)),
            (
                mojito_ast::lang_items::LangItem::StringDict
                    .linked()
                    .to_string(),
                vec![PayloadTyArg::Ty(int.0)]
            )
        );
        assert!(body_ty(ParamKind::Regular).is_int(ctx));
    }
}
