//! What a struct type reads of its arguments: its lowered layout, and each
//! lifecycle member a body runs on a value of it.
//!
//! Upstream runs `RemoveUnusedParams` after `LowerLIT`, which has rewritten
//! each `!lit.struct<@Box, [n]>` into the structural `!kgen.struct` of its
//! substituted fields (`lowerStructType`): a struct argument that no field
//! type spells is gone from every type the pass walks, and a pointer
//! field's pointee is `none` (`PointerType::get(noneType, …)`). A struct
//! argument stays a read where a member runs, since its call passes the
//! struct's parameters the member kept as values: a declared member whose
//! removals are at hand reads the arguments at the parameters it kept, one
//! whose removals are not reads them all, and a member the struct does not
//! declare is synthesized from its fields' members, so it reads what they
//! read.
//!
//! The dialects keep the nominal type, so this module answers both
//! questions over the declarations, and the census of a body's parameters
//! walks a struct type's arguments through them. A struct declaration carries no
//! parametric alignment or register-passability today; one that did would
//! read what it names as well.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

use pliron::context::Context;
use pliron::r#type::TypeHandle;
use pliron::utils::table::{HMap, HSet};

use mojito_ast::lang_items::LangItem;
use mojito_types::param_expr::ParamId;

use crate::kgen::declared_params::{DeclaredParam, DeclaredParams};
use crate::kgen::module::KgenModule;
use crate::kgen::param::PayloadBinder;
use crate::kgen::param::domain::declared_struct;
use crate::kgen::parameter_evaluator::parameter_references;
use crate::kgen::types::{GeneratorType, NeverType, ParamType, ParamTypeBody, PointerType};
use crate::kgen::utils::{elements, positional_elements};
use crate::lit::structs::StructDeclOp;
use crate::lit::type_decl_info::has_no_destructor;
use crate::lit::types::RefType;
use crate::mojito::{ComptimeListType, VariadicPackType};
use crate::parameter_rules::Removals;
use crate::pop::memory::holds_reference;
use crate::types::{PayloadTyArg, dyn_cast, isa};

/// The parameters of a struct, by position, that a question about it reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutReads {
    /// Every argument: the struct is unknown, holds a variadic pack, or
    /// contains itself.
    All,
    /// The positions read.
    Positions(BTreeSet<usize>),
}

impl LayoutReads {
    /// Whether the argument at `position` is read.
    pub fn reads(&self, position: usize) -> bool {
        match self {
            Self::All => true,
            Self::Positions(positions) => positions.contains(&position),
        }
    }
}

/// The lifecycle members a drop, a copy, and a move run, which a struct
/// declaration's member table (`StructDeclaration::members`) records.
pub const LIFECYCLE_MEMBERS: [&str; 3] = ["__deinit__", "__copyinit__", "__moveinit__"];

/// The member a struct's member table records the method `method` under
/// (its spelling before any `$` qualifier), when it is a lifecycle member.
///
/// A constructor, which a call or a slice bound's read reaches, is the
/// instance it names, never a table entry.
pub fn table_member(method: &str) -> Option<&'static str> {
    let base = method.split('$').next().unwrap_or(method);
    LIFECYCLE_MEMBERS.into_iter().find(|member| *member == base)
}

/// The layout reads ([`StructReads::layout`]) and the member reads of one
/// walk's struct types, each struct answered once.
pub struct StructReads<'d, 'a> {
    ctx: &'d Context,
    module: &'d KgenModule,
    removals: Option<&'d Removals<'a>>,
    layouts: RefCell<HashMap<String, LayoutReads>>,
    members: RefCell<HashMap<(String, &'static str), MemberNeeds>>,
    symbols: RefCell<HMap<(TypeHandle, &'static str), BTreeSet<String>>>,
    consulted: RefCell<BTreeSet<String>>,
}

impl<'d, 'a> StructReads<'d, 'a> {
    /// The reads of the structs `module`'s symbols name, a declared
    /// lifecycle member reading every argument of its struct.
    pub fn new(ctx: &'d Context, module: &'d KgenModule) -> Self {
        Self {
            ctx,
            module,
            removals: None,
            layouts: RefCell::new(HashMap::new()),
            members: RefCell::new(HashMap::new()),
            symbols: RefCell::default(),
            consulted: RefCell::new(BTreeSet::new()),
        }
    }

    /// The reads of the structs `module`'s symbols name, a declared
    /// lifecycle member whose removals `removals` answers reading only the
    /// arguments at the struct parameters it kept.
    pub fn with_members(
        ctx: &'d Context,
        module: &'d KgenModule,
        removals: &'d Removals<'a>,
    ) -> Self {
        Self {
            removals: Some(removals),
            ..Self::new(ctx, module)
        }
    }

    /// The context the types asked of are in.
    pub const fn context(&self) -> &'d Context {
        self.ctx
    }

    /// The declared lifecycle members whose removals a member read relied
    /// on, empty removals included.
    pub fn consulted(&self) -> BTreeSet<String> {
        self.consulted.borrow().clone()
    }

    /// The declared members running the lifecycle `member` on a value of
    /// `ty` reaches: a struct declaring it contributes its own, one that
    /// does not the members of its fields' types and its arguments, as do a
    /// tuple's, pack's, or variant's items.
    ///
    /// Each answer is kept, and one walk expands each type it reaches
    /// once, so a nested instance (`List[List[…]]`), which names its
    /// element in its fields and its arguments both, costs its depth.
    pub fn member_symbols(&self, ty: TypeHandle, member: &'static str) -> BTreeSet<String> {
        let key = (ty, member);
        if let Some(symbols) = self.symbols.borrow().get(&key) {
            return symbols.clone();
        }
        let mut symbols = BTreeSet::new();
        self.member_symbols_in(ty, member, &mut SymbolWalk::default(), &mut symbols);
        self.symbols.borrow_mut().insert(key, symbols.clone());
        symbols
    }

    /// The positions of struct `name`'s parameters that its lowered layout
    /// reads.
    ///
    /// Those are the ones its field types spell, where a struct field reads
    /// only the arguments its own layout reads and a pointer field nothing
    /// of its pointee. A pointer elsewhere in a field, and a reference
    /// field, read their pointee in full.
    pub fn layout(&self, name: &str) -> LayoutReads {
        self.layout_in(name, &mut Vec::new())
    }

    /// [`Self::layout`] of `name` by position among the `count` arguments
    /// an instance spells.
    ///
    /// The layout counts the struct's type and value parameters
    /// ([`DeclaredParam::is_argument`]). An instance may also spell each
    /// origin and each origin's `mut=` parameter
    /// ([`DeclaredParams::aligned`]), which no layout reads, as `LowerLIT`
    /// erases origins. A count that more than one spelling has, and they
    /// disagree, reads every argument.
    pub fn argument_reads(&self, name: &str, count: usize) -> LayoutReads {
        let reads = self.layout(name);
        let (LayoutReads::Positions(_), Some((_, generator))) = (&reads, self.structure(name))
        else {
            return reads;
        };
        let declared = DeclaredParams::new(self.ctx, &generator);
        if declared.arguments_params().count() == count {
            return reads;
        }
        let mut position = 0..;
        let read: Vec<(&DeclaredParam<'_>, bool)> = declared
            .params()
            .iter()
            .map(|param| {
                let read = param.is_argument()
                    && position
                        .next()
                        .is_some_and(|position| reads.reads(position));
                (param, read)
            })
            .collect();
        let spellings: [fn(&DeclaredParam<'_>) -> bool; 3] = [
            |_| true,
            |param| !param.is_origin(),
            |param| !param.is_mutability,
        ];
        let mut candidates = spellings.iter().filter_map(|spelled| {
            let positions: Vec<bool> = read
                .iter()
                .filter(|(param, _)| spelled(param))
                .map(|(_, read)| *read)
                .collect();
            (positions.len() == count).then(|| {
                positions
                    .into_iter()
                    .enumerate()
                    .filter_map(|(position, read)| read.then_some(position))
                    .collect::<BTreeSet<_>>()
            })
        });
        match candidates.next() {
            Some(first) if candidates.all(|other| other == first) => LayoutReads::Positions(first),
            _ => LayoutReads::All,
        }
    }

    /// The parts of `ty` that running its lifecycle `member` reads in full:
    /// a struct argument a declared member takes (at the parameters it
    /// kept, when its removals are at hand), a type parameter whose
    /// values it runs the member on, and anything this cannot see into.
    /// Empty when the member runs no code that reads a parameter, as for a
    /// struct with no declared member over fields with none.
    pub fn member_reads(&self, ty: TypeHandle, member: &'static str) -> Vec<PayloadTyArg> {
        self.member_parts(ty, member, &mut Vec::new())
            .into_iter()
            .map(|(part, _)| part)
            .collect()
    }

    /// The declaration of the struct `name`, beside the parameters it
    /// declares.
    fn structure(&self, name: &str) -> Option<(StructDeclOp, GeneratorType)> {
        let declaration = self.module.lookup_struct(name)?;
        Some((declaration, declaration.generator(self.ctx)?))
    }

    fn layout_in(&self, name: &str, visiting: &mut Vec<String>) -> LayoutReads {
        if let Some(reads) = self.layouts.borrow().get(name) {
            return reads.clone();
        }
        // A numeric literal's register holds no value: every reader takes
        // the number from its type's `value` argument, so that argument is
        // read wherever the type is.
        let reads_every_argument = [
            LangItem::IntLiteral.linked(),
            LangItem::FloatLiteral.linked(),
        ]
        .contains(&name);
        let Some((structure, generator)) = self.structure(name).filter(|_| !reads_every_argument)
        else {
            return LayoutReads::All;
        };
        let declared = DeclaredParams::new(self.ctx, &generator);
        if holds_pack(&declared) || visiting.iter().any(|seen| seen == name) {
            return LayoutReads::All;
        }
        visiting.push(name.to_string());
        // A pointer field's pointee lowers to `none`.
        let parts: Vec<NamedParams> = structure
            .fields(self.ctx)
            .into_iter()
            .filter(|(_, field)| !holds_reference(self.ctx, *field))
            .flat_map(|(_, field)| self.layout_parts(field, visiting))
            .map(|part| NamedParams::of(self.ctx, &part))
            .collect();
        visiting.pop();
        let reads = LayoutReads::Positions(
            declared
                .arguments_params()
                .enumerate()
                .filter(|(_, param)| parts.iter().any(|part| part.names(param)))
                .map(|(position, _)| position)
                .collect(),
        );
        self.layouts
            .borrow_mut()
            .insert(name.to_string(), reads.clone());
        reads
    }

    /// The arguments an application of the struct `name` gives its type and
    /// value parameters, whose positions the reads count.
    fn view_arguments(&self, name: &str, arguments: &[PayloadTyArg]) -> Vec<PayloadTyArg> {
        self.structure(name).map_or_else(
            || arguments.to_vec(),
            |(_, generator)| DeclaredParams::new(self.ctx, &generator).view(arguments),
        )
    }

    /// The parts of the field type `ty` its layout reads in full.
    fn layout_parts(&self, ty: TypeHandle, visiting: &mut Vec<String>) -> Vec<PayloadTyArg> {
        if let Some(applied) =
            declared_struct(self.ctx, ty).filter(|applied| !applied.args.is_empty())
        {
            let reads = self.layout_in(&applied.symbol, visiting);
            return self
                .view_arguments(&applied.symbol, &applied.args)
                .into_iter()
                .enumerate()
                .filter(|(position, _)| reads.reads(*position))
                .flat_map(|(_, argument)| match argument {
                    PayloadTyArg::Ty(ty) => self.layout_parts(ty, visiting),
                    other => vec![other],
                })
                .collect();
        }
        positional_elements(self.ctx, ty).map_or_else(
            || vec![PayloadTyArg::Ty(ty)],
            |items| {
                items
                    .into_iter()
                    .flat_map(|item| self.layout_parts(item, visiting))
                    .collect()
            },
        )
    }

    /// Add to `symbols` the members [`Self::member_symbols`] finds below
    /// `ty`, and return whether the walk saw all of them: `false` when it
    /// stopped at a struct it is already expanding.
    ///
    /// A type expanded in full adds nothing when it is reached again: any
    /// later walk of it stops at no fewer structs, so it reaches no other
    /// member.
    fn member_symbols_in(
        &self,
        ty: TypeHandle,
        member: &'static str,
        walk: &mut SymbolWalk,
        symbols: &mut BTreeSet<String>,
    ) -> bool {
        if walk.expanded.contains(&ty) {
            return true;
        }
        let mut reach = |types: Vec<TypeHandle>, walk: &mut SymbolWalk| {
            types.into_iter().fold(true, |complete, ty| {
                self.member_symbols_in(ty, member, walk, symbols) & complete
            })
        };
        let complete = if let Some(applied) = declared_struct(self.ctx, ty) {
            let name = &applied.symbol;
            let Some(structure) = self.module.lookup_struct(name) else {
                return true;
            };
            if let Some(symbol) = structure.member(self.ctx, member) {
                symbols.insert(symbol);
                return true;
            }
            if walk.visiting.contains(name) {
                return false;
            }
            walk.visiting.push(name.clone());
            let fields = structure.fields(self.ctx);
            let fields = reach(fields.into_iter().map(|(_, field)| field).collect(), walk);
            walk.visiting.pop();
            let arguments = applied.args.iter().filter_map(|argument| match argument {
                PayloadTyArg::Ty(argument) => Some(*argument),
                _ => None,
            });
            reach(arguments.collect(), walk) & fields
        } else {
            reach(elements(self.ctx, ty).unwrap_or_default(), walk)
        };
        if complete {
            walk.expanded.insert(ty);
        }
        complete
    }

    /// What `name`'s `member` reads of each of its parameters, by position:
    /// `None` when it reads every one whole (a declared member whose
    /// removals are not at hand, an unknown or variadic struct, or one that
    /// contains itself). A declared member whose removals are at hand reads
    /// the parameters it kept whole and the others not at all.
    fn member_needs(
        &self,
        name: &str,
        member: &'static str,
        visiting: &mut Vec<String>,
    ) -> MemberNeeds {
        let (structure, generator) = self.structure(name)?;
        let declared = DeclaredParams::new(self.ctx, &generator);
        if holds_pack(&declared) {
            return None;
        }
        if let Some(symbol) = structure.member(self.ctx, member) {
            let removed = self.removals.and_then(|removals| removals(&symbol))?;
            self.consulted.borrow_mut().insert(symbol);
            return Some(
                declared
                    .arguments_params()
                    .map(|param| (!is_among(param, removed)).then_some(Need::Whole))
                    .collect(),
            );
        }
        let key = (name.to_string(), member);
        if let Some(needs) = self.members.borrow().get(&key) {
            return needs.clone();
        }
        if visiting.iter().any(|seen| seen == name) {
            return None;
        }
        visiting.push(name.to_string());
        let parts: Vec<(PayloadTyArg, Need, NamedParams)> = structure
            .fields(self.ctx)
            .into_iter()
            .flat_map(|(_, field)| self.member_parts(field, member, visiting))
            .map(|(part, need)| {
                let named = NamedParams::of(self.ctx, &part);
                (part, need, named)
            })
            .collect();
        visiting.pop();
        let needs = Some(
            declared
                .arguments_params()
                .map(|param| {
                    parts
                        .iter()
                        .filter(|(_, _, named)| named.names(param))
                        .map(|(part, need, _)| match part {
                            PayloadTyArg::Ty(ty)
                                if *need == Need::Member
                                    && type_binder(self.ctx, *ty)
                                        .is_some_and(|binder| param.is(&binder)) =>
                            {
                                Need::Member
                            }
                            _ => Need::Whole,
                        })
                        .max()
                })
                .collect(),
        );
        self.members.borrow_mut().insert(key, needs.clone());
        needs
    }

    /// The parts of `ty` running its `member` reads, each with whether the
    /// member runs on a value of it (a type parameter) or takes it whole.
    fn member_parts(
        &self,
        ty: TypeHandle,
        member: &'static str,
        visiting: &mut Vec<String>,
    ) -> Vec<(PayloadTyArg, Need)> {
        let ctx = self.ctx;
        if type_binder(ctx, ty).is_some() {
            return vec![(PayloadTyArg::Ty(ty), Need::Member)];
        }
        if let Some(applied) = declared_struct(ctx, ty) {
            if applied.args.is_empty() {
                return Vec::new();
            }
            let Some(needs) = self.member_needs(&applied.symbol, member, visiting) else {
                let whole = |argument: &PayloadTyArg| (argument.clone(), Need::Whole);
                return applied.args.iter().map(whole).collect();
            };
            return self
                .view_arguments(&applied.symbol, &applied.args)
                .into_iter()
                .enumerate()
                .flat_map(|(position, argument)| {
                    let need = needs.get(position).copied().unwrap_or(Some(Need::Whole));
                    match (need, argument) {
                        (None, _) => Vec::new(),
                        (Some(Need::Member), PayloadTyArg::Ty(ty)) => {
                            self.member_parts(ty, member, visiting)
                        }
                        (Some(_), argument) => vec![(argument, Need::Whole)],
                    }
                })
                .collect();
        }
        let items = positional_elements(ctx, ty)
            .or_else(|| Some(vec![dyn_cast::<ComptimeListType>(ctx, ty)?.0]))
            .or_else(|| Some(vec![dyn_cast::<VariadicPackType>(ctx, ty)?.0]));
        if let Some(items) = items {
            return items
                .into_iter()
                .flat_map(|item| self.member_parts(item, member, visiting))
                .collect();
        }
        let runs_nothing = isa::<RefType>(ctx, ty)
            || isa::<PointerType>(ctx, ty)
            || isa::<NeverType>(ctx, ty)
            || has_no_destructor(ctx, ty);
        if runs_nothing {
            Vec::new()
        } else {
            vec![(PayloadTyArg::Ty(ty), Need::Whole)]
        }
    }
}

/// What a struct's lifecycle member reads of each of its parameters, by
/// position: `None` when it reads every one whole.
type MemberNeeds = Option<Vec<Option<Need>>>;

/// How a member reads one parameter of its struct.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Need {
    /// It runs the same member on a value of the type parameter.
    Member,
    /// It takes the argument whole.
    Whole,
}

/// The parameters a part of a field's type names.
enum NamedParams {
    /// What it names could not be read, so it may name any.
    Unread,
    Read(Vec<PayloadBinder>),
}

impl NamedParams {
    /// Those `part` names; an origin, which erases, names none.
    fn of(ctx: &Context, part: &PayloadTyArg) -> Self {
        if matches!(part, PayloadTyArg::Origin { .. }) {
            return Self::Read(Vec::new());
        }
        parameter_references(ctx, part).map_or(Self::Unread, Self::Read)
    }

    fn names(&self, param: &DeclaredParam<'_>) -> bool {
        match self {
            Self::Unread => true,
            Self::Read(binders) => binders.iter().any(|binder| param.is(binder)),
        }
    }
}

/// One [`StructReads::member_symbols`] walk's state.
#[derive(Default)]
struct SymbolWalk {
    /// The structs whose fields the walk is inside.
    visiting: Vec<String>,
    /// The types the walk expanded in full.
    expanded: HSet<TypeHandle>,
}

/// Whether one of the parameters `declared` is a pack.
fn holds_pack(declared: &DeclaredParams<'_>) -> bool {
    let mut params = declared.params().iter();
    params.any(|param| param.is_variadic() && !param.is_origin())
}

/// Whether `param` is one of the parameters `ids`.
fn is_among(param: &DeclaredParam<'_>, ids: &[ParamId]) -> bool {
    let (owner, slot) = param.id();
    ids.iter()
        .any(|id| *id.owner == *owner && u64::try_from(id.slot) == Ok(slot))
}

/// The type parameter `ty` is.
fn type_binder(ctx: &Context, ty: TypeHandle) -> Option<PayloadBinder> {
    match &dyn_cast::<ParamType>(ctx, ty)?.0 {
        ParamTypeBody::Binder { binder, .. } => Some(binder.clone()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_checked::declaration::StructDeclaration;
    use mojito_checked::declarations::Declarations;
    use mojito_types::origin::{Mutability, Origin};
    use mojito_types::param_expr::{MetaTy, ParamContext, ParamId, ParamRef};
    use mojito_types::symbol_ref::SymbolRef;
    use mojito_types::types::{ParamDecl, SimdDtype, SimdWidth, Ty, TyArg, TyKind};

    use crate::import::fragment_module;
    use crate::types::{import_ty_args, import_type};

    fn value_decl(owner: &str, name: &str) -> ParamDecl {
        ParamDecl::Value {
            id: ParamId::new(owner, 0),
            name: name.to_string(),
            ty: Ty::int(),
            default: None,
            callable_default: None,
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        }
    }

    fn type_decl(owner: &str, name: &str) -> ParamDecl {
        ParamDecl::Type {
            id: ParamId::new(owner, 0),
            name: name.into(),
            bounds: Vec::new(),
            trait_param: None,
            callable_bound: None,
            default: None,
            infer_only: false,
            keyword_only: false,
            variadic: false,
            constraints: Vec::new(),
        }
    }

    fn structure(name: &str, decl: ParamDecl, fields: Vec<Ty>) -> StructDeclaration {
        StructDeclaration {
            name: name.into(),
            module: String::new(),
            fields: fields
                .into_iter()
                .enumerate()
                .map(|(index, ty)| (format!("f{index}"), ty))
                .collect(),
            param_decls: vec![decl],
            explicit_destructors: HashMap::new(),
            provided_defaults: Vec::new(),
            explicit_destroy: None,
            conformances: Vec::new(),
            declared: Vec::new(),
            register_passable: false,
            transparent_wrapper: false,
            associated_types: Vec::new(),
            parameterized_associated_types: Vec::new(),
            associated_values: Vec::new(),
            parameterized_associated_values: Vec::new(),
            witness_tables: Vec::new(),
            members: Vec::new(),
        }
    }

    /// A value argument naming the binder `name` of `owner`.
    fn value(owner: &str, name: &str) -> TyArg {
        let context = ParamContext::detached();
        TyArg::expr(context.decl_ref(ParamId::new(owner, 0), name, MetaTy::int()))
    }

    fn param(owner: &str, name: &str) -> Ty {
        TyKind::Param {
            binder: ParamRef {
                id: ParamId::new(owner, 0),
                name: name.into(),
            },
            bounds: Vec::new(),
            callable_bound: None,
            trait_param: None,
        }
        .into()
    }

    fn applied(name: &str, argument: TyArg) -> Ty {
        TyKind::Struct(SymbolRef::new(name), vec![argument]).into()
    }

    fn declarations() -> Declarations {
        let width = ParamContext::detached().decl_ref(ParamId::new("Arr", 0), "n", MetaTy::int());
        Declarations {
            structs: vec![
                structure("Box", value_decl("Box", "n"), vec![Ty::int()]),
                structure(
                    "Arr",
                    value_decl("Arr", "n"),
                    vec![Ty::simd(
                        SimdDtype::Known(mojito_ast::ast::Dtype::Int64),
                        SimdWidth::Expr(
                            mojito_types::types::simd_length_converted(
                                &ParamContext::detached(),
                                "SIMDLength.__init__$ov$Int",
                                &width,
                            )
                            .expect("an Int converts"),
                        ),
                    )],
                ),
                structure(
                    "Holder",
                    type_decl("Holder", "T"),
                    vec![Ty::int(), param("Holder", "T")],
                ),
                structure("Inner", value_decl("Inner", "k"), vec![Ty::int()]),
                structure(
                    "Outer",
                    value_decl("Outer", "n"),
                    vec![applied("Inner", value("Outer", "n"))],
                ),
                structure(
                    "Outer2",
                    value_decl("Outer2", "n"),
                    vec![applied("Arr", value("Outer2", "n"))],
                ),
                structure(
                    "Link",
                    type_decl("Link", "T"),
                    vec![
                        Ty::pointer(
                            applied("Link", TyArg::Ty(param("Link", "T"))),
                            Origin::Static,
                            &Mutability::Immutable,
                            mojito_types::types::AddressSpaceSlot::GENERIC,
                        ),
                        Ty::int(),
                    ],
                ),
                {
                    let mut nbox = structure("NBox", value_decl("NBox", "n"), vec![Ty::int()]);
                    nbox.record_member("__deinit__", "NBox.__deinit__");
                    nbox
                },
            ],
            ..Declarations::default()
        }
    }

    /// The structs `declarations` declares, in a context of their own.
    struct Held {
        ctx: Context,
        module: KgenModule,
    }

    impl Held {
        fn of(declarations: &Declarations) -> Self {
            let mut ctx = Context::new();
            crate::register(&mut ctx).expect("registers");
            let module = fragment_module(&mut ctx, declarations).expect("declares");
            let module = KgenModule::of(&ctx, module).expect("reads");
            Self { ctx, module }
        }

        fn reads(&self) -> StructReads<'_, '_> {
            StructReads::new(&self.ctx, &self.module)
        }

        fn ty(&self, ty: &Ty) -> TypeHandle {
            import_type(&self.ctx, ty).expect("imports")
        }

        fn arguments(&self, arguments: &[TyArg]) -> Vec<PayloadTyArg> {
            import_ty_args(&self.ctx, arguments).expect("imports")
        }
    }

    fn positions(positions: &[usize]) -> LayoutReads {
        LayoutReads::Positions(positions.iter().copied().collect())
    }

    /// A struct's layout reads a parameter its fields spell, through a
    /// nested struct only where that struct's layout reads it, and never
    /// through a pointer field's pointee.
    #[test]
    fn struct_layout_reads_follow_lowered_fields() {
        let held = Held::of(&declarations());
        let reads = |name| held.reads().layout(name);
        assert_eq!(reads("Box"), positions(&[]));
        assert_eq!(reads("Arr"), positions(&[0]));
        assert_eq!(reads("Holder"), positions(&[0]));
        assert_eq!(reads("Outer"), positions(&[]));
        assert_eq!(reads("Outer2"), positions(&[0]));
        assert_eq!(reads("Link"), positions(&[]));
        assert_eq!(reads("Undeclared"), LayoutReads::All);
    }

    /// An instance spells an origin and its `mut=` binder besides the
    /// argument binders a layout counts, so a layout read lands on the
    /// argument the instance gives that binder, and an arity two spellings
    /// share, aligned differently, reads every argument.
    #[test]
    fn argument_reads_align_with_spelled_origins() {
        let id = |slot| ParamId::new("View", slot);
        let slotted = |mut decl: ParamDecl, slot| {
            if let ParamDecl::Value { id: decl_id, .. } | ParamDecl::Type { id: decl_id, .. } =
                &mut decl
            {
                *decl_id = id(slot);
            }
            decl
        };
        let mutability = slotted(value_decl("View", "mut"), 0);
        let element = slotted(type_decl("View", "T"), 1);
        let origin = ParamDecl::Origin {
            id: id(2),
            name: "o".into(),
            origin: mojito_types::origin::OriginParamId(0),
            mutability: mojito_types::types::OriginMutability::Binder(ParamRef {
                id: id(0),
                name: "mut".into(),
            }),
            infer_only: false,
            keyword_only: false,
            lit: false,
            mlir_origin: None,
        };
        let width = slotted(value_decl("View", "n"), 3);
        let length = ParamContext::detached().decl_ref(id(3), "n", MetaTy::int());
        let mut view = structure(
            "View",
            mutability,
            vec![
                TyKind::Param {
                    binder: ParamRef {
                        id: id(1),
                        name: "T".into(),
                    },
                    bounds: Vec::new(),
                    callable_bound: None,
                    trait_param: None,
                }
                .into(),
                applied("Arr", TyArg::expr(length)),
            ],
        );
        view.param_decls.extend([element, origin, width]);
        let mut declarations = declarations();
        declarations.structs.push(view);
        let held = Held::of(&declarations);
        let reads = held.reads();
        assert_eq!(reads.layout("View"), positions(&[0, 1]));
        assert_eq!(reads.argument_reads("View", 2), positions(&[0, 1]));
        assert_eq!(reads.argument_reads("View", 4), positions(&[1, 3]));
        assert_eq!(reads.argument_reads("View", 3), LayoutReads::All);
    }

    /// Dropping a value reads the arguments of a struct that declares its
    /// destructor at the parameters that destructor kept (all of them when
    /// its removals are not at hand), through a struct that does not only
    /// where a field runs one, and nothing of a struct whose destruction
    /// runs no code.
    #[test]
    fn destruction_reads_declared_destructors_kept_parameters() {
        let held = Held::of(&declarations());
        let structs = held.reads();
        let n = value("f", "n");
        let nbox = applied("NBox", n.clone());
        let holder = held.ty(&applied("Holder", TyArg::Ty(nbox.clone())));
        let boxed = held.ty(&applied("Holder", TyArg::Ty(applied("Box", n.clone()))));
        let generic = held.ty(&applied("Holder", TyArg::Ty(param("f", "T"))));
        let nbox = held.ty(&nbox);
        let whole = held.arguments(&[n]);
        assert_eq!(structs.member_reads(nbox, "__deinit__"), whole);
        assert_eq!(structs.member_reads(holder, "__deinit__"), whole);
        assert!(structs.consulted().is_empty());
        assert_eq!(structs.member_reads(boxed, "__deinit__"), []);
        assert_eq!(
            structs.member_reads(generic, "__deinit__"),
            held.arguments(&[TyArg::Ty(param("f", "T"))])
        );
        assert_eq!(
            structs.member_symbols(holder, "__deinit__"),
            BTreeSet::from(["NBox.__deinit__".to_string()])
        );

        let removed = [ParamId::new("NBox", 0)];
        let removing = |symbol: &str| (symbol == "NBox.__deinit__").then_some(&removed[..]);
        let structs = StructReads::with_members(&held.ctx, &held.module, &removing);
        assert_eq!(structs.member_reads(nbox, "__deinit__"), []);
        assert_eq!(structs.member_reads(holder, "__deinit__"), []);
        assert_eq!(
            structs.consulted(),
            BTreeSet::from(["NBox.__deinit__".to_string()])
        );

        let keeping = |_: &str| Some(&[][..]);
        let structs = StructReads::with_members(&held.ctx, &held.module, &keeping);
        assert_eq!(structs.member_reads(nbox, "__deinit__"), whole);
    }
}
