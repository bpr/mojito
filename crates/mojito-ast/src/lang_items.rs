//! The lang items: the library declarations the compiler names, each found
//! by its declaring module and name, as upstream's `getBuiltinType`,
//! `getBuiltinTrait`, and `getBuiltinFunction` find theirs.
//!
//! One table row per item records where the bundled library declares it and
//! the identity the link gives it. The linker resolves every row of a module
//! it loads from source (`module::resolve_lang_items`) and fails the link
//! naming a row the module does not declare, and the package build fails on
//! a row whose module or method no linked module supplies. A compiler
//! reference to one of these declarations reads its row: `linked` for an
//! identity it compares or builds, `name` for a spelling it prints.

// The generator is defined first because a `macro_rules!` macro is in scope
// only after its definition; its invocation below is the public table.
macro_rules! lang_item_table {
    (@linked $name:literal) => { $name };
    (@linked $name:literal $linked:literal) => { $linked };
    (
        items {
            $($item:ident => $module:literal, $name:literal, $kind:ident $(, $linked:literal)?;)*
        }
        methods {
            $($method:ident => $owner:ident, $member:literal, $symbol:expr;)*
        }
    ) => {
        /// A library declaration the compiler names.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum LangItem {
            $($item,)*
        }

        impl LangItem {
            /// Every lang item, in table order.
            pub const ALL: &'static [LangItem] = &[$(LangItem::$item,)*];

            /// The item's table row.
            pub const fn row(self) -> &'static LangItemRow {
                &ITEM_ROWS[self as usize]
            }

            /// The declaring module's dotted path.
            pub const fn module(self) -> &'static str {
                self.row().module
            }

            /// The declared name, the spelling a diagnostic prints.
            pub const fn name(self) -> &'static str {
                self.row().name
            }

            /// The linked identity, which checked types, symbols, and ops
            /// spell.
            pub const fn linked(self) -> &'static str {
                self.row().linked
            }

            pub const fn kind(self) -> LangItemKind {
                self.row().kind
            }

            /// The lang item `module` declares as `name`.
            pub fn find(module: &str, name: &str) -> Option<LangItem> {
                Self::ALL
                    .iter()
                    .copied()
                    .find(|item| item.module() == module && item.name() == name)
            }

            /// The lang item the link names `linked`.
            pub fn of_linked(linked: &str) -> Option<LangItem> {
                Self::ALL.iter().copied().find(|item| item.linked() == linked)
            }
        }

        /// A member function of a lang item the compiler names by symbol.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum LangMethod {
            $($method,)*
        }

        impl LangMethod {
            /// Every lang method, in table order.
            pub const ALL: &'static [LangMethod] = &[$(LangMethod::$method,)*];

            /// The lang item that declares the method.
            pub const fn owner(self) -> LangItem {
                METHOD_ROWS[self as usize].0
            }

            /// The method's declared name (`__init__`).
            pub const fn member(self) -> &'static str {
                METHOD_ROWS[self as usize].1
            }

            /// The method's linked symbol (`SIMD.__init__$ov$IntLiteral`).
            pub const fn symbol(self) -> &'static str {
                METHOD_ROWS[self as usize].2
            }

            /// The lang methods `owner` declares.
            pub fn of(owner: LangItem) -> impl Iterator<Item = LangMethod> {
                Self::ALL
                    .iter()
                    .copied()
                    .filter(move |method| method.owner() == owner)
            }
        }

        const ITEM_ROWS: &[LangItemRow] = &[$(LangItemRow {
            module: $module,
            name: $name,
            kind: LangItemKind::$kind,
            linked: lang_item_table!(@linked $name $($linked)?),
        },)*];

        const METHOD_ROWS: &[(LangItem, &str, &str)] =
            &[$((LangItem::$owner, $member, $symbol),)*];

        $(const _: () = assert!(
            method_symbol_names_member(LangMethod::$method),
            concat!("the symbol of lang method ", stringify!($method), " does not name its owner's member"),
        );)*
    };
}

/// The overloaded lang methods' linked symbols, one constant each, as
/// `mojito_symbol` spells every other overload key.
/// The mark opening an overload suffix.
pub const OVERLOAD_SUFFIX: &str = "$ov$";
pub const SIMD_FROM_INT_LITERAL: &str = "SIMD.__init__$ov$IntLiteral";
pub const SIMD_FROM_FLOAT_LITERAL: &str = "SIMD.__init__$ov$FloatLiteral";
pub const NONE_FROM_NONE: &str = "NoneType.__init__$ov$None";
pub const SIMD_LENGTH_FROM_INT: &str = "SIMDLength.__init__$ov$Int";
pub const STRING_FROM_STRING_LITERAL: &str =
    "__module$std$string$String.__init__$ov$StringLiteral$V$value$data";
pub const STRING_DICT_INSERT: &str = "StringDict._insert$ov$StringLiteral$V$value$key$V$Movable";

lang_item_table! {
    items {
        Array => "std.collections.array", "Array", Struct;
        List => "std.collections.list", "List", Struct;
        Set => "std.collections.set", "Set", Struct;
        Dict => "std.collections.dict", "Dict", Struct;
        Tuple => "std.builtin.tuple", "Tuple", Struct;
        Optional => "std.collections.optional", "Optional", Struct;
        StringDict => "std.collections.string_dict", "StringDict", Struct;
        ParameterList => "std.builtin.variadics", "ParameterList", Struct;
        TypeList => "std.builtin.variadics", "TypeList", Struct;
        VariadicList => "std.builtin.variadics", "VariadicList", Struct;
        VariadicPack => "std.builtin.variadics", "VariadicPack", Struct;
        SimdLength => "std.builtin.simd_length", "SIMDLength", Struct;
        DType => "std.builtin.dtype", "DType", Struct;
        AddressSpace => "std.memory.address_space", "AddressSpace", Struct;
        Pointer => "std.memory.pointer", "Pointer", Struct;
        OwnedPointer => "std.memory.owned_pointer", "OwnedPointer", Struct,
            "__module$std$memory$owned$pointer$OwnedPointer";
        Error => "std.builtin.error", "Error", Struct;
        NoneType => "std.builtin.none", "NoneType", Struct;
        Bool => "std.builtin.bool", "Bool", Struct;
        Simd => "std.simd", "SIMD", Struct;
        Scalar => "std.simd", "Scalar", Comptime;
        Int => "std.simd", "Int", Comptime;
        UInt => "std.simd", "UInt", Comptime;
        Float64 => "std.simd", "Float64", Comptime;
        Int8 => "std.simd", "Int8", Comptime;
        Int16 => "std.simd", "Int16", Comptime;
        Int32 => "std.simd", "Int32", Comptime;
        Int64 => "std.simd", "Int64", Comptime;
        UInt8 => "std.simd", "UInt8", Comptime;
        UInt16 => "std.simd", "UInt16", Comptime;
        UInt32 => "std.simd", "UInt32", Comptime;
        UInt64 => "std.simd", "UInt64", Comptime;
        Float16 => "std.simd", "Float16", Comptime;
        Float32 => "std.simd", "Float32", Comptime;
        Byte => "std.simd", "Byte", Comptime;
        StringLiteral => "std.builtin.string_literal", "StringLiteral", Struct;
        IntLiteral => "std.builtin.int_literal", "IntLiteral", Struct;
        FloatLiteral => "std.builtin.float_literal", "FloatLiteral", Struct;
        Origin => "std.origin", "Origin", Struct;
        ImmOrigin => "std.origin", "ImmOrigin", Comptime;
        MutOrigin => "std.origin", "MutOrigin", Comptime;
        ImmStaticOrigin => "std.origin", "ImmStaticOrigin", Comptime;
        ImmUntrackedOrigin => "std.origin", "ImmUntrackedOrigin", Comptime;
        MutUntrackedOrigin => "std.origin", "MutUntrackedOrigin", Comptime;
        OriginSet => "std.origin", "OriginSet", Comptime;
        LitOriginTypeOfMut => "std.origin", "_LitOriginTypeOfMut", Comptime,
            "__module$std$origin$_LitOriginTypeOfMut";
        TString => "std.format.tstring", "TString", Struct;
        Span => "std.span", "Span", Struct;
        StringSpan => "std.string", "StringSpan", Struct;
        CStringSpan => "std.string", "CStringSpan", Struct,
            "__module$std$string$CStringSpan";
        Slice => "std.builtin.builtin_slice", "Slice", Struct;
        String => "std.string", "String", Struct, "__module$std$string$String";
        Variant => "std.utils.variant", "Variant", Struct,
            "__module$std$utils$variant$Variant";
        ContiguousSlice => "std.builtin.builtin_slice", "ContiguousSlice", Struct,
            "__module$std$builtin$builtin$slice$ContiguousSlice";
        ZeroStartingRange => "std.range", "_ZeroStartingRange", Struct,
            "__module$std$range$_ZeroStartingRange";
        SequentialRange => "std.range", "_SequentialRange", Struct,
            "__module$std$range$_SequentialRange";
        StridedRange => "std.range", "_StridedRange", Struct,
            "__module$std$range$_StridedRange";
        FloatStridedRange => "std.range", "_FloatStridedRange", Struct,
            "__module$std$range$_FloatStridedRange";
        SumType => "std.builtin.enum_like", "SumType", Trait,
            "__module$std$builtin$enum$like$SumType";
        UnionLike => "std.builtin.enum_like", "UnionLike", Trait,
            "__module$std$builtin$enum$like$UnionLike";
        Enum => "std.builtin._enum", "__Enum", Trait, "__module$std$builtin$$enum$__Enum";
        Union => "std.builtin._enum", "__Union", Trait, "__module$std$builtin$$enum$__Union";
        Hasher => "std.hash.hasher", "Hasher", Trait, "__module$std$hash$hasher$Hasher";
        HasherBuilder => "std.hash.hasher", "HasherBuilder", Trait,
            "__module$std$hash$hasher$HasherBuilder";
        Defaultable => "std.builtin.value", "Defaultable", Trait;
        Sized => "std.builtin.len", "Sized", Trait;
        SizedRaising => "std.builtin.len", "SizedRaising", Trait;
        Equatable => "std.builtin.comparable", "Equatable", Trait;
        Comparable => "std.builtin.comparable", "Comparable", Trait;
        Boolable => "std.builtin.bool", "Boolable", Trait;
        Indexer => "std.builtin.int", "Indexer", Trait;
        Intable => "std.builtin.int", "Intable", Trait;
        Floatable => "std.builtin.floatable", "Floatable", Trait;
        Absable => "std.math.math", "Absable", Trait;
        Roundable => "std.math.math", "Roundable", Trait;
        Ceilable => "std.math.math", "Ceilable", Trait, "__module$std$math$math$Ceilable";
        Floorable => "std.math.math", "Floorable", Trait, "__module$std$math$math$Floorable";
        Truncable => "std.math.math", "Truncable", Trait, "__module$std$math$math$Truncable";
        Hashable => "std.hash.hash", "Hashable", Trait;
        Writable => "std.format", "Writable", Trait;
        Writer => "std.format", "Writer", Trait;
        Iterable => "std.iter", "Iterable", Trait, "__module$std$iter$Iterable";
        IterableOwned => "std.iter", "IterableOwned", Trait, "__module$std$iter$IterableOwned";
        Iterator => "std.iter", "Iterator", Trait, "__module$std$iter$Iterator";
        StopIteration => "std.iter", "StopIteration", Struct,
            "__module$std$iter$StopIteration";
        RegisterPassable => "std.builtin.value", "RegisterPassable", Trait;
        TrivialRegisterPassable => "std.builtin.value", "TrivialRegisterPassable", Trait;
        Len => "std.builtin.len", "len", Function, "__module$std$builtin$len$len";
        Range => "std.range", "range", Function, "__module$std$range$range";
        Input => "std.io.io", "input", Function, "__module$std$io$io$input";
        MakeTString => "std.format.tstring", "__make_tstring", Function,
            "__module$std$format$tstring$__make_tstring";
        DebugAssert => "std.builtin.debug_assert", "debug_assert", Function,
            "__module$std$builtin$debug$assert$debug_assert";
        ListLengthMatches => "std.builtin._stubs", "list_length_matches", Function,
            "__module$std$builtin$$stubs$list_length_matches";
        CheckListLength => "std.builtin._stubs", "check_list_length", Function,
            "__module$std$builtin$$stubs$check_list_length";
        ParamforHasNext => "std.builtin._stubs", "paramfor_has_next", Function,
            "__module$std$builtin$$stubs$paramfor_has_next";
        ParamforNextIter => "std.builtin._stubs", "paramfor_next_iter", Function,
            "__module$std$builtin$$stubs$paramfor_next_iter";
        ParamforNextValue => "std.builtin._stubs", "paramfor_next_value", Function,
            "__module$std$builtin$$stubs$paramfor_next_value";
    }
    methods {
        SimdFromIntLiteral => Simd, "__init__", SIMD_FROM_INT_LITERAL;
        SimdFromFloatLiteral => Simd, "__init__", SIMD_FROM_FLOAT_LITERAL;
        NoneFromNone => NoneType, "__init__", NONE_FROM_NONE;
        SimdLengthFromInt => SimdLength, "__init__", SIMD_LENGTH_FROM_INT;
        StringFromStringLiteral => String, "__init__",
            STRING_FROM_STRING_LITERAL;
        StringDictInit => StringDict, "__init__", "StringDict.__init__";
        StringDictInsert => StringDict, "_insert",
            STRING_DICT_INSERT;
        VariadicListInit => VariadicList, "__init__", "VariadicList.__init__";
        ListAppend => List, "append", "List.append";
        ListInsert => List, "insert", "List.insert";
    }
}

/// The module that declares the helper functions the checker calls to lower
/// sequence patterns and `comptime for` loops.
pub const STUBS_MODULE: &str = "std.builtin._stubs";

/// The kind of declaration a lang item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LangItemKind {
    Struct,
    Trait,
    Function,
    /// A module `comptime` declaration: an alias or a named value
    /// (`comptime MutUntrackedOrigin = UntrackedOrigin[mut=True]`).
    Comptime,
}

/// One declaration the compiler names: where the library declares it, and
/// the identity the link gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LangItemRow {
    /// The declaring module's dotted path (`std.memory.pointer`).
    pub module: &'static str,
    /// The declared name (`Pointer`).
    pub name: &'static str,
    pub kind: LangItemKind,
    /// The linked identity: the declared name for an item the link keeps
    /// bare, else its module-qualified name (`__module$std$hash$hasher$Hasher`).
    pub linked: &'static str,
}

/// Whether `method`'s symbol is its owner's linked name, a dot, and its
/// member, followed by nothing or an overload suffix (`$ov$…`).
const fn method_symbol_names_member(method: LangMethod) -> bool {
    let symbol = method.symbol().as_bytes();
    let owner = method.owner().linked().as_bytes();
    let member = method.member().as_bytes();
    let head = owner.len() + 1 + member.len();
    if symbol.len() < head
        || !bytes_at(symbol, 0, owner)
        || symbol[owner.len()] != b'.'
        || !bytes_at(symbol, owner.len() + 1, member)
    {
        return false;
    }
    symbol.len() == head || bytes_at(symbol, head, OVERLOAD_SUFFIX.as_bytes())
}

const fn bytes_at(haystack: &[u8], at: usize, needle: &[u8]) -> bool {
    if haystack.len() < at + needle.len() {
        return false;
    }
    let mut index = 0;
    while index < needle.len() {
        if haystack[at + index] != needle[index] {
            return false;
        }
        index += 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lang_item_rows_are_distinct() {
        for (index, item) in LangItem::ALL.iter().enumerate() {
            assert_eq!(*item as usize, index);
            assert_eq!(LangItem::find(item.module(), item.name()), Some(*item));
            assert_eq!(LangItem::of_linked(item.linked()), Some(*item));
        }
        for (index, method) in LangMethod::ALL.iter().enumerate() {
            assert_eq!(*method as usize, index);
        }
    }

    #[test]
    fn lang_item_linked_names_are_bare_or_qualified() {
        for item in LangItem::ALL {
            let qualified = format!(
                "__module${}${}",
                item.module()
                    .replace(|c: char| !c.is_ascii_alphanumeric(), "$"),
                item.name()
            );
            assert!(
                item.linked() == item.name() || item.linked() == qualified,
                "{item:?} links as '{}'",
                item.linked()
            );
        }
    }
}
