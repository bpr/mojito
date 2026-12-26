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

use mojito_ast::lang_items::LangItem;
use mojito_checked::declarations::{Declarations, has_no_destructor};
use mojito_types::symbol_ref::SymbolRef;
use mojito_types::types::{ParamDecl, Ty, TyArg, TyKind, names_binder};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};

use crate::parameter_rules::Removals;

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
    declarations: &'d Declarations,
    removals: Option<&'d Removals<'a>>,
    layouts: RefCell<HashMap<String, LayoutReads>>,
    members: RefCell<HashMap<(String, &'static str), MemberNeeds>>,
    symbols: RefCell<HashMap<(Ty, &'static str), BTreeSet<String>>>,
    consulted: RefCell<BTreeSet<String>>,
}

impl<'d, 'a> StructReads<'d, 'a> {
    /// The reads of `declarations`' structs, a declared lifecycle member
    /// reading every argument of its struct.
    pub fn new(declarations: &'d Declarations) -> Self {
        Self {
            declarations,
            removals: None,
            layouts: RefCell::new(HashMap::new()),
            members: RefCell::new(HashMap::new()),
            symbols: RefCell::new(HashMap::new()),
            consulted: RefCell::new(BTreeSet::new()),
        }
    }

    /// The reads of `declarations`' structs, a declared lifecycle member
    /// whose removals `removals` answers reading only the arguments at the
    /// struct parameters it kept.
    pub fn with_members(declarations: &'d Declarations, removals: &'d Removals<'a>) -> Self {
        Self {
            removals: Some(removals),
            ..Self::new(declarations)
        }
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
    pub fn member_symbols(&self, ty: &Ty, member: &'static str) -> BTreeSet<String> {
        let key = (ty.clone(), member);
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
    /// an instance spells. The layout counts the struct's argument binders
    /// ([`ParamDecl::argument_binders`]); an instance may also spell each
    /// origin and each origin's `mut=` binder ([`ParamDecl::aligned_pairs`]),
    /// which no layout reads, as `LowerLIT` erases origins. A count that
    /// more than one spelling has, and they disagree, reads every argument.
    pub fn argument_reads(&self, name: &str, count: usize) -> LayoutReads {
        let reads = self.layout(name);
        let (LayoutReads::Positions(_), Some(structure)) =
            (&reads, self.declarations.structure(name))
        else {
            return reads;
        };
        let decls = &structure.param_decls;
        if ParamDecl::argument_binders(decls).count() == count {
            return reads;
        }
        let spellings: [&dyn Fn(&ParamDecl) -> bool; 3] =
            [&|_| true, &|decl| !decl.is_origin(), &|decl| {
                !decl.is_origin_mutability_binder(decls)
            }];
        let mut candidates = spellings.iter().filter_map(|spelled| {
            let positions: Vec<_> = decls
                .iter()
                .enumerate()
                .filter(|(_, decl)| spelled(decl))
                .map(|(index, _)| {
                    ParamDecl::argument_position(decls, index)
                        .is_some_and(|position| reads.reads(position))
                })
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
    pub fn member_reads(&self, ty: &Ty, member: &'static str) -> Vec<TyArg> {
        self.member_parts(ty, member, &mut Vec::new())
            .into_iter()
            .map(|(part, _)| part)
            .collect()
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
        let Some(structure) = self
            .declarations
            .structure(name)
            .filter(|_| !reads_every_argument)
        else {
            return LayoutReads::All;
        };
        if structure.param_decls.iter().any(is_variadic) || visiting.iter().any(|seen| seen == name)
        {
            return LayoutReads::All;
        }
        visiting.push(name.to_string());
        // A pointer field's pointee lowers to `none`.
        let parts: Vec<TyArg> = structure
            .fields
            .iter()
            .filter(|(_, field)| !field.is_pointer())
            .flat_map(|(_, field)| self.layout_parts(field, visiting))
            .collect();
        visiting.pop();
        let reads = LayoutReads::Positions(
            structure
                .argument_binders()
                .enumerate()
                .filter(|(_, decl)| parts.iter().any(|part| names(part, decl)))
                .map(|(position, _)| position)
                .collect(),
        );
        self.layouts
            .borrow_mut()
            .insert(name.to_string(), reads.clone());
        reads
    }

    /// The arguments an instance of the struct `name` gives its argument
    /// binders, whose positions the reads count.
    fn view_arguments<'t>(
        &self,
        name: &str,
        arguments: &'t [TyArg],
    ) -> std::borrow::Cow<'t, [TyArg]> {
        self.declarations
            .structure(name)
            .map_or(std::borrow::Cow::Borrowed(arguments), |structure| {
                structure.view_arguments(arguments)
            })
    }

    /// The parts of the field type `ty` its layout reads in full.
    fn layout_parts(&self, ty: &Ty, visiting: &mut Vec<String>) -> Vec<TyArg> {
        match ty.kind() {
            struct_ty
                if let Some((name, arguments)) = struct_ty.as_non_simd_struct()
                    && !arguments.is_empty() =>
            {
                let reads = self.layout_in(name, visiting);
                self.view_arguments(name, arguments)
                    .iter()
                    .enumerate()
                    .filter(|(position, _)| reads.reads(*position))
                    .flat_map(|(_, argument)| match argument {
                        TyArg::Ty(ty) => self.layout_parts(ty, visiting),
                        other => vec![other.clone()],
                    })
                    .collect()
            }
            TyKind::Tuple(items) | TyKind::RuntimePack(items) | TyKind::Variant(items) => items
                .iter()
                .flat_map(|item| self.layout_parts(item, visiting))
                .collect(),
            _ => vec![TyArg::Ty(ty.clone())],
        }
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
        ty: &Ty,
        member: &'static str,
        walk: &mut SymbolWalk,
        symbols: &mut BTreeSet<String>,
    ) -> bool {
        if walk.expanded.contains(ty) {
            return true;
        }
        let complete = match ty.kind() {
            struct_ty if let Some((name, arguments)) = struct_ty.as_non_simd_struct() => {
                let Some(structure) = self.declarations.structure(name) else {
                    return true;
                };
                if let Some(symbol) = structure.member(member) {
                    symbols.insert(symbol.to_string());
                    return true;
                }
                if walk.visiting.iter().any(|seen| seen == name) {
                    return false;
                }
                walk.visiting.push(name.to_string());
                let fields = structure.fields.iter().fold(true, |complete, (_, field)| {
                    self.member_symbols_in(field, member, walk, symbols) & complete
                });
                walk.visiting.pop();
                arguments
                    .iter()
                    .filter_map(|argument| match argument {
                        TyArg::Ty(argument) => Some(argument),
                        _ => None,
                    })
                    .fold(fields, |complete, argument| {
                        self.member_symbols_in(argument, member, walk, symbols) & complete
                    })
            }
            TyKind::Tuple(items) | TyKind::RuntimePack(items) | TyKind::Variant(items) => {
                items.iter().fold(true, |complete, item| {
                    self.member_symbols_in(item, member, walk, symbols) & complete
                })
            }
            TyKind::ComptimeList(item)
            | TyKind::VariadicPack(item)
            | TyKind::PopArray { element: item, .. } => {
                self.member_symbols_in(item, member, walk, symbols)
            }
            _ => true,
        };
        if complete {
            walk.expanded.insert(ty.clone());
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
        let structure = self.declarations.structure(name)?;
        if structure.param_decls.iter().any(is_variadic) {
            return None;
        }
        if let Some(symbol) = structure.member(member) {
            let removed = self.removals.and_then(|removals| removals(symbol))?;
            self.consulted.borrow_mut().insert(symbol.to_string());
            return Some(
                structure
                    .argument_binders()
                    .map(|decl| (!removed.contains(decl.id())).then_some(Need::Whole))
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
        let parts: Vec<(TyArg, Need)> = structure
            .fields
            .iter()
            .flat_map(|(_, field)| self.member_parts(field, member, visiting))
            .collect();
        visiting.pop();
        let needs = Some(
            structure
                .argument_binders()
                .map(|decl| {
                    parts
                        .iter()
                        .filter(|(part, _)| names(part, decl))
                        .map(|(part, need)| match (part, need) {
                            (TyArg::Ty(ty), Need::Member)
                                if matches!(ty.kind(), TyKind::Param { binder, .. }
                                    if binder.id == *decl.id()) =>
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
        ty: &Ty,
        member: &'static str,
        visiting: &mut Vec<String>,
    ) -> Vec<(TyArg, Need)> {
        match ty.kind() {
            TyKind::Param { .. } => vec![(TyArg::Ty(ty.clone()), Need::Member)],
            struct_ty
                if let Some((_, arguments)) = struct_ty.as_non_simd_struct()
                    && arguments.is_empty() =>
            {
                Vec::new()
            }
            struct_ty if let Some((name, arguments)) = struct_ty.as_non_simd_struct() => {
                match self.member_needs(name, member, visiting) {
                    None => arguments
                        .iter()
                        .map(|argument| (argument.clone(), Need::Whole))
                        .collect(),
                    Some(needs) => self
                        .view_arguments(name, arguments)
                        .iter()
                        .enumerate()
                        .flat_map(|(position, argument)| {
                            match (
                                needs.get(position).copied().unwrap_or(Some(Need::Whole)),
                                argument,
                            ) {
                                (None, _) => Vec::new(),
                                (Some(Need::Member), TyArg::Ty(ty)) => {
                                    self.member_parts(ty, member, visiting)
                                }
                                (Some(_), argument) => vec![(argument.clone(), Need::Whole)],
                            }
                        })
                        .collect(),
                }
            }
            TyKind::Tuple(items)
            | TyKind::RuntimePack(items)
            | TyKind::Variant(items)
            | TyKind::Overload(items) => items
                .iter()
                .flat_map(|item| self.member_parts(item, member, visiting))
                .collect(),
            TyKind::ComptimeList(item) | TyKind::VariadicPack(item) => {
                self.member_parts(item, member, visiting)
            }
            TyKind::Ref(_) | TyKind::KgenPointer { .. } | TyKind::Never => Vec::new(),
            pointer if pointer.is_pointer() => Vec::new(),
            _ if has_no_destructor(ty) => Vec::new(),
            _ => vec![(TyArg::Ty(ty.clone()), Need::Whole)],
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

const fn is_variadic(decl: &ParamDecl) -> bool {
    matches!(
        decl,
        ParamDecl::Type { variadic: true, .. } | ParamDecl::Value { variadic: true, .. }
    )
}

/// One [`StructReads::member_symbols`] walk's state.
#[derive(Default)]
struct SymbolWalk {
    /// The structs whose fields the walk is inside.
    visiting: Vec<String>,
    /// The types the walk expanded in full.
    expanded: HashSet<Ty>,
}

/// Whether the struct argument `part` names the binder `decl` declares.
fn names(part: &TyArg, decl: &ParamDecl) -> bool {
    let binder = decl.binder();
    match part {
        TyArg::Ty(ty) => names_binder(ty, &binder),
        TyArg::Val(_) => names_binder(
            &TyKind::Struct(SymbolRef::new(String::new()), vec![part.clone()]).into(),
            &binder,
        ),
        TyArg::Origin(..) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mojito_checked::declaration::{FunctionDeclaration, StructDeclaration};
    use mojito_types::origin::{Mutability, Origin};
    use mojito_types::param_expr::{MetaTy, ParamContext, ParamId, ParamRef};
    use mojito_types::symbol_ref::SymbolRef;
    use mojito_types::types::{SimdDtype, SimdWidth};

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

    fn destructor(name: &str) -> FunctionDeclaration {
        FunctionDeclaration {
            lowered_name: format!("{name}.__deinit__"),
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
            param_decls: Vec::new(),
            has_receiver: true,
            receiver_convention: None,
            param_conventions: Vec::new(),
            ret_ty: Ty::none(),
            returns_reference: false,
            result_convention: mojito_checked::checked::ResultConvention::Direct,
            raises: false,
            error_ty: None,
            ref_params: Vec::new(),
            receiver_ref: None,
            availability: Vec::new(),
            enclosing: None,
            region_binders: Vec::new(),
            inline: mojito_checked::declaration::InlineLevel::default(),
            provenance: mojito_checked::declaration::FunctionProvenance::default(),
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
            functions: vec![destructor("NBox")],
            traits: Vec::new(),
            imported: None,
            collectors: mojito_checked::declarations::CollectorParams::default(),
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
        let declarations = declarations();
        let reads = |name| StructReads::new(&declarations).layout(name);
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
        let reads = StructReads::new(&declarations);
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
        let declarations = declarations();
        let structs = StructReads::new(&declarations);
        let n = value("f", "n");
        let nbox = applied("NBox", n.clone());
        let holder = applied("Holder", TyArg::Ty(nbox.clone()));
        assert_eq!(structs.member_reads(&nbox, "__deinit__"), vec![n.clone()]);
        assert_eq!(structs.member_reads(&holder, "__deinit__"), vec![n.clone()]);
        assert!(structs.consulted().is_empty());
        let boxed = applied("Holder", TyArg::Ty(applied("Box", n.clone())));
        assert_eq!(
            structs.member_reads(&boxed, "__deinit__"),
            [] as [mojito_types::types::TyArg; 0]
        );
        let generic = applied("Holder", TyArg::Ty(param("f", "T")));
        assert_eq!(
            structs.member_reads(&generic, "__deinit__"),
            vec![TyArg::Ty(param("f", "T"))]
        );
        assert_eq!(
            structs.member_symbols(&holder, "__deinit__"),
            BTreeSet::from(["NBox.__deinit__".to_string()])
        );

        let removed = [ParamId::new("NBox", 0)];
        let removing = |symbol: &str| (symbol == "NBox.__deinit__").then_some(&removed[..]);
        let structs = StructReads::with_members(&declarations, &removing);
        assert_eq!(
            structs.member_reads(&nbox, "__deinit__"),
            [] as [mojito_types::types::TyArg; 0]
        );
        assert_eq!(
            structs.member_reads(&holder, "__deinit__"),
            [] as [mojito_types::types::TyArg; 0]
        );
        assert_eq!(
            structs.consulted(),
            BTreeSet::from(["NBox.__deinit__".to_string()])
        );

        let keeping = |_: &str| Some(&[][..]);
        let structs = StructReads::with_members(&declarations, &keeping);
        assert_eq!(structs.member_reads(&nbox, "__deinit__"), vec![n]);
    }
}
