//! Error taxonomy for each compiler boundary.
//!
//! Lexing, parsing, module linking, compile-time elaboration, semantic checking,
//! ownership analysis, and execution retain distinct error types so the driver
//! can report the stage that rejected a program without flattening diagnostics
//! into unstructured strings.

use crate::token::Token;
use std::fmt;

/// A declaration as its source spells it: a linked name
/// (`__module$std$hash$hasher$Hasher`, a module's own shadowing
/// `__module$$$main$$$len`) loses its module path.
pub fn declared_spelling(name: &str) -> &str {
    name.strip_prefix("__module$")
        .and_then(|rest| rest.rsplit('$').next())
        .unwrap_or(name)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LexError {
    IndentationError(usize),
    UnmatchedParenthesis(usize),
    UnexpectedCharacter(char, usize),
    InvalidInteger(usize),
    InvalidFloat(usize),
    UnterminatedString(usize),
    UnterminatedIdentifier(usize),
    InvalidEscape(char, usize),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ParseError {
    LexerError(LexError),
    UnexpectedToken(Token, String),
    /// A complete upstream-shaped sentence, rendered verbatim.
    Message(String),
    UnexpectedEof(String),
    UnknownType(String),
    At {
        err: Box<Self>,
        span: crate::token::Span,
    },
}

impl LexError {
    pub const fn byte_pos(&self) -> usize {
        match self {
            Self::IndentationError(pos)
            | Self::UnmatchedParenthesis(pos)
            | Self::UnexpectedCharacter(_, pos)
            | Self::InvalidInteger(pos)
            | Self::InvalidFloat(pos)
            | Self::UnterminatedString(pos)
            | Self::UnterminatedIdentifier(pos)
            | Self::InvalidEscape(_, pos) => *pos,
        }
    }
}

impl ParseError {
    #[must_use]
    pub fn at(self, span: crate::token::Span) -> Self {
        if self.byte_pos().is_some() {
            self
        } else {
            Self::At {
                err: Box::new(self),
                span,
            }
        }
    }

    pub const fn byte_pos(&self) -> Option<usize> {
        match self {
            Self::LexerError(err) => Some(err.byte_pos()),
            Self::At { span, .. } => Some(span.0),
            Self::UnexpectedToken(_, _)
            | Self::Message(_)
            | Self::UnexpectedEof(_)
            | Self::UnknownType(_) => None,
        }
    }
}

/// Errors from semantic checking, produced before HIR lowering. These cover
/// type, declaration, call, trait, convention, and locally decidable borrow rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeError {
    UndefinedVariable(String),
    /// A trait member named through its trait (`Trait.method(x)`), which
    /// upstream rejects.
    DirectTraitMemberAccess,
    /// Two traits a struct conforms to give requirement `method` different
    /// defaults, and the struct spells neither.
    ConflictingTraitDefaults {
        method: String,
        original: String,
        conflicting: String,
    },
    /// An inherited default's compile-time parameter is named like one of
    /// its conformer's own parameters.
    TraitDefaultParameterConflict(String),
    /// A struct's conformance list names trait `0` more than once, with
    /// constraints that compile to different conditions.
    RepeatedConformance(String),
    /// A struct's conformance list both lists trait `0` and opts out of it
    /// with `not`.
    ConformanceListedAndOptedOut(String),
    /// A struct's conformance list opts out of trait `0` with `not` more
    /// than once.
    ConformanceOptedOutTwice(String),
    /// A position that names a concrete type (a result, a struct field, an
    /// uninitialized local, a type argument) spelled a parametric struct
    /// with parameters left unbound; the payload is the type as shown
    /// (`W[_]`).
    NotConcrete(String),
    /// A `comptime` binding's annotation names a parametric struct with
    /// parameters left unbound, so its value cannot be constructed; the
    /// payload is the type as shown (`W[_]`).
    ParametricConstruction(String),
    /// A storage annotation omitted an explicit parameter the position cannot
    /// infer (origin slots infer only from constructor value arguments).
    CannotInferParam {
        name: String,
        param: String,
    },
    /// An infer-only parameter's type reads a later parameter the caller
    /// binds explicitly (`m` of `def f[m: Bool, o: Origin[mut=m]]`, whose
    /// implicit `_mlir_origin` binder is inferred ahead of `m`).
    InferredDependsOnExplicit {
        ty: String,
        param: String,
    },
    /// An executable statement appeared at module scope. Mojo modules contain
    /// declarations and compile-time constants; runtime work belongs in a
    /// function such as `main`.
    InvalidModuleScope(String),
    /// A raising operation appeared outside a `raises` function or protected
    /// `try` body.
    UnhandledRaise(String),
    /// A `with` statement's manager does not satisfy the context-manager
    /// protocol; the text is upstream's diagnostic verbatim.
    ContextManager(String),
    /// A `for` loop's iterator does not satisfy the raising `__next__`
    /// protocol; the text is upstream's diagnostic verbatim.
    IteratorProtocol(String),
    RaiseTypeMismatch {
        expected: String,
        found: String,
    },
    /// A handling `try` body raises `types`, which have no common type and
    /// do not all convert to `Error`; the text is upstream's diagnostic.
    TryErrorUnification {
        types: Vec<String>,
    },
    /// A `try` body raises `types`, distinct in first-raise order, that no
    /// `except` clause takes; the text is upstream's diagnostic.
    UnhandledTryErrors {
        types: Vec<String>,
    },
    /// A non-`Copyable` value is used where it would be copied (bound to a new
    /// variable, passed by value, returned, …). Mojo move-only semantics: transfer
    /// it with `^`, or make the type `Copyable`. `ty` is the type; `context` is the
    /// site (e.g. `variable 'b'`).
    NonCopyable {
        ty: String,
        context: String,
    },
    /// A Copyable-but-not-ImplicitlyCopyable place was used in an owned-value
    /// position without an explicit transfer or copy.
    ImplicitCopy {
        ty: String,
        context: String,
        transferable: bool,
        copyable: bool,
    },
    ExplicitDestroy {
        var: String,
        message: String,
        problem: String,
    },
    /// A name used in call position is not function-typed.
    NotCallable {
        name: String,
        ty: String,
    },
    ArityMismatch {
        name: String,
        expected: usize,
        got: usize,
    },
    /// Re-declaring a name already bound in the same scope.
    Redeclaration(String),
    /// A block reaches an `hlcf.unreachable` marker that carries this
    /// fallthrough error (a `guard`'s `else` that may fall through).
    FallthroughError(String),
    /// Two traits' requirements of one associated member whose types do
    /// not agree: `found` is the first one met, `expected` the other
    /// trait's, each spelled as upstream spells its type.
    InvalidRedefinition {
        name: String,
        found: String,
        expected: String,
    },
    /// A declaration whose signature's resolution reaches the declaration
    /// itself (`W.a` returning `type_of(self.b())` while `b` returns
    /// `type_of(self.a())`). Carries the declaration's dotted name.
    RecursiveReference(String),
    /// A free or nested function uses a word reserved for future Mojo syntax.
    /// These words remain lexer-level identifiers so later syntax can adopt
    /// them contextually.
    ReservedName(String),
    /// A decorator whose operands, or whose combination with another
    /// decorator on the same declaration, the pin rejects. Carries the
    /// pin's message.
    InvalidDecorator(String),
    /// A use of a function its `@unavailable` decorator withdraws, the
    /// call selecting it or a reference naming it. Carries the pin's
    /// message: the decorator's reason, or its `use=` replacement.
    Unavailable(String),
    /// A method's `self` annotation the pin rejects: a non-`Self` type on a
    /// receiver other than an initializer's `out self`, or a refined
    /// `out self` type that is not an instance of the enclosing struct or
    /// moves one of its parameters, or two initializers that differ only
    /// in their refined types. Carries the pin's message.
    InvalidReceiver(String),
    /// An `__accesses(...)` clause that names no origin its function can
    /// reach, or refines one it may not. Carries the pin's message.
    InvalidAccesses(String),
    /// An address builtin's operand of the wrong MLIR type
    /// (`__get_litref_as_mvalue` of a value that is no `!lit.ref`).
    /// Carries the pin's message.
    InvalidAddressOperand(String),
    /// An operator special method declared where or how the pin rejects
    /// it: as a global function, as a static method, or with an operand
    /// count its operator does not take (`'__add__' requires 2 operands`).
    /// Carries the pin's message.
    InvalidSpecialMethod(String),
    /// A bare assignment (`x = e` or `a, b = e`) targets a name that is not in
    /// scope. Mojito requires `var` to declare a new variable.
    AssignToUndeclared(String),
    /// Assignment attempted through an immutable binding, such as an ordinary
    /// function parameter. Mojo function arguments are immutable unless their
    /// convention makes them writable (`mut`, `ref`, `out`).
    ImmutableBinding(String),
    /// A sequence destructuring target that is not a mutable place: a
    /// subscript whose getter yields no mutable reference.
    NotMutableInCollectionLiteral(String),
    /// An augmented assignment whose destination binding is immutable.
    ImmutableInPlaceDestination(String),
    /// An assignment whose target expression is no mutable place, such as
    /// a call's by-value result: the pin names no operand.
    ImmutableExpression,
    /// An augmented assignment whose destination expression is no mutable
    /// place: the pin names no operand.
    ImmutableInPlaceExpression,
    /// A `^` transfer out of a place rooted at an immutable binding, such as
    /// a parameter with no owning convention.
    ImmutableTransfer(String),
    /// A `^` transfer whose source reaches no tracked root through field
    /// projections: a subscript element, a `ref` binding, or a loop binder.
    UntrackedTransfer,
    /// A `^` transfer out of a capture a closure holds by reference (`mut`
    /// or `ref`).
    IndirectTransfer,
    /// A `^` transfer out of a compile-time binding (a value parameter, a
    /// `comptime for` variable): a parameter is a value, not storage.
    ParameterTransfer,
    /// A run-time value, such as a capture-list closure's storage, bound to
    /// a compile-time parameter.
    DynamicParameterValue,
    /// A capturing lambda bound to a compile-time parameter.
    CapturingLambdaParameter,
    /// A call constructs its result in the assignment's target, whose type
    /// cannot be moved, and one of its arguments reaches that target.
    AliasingResultArgument {
        parameter: String,
        /// The argument reaches it mutably.
        mutable: bool,
        callee: String,
        initializer: bool,
    },
    /// A `mut self` method call whose direct argument carries a borrow of the
    /// receiver's storage (`s += s.rstrip()`).
    AliasingMutableReceiverArgument {
        parameter: String,
        callee: String,
    },
    /// Two arguments of one call (the receiver included) reach overlapping
    /// caller storage with a mutable path on at least one side, through an
    /// argument's own place or an origin its declared type carries. The
    /// two are named in argument order, each with whether it reaches the
    /// overlap mutably.
    AliasingArguments {
        first: String,
        first_mutable: bool,
        second: String,
        second_mutable: bool,
        callee: String,
        /// The call is a type's initializer (a tuple literal's).
        initializer: bool,
    },
    /// An interior origin is used at a tag only an instantiation decides: a
    /// call result over one (`g[name, origin_of(l)]()` over
    /// `-> ref[o._get_owned_interior[name]] T`), or a `ref` parameter
    /// declared at one, which upstream rejects.
    ParametricInteriorTag,
    /// A reference return is rooted in storage not named by its declared origin.
    ReturnsReferenceToLocal,
    /// A reference return names storage within its declared origin but not
    /// that origin itself (a field of the declared owner, an element of the
    /// declared container).
    ReturnOriginIncompatible,
    /// A result names the origin of a parameter or receiver whose type is,
    /// or might expand to, `RegisterPassable` (`ty` is `None` for the
    /// latter): a register-passed value has no memory to borrow.
    ReturnedOriginRegisterPassable {
        place: String,
        ty: Option<String>,
    },
    /// A `case` pattern that cannot apply to its subject: the wrong tuple
    /// arity or a non-tuple subject under a tuple pattern, a struct
    /// pattern over another type, with a positional argument, or naming a
    /// field twice. The message is the pin's.
    MatchPattern(String),
    /// An origin specifier or a `ref` binding (`context`) names a read
    /// value of a register-passable type.
    NoMemoryOrigin {
        ty: String,
        context: String,
    },
    /// An origin-bearing pointer would outlive the checked storage it
    /// designates, e.g. returning `Pointer(to=local)`.
    PointerEscapesOrigin,
    /// A function value tried to escape by being returned (downward funargs
    /// only). The static counterpart of `RuntimeError::ClosureEscape`.
    ClosureEscape,
    /// A parametric function read as a runtime value, which binds none of
    /// its parameters: the pin's "cannot use parametric function as a
    /// runtime closure", naming the first unbound parameter and the type it
    /// declares when one is known.
    ParametricRuntimeClosure {
        unbound: Option<(String, String)>,
    },
    /// `return` appearing outside any function body.
    ReturnOutsideFunction,
    /// `break` appearing outside any loop.
    BreakOutsideLoop,
    /// `continue` appearing outside any loop.
    ContinueOutsideLoop,
    /// An inferred type did not match the one required by its context (a
    /// variable annotation, a declared return type, or a parameter type).
    TypeMismatch {
        expected: String,
        found: String,
        context: String,
    },
    /// Two values merging into one result (a conditional expression's
    /// arms, a list or set display's elements) where each converts to the
    /// other's type, or both to different materialization targets:
    /// upstream's ambiguous `findCommonType`.
    AmbiguousMerge {
        left: String,
        right: String,
    },
    /// Two values merging into one result where neither converts to the
    /// other's type nor both to one materialization target.
    IncompatibleMerge {
        left: String,
        right: String,
    },
    /// A struct value whose origin arguments differ from the ones its
    /// destination names (`p = P(Pointer(to=ys))` over a `P[origin_of(xs)]`
    /// binding): the origin is part of the struct's identity, as upstream.
    OriginIdentityMismatch {
        found: String,
        expected: String,
    },
    /// A type bound where its annotation declares a value (`comptime x:
    /// Int = T`): the type's metatype (`found`, a binder's trait bound or
    /// `AnyStruct[S]`) converts to no value type, as upstream.
    MetatypeConversion {
        found: String,
        expected: String,
    },
    /// A read of a constrained compile-time constant (`comptime C: Int
    /// where (...) = ...`), a generator type, whose `where` clause the read
    /// cannot prove (`found` spells the generator, `__generator_type Int
    /// where False`): upstream converts the generator to its result type
    /// only under a proven constraint.
    GeneratorConversion {
        found: String,
        expected: String,
    },
    /// A struct type bound where its annotation declares an instance of
    /// that struct (`comptime x: Int = Int`).
    TypeAsInstance(String),
    /// A type passed where a call declares a run-time value (`f(Int)` over
    /// `def f(x: Int)`): the type's metatype (`found`, `AnyStruct[S]` or a
    /// binder's trait bound) converts to no value type, as upstream. When
    /// `found` is the metatype of `expected` itself, the pin suggests
    /// instantiating the type.
    MetatypeArgument {
        callee: String,
        param: String,
        found: String,
        expected: String,
    },
    /// An operator applied to operand type(s) it is not defined for.
    BadOperator {
        op: String,
        operands: String,
    },
    /// An augmented assignment (`OP=`) on a user-defined value whose type does
    /// not define the required in-place dunder (`+=` needs `__iadd__`, …). Mojo
    /// dispatches augmented assignment to the dedicated in-place method and does
    /// not fall back to the ordinary binary operator.
    MissingInPlaceOperator {
        op: String,
        ty: String,
    },
    /// A type annotation named an identifier that is not a known type/struct.
    UnknownType(String),
    /// Field access on a value whose type has no such field.
    NoSuchField {
        object_type: String,
        field: String,
    },
    /// Associated type/comptime member lookup in type position failed.
    NoSuchAssociatedType {
        object_type: String,
        member: String,
    },
    /// Method call on a value whose type has no such method.
    NoSuchMethod {
        object_type: String,
        method: String,
    },
    /// Constructing a struct that has no constructor (no `@fieldwise_init`).
    NoConstructor(String),
    /// A struct declares both `@fieldwise_init` and a hand-written `__init__`
    /// (each defines a constructor — the decorator *generates* `__init__`).
    ConflictingConstructor(String),
    /// A type-parameter bound named a trait that is not a recognized built-in
    /// (user-defined traits are not supported yet).
    UnknownTrait(String),
    /// A leading-dot contextual member reference (`.red`) could not resolve
    /// its base type: no contextual type was available, or the expected type
    /// cannot supply members (non-struct or generic).
    ContextualMember {
        member: String,
        reason: String,
    },
    /// A parameterized type was applied to the wrong number of type arguments
    /// (e.g. `Pair[Int, Int]` for a one-parameter `Pair`, or type arguments on a
    /// non-generic type).
    WrongTypeArgCount {
        name: String,
        expected: usize,
        got: usize,
    },
    /// `Self.T` used where `T` is not a type parameter of the enclosing struct
    /// (or outside any struct).
    UnknownSelfParam(String),
    /// A member called or read through a struct type as a value
    /// (`Color.nope()`, `P[Int].m`) that the struct does not declare.
    NoTypeAttribute {
        type_name: String,
        attribute: String,
    },
    /// A member read (`T.Z`) through a type parameter whose bound requires
    /// no member of that name.
    NoTraitAttribute {
        trait_name: String,
        attribute: String,
    },
    /// The enclosing struct's own parameter spelled bare (`T`, `n`) inside
    /// its body, where Mojo requires `Self.T` / `Self.n`.
    UnqualifiedStructParam(String),
    /// An overloaded function named bare where a value is formed
    /// (`comptime h = f`): no reference selects one declaration.
    OverloadedReference(String),
    /// An overloaded function named where a value of the type `expected`,
    /// which is no function's, is taken.
    FunctionConversion {
        expected: String,
    },
    /// The functions sharing `name`, none of which is of the function type
    /// `expected`.
    NoOverloadOfType {
        name: String,
        expected: String,
    },
    /// The functions sharing `name`, several of which are of the function
    /// type `expected`.
    AmbiguousOverloadOfType {
        name: String,
        expected: String,
    },
    /// `Self.field` in a compile-time position (a bracket slot, an alias),
    /// where only a parameter or an associated member is in scope.
    InstanceFieldWithoutInstance {
        field: String,
        ty: String,
    },
    /// A `comptime` member read through a struct left unbound (`S.Y`) whose
    /// value depends on the unbound `parameter` (`S.T`).
    UnboundParameterMember {
        member: String,
        parameter: String,
    },
    /// A parameter `member` read through the application `subject` that
    /// leaves it unbound (`Q[_].mut`), as upstream reports it.
    UnboundParameterRead {
        member: String,
        subject: String,
    },
    /// A field typed by a bare struct type parameter whose bounds do not
    /// prove `Deinitable`, in a struct that declares no `Deinitable`
    /// conformance to discharge it.
    FieldNotDeinitable {
        field: String,
        ty: String,
    },
    /// An enum case's payload type `ty` that does not conform to
    /// `trait_name`, which every payload must (`Deinitable`) or which the
    /// enum declares (`Copyable`, `ImplicitlyCopyable`).
    EnumPayloadNotConforming {
        case: String,
        trait_name: String,
        ty: String,
    },
    /// An `enum` case called as a constructor (`Color.red()`): an enum case
    /// is a value, never constructed.
    EnumCaseCalled {
        enum_name: String,
        case: String,
    },
    /// A trait spelled where a stored type goes: `storage` is "struct
    /// fields" or "union case payloads".
    TraitTypedStorage {
        storage: &'static str,
        trait_name: String,
    },
    /// A generic call/construction could not solve a type parameter from the
    /// argument types (no explicit type-argument syntax exists to supply it).
    CannotInferTypeParam {
        name: String,
        param: String,
    },
    /// An argument of a bare parametric type leaves a binder its
    /// auto-parameterization declared unsolved (`f(n)` over `def f(x:
    /// IntLiteral)` with `n: Int`), spelled as the pin does (`x.value`).
    UnresolvedArgumentParameter {
        callee: String,
        argument: String,
        from: String,
        to: String,
        parameter: Box<str>,
    },
    /// A solved type argument does not conform to a type parameter's declared
    /// trait bound (`f[T: Quackable](...)` called with a non-`Quackable` type).
    TraitNotSatisfied {
        param: String,
        ty: String,
        trait_name: String,
        /// The first concrete missing field or operation, when the checker can
        /// identify one without obscuring the primary bound failure.
        reason: Option<String>,
    },
    /// A struct declares conformance to a trait but is missing a required method.
    MissingTraitMethod {
        struct_name: String,
        trait_name: String,
        method: String,
    },
    /// A struct's method exists but does not match the trait's required signature.
    TraitMethodMismatch {
        struct_name: String,
        trait_name: String,
        method: String,
    },
    /// A struct declares conformance to a trait but is missing a required
    /// associated compile-time member.
    MissingTraitComptimeMember {
        struct_name: String,
        trait_name: String,
        member: String,
    },
    /// A struct's associated compile-time member exists but has the wrong
    /// compile-time kind or type for the trait requirement.
    TraitComptimeMemberMismatch {
        struct_name: String,
        trait_name: String,
        member: String,
    },
    /// A compile-time argument whose type is not its parameter's: a trait
    /// that does not refine a trait-valued parameter's bound (`g[Movable]()`
    /// for `Tr: type_of(Copyable)`), or a type or value given for one. The
    /// bracket of a function value has no declaration to name as its callee.
    ParamValueType {
        callee: Option<String>,
        param: String,
        expected: String,
        found: String,
    },
    /// [`Self::ParamValueType`] in a type's application rather than a
    /// call's (`C[origin_of(x)]` for `struct C[os: OriginSet]`).
    TypeParamValueType {
        owner: String,
        param: String,
        expected: String,
        found: String,
    },
    /// A raw list argument whose element does not convert to its
    /// parameter's (`KGENParamList[AnyType]` for `KGENParamList[Tr]` over
    /// `Tr: type_of(Copyable)`, or a list of values for a list of types).
    ParamListConversion {
        param: String,
        from: String,
        to: String,
    },
    /// A value parameter was declared with a type other than `Int` (the only
    /// value-parameter type supported).
    BadValueParamType {
        name: String,
        ty: String,
    },
    /// An expression used in a compile-time position (`comptime NAME = …`, or a
    /// value-parameter argument) is not a constant `Int` expression.
    NotComptime(String),
    /// A compile-time collection read as a runtime value: `Array`, `Dict`,
    /// and `Set` are not implicitly copyable, so they cross only through
    /// `materialize[...]()`. Carries the collection's type as written.
    ComptimeCrossing(String),
    /// A runtime binding initialized with a type (`var x = Pair`), which has
    /// no runtime value. Carries the binding's name.
    DynamicTypeValue(String),
    /// A parameter default names runtime storage (an enclosing local or a
    /// parameter): a default is evaluated at compile time.
    DynamicDefault(String),
    /// A `SIMD` element-type argument was not a recognized `DType.<name>`.
    BadDtype(String),
    /// A SIMD width was not a positive integer.
    BadSimdWidth(String),
    /// A subscript `v[i]` was applied to a non-SIMD value.
    NotIndexable(String),
    /// A subscript of a type that declares `__setitem__` but no
    /// `__getitem__`: the store has no element type to convert its value to.
    SetterWithoutGetter(String),
    /// A function with a non-`None` return type can fall off the end without
    /// returning (does not return on every path).
    MissingReturn(String),
    /// A mutating `List` method (`append`/`pop`) was called on something other
    /// than a plain list variable (mojito has no general member-write, so the
    /// receiver must be a variable whose list can be mutated in place).
    MutationRequiresVariable(String),
    /// A field of `self` was written (`self.x = e`) in a method whose receiver is
    /// a read-only `self`. Mutating `self` requires the `mut self` convention.
    ImmutableSelf,
    /// The left side of an assignment is not a valid place (a variable, or a
    /// field/index chain rooted at one).
    InvalidAssignTarget(String),
    /// A valid-Mojo construct that mojito **parses** (and the AST carries) but
    /// does not implement — flagged at check time because it can't be
    /// meaningfully type-checked (e.g. a `def` with `*args`, `**kwargs`, argument
    /// conventions, or `/`/`*` markers; a keyword-argument call to a method).
    /// Carries a message describing the feature. The runtime analog is
    /// `RuntimeError::Unsupported`.
    Unsupported(String),
    /// A compiler phase received state that violates a contract established by
    /// an earlier phase. This is a Mojito bug, not an error in the source file.
    InvariantViolation(String),
    /// Source validation met a use of an unbound variadic pack or a reflected
    /// symbolic type it has no symbolic rule for. It is no verdict on the
    /// program: validation leaves that one body to the per-instantiation
    /// check.
    SymbolicBoundary(String),
    /// A call whose arguments don't match the callee's parameters in a way arity
    /// alone doesn't capture: an unknown keyword name, a parameter bound twice
    /// (positionally and by keyword, or a duplicate keyword), or a required
    /// parameter left unbound. `reason` describes the specific problem.
    BadCall {
        func: String,
        reason: String,
    },
    /// A value consumed inside a `try` body is used in its `except` arm: the
    /// consuming call may have raised after taking it.
    UninitializedUse {
        var: String,
    },
    /// No overload of a built-in callable accepts the argument (`len` on a
    /// value that is not `Sized`).
    NoMatchingFunction {
        name: String,
    },
    /// An `@explicit_destroy` value was abandoned — left at scope end,
    /// overwritten, or discarded — without reaching a named destructor.
    Abandoned {
        var: String,
        message: String,
    },
    /// A value typed by a type parameter whose bounds do not prove
    /// `Deinitable` reached the end of its scope without being explicitly
    /// destroyed (moved on or consumed).
    LinearAbandoned {
        var: String,
        message: String,
    },
    /// A value that must be explicitly destroyed (an `@explicit_destroy`
    /// value, or `linear`: one typed by a non-`Deinitable` type parameter)
    /// was still owned where an error is thrown past it.
    AbandonedOnRaise {
        var: String,
        message: String,
        linear: bool,
    },
    /// A `ref[<exact origin>]` parameter (`ImmStaticOrigin`,
    /// `ImmUntrackedOrigin`, `MutUntrackedOrigin`) received an actual whose
    /// origin is not that origin. The call site rewrites it into a `BadCall`
    /// naming the function and parameter.
    RefOriginMismatch {
        slot: usize,
        ty: String,
        expected: String,
        actual: String,
    },
    /// A `ref` parameter received a place in an address space other than
    /// the one its clause names (`AddressSpace.generic` for a clause naming
    /// none). The call site rewrites it into a `BadCall` naming the
    /// function and parameter.
    RefAddressSpaceMismatch {
        slot: usize,
        ty: String,
        expected: u32,
        actual: u32,
    },
    /// A `ref` receiver whose clause's origin is mutable
    /// (`ref[o] self` over `o: MutOrigin`) received an immutable place. The
    /// call site rewrites it into a `BadCall` naming the function and
    /// parameter.
    RefMutabilityMismatch {
        slot: usize,
        ty: String,
    },
    /// A reference-returning body returned a place in an address space
    /// other than the one its result clause names.
    ReturnAddressSpaceIncompatible {
        found: u32,
        expected: u32,
    },
}

impl fmt::Display for LexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IndentationError(pos) => write!(f, "Indentation error at byte {pos}"),
            Self::UnmatchedParenthesis(pos) => {
                write!(f, "Unmatched closing parenthesis at byte {pos}")
            }
            Self::UnexpectedCharacter(c, pos) => {
                write!(f, "Unexpected character '{c}' at byte {pos}")
            }
            Self::InvalidInteger(pos) => {
                write!(f, "Invalid integer literal starting at byte {pos}")
            }
            Self::InvalidFloat(pos) => {
                write!(f, "Invalid float literal starting at byte {pos}")
            }
            Self::UnterminatedString(pos) => {
                write!(f, "Unterminated string literal starting at byte {pos}")
            }
            Self::UnterminatedIdentifier(pos) => {
                write!(f, "Unterminated backtick identifier starting at byte {pos}")
            }
            Self::InvalidEscape(c, pos) => {
                write!(f, "Invalid string escape '\\{c}' at byte {pos}")
            }
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LexerError(err) => write!(f, "Lexer error: {err}"),
            Self::UnexpectedToken(token, msg) => {
                write!(f, "Unexpected token {token:?}: {msg}")
            }
            Self::Message(msg) => write!(f, "{msg}"),
            Self::UnexpectedEof(msg) => write!(f, "Unexpected EOF: {msg}"),
            Self::UnknownType(name) => write!(f, "Unknown type '{name}'"),
            Self::At { err, span } => write!(f, "{err} at byte {}", span.0),
        }
    }
}

impl fmt::Display for TypeError {
    #[allow(clippy::too_many_lines, reason = "TODO: split this pass")]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UndefinedVariable(name) => write!(f, "Undefined variable '{name}'"),
            Self::DirectTraitMemberAccess => {
                write!(f, "Direct access of trait members is not supported.")
            }
            Self::ConflictingTraitDefaults {
                method,
                original,
                conflicting,
            } => write!(
                f,
                "trait method requirement '{method}' has conflicting default implementations \
                 in '{original}' and '{conflicting}'; you must implement it manually"
            ),
            Self::TraitDefaultParameterConflict(name) => write!(
                f,
                "name conflict between parameter '{name}' in the default trait method and a \
                 parameter in the struct"
            ),
            Self::RepeatedConformance(name) => write!(
                f,
                "trait '{name}' appears multiple times in the conformance list with different \
                 constraints"
            ),
            Self::ConformanceListedAndOptedOut(name) => write!(
                f,
                "trait '{name}' must not be listed and also opted out with 'not'; remove one of \
                 the entries"
            ),
            Self::ConformanceOptedOutTwice(name) => write!(
                f,
                "trait '{name}' must be opted out at most once; remove the duplicate 'not'"
            ),
            Self::NotConcrete(shown) => write!(
                f,
                "'{shown}' is not concrete, use '[]' to bind missing parameters"
            ),
            Self::ParametricConstruction(shown) => write!(
                f,
                "cannot construct a value with parametric type: '{shown}'"
            ),
            Self::CannotInferParam { name, param } => write!(
                f,
                "'{name}' failed to infer parameter '{param}'; specify the parameter or use '_' or '...' to unbind the parameter explicitly"
            ),
            Self::InferredDependsOnExplicit { ty, param } => write!(
                f,
                "inferred parameter of type '{ty}' cannot depend on non-inferred parameter '{param}'"
            ),
            Self::InvalidModuleScope(statement) => write!(
                f,
                "{statement} is not allowed at file scope; move executable code into a function body"
            ),
            Self::UnhandledRaise(operation) => write!(
                f,
                "{operation} requires a surrounding 'try' block or enclosing function to declare 'raises'"
            ),
            Self::ContextManager(message) | Self::IteratorProtocol(message) => f.write_str(message),
            Self::RaiseTypeMismatch { expected, found } => write!(
                f,
                "raising operation produces '{found}', but this context propagates '{expected}'"
            ),
            Self::TryErrorUnification { types } => write!(
                f,
                "cannot find a unified error type for the try body: {}",
                types.join(", ")
            ),
            Self::UnhandledTryErrors { types } => write!(
                f,
                "unhandled error types in try body: {}",
                types
                    .iter()
                    .map(|ty| format!("'{ty}'"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::NonCopyable { ty, context } => write!(
                f,
                "cannot copy non-Copyable type '{ty}' ({context}); transfer it with '^' \
                 or make '{ty}' Copyable"
            ),
            Self::ImplicitCopy {
                ty,
                context,
                transferable,
                copyable,
            } => {
                write!(
                    f,
                    "value of type '{ty}' cannot be implicitly copied, it does not conform to 'ImplicitlyCopyable' ({context})"
                )?;
                if *transferable {
                    write!(f, "; consider transferring the value with '^'")?;
                }
                if *copyable {
                    write!(f, "; you can copy it explicitly with '.copy()'")?;
                }
                Ok(())
            }
            Self::ExplicitDestroy {
                var,
                message,
                problem,
            } => write!(
                f,
                "explicit-destroy obligation for '{var}' {problem}: {message}"
            ),
            Self::NotCallable { name, ty } => {
                write!(f, "'{name}' has type {ty} and is not callable")
            }
            Self::ArityMismatch {
                name,
                expected,
                got,
            } => {
                write!(f, "'{name}' expects {expected} argument(s), got {got}")
            }
            Self::Redeclaration(name) => {
                write!(f, "'{name}' is already declared in this scope")
            }
            Self::FallthroughError(message) => write!(f, "{message}"),
            Self::InvalidRedefinition {
                name,
                found,
                expected,
            } => write!(
                f,
                "invalid redefinition of '{name}': cannot convert '{found}' to the other trait's member's type '{expected}'"
            ),
            Self::RecursiveReference(name) => {
                write!(
                    f,
                    "attempt to resolve a recursive reference to declaration '{name}'"
                )
            }
            Self::ReservedName(name) => {
                write!(f, "'{name}' is a reserved word and cannot name a function")
            }
            Self::InvalidDecorator(message)
            | Self::Unavailable(message)
            | Self::InvalidReceiver(message)
            | Self::InvalidAccesses(message)
            | Self::InvalidAddressOperand(message)
            | Self::InvalidSpecialMethod(message) => f.write_str(message),
            Self::ImmutableBinding(name) => {
                write!(f, "expression must be mutable in assignment ('{name}')")
            }
            Self::NotMutableInCollectionLiteral(place) => {
                write!(
                    f,
                    "expression must be mutable in collection literal ({place})"
                )
            }
            Self::ImmutableInPlaceDestination(name) => {
                write!(
                    f,
                    "expression must be mutable for in-place operator destination ('{name}')"
                )
            }
            Self::ImmutableExpression => f.write_str("expression must be mutable in assignment"),
            Self::ImmutableInPlaceExpression => {
                f.write_str("expression must be mutable for in-place operator destination")
            }
            Self::ImmutableTransfer(name) => {
                write!(f, "cannot transfer out of immutable reference ('{name}')")
            }
            Self::UntrackedTransfer => {
                write!(f, "expression does not designate a value with an origin")
            }
            Self::IndirectTransfer => {
                write!(f, "cannot consume indirect references to values")
            }
            Self::DynamicParameterValue => {
                write!(f, "cannot use a dynamic value in a parameter list")
            }
            Self::CapturingLambdaParameter => {
                write!(f, "cannot use a capturing lambda in type parameter")
            }
            Self::ParameterTransfer => write!(
                f,
                "cannot transfer from a parameter expression; did you want to introduce a local 'var'?"
            ),
            Self::AliasingResultArgument {
                parameter,
                mutable,
                callee,
                initializer,
            } => {
                let access = if *mutable { "mutably" } else { "immutably" };
                let call = if *initializer {
                    "initializer call"
                } else {
                    "call"
                };
                write!(
                    f,
                    "aliasing values passed {access} to '{parameter}' argument and \
                     constructed as a result in '{callee}' {call}"
                )
            }
            Self::AliasingMutableReceiverArgument { parameter, callee } => write!(
                f,
                "aliasing values passed mutably to 'self' argument and passed immutably \
                 to '{parameter}' argument in '{callee}' call"
            ),
            Self::AliasingArguments {
                first,
                first_mutable,
                second,
                second_mutable,
                callee,
                initializer,
            } => {
                let access = |mutable: bool| if mutable { "mutably" } else { "immutably" };
                write!(
                    f,
                    "aliasing values passed {} to '{first}' argument and passed {} \
                     to '{second}' argument in '{callee}' {}",
                    access(*first_mutable),
                    access(*second_mutable),
                    if *initializer {
                        "initializer call"
                    } else {
                        "call"
                    }
                )
            }
            Self::AssignToUndeclared(name) => {
                write!(
                    f,
                    "cannot assign to undeclared variable '{name}'; declare it with `var {name} = …`"
                )
            }
            Self::ParametricInteriorTag => {
                write!(
                    f,
                    "interior origin name must be a string literal, it cannot be parametric \
                     when used"
                )
            }
            Self::ReturnsReferenceToLocal => {
                write!(
                    f,
                    "returned reference escapes storage outside its declared origin"
                )
            }
            Self::ReturnOriginIncompatible => {
                write!(
                    f,
                    "cannot return reference with incompatible origin: the returned place lies within the declared origin but is not that origin"
                )
            }
            Self::ReturnedOriginRegisterPassable {
                place,
                ty: Some(ty),
            } => {
                write!(
                    f,
                    "cannot return '{place}'s origin, because it has RegisterPassable type '{ty}'"
                )
            }
            Self::ReturnedOriginRegisterPassable { place, ty: None } => {
                write!(
                    f,
                    "cannot return '{place}'s origin, because it might expand to a RegisterPassable type"
                )
            }
            Self::MatchPattern(message) => write!(f, "{message}"),
            Self::NoMemoryOrigin { ty, context } => {
                write!(
                    f,
                    "value of type '{ty}' doesn't have a memory origin in {context}"
                )
            }
            Self::PointerEscapesOrigin => {
                write!(
                    f,
                    "returned pointer escapes storage outside its declared origin"
                )
            }
            Self::ClosureEscape => {
                write!(
                    f,
                    "closures cannot escape their defining scope (downward funargs only)"
                )
            }
            Self::ParametricRuntimeClosure { unbound } => {
                write!(f, "cannot use parametric function as a runtime closure")?;
                if let Some((parameter, declared)) = unbound {
                    write!(
                        f,
                        ": parameter '{parameter}' of type '{declared}' is not bound"
                    )?;
                }
                Ok(())
            }
            Self::ReturnOutsideFunction => write!(f, "'return' outside of a function"),
            Self::BreakOutsideLoop => write!(f, "'break' outside of a loop"),
            Self::ContinueOutsideLoop => write!(f, "'continue' outside of a loop"),
            Self::AmbiguousMerge { left, right } => write!(
                f,
                "ambiguous merge: left value has type '{left}' and right value has type \
                 '{right}', and both convert to each other\nnote: you could disambiguate by \
                 casting the left value to '{right}'\nnote: or cast the right value to '{left}'"
            ),
            Self::IncompatibleMerge { left, right } => write!(
                f,
                "value of type '{left}' is not compatible with value of type '{right}'"
            ),
            Self::OriginIdentityMismatch { found, expected } => {
                write!(
                    f,
                    "cannot implicitly convert '{found}' value to '{expected}'"
                )
            }
            Self::MetatypeConversion { found, expected }
            | Self::GeneratorConversion { found, expected } => {
                write!(
                    f,
                    "cannot implicitly convert '{found}' value to '{expected}'"
                )
            }
            Self::MetatypeArgument {
                callee,
                param,
                found,
                expected,
            } if *found == format!("AnyStruct[{expected}]") => write!(
                f,
                "invalid call to '{callee}': value passed to '{param}' cannot be converted from \
                 type value '{expected}' to an instance of '{expected}'; did you mean to \
                 instantiate '{expected}'?"
            ),
            Self::MetatypeArgument {
                callee,
                param,
                found,
                expected,
            } => write!(
                f,
                "invalid call to '{callee}': value passed to '{param}' cannot be converted from \
                 '{found}' to '{expected}'"
            ),
            Self::TypeAsInstance(ty) => write!(
                f,
                "cannot implicitly convert '{ty}' type as a value to an instance of '{ty}'; did \
                 you mean to instantiate '{ty}'?"
            ),
            Self::TypeMismatch {
                expected,
                found,
                context,
            } => {
                write!(
                    f,
                    "type mismatch for {context}: expected {expected}, found {found}"
                )
            }
            Self::BadOperator { op, operands } => {
                write!(f, "operator '{op}' is not defined for {operands}")
            }
            Self::MissingInPlaceOperator { op, ty } => {
                write!(
                    f,
                    "augmented assignment '{op}' requires an in-place method on '{ty}'"
                )
            }
            Self::UnknownType(name) => write!(f, "unknown type '{name}'"),
            Self::NoSuchField { object_type, field } => {
                write!(f, "type '{object_type}' has no field '{field}'")
            }
            Self::NoSuchAssociatedType {
                object_type,
                member,
            } => {
                write!(f, "type '{object_type}' has no associated type '{member}'")
            }
            Self::NoSuchMethod {
                object_type,
                method,
            } => {
                write!(f, "type '{object_type}' has no method '{method}'")
            }
            Self::NoConstructor(name) => {
                write!(
                    f,
                    "struct '{name}' has no constructor (add @fieldwise_init)"
                )
            }
            Self::ConflictingConstructor(name) => {
                write!(
                    f,
                    "struct '{name}' has both @fieldwise_init and a hand-written __init__"
                )
            }
            Self::UnknownTrait(name) => {
                write!(f, "unknown trait '{name}' in a type-parameter bound")
            }
            Self::ContextualMember { member, reason } => {
                write!(f, "cannot resolve leading '.{member}': {reason}")
            }
            Self::WrongTypeArgCount {
                name,
                expected,
                got,
            } => {
                write!(
                    f,
                    "type '{name}' expects {expected} type argument(s), got {got}"
                )
            }
            Self::NoTraitAttribute {
                trait_name: type_name,
                attribute,
            }
            | Self::NoTypeAttribute {
                type_name,
                attribute,
            } => write!(f, "'{type_name}' value has no attribute '{attribute}'"),
            Self::UnknownSelfParam(name) => {
                write!(
                    f,
                    "'Self.{name}' is not a type parameter of the enclosing struct"
                )
            }
            Self::OverloadedReference(name) => write!(
                f,
                "cannot form a reference to overloaded declaration of '{name}'"
            ),
            Self::FunctionConversion { expected } => write!(
                f,
                "cannot convert function to non-function type '{expected}'"
            ),
            Self::NoOverloadOfType { name, expected } => {
                write!(f, "no '{name}' candidates have type '{expected}'")
            }
            Self::AmbiguousOverloadOfType { name, expected } => {
                write!(f, "ambiguous use of '{name}' as type '{expected}'")
            }
            Self::UnqualifiedStructParam(name) => write!(
                f,
                "unqualified access to struct parameter '{name}'; use 'Self.{name}' instead"
            ),
            Self::UnboundParameterMember { member, parameter } => write!(
                f,
                "cannot access comptime member '{member}' with unbound parameter '{parameter}'"
            ),
            Self::UnboundParameterRead { member, subject } => write!(
                f,
                "'{member}' refers to an unbound parameter in '{subject}'"
            ),
            Self::InstanceFieldWithoutInstance { field, ty } => write!(
                f,
                "cannot access instance field '{field}' without an instance of '{ty}'"
            ),
            Self::FieldNotDeinitable { field, ty } => {
                write!(f, "field '{field}' has non-'Deinitable' type '{ty}'")
            }
            Self::EnumCaseCalled { enum_name, case } => write!(
                f,
                "enum case '{case}' is a value, not a constructor; write '{enum_name}.{case}' without parentheses"
            ),
            Self::EnumPayloadNotConforming {
                case,
                trait_name,
                ty,
            } => write!(
                f,
                "case '{case}' has non-'{trait_name}' payload type '{ty}'"
            ),
            Self::TraitTypedStorage {
                storage,
                trait_name,
            } => write!(
                f,
                "{storage} do not support trait types; '{trait_name}' is a trait, use a concrete type or compile-time generic"
            ),
            Self::CannotInferTypeParam { name, param } => write!(
                f,
                "cannot infer type parameter '{param}' of '{name}' from the arguments"
            ),
            Self::UnresolvedArgumentParameter {
                callee,
                argument,
                from,
                to,
                parameter,
            } => write!(
                f,
                "invalid call to '{callee}': value passed to '{argument}' cannot be converted \
                 from '{from}' to '{to}', it depends on an unresolved parameter '{parameter}'"
            ),
            Self::TraitNotSatisfied {
                param,
                ty,
                trait_name,
                reason,
            } => {
                let trait_name = declared_spelling(trait_name);
                write!(
                    f,
                    "type '{ty}' for parameter '{param}' does not conform to trait '{trait_name}'"
                )?;
                if let Some(reason) = reason {
                    write!(f, ": {reason}")?;
                }
                Ok(())
            }
            Self::MissingTraitMethod {
                struct_name,
                trait_name,
                method,
            } => write!(
                f,
                "struct '{struct_name}' declares conformance to trait '{}' but is missing method '{method}'",
                declared_spelling(trait_name)
            ),
            Self::TraitMethodMismatch {
                struct_name,
                trait_name,
                method,
            } => write!(
                f,
                "struct '{struct_name}' method '{method}' does not match the signature required by trait '{}'",
                declared_spelling(trait_name)
            ),
            Self::MissingTraitComptimeMember {
                struct_name,
                trait_name,
                member,
            } => write!(
                f,
                "struct '{struct_name}' declares conformance to trait '{trait_name}' but is missing comptime member '{member}'"
            ),
            Self::TraitComptimeMemberMismatch {
                struct_name,
                trait_name,
                member,
            } => write!(
                f,
                "struct '{struct_name}' comptime member '{member}' does not match the requirement from trait '{trait_name}'"
            ),
            Self::ParamValueType {
                callee,
                param,
                expected,
                found,
            } => {
                match callee {
                    Some(callee) => {
                        write!(f, "invalid call to '{callee}': '{callee}' parameter")?;
                    }
                    None => f.write_str("parameter")?,
                }
                write!(
                    f,
                    " '{param}' has '{expected}' type, but value has type '{found}'"
                )
            }
            Self::TypeParamValueType {
                owner,
                param,
                expected,
                found,
            } => write!(
                f,
                "'{owner}' parameter '{param}' has '{expected}' type, but value has type '{found}'"
            ),
            Self::ParamListConversion { param, from, to } => write!(
                f,
                "value passed to '{param}' cannot be converted from '{from}' to '{to}'"
            ),
            Self::BadValueParamType { name, ty } => {
                write!(f, "value parameter '{name}' must have type Int, not '{ty}'")
            }
            Self::NotComptime(what) => {
                write!(f, "not a compile-time Int constant: {what}")
            }
            Self::DynamicTypeValue(_) => write!(
                f,
                "dynamic type values not permitted yet; try creating a 'comptime' instead of a \
                 'var'"
            ),
            Self::ComptimeCrossing(ty) => write!(
                f,
                "cannot materialize comptime value of type '{ty}' to runtime because it is not \
                 'ImplicitlyCopyable'; use materialize[...]() to cross explicitly"
            ),
            Self::DynamicDefault(name) => {
                write!(
                    f,
                    "cannot use a dynamic value in default argument: '{name}'"
                )
            }
            Self::BadDtype(what) => write!(f, "not a valid SIMD element type: {what}"),
            Self::BadSimdWidth(w) => {
                write!(f, "SIMD width must be a positive integer, got {w}")
            }
            Self::NotIndexable(ty) => {
                write!(f, "type '{ty}' cannot be indexed here")
            }
            Self::SetterWithoutGetter(ty) => {
                write!(f, "'{ty}' has '__setitem__' but no '__getitem__' method")
            }
            Self::MissingReturn(name) => {
                write!(f, "'{name}' does not return a value on every path")
            }
            Self::MutationRequiresVariable(method) => write!(
                f,
                "'{method}' must be called on a plain list variable (mutating a temporary or field is not supported)"
            ),
            Self::ImmutableSelf => write!(
                f,
                "cannot assign to a field of 'self' in a method with a read-only receiver (use 'mut self')"
            ),
            Self::InvalidAssignTarget(what) => {
                write!(f, "invalid assignment target: {what}")
            }
            Self::Unsupported(what) => write!(f, "unsupported feature: {what}"),
            Self::InvariantViolation(detail) => {
                write!(f, "compiler invariant violated: {detail}")
            }
            Self::SymbolicBoundary(what) => {
                write!(
                    f,
                    "no symbolic rule for an unbound pack or reflected type: {what}"
                )
            }
            Self::BadCall { func, reason } => {
                write!(f, "invalid call to '{func}': {reason}")
            }
            Self::UninitializedUse { var } => write!(
                f,
                "use of uninitialized value '{var}'\nnote: '{var}' declared here"
            ),
            Self::NoMatchingFunction { name } => {
                write!(f, "no matching function in call to '{name}'")
            }
            Self::Abandoned { var, message } => write!(
                f,
                "'{var}' abandoned without being explicitly destroyed: {message}"
            ),
            Self::LinearAbandoned { var, message } => write!(
                f,
                "'{var}' abandoned without being explicitly destroyed: {message}\nnote: consider adding trait conformance to Deinitable"
            ),
            Self::AbandonedOnRaise {
                var,
                message,
                linear,
            } => {
                write!(
                    f,
                    "'{var}' abandoned without being explicitly destroyed: {message}\nnote: value was not consumed when an error is thrown"
                )?;
                if *linear {
                    write!(f, "\nnote: consider adding trait conformance to Deinitable")?;
                }
                Ok(())
            }
            Self::RefOriginMismatch {
                slot,
                ty,
                expected,
                actual,
            } => write!(
                f,
                "value passed to argument {slot} cannot be converted from '{ty}' to ref '{ty}'\nnote: operand origin '{actual}' doesn't match expected origin '{expected}'"
            ),
            Self::RefAddressSpaceMismatch {
                slot,
                ty,
                expected,
                actual,
            } => write!(
                f,
                "value passed to argument {slot} cannot be converted from '{ty}' to ref '{ty}'\nnote: operand address space '{actual}' doesn't match expected address space '{expected}'"
            ),
            Self::RefMutabilityMismatch { slot, ty } => write!(
                f,
                "value passed to argument {slot} cannot be converted from '{ty}' to ref '{ty}'\nnote: operand mutability 'False' doesn't match expected mutability 'True'"
            ),
            Self::ReturnAddressSpaceIncompatible { found, expected } => write!(
                f,
                "cannot return reference with incompatible address space: '{found}' vs '{expected}'"
            ),
        }
    }
}

/// Errors from the ownership analysis (`analysis`), a pass over the emitted
/// ops that runs after type-checking.
///
/// These model Mojo's move semantics — a value transferred with `^` is left
/// uninitialized, so using it again is an error. Each carries the source
/// `Span` (byte range) of the offending use, recovered from the op's location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnershipError {
    /// Ownership analysis was requested for a program that did not pass semantic
    /// checking. The production compiler reports the earlier error directly;
    /// this variant protects the compatibility API from panicking.
    InvalidInput(String),
    /// A variable is used after it was transferred (`x^`) on every path to here.
    UseAfterMove {
        var: String,
        span: crate::token::SourceSpan,
    },
    /// A variable is used after being transferred on *some* (not all) paths — a
    /// move inside one branch of an `if`, then a use after the merge.
    ConditionallyMoved {
        var: String,
        span: crate::token::SourceSpan,
    },
    /// A field was moved out of a value (`p.a^`) and a disjoint part of the
    /// same value (`p.b`) is read or written later, before the field is
    /// reinitialized.
    ConsumedFieldUsedLater {
        field: String,
        var: String,
        span: crate::token::SourceSpan,
    },
    /// A value reaches its end of life — a whole redefinition, or the
    /// function's exit — with a field moved out and not reinitialized, so
    /// the whole value cannot be destroyed.
    FieldDestroyedOutOfTheMiddle {
        field: String,
        span: crate::token::SourceSpan,
    },
    /// A `mut` parameter — the caller's storage — or a part of it was
    /// transferred away and not written back before the function returns.
    ReferenceParameterLeftUninitialized {
        var: String,
        span: crate::token::SourceSpan,
    },
    /// An owner place was accessed incompatibly while a local reference loan to
    /// overlapping storage remained live.
    LoanConflict {
        place: String,
        loan: String,
        span: crate::token::SourceSpan,
    },
    /// A reference into container-owned storage was used after an operation
    /// that may have replaced or reallocated that storage generation. An
    /// unnamed reference (a call operand awaiting its setup read) is named
    /// by its origin, as `reference`; the diagnostic names the origin.
    InvalidatedInteriorReference {
        reference: String,
        origin: String,
        span: crate::token::SourceSpan,
        invalidated_at: Box<crate::token::SourceSpan>,
    },
    /// A value that must be explicitly destroyed dies: at the end of its
    /// scope, overwritten, or discarded.
    Abandoned {
        /// The variable, or [`Self::TEMPORARY`].
        var: String,
        /// Why it cannot be implicitly destroyed.
        message: String,
        /// Whether its type is a parameter, which a bound could make
        /// `Deinitable`.
        archetype: bool,
        span: crate::token::SourceSpan,
    },
}

impl fmt::Display for OwnershipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(error) => {
                write!(f, "ownership analysis requires a checked program: {error}")
            }
            // Upstream reports a definite and a path-dependent transfer alike.
            Self::UseAfterMove { var, .. } | Self::ConditionallyMoved { var, .. } => write!(
                f,
                "use of uninitialized value '{var}'\nnote: '{var}' declared here"
            ),
            Self::ConsumedFieldUsedLater { field, var, .. } => write!(
                f,
                "value '{field}' cannot be consumed, because '{var}' is used later"
            ),
            Self::FieldDestroyedOutOfTheMiddle { field, .. } => write!(
                f,
                "field '{field}' destroyed out of the middle of a value, \
                 preventing the overall value from being destroyed"
            ),
            Self::ReferenceParameterLeftUninitialized { var, .. } => {
                write!(f, "'{var}' is uninitialized at return from this function")
            }
            Self::LoanConflict { place, loan, .. } => write!(
                f,
                "access to '{place}' conflicts with live reference '{loan}'"
            ),
            // Upstream names the invalidated origin, not the reference
            // that carries it.
            Self::InvalidatedInteriorReference {
                origin,
                invalidated_at,
                ..
            } => {
                let (start, end) = invalidated_at.span;
                write!(
                    f,
                    "use of invalidated interior reference '{origin}'\n\
                     note: origin was invalidated here (bytes {start}..{end})"
                )
            }
            Self::Abandoned {
                var,
                message,
                archetype,
                ..
            } => {
                write!(
                    f,
                    "'{var}' abandoned without being explicitly destroyed: {message}"
                )?;
                if *archetype {
                    write!(f, "\nnote: consider adding trait conformance to Deinitable")?;
                }
                Ok(())
            }
        }
    }
}

impl OwnershipError {
    /// How a diagnostic names a value no variable holds.
    pub const TEMPORARY: &str = "(expression temporary)";

    /// The source span (byte range) of the offending use.
    pub const fn span(&self) -> (usize, usize) {
        match self {
            Self::InvalidInput(_) => crate::token::DUMMY_SPAN,
            Self::UseAfterMove { span, .. }
            | Self::ConditionallyMoved { span, .. }
            | Self::ConsumedFieldUsedLater { span, .. }
            | Self::FieldDestroyedOutOfTheMiddle { span, .. }
            | Self::ReferenceParameterLeftUninitialized { span, .. }
            | Self::LoanConflict { span, .. }
            | Self::InvalidatedInteriorReference { span, .. }
            | Self::Abandoned { span, .. } => span.span,
        }
    }

    pub fn source(&self) -> Option<&str> {
        match self {
            Self::InvalidInput(_) => None,
            Self::UseAfterMove { span, .. }
            | Self::ConditionallyMoved { span, .. }
            | Self::ConsumedFieldUsedLater { span, .. }
            | Self::FieldDestroyedOutOfTheMiddle { span, .. }
            | Self::ReferenceParameterLeftUninitialized { span, .. }
            | Self::LoanConflict { span, .. }
            | Self::InvalidatedInteriorReference { span, .. }
            | Self::Abandoned { span, .. } => span.source.as_deref(),
        }
    }

    /// The mutation/replacement site that invalidated an interior generation,
    /// when this is an invalidated-reference diagnostic.
    pub fn invalidation_span(&self) -> Option<&crate::token::SourceSpan> {
        match self {
            Self::InvalidatedInteriorReference { invalidated_at, .. } => {
                Some(invalidated_at.as_ref())
            }
            _ => None,
        }
    }
}

impl std::error::Error for LexError {}
impl std::error::Error for ParseError {}
impl std::error::Error for TypeError {}
impl std::error::Error for OwnershipError {}
