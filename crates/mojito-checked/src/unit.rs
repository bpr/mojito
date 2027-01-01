//! Lowering units: the pieces of a checked program that lower on their own.
//!
//! A unit is one declaration's checked syntax: a module `def`, one method a
//! struct spells, the wrapper of a trait default a struct inherits, a
//! trait's method as its trait's member, or a module `comptime` constant
//! whose applications are lifted. It lowers to one function (none for a
//! constant or a requirement) and every function lifted from it.

use crate::ast_type::{AstType, TableParams};
use crate::checked::{
    AnnotationSite, CheckedDefaultWrapper, CheckedExpr, CheckedNodeId, CheckedProgram, CheckedStmt,
    CheckedStmtId, CheckedStmtOp, CheckedStruct, CheckedTables, ConformanceFacts,
    DeclarationEffect, DeclarationSites, GenericSite, StructShell, WalkResult, Walked,
};
use crate::package::{ProgramConstants, ProgramOverloads};
use mojito_common::owner::encoding_packaged_owners;
use mojito_common::token::SyntaxId;
use mojito_dialect::declaration::{ExplicitDestroyObligation, TraitDeclaration};
use mojito_dialect::kgen::param_list::ParamList;
use mojito_dialect::kgen::pog::always;
use mojito_dialect::lit::application::application;
use mojito_dialect::package_declarations::LibraryRoot;
use pliron::context::Context;
use std::collections::HashMap;
use std::sync::Arc;

/// Whether a struct gets the synthesized fieldwise `__init__`.
///
/// It does when declared `@fieldwise_init` (`fieldwise_init`) and none of its
/// `methods` is an `__init__` of its own
/// ([`ProgramDeclarations::synthesizes_fieldwise_constructor`]). The check lists
/// that constructor for a compile-time construction by the same rule the
/// emitter lowers it by.
pub fn synthesizes_fieldwise_constructor<'m>(
    fieldwise_init: bool,
    mut methods: impl Iterator<Item = &'m str>,
) -> bool {
    fieldwise_init && !methods.any(|method| method == "__init__")
}

/// What the emission of one body reads of the check: the tables its nodes
/// lie in, the types of the declarations those nodes name, and the overload
/// sets.
///
/// Each is answered by a node, a declaration's site, or a name. The
/// program's units, conformances, and declaration tables are its
/// [`CheckedProgram`]'s, which gives a body ([`CheckedProgram::body`]).
#[derive(Debug, Clone, Copy)]
pub struct CheckedBody<'a> {
    tables: &'a Arc<CheckedTables>,
    checked_types: &'a HashMap<AnnotationSite, AstType>,
    generic_parameters: &'a HashMap<GenericSite, AstType>,
    overloads: &'a ProgramOverloads,
}

impl<'a> CheckedBody<'a> {
    /// The body whose nodes lie in `tables`, over the types of the check's
    /// declaration sites and its overload sets.
    pub const fn new(
        tables: &'a Arc<CheckedTables>,
        checked_types: &'a HashMap<AnnotationSite, AstType>,
        generic_parameters: &'a HashMap<GenericSite, AstType>,
        overloads: &'a ProgramOverloads,
    ) -> Self {
        Self {
            tables,
            checked_types,
            generic_parameters,
            overloads,
        }
    }

    /// The body with its nodes read from `tables`, as they stood at another
    /// point of its check.
    #[must_use]
    pub const fn over(self, tables: &'a Arc<CheckedTables>) -> Self {
        Self { tables, ..self }
    }

    /// The tables the body's nodes lie in.
    pub const fn tables(&self) -> &'a Arc<CheckedTables> {
        self.tables
    }

    pub fn expression(&self, id: CheckedNodeId) -> Option<&'a CheckedExpr> {
        self.tables.expression(id)
    }

    /// The function type of the `def` whose statement node is `statement`.
    pub fn function_type(&self, statement: &CheckedStmt) -> Option<AstType> {
        let site = AnnotationSite::of_function(statement);
        self.checked_types.get(&site).copied()
    }

    /// The parameter list the declaration at `site` declares, as a
    /// declaration table holds one ([`TableParams::handle`]).
    pub fn generic_parameters_at(&self, site: &GenericSite) -> Option<AstType> {
        self.generic_parameters.get(site).copied()
    }

    /// The overload sets of every declaration the check knew, which tell a
    /// function's name read as a value from an unbound name.
    pub const fn overloads(&self) -> &'a ProgramOverloads {
        self.overloads
    }
}

/// One lowering unit of a checked program, borrowed from it: the nodes of
/// one declaration, as upstream's unit is an op.
#[derive(Debug, Clone, Copy)]
pub enum LoweringUnit<'a> {
    /// A module `def`, and its statement node.
    Function { root: CheckedStmtId },
    /// The method at `index` among the members of the struct whose
    /// statement node is `root`; `member` is the method's position among
    /// its node's methods.
    Method {
        index: usize,
        root: CheckedStmtId,
        member: usize,
    },
    /// The wrapper of a trait default the struct whose statement node is
    /// `root` inherits, at `index` among the program's default wrappers.
    Wrapper {
        root: CheckedStmtId,
        wrapper: &'a CheckedDefaultWrapper,
        index: usize,
    },
    /// The method at `index` among the methods of the trait whose
    /// statement node is `root`, its trait's member: a default's body, or
    /// a requirement's parameter defaults; `member` is the method's
    /// position among its node's methods.
    TraitMember {
        index: usize,
        root: CheckedStmtId,
        member: usize,
    },
    /// A module `comptime` constant, and its statement node.
    Constant { root: CheckedStmtId },
    /// The destructor the compiler synthesizes for the struct whose
    /// statement node is `root`, which declares none over fields whose
    /// destruction may run code ([`ProgramDeclarations::synthesizes_destructor`]).
    Destructor { root: CheckedStmtId },
    /// The fieldwise `__init__` the compiler synthesizes for the
    /// `@fieldwise_init` struct whose statement node is `root`
    /// ([`ProgramDeclarations::synthesizes_fieldwise_constructor`]).
    FieldwiseConstructor { root: CheckedStmtId },
    /// The copy constructor the compiler synthesizes for the struct whose
    /// statement node is `root`, which declares none over fields whose
    /// copy may run code ([`ProgramDeclarations::synthesizes_copy_constructor`]).
    CopyConstructor { root: CheckedStmtId },
    /// The move constructor the compiler synthesizes for the struct whose
    /// statement node is `root`, which declares none over fields whose
    /// move may run code ([`ProgramDeclarations::synthesizes_move_constructor`]).
    MoveConstructor { root: CheckedStmtId },
}

impl LoweringUnit<'_> {
    /// What names the unit among its program's.
    pub const fn id(&self) -> UnitId {
        let (root, part) = match self {
            Self::Function { root } | Self::Constant { root } => (*root, UnitPart::Whole),
            Self::Method { root, index, .. } | Self::TraitMember { root, index, .. } => {
                (*root, UnitPart::Member(*index))
            }
            // A wrapper is one of the program's list, whatever its struct.
            Self::Wrapper { index, .. } => (CheckedStmtId(0), UnitPart::Wrapper(*index)),
            Self::Destructor { root } => (*root, UnitPart::Destructor),
            Self::FieldwiseConstructor { root } => (*root, UnitPart::FieldwiseConstructor),
            Self::CopyConstructor { root } => (*root, UnitPart::CopyConstructor),
            Self::MoveConstructor { root } => (*root, UnitPart::MoveConstructor),
        };
        UnitId { root, part }
    }

    /// The module and name of the struct the unit is a member of, and its
    /// position among the struct's members, read from its node in
    /// `tables`.
    fn structure<'t>(
        &self,
        tables: &'t CheckedTables,
    ) -> Option<(&'t Option<String>, &'t str, usize)> {
        let (root, member) = match self {
            Self::Method { root, index, .. } => (root, *index),
            Self::Wrapper { root, wrapper, .. } => (root, wrapper.method_index),
            Self::TraitMember { root, index, .. } => (root, *index),
            _ => return None,
        };
        let node = tables.statement(*root)?;
        let name = match &node.op {
            CheckedStmtOp::Struct(declaration) => &declaration.name,
            CheckedStmtOp::Trait(declaration) => &declaration.name,
            _ => return None,
        };
        Some((&node.module, name, member))
    }
}

/// What names a lowering unit among its program's
/// ([`LoweringUnit::id`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UnitId {
    root: CheckedStmtId,
    part: UnitPart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum UnitPart {
    Whole,
    Member(usize),
    Wrapper(usize),
    Destructor,
    FieldwiseConstructor,
    CopyConstructor,
    MoveConstructor,
}

/// The struct or trait whose member a unit's body is.
///
/// Upstream's emitter enters a member's body from its owner's
/// declaration, which gives the compile-time parameters enclosing the
/// member and the type its `self` names.
#[derive(Debug, Clone, Copy)]
pub enum MemberOwner<'a> {
    Struct {
        module: Option<&'a String>,
        name: &'a str,
    },
    /// A trait, whose one binder `_Self`
    /// ([`TraitDeclaration::self_binder`]) encloses its members.
    Trait {
        module: Option<&'a String>,
        name: &'a str,
    },
}

impl<'a> MemberOwner<'a> {
    /// The owner's name.
    pub const fn name(&self) -> &'a str {
        match self {
            Self::Struct { name, .. } | Self::Trait { name, .. } => name,
        }
    }

    /// The module declaring the owner.
    pub const fn module(&self) -> Option<&'a String> {
        match self {
            Self::Struct { module, .. } | Self::Trait { module, .. } => *module,
        }
    }

    /// Whether the owner is a trait.
    pub const fn is_trait(&self) -> bool {
        matches!(self, Self::Trait { .. })
    }

    /// The compile-time parameters enclosing its members: a struct's
    /// declared ones, a trait's `_Self`.
    pub fn binders(&self, ctx: &Context, checked: CheckedBody<'_>) -> ParamList {
        match self {
            Self::Trait { name, .. } => TraitDeclaration::self_list(ctx, name),
            Self::Struct { module, name } => {
                let declared = checked.generic_parameters_at(&GenericSite::Struct {
                    module: module.cloned(),
                    declaration: (*name).to_string(),
                });
                TableParams::of_recorded(ctx, declared).list(ctx)
            }
        }
    }

    /// The type a member's `self` names when its signature records none:
    /// a struct's applied to `binders`, its [`Self::binders`], and a trait's
    /// `_Self` parameter's own type.
    pub fn self_type(&self, ctx: &Context, binders: &ParamList) -> AstType {
        match self {
            Self::Trait { name, .. } => AstType(TraitDeclaration::self_handle(ctx, name)),
            Self::Struct { name, .. } => {
                let own = binders.params(ctx).own_arguments(ctx);
                AstType(application(ctx, name, own))
            }
        }
    }
}

impl CheckedTables {
    /// The units of the bodies the module's statement `root` declares: a
    /// `def`'s, a constant's, each of a struct's methods and then its
    /// `wrappers`, and each trait method's that has a body or a default.
    fn statement_bodies<'w>(
        &self,
        root: CheckedStmtId,
        wrappers: &'w [CheckedDefaultWrapper],
    ) -> Vec<LoweringUnit<'w>> {
        let Some(node) = self.statement(root) else {
            return Vec::new();
        };
        match &node.op {
            CheckedStmtOp::Def(def) if !def.unavailable => vec![LoweringUnit::Function { root }],
            CheckedStmtOp::Struct(declaration) => {
                let methods = (0..declaration.methods.len()).map(|index| LoweringUnit::Method {
                    index,
                    root,
                    member: index,
                });
                let inherited = (wrappers.iter().enumerate()).filter(|(_, wrapper)| {
                    let owner = (&wrapper.declaration, &wrapper.module);
                    owner == (&declaration.name, &node.module)
                });
                let inherited = inherited.map(|(index, wrapper)| LoweringUnit::Wrapper {
                    root,
                    wrapper,
                    index,
                });
                methods.chain(inherited).collect()
            }
            CheckedStmtOp::Trait(declaration) => (declaration.methods.iter().enumerate())
                .filter(|(_, method)| {
                    method.default.is_some()
                        || method.params.iter().any(|param| param.default.is_some())
                })
                .map(|(index, _)| LoweringUnit::TraitMember {
                    index,
                    root,
                    member: index,
                })
                .collect(),
            CheckedStmtOp::Comptime { .. } => vec![LoweringUnit::Constant { root }],
            _ => Vec::new(),
        }
    }

    /// The statement nodes of the module initializer: the top-level
    /// statements but the declarations.
    pub fn module_initializer(&self) -> Vec<CheckedStmtId> {
        self.initializer_among(self.roots().iter().copied())
    }

    /// The statement nodes among `roots` that belong to the module
    /// initializer.
    pub(crate) fn initializer_among(
        &self,
        roots: impl Iterator<Item = CheckedStmtId>,
    ) -> Vec<CheckedStmtId> {
        roots
            .filter(|root| {
                self.statement(*root).is_some_and(|statement| {
                    !matches!(
                        statement.op,
                        CheckedStmtOp::Def(_)
                            | CheckedStmtOp::Struct(_)
                            | CheckedStmtOp::Trait(_)
                            | CheckedStmtOp::Comptime { .. }
                    )
                })
            })
            .collect()
    }
}

/// What a program's signatures are declared from: its declarations' nodes,
/// each of whose bodies may still be empty, and the tables beside them.
///
/// The check lends one before its first body's check, and a
/// [`CheckedProgram`] lends its own ([`CheckedProgram::declarations`]).
#[derive(Debug, Clone, Copy)]
pub struct ProgramDeclarations<'a> {
    pub body: CheckedBody<'a>,
    /// The root statement nodes sealed so far, in module order.
    pub roots: &'a [CheckedStmtId],
    pub conformances: &'a ConformanceFacts,
    pub explicit_destroy_types: &'a HashMap<String, ExplicitDestroyObligation>,
    pub struct_destructors: &'a HashMap<String, HashMap<String, bool>>,
    pub provided_defaults: &'a HashMap<String, Vec<(String, usize)>>,
    pub struct_modules: &'a HashMap<String, String>,
    pub default_wrappers: &'a [CheckedDefaultWrapper],
}

impl<'a> ProgramDeclarations<'a> {
    /// Whether the compiler synthesizes `declaration`'s fieldwise
    /// `__init__`, as upstream's `StructEmitter::synthesizeFieldwiseInit`
    /// declares one for every `@fieldwise_init` struct: one parameter per
    /// field, named after it, with the convention the check recorded
    /// ([`crate::checked::CheckedField::fieldwise_convention`]), storing
    /// each argument into its field. A struct that also
    /// declares an `__init__` gets none.
    pub fn synthesizes_fieldwise_constructor(&self, declaration: &CheckedStruct) -> bool {
        synthesizes_fieldwise_constructor(
            declaration.fieldwise_init,
            declaration
                .methods
                .iter()
                .map(|method| method.registered.as_str()),
        )
    }

    /// Whether the compiler synthesizes `declaration`'s destructor, as
    /// upstream synthesizes a `__del__` for every struct that declares
    /// none: the struct declares no `__deinit__`, and its synthesized
    /// `IsTriviallyDeinitable` conformance is not unconditional, so
    /// destroying a value of it may run a field's destructor. A struct
    /// whose every field's destruction runs no code gets none, as nothing
    /// would call it.
    pub fn synthesizes_destructor(&self, ctx: &Context, declaration: &CheckedStruct) -> bool {
        self.synthesizes_lifecycle_member(ctx, declaration, "__deinit__", "Deinitable")
    }

    /// Whether the compiler synthesizes `declaration`'s copy constructor,
    /// as upstream synthesizes a fieldwise `__copyinit__` for every
    /// `Copyable` struct that declares none: the struct declares no
    /// `__copyinit__`, may conform to `Copyable`, and its synthesized
    /// `IsTriviallyCopyable` conformance is not unconditional, so copying
    /// a value of it may run a field's copy constructor. A struct whose
    /// every field copies without running code gets none: its copy is the
    /// value itself.
    pub fn synthesizes_copy_constructor(&self, ctx: &Context, declaration: &CheckedStruct) -> bool {
        self.synthesizes_lifecycle_member(ctx, declaration, "__copyinit__", "Copyable")
    }

    /// Whether the compiler synthesizes `declaration`'s move constructor,
    /// as upstream synthesizes a fieldwise `__moveinit__` for every
    /// `Movable` struct that declares none: the struct declares no
    /// `__moveinit__`, may conform to `Movable`, and its synthesized
    /// `IsTriviallyMovable` conformance is not unconditional, so moving a
    /// value of it may run a field's move constructor.
    pub fn synthesizes_move_constructor(&self, ctx: &Context, declaration: &CheckedStruct) -> bool {
        self.synthesizes_lifecycle_member(ctx, declaration, "__moveinit__", "Movable")
    }

    /// Whether the compiler synthesizes the lifecycle member `member` of
    /// `declaration`: the struct declares none, its `capability`
    /// conformance is possible (a struct that can never be copied gets no
    /// copy constructor), and its `IsTrivially{capability}` conformance is
    /// not unconditional, so the member may run a field's.
    fn synthesizes_lifecycle_member(
        &self,
        ctx: &Context,
        declaration: &CheckedStruct,
        member: &str,
        capability: &str,
    ) -> bool {
        if declaration
            .methods
            .iter()
            .any(|method| method.registered == member)
        {
            return false;
        }
        let Some(rows) = self.conformances.structs.get(&declaration.name) else {
            return false;
        };
        let row = |trait_name: &str| {
            rows.iter()
                .find(|row| row.trait_name == trait_name)
                .map(|row| row.conditions.as_slice())
        };
        row(capability).is_some_and(|conditions| !conditions.is_empty())
            && row(&format!("IsTrivially{capability}"))
                .is_some_and(|conditions| conditions != [always(ctx)])
    }

    /// Every lowering unit of the program, in the order it lowers them: its
    /// statements' declarations in order, each struct's methods before its
    /// wrappers and its synthesized fieldwise constructor, copy
    /// constructor, move constructor, and destructor, and every module
    /// constant last. The program's types are nodes of `ctx`.
    pub fn lowering_units(&self, ctx: &Context) -> Vec<LoweringUnit<'a>> {
        let mut units = Vec::new();
        let mut constants = Vec::new();
        for root in self.roots {
            let root = *root;
            let bodies = self
                .body
                .tables()
                .statement_bodies(root, self.default_wrappers);
            match self.body.tables().statement(root).map(|node| &node.op) {
                Some(CheckedStmtOp::Comptime { .. }) => constants.extend(bodies),
                Some(CheckedStmtOp::Struct(declaration)) => {
                    units.extend(bodies);
                    let synthesized = [
                        (
                            self.synthesizes_fieldwise_constructor(declaration),
                            LoweringUnit::FieldwiseConstructor { root },
                        ),
                        (
                            self.synthesizes_copy_constructor(ctx, declaration),
                            LoweringUnit::CopyConstructor { root },
                        ),
                        (
                            self.synthesizes_move_constructor(ctx, declaration),
                            LoweringUnit::MoveConstructor { root },
                        ),
                        (
                            self.synthesizes_destructor(ctx, declaration),
                            LoweringUnit::Destructor { root },
                        ),
                    ];
                    units.extend(
                        (synthesized.into_iter()).filter_map(|(is, unit)| is.then_some(unit)),
                    );
                }
                _ => units.extend(bodies),
            }
        }
        units.extend(constants);
        units
    }
}

impl CheckedProgram {
    /// What the emission of a body of the program reads.
    pub fn body(&self) -> CheckedBody<'_> {
        CheckedBody {
            tables: self.tables(),
            checked_types: self.checked_types(),
            generic_parameters: self.generic_parameters(),
            overloads: self.overloads(),
        }
    }

    /// What the program declares, as its signatures are read.
    pub fn declarations(&self) -> ProgramDeclarations<'_> {
        ProgramDeclarations {
            body: self.body(),
            roots: self.tables().roots(),
            conformances: self.conformances(),
            explicit_destroy_types: self.explicit_destroy_types(),
            struct_destructors: self.struct_destructors(),
            provided_defaults: self.provided_defaults(),
            struct_modules: self.struct_modules(),
            default_wrappers: self.default_wrappers(),
        }
    }

    /// Every lowering unit of the program
    /// ([`ProgramDeclarations::lowering_units`]).
    pub fn lowering_units(&self, ctx: &Context) -> Vec<LoweringUnit<'_>> {
        self.declarations().lowering_units(ctx)
    }

    /// The statement nodes of the module initializer
    /// ([`CheckedTables::module_initializer`]).
    pub fn module_initializer(&self) -> Vec<CheckedStmtId> {
        self.tables().module_initializer()
    }

    /// Each lowering unit's checked nodes and site facts, in
    /// [`Self::lowering_units`]' order.
    ///
    /// A unit's nodes are its subtree of the program's tables. A
    /// site fact belongs to every unit whose nodes hold the occurrence its
    /// key names, or the occurrence that one was derived from, and a
    /// member's own sites to the member; a struct's own sites belong to
    /// none, since its declaration holds them.
    ///
    /// The program's types are nodes of `ctx`.
    ///
    /// # Errors
    ///
    /// When a unit names a node the program's tables do not hold.
    pub fn units(&self, ctx: &Context) -> Result<Vec<CheckedUnit>, String> {
        let tables = self.tables();
        let units = self.lowering_units(ctx);
        let mut owners = Owners::default();
        let mut syntax = Vec::with_capacity(units.len());
        let mut sliced: Vec<CheckedUnit> = units
            .iter()
            .enumerate()
            .map(|(position, unit)| {
                let checked = CheckedUnit::extracted(unit, tables);
                let nodes = &checked.tables;
                if nodes.roots().is_empty() || nodes.statements.is_empty() {
                    return Err("a lowering unit names no statement of the program".to_string());
                }
                let mut occurrences = Vec::new();
                let mut visit = |node: Walked<'_>| {
                    occurrences.push(match node {
                        Walked::Statement(statement) => statement.syntax_id,
                        Walked::Expression(expression) => expression.syntax_id,
                    });
                    WalkResult::Advance
                };
                nodes.walk(nodes.roots(), &mut visit);
                nodes.walk(nodes.wrapper_roots(0), &mut visit);
                let mut ranks = HashMap::new();
                for occurrence in occurrences {
                    let next = ranks.len();
                    ranks.entry(occurrence).or_insert(next);
                    let units = owners.syntax.entry(occurrence).or_default();
                    if units.last() != Some(&position) {
                        units.push(position);
                    }
                }
                syntax.push(UnitSyntax { ranks });
                if let Some((module, name, member)) = unit.structure(tables) {
                    owners
                        .members
                        .entry((module.clone(), name.to_string(), member))
                        .or_default()
                        .push(position);
                }
                Ok(checked)
            })
            .collect::<Result<_, String>>()?;
        let checked_types = shares(self.checked_types(), &owners, &syntax);
        let generic_parameters = shares(self.generic_parameters(), &owners, &syntax);
        let declaration_effects = shares(self.declaration_effects(), &owners, &syntax);
        for ((unit, checked_types), (generic_parameters, declaration_effects)) in sliced
            .iter_mut()
            .zip(checked_types)
            .zip(generic_parameters.into_iter().zip(declaration_effects))
        {
            unit.sites = SiteFacts {
                checked_types,
                generic_parameters,
                declaration_effects,
            };
        }
        Ok(sliced)
    }
}

/// What kind of lowering unit a [`CheckedUnit`] holds.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum UnitKind {
    Function,
    /// A struct's method, at its position among the struct's members.
    Method {
        index: usize,
    },
    Wrapper,
    /// A trait's method, a default or a requirement declaring parameter
    /// defaults, at its position among the trait's methods.
    TraitMember {
        index: usize,
    },
    Constant,
    /// A struct's synthesized destructor.
    Destructor,
    /// A struct's synthesized copy constructor.
    CopyConstructor,
    /// A struct's synthesized move constructor.
    MoveConstructor,
    /// A struct's synthesized fieldwise constructor.
    FieldwiseConstructor,
}

/// One lowering unit's checked nodes and the facts of its declaration
/// sites.
///
/// It is what a package keeps of a body, as upstream's keeps each body's
/// IR as its semantic checks left it, each op carrying its own type and
/// attributes, and what an importer lowers when it first reaches the body.
///
/// Its nodes are the unit's declaration alone: a struct's member holds a
/// shell of its struct, its name and no method but its own. The struct's
/// compile-time parameters are its declaration's.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct CheckedUnit {
    kind: UnitKind,
    /// A wrapper's declaration, whose body `tables` holds.
    wrapper: Option<CheckedDefaultWrapper>,
    tables: CheckedTables,
    sites: SiteFacts,
}

impl CheckedUnit {
    /// The unit's checked program, its overload and constant lookups
    /// answered by `overloads` and `constants`, and a member's struct's
    /// compile-time parameters by `struct_parameters`, from the struct's
    /// declaration.
    pub fn program(
        self,
        overloads: Arc<ProgramOverloads>,
        constants: Arc<ProgramConstants>,
        struct_parameters: &dyn Fn(&str) -> Result<Option<AstType>, String>,
    ) -> Result<UnitProgram, String> {
        let mut sites = DeclarationSites {
            checked_types: self.sites.checked_types.into_iter().collect(),
            generic_parameters: self.sites.generic_parameters.into_iter().collect(),
            declaration_effects: self.sites.declaration_effects.into_iter().collect(),
            declaration_symbols: HashMap::new(),
        };
        if matches!(
            self.kind,
            UnitKind::Method { .. }
                | UnitKind::Wrapper
                | UnitKind::Destructor
                | UnitKind::CopyConstructor
                | UnitKind::MoveConstructor
                | UnitKind::FieldwiseConstructor
        ) && let Some(structure) = self
            .tables
            .roots()
            .first()
            .and_then(|root| self.tables.statement(*root))
            && let CheckedStmtOp::Struct(declaration) = &structure.op
        {
            let site = GenericSite::Struct {
                module: structure.module.clone(),
                declaration: declaration.name.clone(),
            };
            if let Some(parameters) = struct_parameters(&declaration.name)? {
                sites.generic_parameters.insert(site, parameters);
            }
        }
        Ok(UnitProgram {
            kind: self.kind,
            program: CheckedProgram::installed(
                self.tables,
                sites,
                overloads,
                constants,
                self.wrapper,
            ),
        })
    }

    /// The unit as package bytecode: its file table, which names each file
    /// relative to the library `root`, then the unit, whose nodes keep
    /// their occurrence identities and binding owners.
    ///
    /// # Errors
    ///
    /// When a fact does not encode, or the unit names a file outside
    /// `root`.
    pub fn encode(&self, root: &LibraryRoot) -> Result<Vec<u8>, String> {
        let (bytes, files) = mojito_common::token::encoding_occurrences(|| {
            encoding_packaged_owners(|| postcard::to_stdvec(self))
        });
        let bytes = bytes.map_err(|error| error.to_string())?;
        let files = files
            .into_iter()
            .map(|file| file.map(|file| root.relative(&file)).transpose())
            .collect::<Result<Vec<_>, _>>()?;
        postcard::to_stdvec(&(files, bytes)).map_err(|error| error.to_string())
    }

    /// Decode a unit [`Self::encode`] wrote, its files under the library
    /// `root`. Its nodes draw fresh identities, one per identity the
    /// encoding held.
    ///
    /// # Errors
    ///
    /// When the bytes do not decode.
    pub fn decode(bytes: &[u8], root: &LibraryRoot) -> Result<Self, String> {
        let (files, bytes): (Vec<Option<String>>, Vec<u8>) =
            postcard::from_bytes(bytes).map_err(|error| error.to_string())?;
        let files = files
            .into_iter()
            .map(|file| file.map(|file| root.join(&file)))
            .collect();
        mojito_common::token::decoding_occurrences(files, || {
            encoding_packaged_owners(|| postcard::from_bytes(&bytes))
        })
        .map_err(|error| error.to_string())
    }

    /// The unit `unit` of the program whose nodes are `tables`, with no
    /// site facts yet: its nodes are its subtree of `tables`.
    fn extracted(unit: &LoweringUnit<'_>, tables: &CheckedTables) -> Self {
        let mut wrapper = None;
        let (kind, root, shell, body) = match unit {
            LoweringUnit::Function { root } => (UnitKind::Function, *root, None, &[][..]),
            LoweringUnit::Constant { root } => (UnitKind::Constant, *root, None, &[][..]),
            LoweringUnit::Method {
                index,
                root,
                member,
            } => (
                UnitKind::Method { index: *index },
                *root,
                Some(StructShell::Method(*member)),
                &[][..],
            ),
            LoweringUnit::Wrapper {
                root,
                wrapper: inherited,
                index,
            } => {
                wrapper = Some((*inherited).clone());
                (
                    UnitKind::Wrapper,
                    *root,
                    Some(StructShell::Wrapper),
                    tables.wrapper_roots(*index),
                )
            }
            LoweringUnit::TraitMember {
                index,
                root,
                member,
            } => (
                UnitKind::TraitMember { index: *index },
                *root,
                Some(StructShell::TraitDefault(*member)),
                &[][..],
            ),
            LoweringUnit::Destructor { root } => (
                UnitKind::Destructor,
                *root,
                Some(StructShell::Synthesized),
                &[][..],
            ),
            LoweringUnit::CopyConstructor { root } => (
                UnitKind::CopyConstructor,
                *root,
                Some(StructShell::Synthesized),
                &[][..],
            ),
            LoweringUnit::MoveConstructor { root } => (
                UnitKind::MoveConstructor,
                *root,
                Some(StructShell::Synthesized),
                &[][..],
            ),
            LoweringUnit::FieldwiseConstructor { root } => (
                UnitKind::FieldwiseConstructor,
                *root,
                Some(StructShell::Synthesized),
                &[][..],
            ),
        };
        Self {
            kind,
            wrapper,
            tables: tables.extract(root, shell, body),
            sites: SiteFacts::default(),
        }
    }
}

/// A unit's own checked program, and the unit in it.
#[derive(Debug)]
pub struct UnitProgram {
    kind: UnitKind,
    program: CheckedProgram,
}

impl UnitProgram {
    /// What the unit's emission reads.
    pub fn body(&self) -> CheckedBody<'_> {
        self.program.body()
    }

    /// The unit, borrowed from its program; `None` when the unit's nodes
    /// are not of its kind.
    pub fn unit(&self) -> Option<LoweringUnit<'_>> {
        let tables = self.program.tables();
        let root = *tables.roots().first()?;
        Some(match &self.kind {
            UnitKind::Function => LoweringUnit::Function { root },
            UnitKind::Constant => LoweringUnit::Constant { root },
            UnitKind::TraitMember { index } => {
                let CheckedStmtOp::Trait(declaration) = &tables.statement(root)?.op else {
                    return None;
                };
                declaration.methods.first()?;
                LoweringUnit::TraitMember {
                    index: *index,
                    root,
                    member: 0,
                }
            }
            UnitKind::Method { index } => {
                let CheckedStmtOp::Struct(declaration) = &tables.statement(root)?.op else {
                    return None;
                };
                declaration.methods.first()?;
                LoweringUnit::Method {
                    index: *index,
                    root,
                    member: 0,
                }
            }
            UnitKind::Wrapper => LoweringUnit::Wrapper {
                root,
                wrapper: self.program.default_wrappers().first()?,
                index: 0,
            },
            UnitKind::Destructor => LoweringUnit::Destructor { root },
            UnitKind::CopyConstructor => LoweringUnit::CopyConstructor { root },
            UnitKind::MoveConstructor => LoweringUnit::MoveConstructor { root },
            UnitKind::FieldwiseConstructor => LoweringUnit::FieldwiseConstructor { root },
        })
    }
}

/// The units each fact key belongs to.
#[derive(Default)]
struct Owners {
    syntax: HashMap<SyntaxId, Vec<usize>>,
    /// By struct member.
    members: HashMap<(Option<String>, String, usize), Vec<usize>>,
}

impl Owners {
    /// The units holding `syntax`, or the occurrence it was derived from.
    fn of_syntax(&self, syntax: SyntaxId) -> &[usize] {
        let mut current = syntax;
        loop {
            if let Some(units) = self.syntax.get(&current) {
                return units;
            }
            match current.derivation() {
                Some((parent, _)) => current = parent,
                None => return &[],
            }
        }
    }
}

/// A fact key: which units its fact belongs to.
trait UnitKey {
    fn units<'o>(&self, owners: &'o Owners) -> &'o [usize];
}

impl UnitKey for AnnotationSite {
    fn units<'o>(&self, owners: &'o Owners) -> &'o [usize] {
        let units = match self {
            Self::FunctionParam { syntax, .. }
            | Self::FunctionParamDefault { syntax, .. }
            | Self::FunctionReturn { syntax, .. }
            | Self::FunctionType { syntax, .. } => return owners.of_syntax(*syntax),
            // A field's type is its struct's declaration's, which a
            // package's declaration record holds.
            Self::StructField { .. } => None,
            Self::MethodParam {
                module,
                declaration,
                method,
                ..
            }
            | Self::MethodParamDefault {
                module,
                declaration,
                method,
                ..
            }
            | Self::MethodReturn {
                module,
                declaration,
                method,
            }
            | Self::MethodReceiver {
                module,
                declaration,
                method,
            } => owners
                .members
                .get(&(module.clone(), declaration.clone(), *method)),
        };
        units.map_or(&[][..], Vec::as_slice)
    }
}

impl UnitKey for GenericSite {
    fn units<'o>(&self, owners: &'o Owners) -> &'o [usize] {
        let units = match self {
            Self::Function { syntax, .. } => return owners.of_syntax(*syntax),
            // A struct's parameters are its declaration's, which a
            // package's declaration record holds and a member's unit is
            // given when it lowers.
            Self::Struct { .. } => None,
            Self::Method {
                module,
                declaration,
                method,
            } => owners
                .members
                .get(&(module.clone(), declaration.clone(), *method)),
        };
        units.map_or(&[][..], Vec::as_slice)
    }
}

/// A unit's share of each of the check's tables keyed by a declaration
/// site, as a declaration's op holds its attributes.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct SiteFacts {
    checked_types: Vec<(AnnotationSite, AstType)>,
    generic_parameters: Vec<(GenericSite, AstType)>,
    declaration_effects: Vec<(AnnotationSite, DeclarationEffect)>,
}

/// One lowering unit's syntax as [`CheckedProgram::units`] orders its
/// site facts by it.
struct UnitSyntax {
    /// Each occurrence's position in the unit's walk.
    ranks: HashMap<SyntaxId, usize>,
}

/// The order a fact keyed by `syntax` takes among a unit's: by where the
/// occurrence it was derived from sits in the unit's walk (`ranks`), then
/// by its derivation.
fn occurrence_order(syntax: SyntaxId, ranks: &HashMap<SyntaxId, usize>) -> (usize, Vec<u32>) {
    let mut ordinals = Vec::new();
    let mut current = syntax;
    loop {
        if let Some(rank) = ranks.get(&current) {
            ordinals.reverse();
            return (*rank, ordinals);
        }
        match current.derivation() {
            Some((parent, ordinal)) => {
                ordinals.push(ordinal);
                current = parent;
            }
            None => return (usize::MAX, ordinals),
        }
    }
}

/// A site fact's key: the occurrence it names, if any, orders it.
trait SiteKey: UnitKey + std::fmt::Debug {
    fn syntax(&self) -> Option<SyntaxId>;
}

impl SiteKey for AnnotationSite {
    fn syntax(&self) -> Option<SyntaxId> {
        match self {
            Self::FunctionParam { syntax, .. }
            | Self::FunctionParamDefault { syntax, .. }
            | Self::FunctionReturn { syntax, .. }
            | Self::FunctionType { syntax, .. } => Some(*syntax),
            Self::StructField { .. }
            | Self::MethodParam { .. }
            | Self::MethodParamDefault { .. }
            | Self::MethodReturn { .. }
            | Self::MethodReceiver { .. } => None,
        }
    }
}

impl SiteKey for GenericSite {
    fn syntax(&self) -> Option<SyntaxId> {
        match self {
            Self::Function { syntax, .. } => Some(*syntax),
            Self::Struct { .. } | Self::Method { .. } => None,
        }
    }
}

/// `entries` in an order that does not depend on hashing.
fn ordered_sites<K: SiteKey, V>(
    entries: Vec<(K, V)>,
    ranks: &HashMap<SyntaxId, usize>,
) -> Vec<(K, V)> {
    let mut keyed: Vec<_> = entries
        .into_iter()
        .map(|(key, value)| {
            let order = (
                key.syntax().map(|syntax| occurrence_order(syntax, ranks)),
                format!("{key:?}"),
            );
            (order, key, value)
        })
        .collect();
    keyed.sort_by(|left, right| left.0.cmp(&right.0));
    keyed
        .into_iter()
        .map(|(_, key, value)| (key, value))
        .collect()
}

/// Each unit's share of the site table `table`, in an order that does not
/// depend on hashing.
fn shares<K: SiteKey + Clone, V: Clone>(
    table: &HashMap<K, V>,
    owners: &Owners,
    syntax: &[UnitSyntax],
) -> Vec<Vec<(K, V)>> {
    let mut shares: Vec<Vec<(K, V)>> = syntax.iter().map(|_| Vec::new()).collect();
    for (key, value) in table {
        for unit in key.units(owners) {
            shares[*unit].push((key.clone(), value.clone()));
        }
    }
    shares
        .into_iter()
        .zip(syntax)
        .map(|(share, syntax)| ordered_sites(share, &syntax.ranks))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::checked::{
        CheckedCallee, CheckedExpr, CheckedNodeId, CheckedOp, CheckedStmt, EffectFacts,
        ValueCategory,
    };
    use mojito_ast::ast::{Expr, ExprKind, Stmt, StmtKind};
    use mojito_ast::lang_items::LangItem;
    use mojito_dialect::bytecode::{Section, SectionWriter, decoding, encoding};
    use mojito_dialect::kgen::param::ParamKey;
    use mojito_dialect::lit::application::application;
    use mojito_dialect::lit::origin::static_at;
    use mojito_dialect::lit::types::OriginMutSlot;
    use mojito_dialect::types::PayloadTyArg;
    use pliron::printable::Printable;

    #[test]
    fn a_unit_decodes_under_another_root() {
        let program = one_expression(CheckedOp::Bool(true), None);
        let unit = CheckedUnit::extracted(
            &LoweringUnit::Function {
                root: CheckedStmtId(0),
            },
            &program,
        );
        let built = LibraryRoot {
            stamped: "/a/stdlib".to_string(),
            canonical: "/a/stdlib".to_string(),
        };
        let bytes = unit.encode(&built).expect("encodes");
        assert!(
            !bytes.windows(2).any(|window| window == b"/a"),
            "the unit names its build's root"
        );
        let installed = LibraryRoot {
            stamped: "/b/stdlib".to_string(),
            canonical: "/b/stdlib".to_string(),
        };
        let decoded = CheckedUnit::decode(&bytes, &installed).expect("decodes");
        assert_eq!(decoded.tables.roots().len(), 1);
        let statement = decoded
            .tables
            .statement(decoded.tables.roots()[0])
            .expect("the root is a node");
        assert_eq!(statement.module.as_deref(), Some("/b/stdlib/std/x.mojo"));
        let source = match &statement.op {
            CheckedStmtOp::Expr(expression) => decoded
                .tables
                .expression(*expression)
                .and_then(|expression| expression.source.as_deref()),
            _ => None,
        };
        assert_eq!(source, Some("/b/stdlib/std/x.mojo"));
        let elsewhere = LibraryRoot {
            stamped: "/c/stdlib".to_string(),
            canonical: "/c/stdlib".to_string(),
        };
        assert!(unit.encode(&elsewhere).is_err());
    }

    /// A unit holds its facts' types as entries of its package's section, a
    /// callee's arguments of each kind among them.
    #[test]
    fn a_unit_round_trips_the_types_it_holds() {
        let ctx = &mut Context::new();
        let int = PayloadTyArg::Ty(AstType::int(ctx).0);
        let arguments = [
            PayloadTyArg::Ty(application(ctx, LangItem::List.linked(), vec![int])),
            PayloadTyArg::Val(ParamKey::boolean(ctx, true)),
            PayloadTyArg::origin(ctx, static_at(ctx, false), OriginMutSlot::Known(false)),
        ];
        let callee = CheckedCallee {
            instantiated_args: Some(arguments.to_vec()),
            ..CheckedCallee::default()
        };
        let ty = AstType::int(ctx);
        let program = one_expression(
            CheckedOp::Identifier("f".to_string(), Some(Box::new(callee))),
            Some(ty),
        );
        let unit = CheckedUnit::extracted(
            &LoweringUnit::Function {
                root: CheckedStmtId(0),
            },
            &program,
        );
        let root = LibraryRoot {
            stamped: "/a/stdlib".to_string(),
            canonical: "/a/stdlib".to_string(),
        };
        let mut section = SectionWriter::new(None);
        let bytes = encoding(ctx, &mut section, || unit.encode(&root)).expect("encodes");
        let entries = section.finish();
        let range = 0..entries.len();
        let section = Arc::new(Section::new(Arc::new(entries), range, None).expect("opens"));

        let into = &mut Context::new();
        section.attach(into);
        let decoded = decoding(into, &section, || CheckedUnit::decode(&bytes, &root))
            .expect("decodes under a context of its own");
        let node = decoded
            .tables
            .expression(CheckedNodeId(0))
            .expect("the unit holds its expression");
        assert!(node.ty.is_some_and(|ty| ty.is_int(into)));
        let CheckedOp::Identifier(_, Some(callee)) = &node.op else {
            panic!("the expression keeps its op: {:?}", node.op);
        };
        let read = callee
            .instantiated_args
            .as_deref()
            .expect("the callee keeps its arguments");
        assert_eq!(displayed(into, read), displayed(ctx, &arguments));
        assert!(matches!(
            read,
            [
                PayloadTyArg::Ty(_),
                PayloadTyArg::Val(_),
                PayloadTyArg::Origin(_)
            ]
        ));
    }

    fn displayed(ctx: &Context, arguments: &[PayloadTyArg]) -> Vec<String> {
        arguments
            .iter()
            .map(|argument| argument.disp(ctx).to_string())
            .collect()
    }

    /// The nodes of one statement, an expression of the operation `op`.
    fn one_expression(op: CheckedOp, ty: Option<AstType>) -> CheckedTables {
        let mut statement = Stmt::new(
            StmtKind::Expr(Expr::new(ExprKind::Bool(true), (4, 8))),
            (4, 8),
        );
        mojito_ast::ast::stamp_source(std::slice::from_mut(&mut statement), "/a/stdlib/std/x.mojo");
        let mut program = CheckedTables::default();
        if let StmtKind::Expr(expression) = &statement.kind {
            program.expressions.push(CheckedExpr {
                id: CheckedNodeId(0),
                op,
                span: expression.span,
                source: expression.source.clone(),
                syntax_id: expression.syntax_id,
                ty,
                place_ty: None,
                binding_ty: None,
                category: ValueCategory::Value,
                binding: None,
                effects: EffectFacts::default(),
                comprehension_bindings: Vec::new(),
            });
        }
        program.statements.push(CheckedStmt {
            id: CheckedStmtId(0),
            op: CheckedStmtOp::Expr(CheckedNodeId(0)),
            span: statement.span,
            module: statement.module.clone(),
            syntax_id: statement.syntax_id,
            binding: None,
            binding_ty: None,
        });
        program
    }
}
