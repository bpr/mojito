//! A program's declarations, built from its checked program before any
//! body is emitted, as upstream's emitter declares each function's symbol
//! and type before it emits a body.
//!
//! [`declare_program`] declares every struct the program spells or a
//! function type inflates to, every frame a lowering unit lowers to, and
//! every `$default$` function a frame's parameter default lifts, then what
//! each body nests ([`nested`]): the functions its compile-time expressions
//! lift, and its nested `def`s and lambdas, with each closure storage and
//! its members. It links an imported package's declarations, adopts each
//! trait default wrapper's member defaults, and records each struct's
//! lifecycle members. The walk of a body reads every declaration from the
//! result and makes none.

use mojito_ast::ast::{ArgConvention, DeclaredParam, ParamKind, PrefixOp};
use mojito_ast::call::{effective_keyword_only_index, regular_marker_index};
use mojito_ast::lang_items::LangItem;
use mojito_checked::ast_type::{AstType, Seam};
use mojito_checked::checked::{
    CheckedDef, CheckedFnParam, CheckedNodeId, CheckedOp, CheckedProgram, CheckedSignature,
    CheckedStmtId, CheckedStmtOp, CheckedStruct, CheckedTables, CheckedTraitMethod,
    DeclarationEffect, GenericSite, ImplicitOp, SignatureParam,
};
use mojito_checked::unit::{LoweringUnit, MemberOwner};
use mojito_common::token::SourceSpan;
use mojito_dialect::declaration::{
    CheckedConst, ExplicitDestroyObligation, FunctionDeclaration, FunctionProvenance, InlineLevel,
    ResultConvention, StructConformance, StructDeclaration, TraitDeclaration,
};
use mojito_dialect::declarations::{CollectorParams, Declarations, link_declarations};
use mojito_dialect::lit::application::application;
use mojito_dialect::lit::types::{OriginMutSlot, RefType};
use mojito_dialect::package_declarations::PackageDeclarations;
use mojito_dialect::slots::returns_out_self;
use mojito_dialect::struct_reads::LIFECYCLE_MEMBERS;
use mojito_dialect::type_facts::replace_abstract_self;
use mojito_dialect::types::PayloadTyArg;
use mojito_types::origin::{Mutability, RefTy};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{
    CollectorDecls, GenericConstraint, ParamDecl, Ty, TyArg, map_origins, variadic_collector_type,
};
use pliron::context::Context;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

pub mod nested;

use nested::{declare_body, declare_module_thunks, declare_thunk};

use crate::binders::{EnclosingBinders, value_and_type_binders};

/// A program's declarations, and the violations of the checked-program
/// contract found building them.
#[derive(Debug, Clone, Default)]
pub struct Declared {
    pub declarations: Declarations,
    pub invariant_errors: Vec<String>,
}

/// Declare `checked` before any of its bodies is lowered, linking the
/// declarations of the `package` it imports, if any. `ctx` holds the types
/// the check recorded.
pub fn declare_program(
    ctx: &Context,
    checked: &CheckedProgram,
    package: Option<&Arc<PackageDeclarations>>,
) -> Declared {
    let seam = &Seam::new(ctx);
    let mut invariant_errors = Vec::new();
    let mut declarations = Declarations {
        traits: checked.conformances().traits.clone(),
        ..Declarations::default()
    };
    for root in checked.tables().roots() {
        declarations.structs.extend(struct_declaration(
            seam,
            checked,
            *root,
            &mut invariant_errors,
        ));
    }
    declarations.structs.extend(inflated_function_declarations(
        seam,
        checked,
        &mut invariant_errors,
    ));
    declarations.decide_register_passability();
    declarations.collectors = CollectorParams::of(|name| {
        declarations
            .structure(name)
            .or_else(|| package?.structure(name))
            .map(|declaration| declaration.param_decls.as_slice())
    });
    let units = checked.lowering_units();
    let (units, constants) = units.split_at(
        units
            .iter()
            .position(|unit| matches!(unit, LoweringUnit::Constant { .. }))
            .unwrap_or(units.len()),
    );
    for unit in units {
        declare_unit(
            seam,
            *unit,
            checked,
            &mut declarations,
            &mut invariant_errors,
        );
    }
    declare_module_thunks(
        seam,
        checked,
        &checked.module_initializer(),
        &mut declarations,
        &mut invariant_errors,
    );
    for unit in constants {
        declare_unit(
            seam,
            *unit,
            checked,
            &mut declarations,
            &mut invariant_errors,
        );
    }
    if let Some(package) = package {
        link_declarations(&mut declarations, package);
    }
    adopt_member_defaults(seam, checked, &mut declarations, &mut invariant_errors);
    record_lifecycle_members(&mut declarations);
    address_unchecked_arguments(&mut declarations);
    Declared {
        declarations,
        invariant_errors,
    }
}

/// Declare the frame the lowering `unit` of `checked` lowers to, then what
/// its body nests ([`nested`]).
///
/// The `$default$` function of each of its parameter defaults that is not
/// a constant is declared first. A bodiless trait requirement's defaults
/// are written onto its trait's declaration instead, and a module
/// constant declares only what its value lifts.
pub fn declare_unit(
    seam: &Seam<'_>,
    unit: LoweringUnit<'_>,
    checked: &CheckedProgram,
    declarations: &mut Declarations,
    invariant_errors: &mut Vec<String>,
) {
    match UnitFrame::of(unit, checked) {
        None => {}
        Some(UnitFrame::Constant(root)) => {
            declare_module_thunks(seam, checked, &[root], declarations, invariant_errors);
        }
        Some(UnitFrame::Function(def)) => {
            declare_function(seam, def, checked, declarations, invariant_errors);
        }
        Some(UnitFrame::Member(owner, member)) => {
            declare_member(
                seam,
                (checked, owner),
                &member,
                declarations,
                invariant_errors,
            );
        }
        Some(UnitFrame::Wrapper(owner, member)) => {
            declare_member(
                seam,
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
            seam,
            (checked, trait_name, index),
            method,
            declarations,
            invariant_errors,
        ),
        Some(UnitFrame::Fieldwise(structure)) => {
            let byref_result =
                declarations.initializer_byref_result(&structure.declaration.name, false);
            declarations.functions.push(fieldwise_declaration(
                seam,
                (
                    &structure.declaration.name,
                    &or_record(
                        structure.param_decls(seam),
                        &format!("struct '{}'", structure.declaration.name),
                        invariant_errors,
                    ),
                ),
                &structure.fieldwise_parameters(),
                byref_result,
                invariant_errors,
            ));
        }
        Some(UnitFrame::Lifecycle(structure, member)) => {
            let byref_result = member.is_initializer()
                && declarations.initializer_byref_result(&structure.declaration.name, false);
            declarations.functions.push(synthesized_declaration(
                &structure.declaration.name,
                &or_record(
                    structure.param_decls(seam),
                    &format!("struct '{}'", structure.declaration.name),
                    invariant_errors,
                ),
                member,
                byref_result,
            ));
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
    /// What `unit` lowers; `None` when its nodes are not of its kind.
    pub fn of(unit: LoweringUnit<'a>, checked: &'a CheckedProgram) -> Option<Self> {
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
    /// The `ParamDecl`s of its compile-time parameters.
    ///
    /// # Errors
    ///
    /// Those of [`Seam::declared`].
    pub fn param_decls(&self, seam: &Seam<'_>) -> Result<Vec<ParamDecl>, String> {
        (self.parameters).map_or(Ok(Vec::new()), |list| seam.declared(list))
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
    pub checked: &'a CheckedProgram,
    pub owner: &'a str,
    pub parameter: &'a str,
    pub default: Option<CheckedNodeId>,
    pub binders: &'a EnclosingBinders,
    pub ty: Option<AstType>,
}

/// A parameter default as its frame's declaration holds it.
pub enum ParameterDefault {
    /// A folded literal, or a recorded conversion of one.
    Constant(CheckedConst),
    /// Any other default: the zero-parameter function lifted from it.
    Evaluated(LiftedThunk),
}

impl ParameterDefault {
    /// The default at `site`, `None` when the parameter has none or the
    /// check typed it at none.
    ///
    /// # Errors
    ///
    /// Fails for a recorded conversion a declaration cannot hold.
    pub fn of(seam: &Seam<'_>, site: DefaultSite<'_>) -> Result<Option<Self>, String> {
        let Some(node) = site.default else {
            return Ok(None);
        };
        if let Some(constant) = default_constant(seam, site.checked, node)? {
            return Ok(Some(Self::Constant(constant)));
        }
        Ok(site.ty.map(|ty| {
            Self::Evaluated(LiftedThunk {
                name: mojito_symbol::symbol::lifted_default_name(site.owner, site.parameter),
                node,
                binders: site
                    .binders
                    .read_by(seam.ctx(), site.checked.tables(), node),
                ty,
            })
        }))
    }

    /// The default's declaration attribute: the constant, or the
    /// compile-time application of the lifted function a call leaving the
    /// slot out materializes.
    pub fn constant(&self) -> CheckedConst {
        match self {
            Self::Constant(constant) => constant.clone(),
            Self::Evaluated(thunk) => CheckedConst::Evaluate {
                function: SymbolRef::new(thunk.name.as_str()),
                arguments: Vec::new(),
            },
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
    pub fn declaration(
        &self,
        seam: &Seam<'_>,
        invariant_errors: &mut Vec<String>,
    ) -> FunctionDeclaration {
        FunctionDeclaration {
            lowered_name: self.name.clone(),
            param_names: Vec::new(),
            param_types: Vec::new(),
            defaults: Vec::new(),
            required: Vec::new(),
            variadic: None,
            variadic_convention: None,
            variadic_index: None,
            kw_variadic: None,
            kw_variadic_convention: None,
            positional_only: None,
            keyword_only: None,
            param_decls: self.binders.declarations.clone(),
            has_receiver: false,
            receiver_convention: None,
            param_conventions: Vec::new(),
            ret_ty: checked_or_record(
                seam,
                Some(self.ty),
                &format!("the result of '{}'", self.name),
                invariant_errors,
            ),
            implicit_origins: 0,
            returns_reference: false,
            result_convention: ResultConvention::Direct,
            raises: false,
            error_ty: None,
            receiver_ty: None,
            receiver_ref: None,
            availability: Vec::new(),
            enclosing: None,
            region_binders: Vec::new(),
            inline: InlineLevel::Automatic,
            provenance: FunctionProvenance::Source,
        }
    }
}

/// The binders in scope of a module `def` with `signature`: every binder
/// but an origin, each origin's `mut=` binder among them, which its types
/// and lifted expressions read.
///
/// # Errors
///
/// Those of [`Seam::declared`].
pub fn function_binders(
    seam: &Seam<'_>,
    signature: &CheckedSignature,
) -> Result<EnclosingBinders, String> {
    let declared = signature.param_decls(seam)?;
    Ok(EnclosingBinders::of(value_and_type_binders(&declared)))
}

/// The binders in scope of a member with `signature` of the struct or
/// trait whose binders are `owner_binders`: `Self`'s, then the member's
/// own.
///
/// # Errors
///
/// Those of [`Seam::declared`].
pub fn member_binders(
    seam: &Seam<'_>,
    owner_binders: &[ParamDecl],
    signature: &CheckedSignature,
) -> Result<EnclosingBinders, String> {
    let declared = signature.param_decls(seam)?;
    Ok(EnclosingBinders::of(
        value_and_type_binders(owner_binders).chain(value_and_type_binders(&declared)),
    ))
}

/// The binders in scope of the requirement `method` of the trait
/// `trait_name`: its trait's `_Self` (a default's `Self`) and the
/// requirement's own.
///
/// # Errors
///
/// Those of [`Seam::declared`].
pub fn requirement_binders(
    seam: &Seam<'_>,
    trait_name: &str,
    method: &CheckedTraitMethod,
) -> Result<EnclosingBinders, String> {
    let declared = method.signature.param_decls(seam)?;
    Ok(
        EnclosingBinders::of(&[TraitDeclaration::self_binder(trait_name)])
            .with(value_and_type_binders(&declared)),
    )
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
    seam: &Seam<'_>,
    (name, parameters): (&str, &[ParamDecl]),
    fields: &[FieldwiseParameter<'_>],
    byref_result: bool,
    invariant_errors: &mut Vec<String>,
) -> FunctionDeclaration {
    let arity = fields.len();
    FunctionDeclaration {
        lowered_name: format!("{name}.__init__"),
        param_names: fields
            .iter()
            .map(|field| field.parameter.to_string())
            .collect(),
        param_types: fields
            .iter()
            .map(|field| {
                checked_or_record(
                    seam,
                    Some(field.ty),
                    &format!("field '{}' of struct '{name}'", field.field),
                    invariant_errors,
                )
            })
            .collect(),
        defaults: vec![None; arity],
        required: vec![true; arity],
        variadic: None,
        variadic_convention: None,
        variadic_index: None,
        kw_variadic: None,
        kw_variadic_convention: None,
        positional_only: None,
        keyword_only: None,
        param_decls: parameters.to_vec(),
        has_receiver: false,
        receiver_convention: None,
        param_conventions: fields.iter().map(|field| field.convention).collect(),
        ret_ty: StructDeclaration::self_type(name, parameters),
        implicit_origins: 0,
        returns_reference: false,
        result_convention: ResultConvention::slot_if(byref_result),
        raises: false,
        error_ty: None,
        receiver_ty: None,
        receiver_ref: None,
        availability: Vec::new(),
        enclosing: None,
        region_binders: Vec::new(),
        inline: InlineLevel::NoDebug,
        provenance: FunctionProvenance::Synthesized,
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
    name: &str,
    parameters: &[ParamDecl],
    member: SynthesizedMember,
    byref_result: bool,
) -> FunctionDeclaration {
    let receiver = StructDeclaration::self_type(name, parameters);
    let (param_name, param_convention) = member.source_parameter().unzip();
    let sources = usize::from(param_name.is_some());
    let initializer = member.is_initializer();
    FunctionDeclaration {
        lowered_name: member.symbol(name),
        param_names: param_name.map(str::to_string).into_iter().collect(),
        param_types: vec![receiver.clone(); sources],
        defaults: vec![None; sources],
        required: vec![true; sources],
        variadic: None,
        variadic_convention: None,
        variadic_index: None,
        kw_variadic: None,
        kw_variadic_convention: None,
        positional_only: None,
        keyword_only: (member == SynthesizedMember::Copy).then_some(0),
        param_decls: if initializer {
            parameters.to_vec()
        } else {
            Vec::new()
        },
        has_receiver: !initializer,
        receiver_convention: (!initializer).then_some(ArgConvention::Deinit),
        param_conventions: param_convention.into_iter().collect(),
        ret_ty: if initializer { receiver } else { Ty::none() },
        implicit_origins: 0,
        returns_reference: false,
        result_convention: ResultConvention::slot_if(byref_result),
        raises: false,
        error_ty: None,
        receiver_ty: None,
        receiver_ref: None,
        availability: Vec::new(),
        enclosing: None,
        region_binders: Vec::new(),
        inline: InlineLevel::NoDebug,
        provenance: FunctionProvenance::Synthesized,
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
/// collector's [`mojito_types::types::variadic_collector_type`] over the
/// element, a keyword one's owning `StringDict` of it. Every other
/// parameter's slot has its declared type.
///
/// # Errors
///
/// Fails for an element the collector's declaration cannot be applied to.
pub fn body_parameter_ty<P: DeclaredParam>(
    ctx: &Context,
    parameter: &P,
    ty: AstType,
    collectors: CollectorDecls<'_>,
) -> Result<AstType, String> {
    match parameter.kind() {
        ParamKind::Variadic => {
            let seam = Seam::new(ctx);
            let convention = parameter.convention();
            seam.handle(&variadic_collector_type(
                collectors,
                seam.ty(ty)?,
                convention,
            ))
        }
        ParamKind::KwVariadic => Ok(AstType(application(
            ctx,
            LangItem::StringDict.linked(),
            vec![PayloadTyArg::Ty(ty.0)],
        ))),
        ParamKind::Regular => Ok(ty),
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

/// `ty`, a declaration's checked type for `description`, as the declaration
/// holds it; when the check recorded none, or one no declaration holds, an
/// invariant error and no type.
fn checked_or_record(
    seam: &Seam<'_>,
    ty: Option<AstType>,
    description: &str,
    invariant_errors: &mut Vec<String>,
) -> Ty {
    let held = match ty {
        Some(ty) => seam
            .ty(ty)
            .map_err(|error| format!("checked type for {description}: {error}")),
        None => Err(format!("missing checked type for {description}")),
    };
    held.unwrap_or_else(|error| {
        invariant_errors.push(error);
        Ty::none()
    })
}

/// The parameters `list` declares, the checked list of the declaration
/// `description`; when no declaration holds one of them, an invariant error and
/// none.
fn params_or_record(
    seam: &Seam<'_>,
    list: Option<AstType>,
    description: &str,
    invariant_errors: &mut Vec<String>,
) -> Vec<ParamDecl> {
    let declared = list.map_or(Ok(Vec::new()), |list| seam.declared(list));
    or_record(declared, description, invariant_errors)
}

/// What the parameters of the declaration `description` give, or the invariant
/// error reading them met.
fn or_record<T: Default>(
    read: Result<T, String>,
    description: &str,
    invariant_errors: &mut Vec<String>,
) -> T {
    read.unwrap_or_else(|error| {
        invariant_errors.push(format!("checked parameters of {description}: {error}"));
        T::default()
    })
}

/// The error type `effect` names for the declaration `description`, as the
/// declaration holds it.
fn error_or_record(
    seam: &Seam<'_>,
    effect: &DeclarationEffect,
    description: &str,
    invariant_errors: &mut Vec<String>,
) -> Option<Ty> {
    let error = effect.error?;
    let description = format!("the error of {description}");
    Some(checked_or_record(
        seam,
        Some(error),
        &description,
        invariant_errors,
    ))
}

/// Type the by-address arguments no check typed over their implicit
/// origins, as [`DeclarationEffect::ref_arguments`] types a source
/// declaration's: a synthesized member's memory-only ones, its receiver's
/// among them, and a closure method's receiver, a `read` of its storage,
/// which the implicit origins of the arguments its `def` spells follow.
fn address_unchecked_arguments(declarations: &mut Declarations) {
    let addressed: Vec<(usize, FunctionDeclaration)> = declarations
        .functions
        .iter()
        .enumerate()
        .filter_map(|(index, function)| {
            let consumes = function.receiver_convention == Some(ArgConvention::Deinit);
            let addressed = if function.is_closure_method() && !consumes {
                addressed_closure_receiver(declarations, function)
            } else if function.is_synthesized() {
                Some(addressed_arguments(declarations, function))
            } else {
                None
            };
            Some((index, addressed?))
        })
        .collect();
    for (index, function) in addressed {
        declarations.functions[index] = function;
    }
}

/// The closure method `function` with its receiver typed; `None` when its
/// storage is passed in a register, or its receiver is taken whole.
fn addressed_closure_receiver(
    declarations: &Declarations,
    function: &FunctionDeclaration,
) -> Option<FunctionDeclaration> {
    let reads = matches!(
        function.receiver_convention,
        None | Some(ArgConvention::Imm)
    );
    let (owner, _) = mojito_symbol::symbol::split_method_symbol(&function.lowered_name)?;
    let storage = StructDeclaration::self_type(owner, &declarations.structure(owner)?.param_decls);
    if !reads || declarations.borrowed_in_register(&storage) {
        return None;
    }
    let mut addressed = function.clone();
    if !declarations.register_passable(&storage) {
        addressed.receiver_ref = Some(RefTy::implicit(Ty::self_type(), 0, Mutability::Immutable));
    }
    let result = std::iter::once(&mut addressed.ret_ty);
    for ty in addressed.param_types.iter_mut().chain(result) {
        *ty = map_origins(ty, &|origin| origin.behind_implicit(1));
    }
    addressed.implicit_origins += 1;
    Some(addressed)
}

/// The synthesized member `function` with its memory-only arguments typed.
fn addressed_arguments(
    declarations: &Declarations,
    function: &FunctionDeclaration,
) -> FunctionDeclaration {
    let mut addressed = function.clone();
    // The one receiver a synthesized member takes is `deinit self`.
    let receiver_addressed = function.has_receiver
        && mojito_symbol::symbol::split_method_symbol(&function.lowered_name)
            .and_then(|(owner, _)| {
                let structure = declarations.structure(owner)?;
                Some(StructDeclaration::self_type(owner, &structure.param_decls))
            })
            .is_some_and(|storage| !declarations.register_passable(&storage));
    if receiver_addressed {
        addressed.receiver_ref = Some(RefTy::implicit(Ty::self_type(), 0, Mutability::Mutable));
    }
    let mut implicit = u32::from(receiver_addressed);
    for (ty, convention) in addressed
        .param_types
        .iter_mut()
        .zip(&function.param_conventions)
    {
        let memory_only = !declarations.register_passable(ty);
        let (declares, mutability) = match convention {
            None | Some(ArgConvention::Imm) => (
                !declarations.borrowed_in_register(ty),
                memory_only.then_some(Mutability::Immutable),
            ),
            Some(ArgConvention::Var | ArgConvention::Deinit) => {
                (memory_only, memory_only.then_some(Mutability::Mutable))
            }
            Some(ArgConvention::Mut) => (true, None),
            Some(ArgConvention::Ref | ArgConvention::Out) => (false, None),
        };
        if let Some(mutability) = mutability {
            *ty = Ty::lit_ref(RefTy::implicit(ty.clone(), implicit, mutability));
        }
        implicit += u32::from(declares);
    }
    addressed.implicit_origins = implicit;
    addressed
}

/// The declaration attribute of the default at `site`, declaring the
/// function an evaluated one is lifted to.
fn declare_default(
    seam: &Seam<'_>,
    site: DefaultSite<'_>,
    declarations: &mut Declarations,
    invariant_errors: &mut Vec<String>,
) -> Option<CheckedConst> {
    let default = default_or_record(seam, site, invariant_errors)?;
    if let ParameterDefault::Evaluated(thunk) = &default {
        declare_thunk(
            seam,
            (site.checked, thunk),
            &HashMap::new(),
            declarations,
            invariant_errors,
        );
    }
    Some(default.constant())
}

/// The default at `site`; when its recorded conversion is one no
/// declaration holds, an invariant error and no default.
fn default_or_record(
    seam: &Seam<'_>,
    site: DefaultSite<'_>,
    invariant_errors: &mut Vec<String>,
) -> Option<ParameterDefault> {
    ParameterDefault::of(seam, site).unwrap_or_else(|error| {
        invariant_errors.push(format!(
            "default of parameter '{}' of '{}': {error}",
            site.parameter, site.owner
        ));
        None
    })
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

/// Declare the module `def` `def`, its parameter defaults, and what its
/// body nests.
fn declare_function(
    seam: &Seam<'_>,
    def: &CheckedDef,
    checked: &CheckedProgram,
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
        body,
        ..
    } = def;
    let param_decls = params_or_record(
        seam,
        signature.parameters,
        &format!("function '{name}'"),
        invariant_errors,
    );
    let binders = EnclosingBinders::of(value_and_type_binders(&param_decls));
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
    let ret_ty = checked_or_record(
        seam,
        (signature.result).map(|ty| declared_ty(seam.ctx(), ty, effect.ref_result.clone())),
        &format!("return type of function '{name}'"),
        invariant_errors,
    );
    let error_ty = error_or_record(
        seam,
        &effect,
        &format!("function '{name}'"),
        invariant_errors,
    );
    let ref_argument = |index: usize| effect.ref_arguments.get(index).cloned().flatten();
    let defaults = regular
        .iter()
        .map(|p| {
            declare_default(
                seam,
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
    let param_types = regular
        .iter()
        .enumerate()
        .map(|(index, p)| {
            checked_or_record(
                seam,
                (signature.param(position(p)))
                    .map(|ty| declared_ty(seam.ctx(), *ty, ref_argument(index))),
                &format!("parameter '{}' of function '{name}'", p.name),
                invariant_errors,
            )
        })
        .collect();
    let mut collector = |index: usize, kind: &str| {
        checked_or_record(
            seam,
            signature.param(index).copied(),
            &format!("{kind} parameter of function '{name}'"),
            invariant_errors,
        )
    };
    let variadic = variadic_idx.map(|index| collector(index, "variadic"));
    let kw_variadic = kw_variadic_idx.map(|index| collector(index, "keyword variadic"));
    declarations.functions.push(FunctionDeclaration {
        lowered_name: lowered_name.clone(),
        param_names: regular.iter().map(|p| p.name.clone()).collect(),
        param_types,
        defaults,
        required: regular.iter().map(|p| p.default.is_none()).collect(),
        variadic,
        variadic_convention: variadic_idx.and_then(|i| params[i].convention),
        variadic_index: runtime_variadic_index(params, variadic_idx),
        kw_variadic,
        kw_variadic_convention: kw_variadic_idx.and_then(|i| params[i].convention),
        positional_only: regular_marker_index(params, *positional_only),
        keyword_only: effective_keyword_only_index(params, *keyword_only, variadic_idx),
        param_decls,
        has_receiver: false,
        receiver_convention: None,
        param_conventions: regular.iter().map(|p| p.convention).collect(),
        ret_ty,
        implicit_origins: effect.implicit_origins,
        returns_reference: effect.ref_result.is_some(),
        result_convention: ResultConvention::Direct,
        raises: effect.raises,
        error_ty,
        receiver_ty: None,
        receiver_ref: None,
        availability: Vec::new(),
        enclosing: None,
        region_binders: Vec::new(),
        inline: *inline,
        provenance: FunctionProvenance::Source,
    });
    declare_body(
        seam,
        (checked, lowered_name, body),
        &binders,
        declarations,
        invariant_errors,
    );
}

/// Declare the member `m` of the struct or trait `owner`, its parameter
/// defaults, and what its body nests.
fn declare_member<P: DeclaredParam>(
    seam: &Seam<'_>,
    (checked, owner): (&CheckedProgram, MemberOwner<'_>),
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
    let ret_ty = checked_or_record(
        seam,
        (signature.result).map(|ty| declared_ty(seam.ctx(), ty, effect.ref_result.clone())),
        &format!("return type of method '{source_mangled}'"),
        invariant_errors,
    );
    let error_ty = error_or_record(
        seam,
        &effect,
        &format!("method '{source_mangled}'"),
        invariant_errors,
    );
    let ref_argument = |index: usize| effect.ref_arguments.get(index).cloned().flatten();
    let method_params = format!("method '{source_mangled}'");
    let own = params_or_record(seam, signature.parameters, &method_params, invariant_errors);
    let owner_binders = or_record(
        owner.binders(seam, checked),
        &method_params,
        invariant_errors,
    );
    let binders = EnclosingBinders::of(
        value_and_type_binders(&owner_binders).chain(value_and_type_binders(&own)),
    );
    let mut param_decls = own;
    if mojito_symbol::symbol::is_initializer_member(m.name) {
        // A constructor's compile-time interface is the struct's
        // parameter list, a copy or move constructor's too, as each is
        // an `__init__` overload upstream: an explicit
        // `Array[Int, 3](fill=7)` call supplies the struct arguments,
        // and the VM reifies the constructed value's `value_params` in
        // this declaration order.
        let struct_decls = params_or_record(
            seam,
            checked.generic_parameters_at(&GenericSite::Struct {
                module: owner.module().cloned(),
                declaration: name.to_string(),
            }),
            &format!("struct '{name}'"),
            invariant_errors,
        );
        param_decls = struct_decls.into_iter().chain(param_decls).collect();
    }
    let defaults = regular
        .iter()
        .map(|param| {
            let position = position(param);
            declare_default(
                seam,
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
    let self_type = owner
        .self_type(seam.ctx(), &owner_binders)
        .and_then(|self_type| seam.ty(self_type))
        .unwrap_or_else(|error| {
            invariant_errors.push(format!("`Self` of method '{source_mangled}': {error}"));
            Ty::none()
        });
    let receiver = signature.receiver.map(|receiver| {
        checked_or_record(
            seam,
            Some(receiver),
            &format!("receiver of method '{source_mangled}'"),
            invariant_errors,
        )
    });
    let ret_ty = if out_self {
        receiver.clone().unwrap_or_else(|| self_type.clone())
    } else {
        ret_ty
    };
    let has_receiver = m.has_self && !out_self;
    let receiver_ref = has_receiver
        .then(|| ref_argument(0))
        .flatten()
        .map(|reference| seam.reference_record(&reference))
        .transpose()
        .unwrap_or_else(|error| {
            invariant_errors.push(format!("receiver of method '{source_mangled}': {error}"));
            None
        });
    let param_types = regular
        .iter()
        .enumerate()
        .map(|(index, param)| {
            let reference = ref_argument(usize::from(m.has_self) + index);
            checked_or_record(
                seam,
                (signature.param(position(param)))
                    .map(|ty| declared_ty(seam.ctx(), *ty, reference)),
                &format!("parameter '{}' of method '{source_mangled}'", param.name()),
                invariant_errors,
            )
        })
        .collect();
    let mut collector = |index: usize, kind: &str| {
        checked_or_record(
            seam,
            signature.param(index).copied(),
            &format!("{kind} parameter of method '{source_mangled}'"),
            invariant_errors,
        )
    };
    let variadic = variadic_idx.map(|index| collector(index, "variadic"));
    let kw_variadic = kw_variadic_idx.map(|index| collector(index, "keyword variadic"));
    declarations.functions.push(FunctionDeclaration {
        lowered_name: m.lowered.to_string(),
        param_names: regular
            .iter()
            .map(|param| param.name().to_string())
            .collect(),
        param_types,
        defaults,
        required: regular.iter().map(|param| !param.has_default()).collect(),
        variadic,
        variadic_convention: variadic_idx.and_then(|index| m.params[index].convention()),
        variadic_index: runtime_variadic_index(m.params, variadic_idx),
        kw_variadic,
        kw_variadic_convention: kw_variadic_idx.and_then(|index| m.params[index].convention()),
        positional_only: regular_marker_index(m.params, m.positional_only),
        keyword_only: effective_keyword_only_index(m.params, m.keyword_only, variadic_idx),
        param_decls,
        has_receiver,
        receiver_convention: m.self_convention.filter(|_| has_receiver),
        param_conventions: regular.iter().map(|param| P::convention(param)).collect(),
        ret_ty,
        implicit_origins: effect.implicit_origins,
        returns_reference: effect.ref_result.is_some(),
        result_convention: ResultConvention::slot_if(byref_result),
        raises: effect.raises,
        error_ty,
        receiver_ty: receiver.filter(|receiver| has_receiver && *receiver != self_type),
        receiver_ref,
        availability: effect.availability.clone(),
        enclosing: None,
        region_binders: Vec::new(),
        inline: m.inline,
        provenance: FunctionProvenance::Source,
    });
    declare_body(
        seam,
        (checked, m.lowered, m.statements),
        &binders,
        declarations,
        invariant_errors,
    );
}

/// Declare the parameter defaults of `m`, the bodiless `index`-th method of
/// the trait `name`, onto its requirement's declaration
/// ([`mojito_dialect::declaration::TraitRequirement::defaults`]), as
/// upstream's requirement function type carries each default attribute: a
/// literal or a conversion of one as its constant, any other default as
/// the lifted `$default$Trait.method$param` function over the binders it
/// reads ([`requirement_binders`]), which a call through the bound leaving
/// the slot out applies.
fn declare_requirement_defaults(
    seam: &Seam<'_>,
    (checked, name, index): (&CheckedProgram, &str, usize),
    m: &CheckedTraitMethod,
    declarations: &mut Declarations,
    invariant_errors: &mut Vec<String>,
) {
    let binders = or_record(
        requirement_binders(seam, name, m),
        &format!("requirement '{name}.{}'", m.name),
        invariant_errors,
    );
    let regular: Vec<(usize, &CheckedFnParam)> = m
        .params
        .iter()
        .enumerate()
        .filter(|(_, param)| {
            param.kind == ParamKind::Regular
                && !matches!(param.convention, Some(ArgConvention::Out))
        })
        .collect();
    let ctx = seam.ctx();
    let self_type = seam.asked(&TraitDeclaration::self_type(name));
    let defaults: Vec<Option<CheckedConst>> = regular
        .iter()
        .map(|(position, param)| {
            let ty = m
                .signature
                .default_param(*position)
                .map(|ty| AstType(replace_abstract_self(ctx, ty.0, self_type.0)));
            declare_default(
                seam,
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
    let Some(declaration) = declarations
        .traits
        .iter_mut()
        .find(|declaration| declaration.name == name)
    else {
        return;
    };
    let requirement = declaration
        .requirements
        .get_mut(index)
        .filter(|requirement| {
            requirement.name == m.name
                && requirement
                    .param_names
                    .iter()
                    .eq(regular.iter().map(|(_, param)| &param.name))
        });
    match requirement {
        Some(requirement) => requirement.defaults = defaults,
        None => invariant_errors.push(format!(
            "trait '{name}' declares no requirement '{}' at method {index} for its defaults",
            m.name
        )),
    }
}

/// The declaration of the struct the statement node `root` declares, if
/// it declares one.
fn struct_declaration(
    seam: &Seam<'_>,
    checked: &CheckedProgram,
    root: CheckedStmtId,
    invariant_errors: &mut Vec<String>,
) -> Option<StructDeclaration> {
    let s = checked.tables().statement(root)?;
    let CheckedStmtOp::Struct(declaration) = &s.op else {
        return None;
    };
    let CheckedStruct {
        name,
        fields,
        transparent_wrapper,
        ..
    } = &**declaration;
    let conformances = checked.conformances();
    Some(StructDeclaration {
        name: name.clone(),
        module: checked
            .struct_modules()
            .get(name)
            .cloned()
            .unwrap_or_default(),
        fields: fields
            .iter()
            .map(|field| {
                (
                    field.name.clone(),
                    checked_or_record(
                        seam,
                        field.ty,
                        &format!("field '{}' of struct '{name}'", field.name),
                        invariant_errors,
                    ),
                )
            })
            .collect(),
        param_decls: params_or_record(
            seam,
            checked.generic_parameters_at(&GenericSite::Struct {
                module: s.module.clone(),
                declaration: name.clone(),
            }),
            &format!("struct '{name}'"),
            invariant_errors,
        ),
        explicit_destructors: checked
            .struct_destructors()
            .get(name)
            .cloned()
            .unwrap_or_default(),
        provided_defaults: checked
            .provided_defaults()
            .get(name)
            .cloned()
            .unwrap_or_default(),
        explicit_destroy: checked
            .explicit_destroy_types()
            .get(name)
            .map(ExplicitDestroyObligation::of),
        conformances: conformances.structs.get(name).cloned().unwrap_or_default(),
        declared: conformances.declared.get(name).cloned().unwrap_or_default(),
        register_passable: false,
        transparent_wrapper: *transparent_wrapper,
        associated_types: conformances
            .associated
            .get(name)
            .into_iter()
            .flatten()
            .map(|(member, ty)| {
                let description = format!("`{member}` of struct '{name}'");
                let ty = checked_or_record(seam, Some(*ty), &description, invariant_errors);
                (member.clone(), ty)
            })
            .collect(),
        parameterized_associated_types: conformances
            .parameterized_associated
            .get(name)
            .cloned()
            .unwrap_or_default(),
        associated_values: conformances
            .associated_values
            .get(name)
            .cloned()
            .unwrap_or_default(),
        parameterized_associated_values: conformances
            .parameterized_values
            .get(name)
            .cloned()
            .unwrap_or_default(),
        members: Vec::new(),
        witness_tables: conformances
            .witness_tables
            .get(name)
            .cloned()
            .unwrap_or_default(),
    })
}

/// The declaration of each type a function inflated to where the program
/// binds a `def(...)` bound with it ([`ImplicitOp::Inflate`]), as upstream
/// declares `inflated$<signature>`: one value parameter naming the callee,
/// which is its `__call__` witness, no field, no member, and trivial
/// lifecycles. Every signature recorded under one name is equal up to its
/// own binders (`mojito_symbol::symbol::inflated_function_name`), so any
/// one of them declares it.
fn inflated_function_declarations(
    seam: &Seam<'_>,
    checked: &CheckedProgram,
    invariant_errors: &mut Vec<String>,
) -> Vec<StructDeclaration> {
    let signatures: BTreeMap<String, AstType> = checked
        .expressions()
        .iter()
        .filter_map(|expression| match &expression.op {
            CheckedOp::Implicit {
                op: ImplicitOp::Inflate { ty, signature },
                ..
            } => {
                let inflated = ty.non_simd_struct(seam.ctx())?;
                Some((inflated.symbol.clone(), *signature))
            }
            _ => None,
        })
        .collect();
    let holds = |trait_name: &str| StructConformance {
        trait_name: trait_name.to_string(),
        conditions: vec![GenericConstraint::Bool(true)],
    };
    signatures
        .into_iter()
        .map(|(name, signature)| StructDeclaration {
            param_decls: vec![ParamDecl::Value {
                id: mojito_types::param_expr::ParamId::new(&name, 0),
                name: mojito_symbol::symbol::INFLATED_CALLEE.to_string(),
                ty: checked_or_record(
                    seam,
                    Some(signature),
                    &format!("the signature of '{name}'"),
                    invariant_errors,
                ),
                default: None,
                callable_default: None,
                infer_only: false,
                keyword_only: false,
                variadic: false,
                constraints: Vec::new(),
            }],
            name,
            module: String::new(),
            fields: Vec::new(),
            explicit_destructors: HashMap::new(),
            provided_defaults: Vec::new(),
            explicit_destroy: None,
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
            register_passable: true,
            transparent_wrapper: false,
            associated_types: Vec::new(),
            parameterized_associated_types: Vec::new(),
            associated_values: Vec::new(),
            parameterized_associated_values: Vec::new(),
            members: Vec::new(),
            witness_tables: Vec::new(),
        })
        .collect()
}

/// Give each trait default wrapper's declaration its member's parameter
/// defaults, as upstream's wrapper takes its trait function's signature
/// (`getTraitFunctionSignature`): the member's declaration holds each
/// default once, for every conformer. An evaluated default is applied to
/// the wrapper's instantiation of the member, which its forwarding call
/// records, so the default's function binds its binders from the wrapper's.
fn adopt_member_defaults(
    seam: &Seam<'_>,
    checked: &CheckedProgram,
    declarations: &mut Declarations,
    invariant_errors: &mut Vec<String>,
) {
    for (index, wrapper) in checked.default_wrappers().iter().enumerate() {
        match member_defaults(seam, checked, declarations, wrapper, index) {
            Ok((defaults, required)) => {
                if let Some(declaration) = declarations
                    .functions
                    .iter_mut()
                    .find(|declaration| declaration.lowered_name == wrapper.lowered_name)
                {
                    declaration.defaults = defaults;
                    declaration.required = required;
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
/// declaration, its trait's method over the same parameters. The member's
/// instantiation is its forwarding call node's callee application, the
/// call wrapper `index`'s first checked statement makes.
fn member_defaults(
    seam: &Seam<'_>,
    checked: &CheckedProgram,
    declarations: &Declarations,
    wrapper: &mojito_checked::checked::CheckedDefaultWrapper,
    index: usize,
) -> Result<(Vec<Option<CheckedConst>>, Vec<bool>), String> {
    let own = declarations
        .function(&wrapper.lowered_name)
        .ok_or("its declaration was not declared")?;
    let member = declarations
        .function(&wrapper.member)
        .ok_or("the member's declaration is not reached")?;
    if !member.has_receiver && !returns_out_self(&wrapper.member, member) {
        return Err("the member takes no receiver".into());
    }
    if member.param_names != own.param_names {
        return Err(format!(
            "parameters {:?} differ from the member's {:?}",
            own.param_names, member.param_names
        ));
    }
    let tables = checked.tables();
    let call = tables
        .wrapper_roots(index)
        .first()
        .and_then(|&root| tables.statement(root))
        .and_then(|statement| match statement.op {
            CheckedStmtOp::Return(Some(call)) | CheckedStmtOp::Expr(call) => {
                tables.expression(call)
            }
            _ => None,
        })
        .ok_or("its body is not one forwarding call")?;
    let instantiation = call
        .op
        .callee()
        .and_then(|callee| callee.instantiated_args.as_deref())
        .unwrap_or_default();
    let instantiation = seam.arguments(instantiation)?;
    // The trait's `_Self` is the wrapper's struct, whose `Self` its
    // receiver is.
    let trait_self = mojito_symbol::symbol::split_method_symbol(&wrapper.member)
        .map(|(trait_name, _)| TraitDeclaration::self_binder(trait_name));
    let wrapper_self = TyArg::Ty(StructDeclaration::self_type(
        &wrapper.declaration,
        declarations
            .structure(&wrapper.declaration)
            .map_or(&[][..], |structure| &structure.param_decls),
    ));
    let defaults = member
        .defaults
        .iter()
        .map(|default| match default {
            Some(CheckedConst::Evaluate {
                function,
                arguments,
            }) if arguments.is_empty() => {
                let binders = declarations
                    .function(function)
                    .map_or_default(|thunk| thunk.application_view());
                let arguments = binders
                    .iter()
                    .map(|binder| {
                        if trait_self
                            .as_ref()
                            .is_some_and(|decl| decl.id() == binder.id())
                        {
                            return Ok(wrapper_self.clone());
                        }
                        member
                            .param_decls
                            .iter()
                            .position(|own| own.id() == binder.id())
                            .and_then(|position| instantiation.get(position).cloned())
                            .ok_or_else(|| {
                                format!(
                                    "the call binds no argument for `{}` of `{function}`",
                                    binder.name()
                                )
                            })
                    })
                    .collect::<Result<_, _>>()?;
                Ok(Some(CheckedConst::Evaluate {
                    function: function.clone(),
                    arguments,
                }))
            }
            default => Ok(default.clone()),
        })
        .collect::<Result<_, String>>()?;
    Ok((defaults, member.required.clone()))
}

/// Record in each struct declaration's member table the lifecycle members
/// it declares: the functions declared `{struct}.{member}`.
fn record_lifecycle_members(declarations: &mut Declarations) {
    let declared: HashSet<&str> = declarations
        .functions
        .iter()
        .map(|declaration| declaration.lowered_name.as_str())
        .collect();
    let mut found = Vec::new();
    for (position, declaration) in declarations.structs.iter().enumerate() {
        for member in LIFECYCLE_MEMBERS {
            let symbol = format!("{}.{member}", declaration.name);
            if declared.contains(symbol.as_str()) {
                found.push((position, member, symbol));
            }
        }
    }
    for (position, member, symbol) in found {
        declarations.structs[position].record_member(member, &symbol);
    }
}

/// A parameter's default as a constant: a folded literal, or a `Construct`
/// when the checker recorded an `@implicit` conversion at the default's
/// node (so the omitted-arg slot materializes by running the converting
/// constructor, e.g. a `None` default for `Optional[T]`). Any other
/// default is `None` here; it is lifted to a function
/// ([`ParameterDefault::Evaluated`]).
fn default_constant(
    seam: &Seam<'_>,
    checked: &CheckedProgram,
    default: CheckedNodeId,
) -> Result<Option<CheckedConst>, String> {
    let Some(expression) = checked.expression(default) else {
        return Ok(None);
    };
    // An index normalization of the default is a construction through its
    // `__mlir_index__`, as a converting constructor's is.
    Ok(match &expression.op {
        CheckedOp::Implicit {
            op: ImplicitOp::IndexOf { method },
            operand,
        } => literal_node(checked.tables(), *operand).map(|arg| CheckedConst::Construct {
            target: SymbolRef::new(method.as_str()),
            arg: Box::new(arg),
            parameter: None,
            instantiated_args: Vec::new(),
        }),
        CheckedOp::Implicit {
            op: ImplicitOp::Construct(conversion),
            operand,
        } => literal_node(checked.tables(), *operand)
            .map(|arg| {
                Ok::<_, String>(CheckedConst::Construct {
                    target: conversion.constructor.clone(),
                    arg: Box::new(arg),
                    parameter: conversion
                        .source_literal
                        .map(|literal| seam.ty(literal))
                        .transpose()?,
                    instantiated_args: seam.arguments(&conversion.instantiated_args)?,
                })
            })
            .transpose()?,
        _ => literal_node(checked.tables(), default),
    })
}

/// [`CheckedConst::from_expr`] over the node `id` of `tables`, through the uses
/// that take its value where it lies ([`CheckedTables::held`]).
fn literal_node(tables: &CheckedTables, id: CheckedNodeId) -> Option<CheckedConst> {
    match &tables.expression(tables.held(id))?.op {
        CheckedOp::Int(value) => Some(CheckedConst::Int(value.clone())),
        CheckedOp::Float(value) => Some(CheckedConst::Float(value.clone())),
        CheckedOp::Bool(value) => Some(CheckedConst::Bool(*value)),
        CheckedOp::Str(value) => Some(CheckedConst::String(value.clone())),
        CheckedOp::None => Some(CheckedConst::None),
        CheckedOp::Prefix(PrefixOp::Neg, inner, ..) => match literal_node(tables, *inner)? {
            CheckedConst::Int(value) => Some(CheckedConst::Int(value.neg())),
            CheckedConst::Float(value) => Some(CheckedConst::Float(value.neg())),
            _ => None,
        },
        CheckedOp::Prefix(PrefixOp::Pos, inner, ..) => match literal_node(tables, *inner)? {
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
        let body_ty = |kind| {
            body_parameter_ty(ctx, &Param(kind), int, CollectorDecls::default())
                .expect("the parameter has a type")
        };
        let applied = |ty: AstType| {
            let applied = ty.non_pointer_struct(ctx).expect("an aggregate's struct");
            (applied.symbol.as_str().to_string(), applied.args.clone())
        };
        let list = Seam::new(ctx)
            .handle(&variadic_collector_type(
                CollectorDecls::default(),
                Ty::int(),
                None,
            ))
            .expect("the dialects hold the list");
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
