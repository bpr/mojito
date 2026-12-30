//! The key a type and a parameter value spell in a symbol, one walk over
//! every form the compiler holds them in.
//!
//! Upstream mangles from the type and attribute handles its parser and its
//! elaborator share. This crate is below the dialects that define Mojito's, so a
//! [`KeyForm`] opens one of its types into a [`KeyNode`], and [`type_key`] and
//! [`instance_name`] alone decide what each node spells. `mojito-dialect`'s
//! `mangling` has the handles' form.

use std::fmt::Write as _;

use sha2::{Digest, Sha256};

use mojito_ast::lang_items::LangItem;
use mojito_types::types::is_stdlib_string_struct;

/// A form the compiler holds types and parameter values in.
pub trait KeyForm: Sized {
    type Ty;
    /// A constant, or a placeholder.
    type Value;
    /// A parameter expression no constant is known for.
    type Expr;

    /// What `ty` is.
    fn node(&self, ty: &Self::Ty) -> KeyNode<Self>;

    /// Whether `ty` is the enclosing struct's type `receiver`, however each
    /// spells its origins.
    fn is_receiver(&self, receiver: &Self::Ty, ty: &Self::Ty) -> bool;

    /// `value` as source spells it.
    fn value_text(&self, value: &Self::Value) -> String;

    /// [`Self::value_text`] with the origins inside its types erased.
    fn erased_value_text(&self, value: &Self::Value) -> String;

    /// `expression` as source spells it.
    fn expression_text(&self, expression: &Self::Expr) -> String;

    /// The name and value type of the binder `expression` is a bare read of;
    /// `None` for a binder of a type or of a compile-time aggregate.
    fn value_binder(&self, expression: &Self::Expr) -> Option<(String, Self::Ty)>;

    /// Whether `expression` applies a function and is closed.
    fn is_closed_application(&self, expression: &Self::Expr) -> bool;
}

/// What a type is to its key, each part in the form `F`.
pub enum KeyNode<F: KeyForm> {
    /// The type of a numeric literal: the struct `item` applied to a value of
    /// the text `value`.
    NumericLiteral {
        item: LangItem,
        value: String,
    },
    /// The type of a string literal, applied to a value of this text.
    StringLiteral(String),
    /// The storage of the vector source spells so.
    Storage(String),
    /// A type constructor of the compiler over element types.
    Applied(TypeConstructor, Vec<F::Ty>),
    /// The metatype of a trait composition.
    AnyTrait(Vec<String>),
    /// A trait composition.
    Trait(Vec<String>),
    KgenString,
    KgenDeferred,
    KgenTarget,
    /// A declared struct that is no vector, no pointer, and no literal's.
    Struct {
        name: String,
        arguments: Vec<KeyArg<F>>,
    },
    /// A type parameter.
    Param {
        name: String,
        bounds: Vec<String>,
        callable_bound: Option<F::Ty>,
        trait_param: Option<String>,
    },
    /// A pointer or a reference.
    Address {
        kind: AddressKind,
        /// Whether it is known to be mutable; `None` while symbolic, and for a
        /// `!kgen.pointer`, which has no mutability.
        mutability: Option<bool>,
        referent: F::Ty,
        space: KeySpace,
    },
    /// An associated type of `base`.
    Assoc {
        base: F::Ty,
        name: String,
        arguments: Vec<KeyArg<F>>,
    },
    /// The abstract `Self` of a trait.
    SelfType,
    /// A type whose key is its source spelling: a vector, a function type, and
    /// each type that has no arguments.
    Text(String),
}

/// A type constructor whose key is its name and its element types.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TypeConstructor {
    ComptimeList,
    ParamList,
    AnyStruct,
    Tuple,
    RuntimePack,
    VariadicPack,
    Variant,
    RefPack,
}

/// A type whose value is an address.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AddressKind {
    /// The declared `Pointer`.
    Pointer,
    /// `!kgen.pointer`.
    KgenPointer,
    /// `!lit.ref`.
    Ref,
}

/// The address space of a pointer or a reference: its index, or the text of
/// the expression it is.
pub enum KeySpace {
    Known(u32),
    Symbolic(String),
}

/// An argument of a struct, an associated type, or an instance.
pub enum KeyArg<F: KeyForm> {
    Ty(F::Ty),
    Value(KeyValue<F>),
    Origin,
}

/// A value argument: a constant or placeholder, or the expression it is.
pub enum KeyValue<F: KeyForm> {
    Known(F::Value),
    Residual(F::Expr),
}

/// Which identity a key serves: an overload's, or a generic instance's name,
/// which spells a minted instance (`W$mono$TInt`) as its own symbol.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KeyMode {
    Overload,
    Instance,
}

/// The key of `ty` in a symbol, before [`sanitize`] closes it.
///
/// The enclosing struct's type `receiver` keys as `Self` however it is spelled
/// (`Self`, `Pair`, or `List[Self.T]` inside `List`), so a same-arity
/// overload's self-typed parameter has one key and the callee the check
/// records names the real function. Origins erase from callable identity, so a
/// `sep: StringSpan` parameter inside `StringSpan` is `Self` whatever origin
/// tail the receiver carries.
pub fn type_key<F: KeyForm>(
    form: &F,
    ty: &F::Ty,
    receiver: Option<&F::Ty>,
    mode: KeyMode,
) -> String {
    if receiver.is_some_and(|receiver| form.is_receiver(receiver, ty)) {
        return SELF_KEY.to_string();
    }
    let nested = |ty: &F::Ty| type_key(form, ty, receiver, mode);
    match form.node(ty) {
        // A numeric literal's parameter is an overload of its own beside an
        // `Int` or a `Float64` one, as upstream's `IntLiteral[_]` is, and an
        // instance spells the value.
        KeyNode::NumericLiteral { item, value } => match mode {
            KeyMode::Overload => item.name().to_string(),
            KeyMode::Instance => format!("{}$V{value}", encode_identifier(item.linked())),
        },
        // An instance escapes each byte `sanitize` would collapse, so two
        // texts (`"a\nb"`, `"a b"`) never name one.
        KeyNode::StringLiteral(text) => format!(
            "{}$V{}",
            encode_identifier(LangItem::StringLiteral.linked()),
            match mode {
                KeyMode::Instance => escape_bytes(&text),
                KeyMode::Overload => text,
            }
        ),
        KeyNode::Storage(vector) => format!("__KgenSimd${vector}"),
        KeyNode::Applied(constructor, types) => {
            let types: Vec<String> = types.iter().map(nested).collect();
            format!("{}${}", constructor.key(), types.join("$"))
        }
        KeyNode::AnyTrait(traits) => format!("__AnyTrait${}", traits.join("$")),
        KeyNode::Trait(traits) => format!("__Trait${}", traits.join("$")),
        KeyNode::KgenString => "__KgenString".to_string(),
        KeyNode::KgenDeferred => "__KgenDeferred".to_string(),
        KeyNode::KgenTarget => "__KgenTarget".to_string(),
        KeyNode::Struct { name, arguments } => {
            struct_key(form, (&name, &arguments), receiver, mode)
        }
        KeyNode::Param {
            name,
            bounds,
            callable_bound,
            trait_param,
        } => {
            let mut key = encode_identifier(&name);
            for bound in &bounds {
                key.push('$');
                key.push_str(&encode_identifier(bound));
            }
            if let Some(callable) = &callable_bound {
                key.push_str("$Callable$");
                key.push_str(&nested(callable));
            }
            if let Some(trait_param) = &trait_param {
                key.push_str("$TraitParam$");
                key.push_str(&encode_identifier(trait_param));
            }
            key
        }
        // An origin affects checking and lifetimes and erases from the runtime
        // ABI. An instance spells the closed mutability it leaves, as
        // upstream's `!lit.ref` keeps that of its erased origin, so
        // `T = ref M` and `T = mut ref M` name two instances. The generic
        // address space spells nothing.
        KeyNode::Address {
            kind,
            mutability,
            referent,
            space,
        } => {
            let mutability = mutability
                .filter(|_| mode == KeyMode::Instance)
                .map_or_else(String::new, |mutable| format!("V{mutable}$"));
            let space = match space {
                KeySpace::Known(0) => String::new(),
                KeySpace::Known(space) => format!("$as{space}"),
                KeySpace::Symbolic(space) => format!("$as{}", encode_identifier(&space)),
            };
            format!("{}${mutability}{}{space}", kind.key(), nested(&referent))
        }
        // The arguments are part of the identity, so `IteratorType[a]` and
        // `IteratorType[b]` are distinct. Every origin spells one marker.
        KeyNode::Assoc {
            base,
            name,
            arguments,
        } => {
            let mut key = format!("Assoc${}${}", nested(&base), encode_identifier(&name));
            for argument in &arguments {
                key.push('$');
                match argument {
                    KeyArg::Ty(ty) => key.push_str(&nested(ty)),
                    KeyArg::Value(value) => key.push_str(&value_key(form, value, mode)),
                    KeyArg::Origin => key.push('O'),
                }
            }
            key
        }
        KeyNode::SelfType => SELF_KEY.to_string(),
        KeyNode::Text(text) => text,
    }
}

/// The name of the instance of `template` that `arguments` apply.
///
/// An argument spelling longer than [`INSTANCE_SPELLING_LIMIT`] is replaced
/// by its digest (`W$mono$H…`), so a nested instance, whose spelling holds the
/// symbol of the level below, stays bounded at every nesting depth.
pub fn instance_name<F: KeyForm>(form: &F, template: &str, arguments: &[KeyArg<F>]) -> String {
    let mut spelling = String::new();
    for argument in arguments {
        match argument {
            KeyArg::Ty(ty) => {
                let key = type_key(form, ty, None, KeyMode::Instance);
                spelling.push('$');
                spelling.push_str(&sanitize(&format!("T{key}")));
            }
            KeyArg::Value(value) => {
                spelling.push('$');
                spelling.push_str(&value_key(form, value, KeyMode::Instance));
            }
            KeyArg::Origin => {}
        }
    }
    if spelling.len() > INSTANCE_SPELLING_LIMIT {
        // Every spelled argument opens with `$T`, `$V`, or `$A`, so the `$H`
        // marker keeps a digest apart from any spelling short enough to stay.
        let digest = Sha256::digest(spelling.as_bytes());
        spelling = format!("$H{}", hex_digest(&digest[..16]));
    }
    format!("{template}$mono{spelling}")
}

/// `raw` with every character no symbol holds spelled `$`.
pub(crate) fn sanitize(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '$' })
        .collect()
}

/// Lowercase hexadecimal of `bytes`.
pub(crate) fn hex_digest(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

impl TypeConstructor {
    const fn key(self) -> &'static str {
        match self {
            Self::ComptimeList => "__ComptimeList",
            Self::ParamList => "__ParamList",
            Self::AnyStruct => "__AnyStruct",
            Self::Tuple => LangItem::Tuple.name(),
            Self::RuntimePack => "$pack",
            Self::VariadicPack => "$variadic",
            Self::Variant => LangItem::Variant.name(),
            Self::RefPack => "LitRefPack",
        }
    }
}

impl AddressKind {
    const fn key(self) -> &'static str {
        match self {
            Self::Pointer => LangItem::Pointer.name(),
            Self::KgenPointer => "KgenPointer",
            Self::Ref => "Ref",
        }
    }
}

/// The key of the enclosing struct's type and of a trait's `Self`.
const SELF_KEY: &str = "Self";

/// The longest argument spelling [`instance_name`] keeps verbatim.
const INSTANCE_SPELLING_LIMIT: usize = 96;

/// The key of a value argument.
///
/// An overload spells a bare read of a value binder (`Array[Int, n]`, the
/// auto-parameterized `Array[T, _]`) as the declaration's annotation does, the
/// binder followed by its value type (`n$Int`), and any other value as `V` and
/// its text. An instance escapes that text's bytes, so two values of one
/// parameter (`"("` and `")"`) never name one instance, and spells an
/// application it is keyed by unevaluated apart from any value whose text it
/// shares. Origins erase from an instance, inside a value's types as in a type
/// argument.
fn value_key<F: KeyForm>(form: &F, value: &KeyValue<F>, mode: KeyMode) -> String {
    match (mode, value) {
        (KeyMode::Overload, KeyValue::Known(value)) => format!("V{}", form.value_text(value)),
        (KeyMode::Overload, KeyValue::Residual(expression)) => {
            match form.value_binder(expression) {
                Some((name, ty)) => {
                    let ty = type_key(form, &ty, None, mode);
                    format!("{}${ty}", encode_identifier(&name))
                }
                None => format!("V{}", form.expression_text(expression)),
            }
        }
        (KeyMode::Instance, KeyValue::Known(value)) => {
            format!("V{}", escape_bytes(&form.erased_value_text(value)))
        }
        (KeyMode::Instance, KeyValue::Residual(expression)) => {
            let marker = if form.is_closed_application(expression) {
                'A'
            } else {
                'V'
            };
            let text = escape_bytes(&form.expression_text(expression));
            format!("{marker}{text}")
        }
    }
}

/// The key of the struct `name` applied to `arguments`: its declared name and
/// its arguments' keys, as its annotation reads (`Point`, `Pair$Int`).
fn struct_key<F: KeyForm>(
    form: &F,
    (name, arguments): (&str, &[KeyArg<F>]),
    receiver: Option<&F::Ty>,
    mode: KeyMode,
) -> String {
    if arguments.is_empty() {
        // A literal argument selects the exact `StringLiteral` overload beside
        // a `String` one, so the two have distinct keys.
        if is_stdlib_string_struct(name) {
            return LangItem::String.name().to_string();
        }
        if name == LangItem::Bool.linked() {
            return LangItem::Bool.name().to_string();
        }
    }
    // A minted instance's symbol already carries every argument, so spelling
    // them again would make a nested instance's name grow with its depth.
    if mode == KeyMode::Instance && is_instance_struct_symbol(name) {
        return name.to_string();
    }
    let mut key = encode_identifier(name);
    for argument in arguments {
        let argument = match argument {
            KeyArg::Ty(ty) => type_key(form, ty, receiver, mode),
            KeyArg::Value(value) => value_key(form, value, mode),
            // Types that differ in their origins share a specialization.
            KeyArg::Origin => continue,
        };
        key.push('$');
        key.push_str(&argument);
    }
    key
}

/// Whether `name` is a struct instance symbol [`instance_name`] minted.
/// No source identifier contains `$`, so the `$mono` marker cannot be
/// spelled by a user type.
fn is_instance_struct_symbol(name: &str) -> bool {
    name.contains("$mono")
}

/// Encode source-controlled identifier text injectively while leaving ordinary
/// ASCII identifiers unchanged. Structural `$` separators are added only after
/// this encoding, so stropped names such as `A-B` and `A_B` cannot collide.
fn encode_identifier(name: &str) -> String {
    name.chars().fold(String::new(), |mut encoded, ch| {
        if ch.is_ascii_alphanumeric() {
            encoded.push(ch);
        } else {
            let _ = write!(encoded, "$u{:X}$", ch as u32);
        }
        encoded
    })
}

/// `text` with its alphanumerics kept and every other byte spelled `$` and
/// two hex digits, which [`sanitize`] keeps and no two texts share.
fn escape_bytes(text: &str) -> String {
    text.bytes().fold(String::new(), |mut escaped, byte| {
        if byte.is_ascii_alphanumeric() {
            escaped.push(char::from(byte));
        } else {
            let _ = write!(escaped, "${byte:02x}");
        }
        escaped
    })
}
