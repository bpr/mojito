# Upstream's `std/builtin/variadics.mojo` surface for the proof subset:
# `_MLIR`'s raw parameter list type, `TypeList`, the compile-time list a
# variadic type pack (`*Ts: Movable`) is, `ParameterList`, the zero-sized
# runtime value a homogeneous value pack (`*values: Int`) is when it is read
# at run time, and its iterator, and `VariadicList`, the run-time
# homogeneous argument collector, and its iterator.
#
# A pack's `Ts.length` and `Ts[i]` read `TypeList`'s `length` and
# `__getitem_param__`. `TypeList`'s `_mlir_type`, `_raw_length`, `length`,
# and `_get_type_at_index`, and `ParameterList`'s `_mlir_type` and `length`,
# are upstream's `#kgen.param_list` bodies, as is `TypeList.__getitem_param__`.
# Omitted: the `@implicit` upcast constructor (`#kgen.upcast`,
# `#kgen.is_refined_type`), and the list vocabulary (`tabulate`, `splat`,
# `_concat`, `reduce`, `any`, `all`, `all_conforms_to`, `contains`, `map`,
# `filter_idx`, `reverse`, `slice`), which the compiler still answers by
# spelling. `TypeList.of` and `ParameterList.of`/`empty_of` are upstream's
# aliases.
#
# `ParameterList`'s `values` is upstream's one raw `KGENParamListType[T]`
# parameter, and a pack's `vs.values` is that list.
#
# `VariadicList`, the run-time homogeneous collector a `*xs: T` parameter is
# in its body, and its `_VariadicListIter` are upstream's, except:
# - `__getitem__` returns `ref[origin_of(self)]` rather than upstream's union
#   of the elements' and the list's origins, and binds the span's pointer
#   before indexing it;
# - `__deinit__` reaches each element pointer through the span where
#   upstream's takes `Pointer(to=self[i])`;
# - `_VariadicListIter` writes its constructor out (no `@fieldwise_init`
#   beside it), and `__iter__` takes `ref self` and names the iterator's origin arguments,
#   which a positional origin argument before a value one cannot be yet;
# - `consume_elements` takes an explicit `F` binder where upstream's
#   parameter is `Some[def(...)]` (R813), and spells its `where ... else`
#   message in the tuple form (R1115).
# `ParameterList`'s and `VariadicList`'s `write_repr_to` write the text
# upstream's `FormatStruct` builder writes, directly.
#
# `VariadicPack`, the heterogeneous collector a `read` `*args: *Ts` is in
# its body, is upstream's declaration over its `!lit.ref.pack` field, which
# the call builds over its arguments' references; an owned `var *args: *Ts`
# collector is still the tuple of its elements (roadmap R2197). Otherwise it
# differs from upstream's:
# - the `Copyable` conformance has no `else` message, and
#   `consume_elements` spells its `where ... else` message in the tuple
#   form (R1115);
# - `__init__` keeps `@__unsafe_nested_origins_read_only` where upstream's
#   declares `__accesses(none Self.origin)` (R2959).
from std.builtin.globals import global_constant
from std.builtin.rebind import rebind
from std.builtin.constrained import _constrained_conforms_to
from std.builtin.reversed import reversed
from std.collections.optional import Optional
from std.iter import Iterable, Iterator, StopIteration
from std.range import range
from std.reflection.type_info import _unqualified_type_name
from std.span import Span
from std.string import StaticString, StringSpan
from std.builtin.len import len


struct _MLIR:
    comptime KGENTypeType = __mlir_type.`!kgen.type`

    comptime POPArrayType[
        size: __mlir_type.index, T: AnyType
    ] = __mlir_type[`!pop.array<`, size, `, `, T, `>`]

    comptime KGENParamListType[elt_type: Self.KGENTypeType] = __mlir_type[
        `!kgen.param_list<`, elt_type, `>`
    ]


struct TypeList[
    Trait: type_of(AnyType), //, values: _MLIR.KGENParamListType[Trait]
](Sized, TrivialRegisterPassable):
    """A compile-time list of types conforming to a common trait.

    `TypeList` provides type-level operations on variadic sequences of types,
    such as reversing, slicing, mapping, and membership testing.

    Parameters:
        Trait: The trait that all types in the list must conform to.
        values: The types in the list.
    """

    comptime _mlir_type = _MLIR.KGENParamListType[Self.Trait]
    """The low-level MLIR type of the type list."""

    # Raw MLIR value for stdlib bootstrap users that cannot construct `Int` or
    # `SIMDLength` yet.
    comptime _raw_length: __mlir_type.index = __mlir_attr[
        `#kgen.param_list.size<:`,
        Self._mlir_type,
        ` `,
        +Self.values,
        `> : index`,
    ]
    """The number of types as a raw `!kgen.index`."""

    comptime length = Int(mlir_value=Self._raw_length)
    """The number of types in the list."""

    comptime __getitem_param__[idx: SIMDLength] = __mlir_attr[
        `#kgen.param_list.get<:`,
        Self._mlir_type,
        ` `,
        +Self.values,
        `, `,
        idx._mlir_value,
        `> : `,
        +Self.Trait,
    ]
    """Gets a type at the given index.

    Parameters:
        idx: The index of the type to access.
    """

    comptime _get_type_at_index[idx: __mlir_type.index] = __mlir_attr[
        `#kgen.param_list.get<:`,
        Self._mlir_type,
        ` `,
        +Self.values,
        `, `,
        idx,
        `> : `,
        +Self.Trait,
    ]
    """Gets a type at the given raw `index`.

    Unlike `__getitem_param__`, this accepts a raw `!kgen.index` so callers can
    index without constructing a `SIMDLength` (and thus without pulling in
    `SIMDLength` comparison machinery). Used by the stdlib plugin router during
    bootstrap.

    Parameters:
        idx: The raw `index` of the type to access.
    """

    @inline(.always)
    def __init__(out self):
        """Constructs a TypeList."""
        pass

    @inline(.always)
    def __len__(self) -> Int:
        """Gets the number of elements in the TypeList.

        Returns:
            The number of elements on the TypeList.
        """
        return Self.length

    comptime of[Trait: type_of(AnyType), //, *Ts: Trait] = TypeList[
        Trait=Trait, Ts.values
    ]
    """Form a compile-time list of types with some elements, uninstantiated.

    Parameters:
        Trait: The type of the elements in the list.
        Ts: The types in the list.
    """


@fieldwise_init
struct _ParameterListIter[T: Copyable, //, *values: T](
    ImplicitlyCopyable, Iterable, Iterator, TrivialRegisterPassable
):
    """Const Iterator for ParameterList.

    Parameters:
        T: The type of the elements in the list.
        values: The values in the list.
    """

    comptime Element = Self.T
    comptime IteratorType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ]: Iterator = Self

    var index: Int

    @inline(.always)
    def __next__(
        mut self,
    ) raises StopIteration -> ref[ImmStaticOrigin] Self.T:
        var index = self.index

        if index >= Self.values.length:
            raise StopIteration()
        self.index = index + 1
        return Self.values[index]

    def __iter__(ref self) -> Self.IteratorType[origin_of(self)]:
        return self

    @inline(.always)
    def bounds(self) -> Tuple[Int, Optional[Int]]:
        var len = Self.values.length - self.index
        return (len, {len})


struct ParameterList[T: AnyType, //, values: _MLIR.KGENParamListType[T]](
    Sized,
    TrivialRegisterPassable,
    Writable where conforms_to(T, Writable),
):
    """A utility class to access homogeneous variadic parameters.

    `ParameterList` is used by homogenous variadic parameter lists. Unlike
    `VariadicPack` (which is heterogeneous), `ParameterList` requires all
    elements to have the same type.

    Parameters:
        T: The type of the elements in the list.
        values: The values in the list.
    """

    comptime _mlir_type = _MLIR.KGENParamListType[Self.T]
    """The low-level MLIR type of the parameter list."""

    comptime length: Int = Int(
        mlir_value=__mlir_attr[
            `#kgen.param_list.size<:`,
            Self._mlir_type,
            ` `,
            +Self.values,
            `> : index`,
        ]
    )
    """The number of elements in the list."""

    # ===-------------------------------------------------------------------===#
    # Accessors
    # ===-------------------------------------------------------------------===#

    @inline(.always)
    def __len__(self) -> Int:
        """Gets the size of the list.

        Returns:
            The number of elements on the variadic list.
        """
        return Self.length

    @staticmethod
    def get_span() -> Span[Self.T, ImmStaticOrigin]:
        """Gets a span of the elements on the variadic list.

        Returns:
            A span of the elements on the variadic list.
        """

        # Convert 'values' to use a flat array representation.
        comptime array = __mlir_attr[
            `#pop.variadic_to_array<:`,
            Self._mlir_type,
            ` `,
            +Self.values,
            `>`,
        ]
        # Map it into a runtime constant.
        ref static_array = global_constant[array]()
        # Get a pointer to the first element, not the whole array.
        var first_elt = Pointer(to=static_array).unsafe_bitcast[Self.T]()
        return Span(unsafe_ptr=first_elt, length=Self.length)

    @inline(.always)
    def __getitem__(self, idx: Int) -> ref[ImmStaticOrigin] Self.T:
        """Gets a single element on the variadic list.

        Args:
            idx: The index of the element to access on the list.

        Returns:
            The element on the list corresponding to the given index.
        """
        return self.get_span()[idx]

    # ===-------------------------------------------------------------------===#
    # Constructors
    # ===-------------------------------------------------------------------===#

    @inline(.always)
    def __init__(out self):
        """Constructs a ParameterList."""
        pass

    comptime empty_of[T: AnyType] = Self.of[T=T]
    """Form an empty compile-time list of values some element type.

    Parameters:
        T: The type of the elements in the list.
    """

    comptime of[T: AnyType, //, *values: T] = ParameterList[
        T=T, values.values
    ]
    """Form a compile-time list of values with some elements, uninstantiated.

    Parameters:
        T: The type of the elements in the list.
        values: The values in the list.
    """

    # ===-------------------------------------------------------------------===#
    # Other
    # ===-------------------------------------------------------------------===#

    def _write_elements[
        is_repr: Bool = False
    ](self, mut writer: Some[Writer]) where conforms_to(Self.T, Writable):
        writer.write_string("(")
        for i in range(len(self)):
            if i > 0:
                writer.write_string(", ")

            comptime if is_repr:
                self[i].write_repr_to(writer)
            else:
                self[i].write_to(writer)
        writer.write_string(")")

    @inline(.never)
    def write_to(
        self, mut writer: Some[Writer]
    ) where conforms_to(Self.T, Writable):
        """Writes the elements of this variadic list to a writer.

        Constraints:
            `T` must conform to `Writable`.

        Args:
            writer: The object to write to.
        """
        self._write_elements(writer)

    @inline(.never)
    def write_repr_to(
        self, mut writer: Some[Writer]
    ) where conforms_to(Self.T, Writable):
        """Writes the repr of this variadic list to a writer.

        Constraints:
            `T` must conform to `Writable`.

        Args:
            writer: The object to write to.
        """
        # Upstream's text: `FormatStruct(writer, "ParameterList").params(
        # TypeNames[Self.T]()).fields(write_fields)`.
        writer.write(
            "ParameterList[", _unqualified_type_name[Self.T](), "]"
        )
        writer.write_string("(")
        self._write_elements[is_repr=True](writer)
        writer.write_string(")")

    # We can only support iteration when the elements are Copyable, because
    # iterators currently need to return the elements by value.
    # Upstream launders the list through `rebind[_MLIR.KGENParamListType[
    # downcast[Self.T, Copyable]]](Self.values)` and returns `{0}`.
    @inline(.always)
    def __iter__(
        ref self,
    ) -> _ParameterListIter[*ParameterList[Self.values]()] where conforms_to(
        Self.T, Copyable
    ):
        """Iterate over the list.

        Returns:
            An iterator to the start of the list.
        """
        return {0}


# ===-----------------------------------------------------------------------===#
# VariadicList
# ===-----------------------------------------------------------------------===#


struct _VariadicListIter[
    elt_is_mutable: Bool,
    //,
    T: AnyType,
    elt_origin: Origin[mut=elt_is_mutable],
    list_origin: ImmOrigin,
    is_owned: Bool,
](RegisterPassable):
    """Iterator for VariadicList.

    Parameters:
        elt_is_mutable: Whether the elements in the list are mutable.
        T: The type of the elements in the list.
        elt_origin: The origin of the elements.
        list_origin: The origin of the VariadicList.
        is_owned: Whether the elements are owned by the list because they are
                  passed as an 'var' argument.
    """

    comptime variadic_list_type = VariadicList[
        origin=Self.elt_origin, Self.T, Self.is_owned
    ]

    comptime Element = Self.T

    var index: Int
    var src: Pointer[Self.variadic_list_type, Self.list_origin]

    def __init__(
        out self,
        index: Int,
        ref[Self.list_origin] list: Self.variadic_list_type,
    ):
        self.index = index
        self.src = Pointer(to=list)

    @inline(.always)
    def __next__(
        mut self,
    ) raises StopIteration -> ref[self.src[][0]] Self.T:
        var index = self.index
        if index == len(self.src[]):
            raise StopIteration()
        self.index = index + 1
        return self.src[][index]


struct VariadicList[
    elt_is_mutable: Bool,
    origin: Origin[mut=elt_is_mutable],
    //,
    T: AnyType,
    is_owned: Bool,
](
    RegisterPassable,
    Sized,
    Writable where conforms_to(T, Writable),
):
    """A utility class to access variadic function arguments of memory-only
    types that may have ownership. It exposes references to the elements in a
    way that can be enumerated.  Each element may be accessed with `elt[]`.

    Parameters:
        elt_is_mutable: True if the elements of the list are mutable for an
                        mut or owned argument.
        origin: The origin of the underlying elements.
        T: The type of the elements in the list.
        is_owned: Whether the elements are owned by the list because they are
                  passed as an 'var' argument.
    """

    comptime _EltPointerType = Pointer[Self.T, Self.origin]
    # FIXME: This should be the origin of the container, not UntrackedOrigin.
    var _value: Span[Self._EltPointerType, ImmUntrackedOrigin]

    # ===-------------------------------------------------------------------===#
    # Life cycle methods
    # ===-------------------------------------------------------------------===#

    @doc_hidden
    @inline(.always)
    @implicit
    def __init__[
        size: __mlir_type.index, container_origin: ImmOrigin
    ](
        out self,
        value: Pointer[
            _MLIR.POPArrayType[size, Self._EltPointerType._mlir_lit_ref],
            container_origin,
        ]._mlir_lit_ref,
    ):
        """Constructs a VariadicList from a compiler-generated array of element
        pointers.

        Parameters:
            size: The number of elements in the variadic list.
            container_origin: The origin of the container.

        Args:
            value: The raw reference to the array of element pointers.
        """
        # Convert the !lit.ref to a pointer, then cast to a pointer to
        # the first element.
        var array_up = Pointer(to=Pointer(_mlir_value=value)[])
        var elt_ptr = Pointer[_, ImmUntrackedOrigin](
            _mlir_value=__mlir_op.`pop.array.gep`(
                array_up._get_kgen_pointer(),
                Int(0)._mlir_value,
            )
        ).unsafe_bitcast[Self._EltPointerType]()
        self._value = Span(unsafe_ptr=elt_ptr, length=Int(mlir_value=size))

    # The destructor for this type is trivial if not an "owned" list.
    comptime __unsafe_is_trivially_deinitable: Bool = not Self.is_owned

    @inline(.always)
    def __deinit__(deinit self):
        """Destructor that releases elements if owned."""

        # Destroy each element if this variadic has owned elements, destroy
        # them.  We destroy in backwards order to match how arguments are
        # normally torn down when CheckLifetimes is left to its own devices.
        comptime if Self.is_owned:
            _constrained_conforms_to[
                conforms_to(Self.T, Deinitable),
                Parent=Self,
                Element=Self.T,
                parent_conforms_to="Deinitable",
            ]()
            comptime assert conforms_to(Self.T, Deinitable)

            for i in reversed(range(len(self))):
                # Safety: We own the elements in this list.
                self._value.unsafe_ptr()[unsafe_offset=i].unsafe_mut_cast[
                    True
                ]().unsafe_deinit_pointee()

    def consume_elements[
        F: def(idx: Int, var elt: Self.T)
    ](deinit self, elt_handler: F) where (
        Self.is_owned,
        "consume_elements may only be called on owned variadic lists",
    ):
        """Consume the variadic list by transferring ownership of each element
        into the provided closure one at a time.  This is only valid on 'owned'
        variadic lists.

        Args:
            elt_handler: A function that will be called for each element of the
                         list.
        """

        for i in range(len(self)):
            var ptr = Pointer(to=self[i])
            # TODO: Cannot use Pointer.unsafe_take_pointee because it requires
            # the element to be Movable, which is not required here.
            elt_handler(
                i, __get_address_as_owned_value(ptr._get_kgen_pointer())
            )

    # FIXME: This is a hack to work around a miscompile, do not use.
    def _annihilate(deinit self):
        pass

    # ===-------------------------------------------------------------------===#
    # Trait implementations
    # ===-------------------------------------------------------------------===#

    @inline(.always)
    def __len__(self) -> Int:
        """Gets the size of the list.

        Returns:
            The number of elements on the variadic list.
        """
        return len(self._value)

    # ===-------------------------------------------------------------------===#
    # Operator dunders
    # ===-------------------------------------------------------------------===#

    @inline(.always)
    def __getitem__(ref self, idx: Int) -> ref[origin_of(self)] Self.T:
        """Gets a single element on the variadic list.

        Args:
            idx: The index of the element to access on the list.

        Returns:
            A low-level pointer to the element on the list corresponding to the
            given index.
        """
        var elements = self._value.unsafe_ptr()
        return elements[unsafe_offset=idx][]

    def _write_elements[
        is_repr: Bool = False
    ](self, mut writer: Some[Writer]) where conforms_to(
        Self.T, Writable
    ):
        writer.write_string("(")
        for i in range(len(self)):
            if i > 0:
                writer.write_string(", ")

            comptime if is_repr:
                self[i].write_repr_to(writer)
            else:
                self[i].write_to(writer)
        writer.write_string(")")

    @inline(.never)
    def write_to(
        self, mut writer: Some[Writer]
    ) where conforms_to(Self.T, Writable):
        """Writes the elements of this variadic list to a writer.

        Constraints:
            `T` must conform to `Writable`.

        Args:
            writer: The object to write to.
        """
        self._write_elements(writer)

    @inline(.never)
    def write_repr_to(
        self, mut writer: Some[Writer]
    ) where conforms_to(Self.T, Writable):
        """Writes the repr of this variadic list to a writer.

        Constraints:
            `T` must conform to `Writable`.

        Args:
            writer: The object to write to.
        """
        # Upstream's text: `FormatStruct(writer, "VariadicList").params(
        # TypeNames[Self.T]()).fields(write_fields)`.
        writer.write(
            "VariadicList[", _unqualified_type_name[Self.T](), "]"
        )
        writer.write_string("(")
        self._write_elements[is_repr=True](writer)
        writer.write_string(")")

    def __iter__[
        self_origin: ImmOrigin
    ](
        ref[self_origin] self,
    ) -> _VariadicListIter[
        Self.T, Self.origin, self_origin, Self.is_owned
    ]:
        """Iterate over the list.

        Parameters:
            self_origin: The origin of the list.

        Returns:
            An iterator to the start of the list.
        """
        return {0, self}


# ===-----------------------------------------------------------------------===#
# VariadicPack
# ===-----------------------------------------------------------------------===#


@__transparent_wrapper
struct VariadicPack[
    elt_is_mutable: Bool,
    origin: Origin[mut=elt_is_mutable],
    element_trait: type_of(AnyType),
    //,
    is_owned: Bool,
    *Ts: element_trait,
](
    Copyable where not is_owned,
    RegisterPassable,
    Sized,
    Writable where Ts.all_conforms_to[Writable](),
):
    """A utility class to access heterogeneous variadic function arguments.

    `VariadicPack` is used when you need to accept variadic arguments where each
    argument can have a different type, but all types conform to a common trait.
    Unlike `ParameterList` (which is homogeneous), `VariadicPack` allows each
    element to have a different concrete type.

    Indexing into `VariadicPack` requires compile-time indices using
    `comptime for` loops, whereas indexing into `ParameterList` uses runtime
    indices.

    Parameters:
        elt_is_mutable: True if the elements of the list are mutable for an
                        mut or owned argument pack.
        origin: The origin of the underlying elements.
        element_trait: The trait that each element of the pack conforms to.
        is_owned: Whether the elements are owned by the pack. If so, the pack
                  will release the elements when it is destroyed.
        Ts: The list of types held by the argument pack.
    """

    comptime _mlir_type = __mlir_type[
        `!lit.ref.pack<:param_list<`,
        Self.element_trait,
        `> `,
        Self.Ts.values,
        `, `,
        Self.origin._mlir_origin,
        `>`,
    ]

    var _value: Self._mlir_type

    # ===-------------------------------------------------------------------===#
    # Life cycle methods
    # ===-------------------------------------------------------------------===#

    @doc_hidden
    @inline(.nodebug)
    # This disables nested origin exclusivity checking because it is taking a
    # raw variadic pack which can have nested origins in it (which this does not
    # dereference).
    @__unsafe_nested_origins_read_only
    def __init__(out self, value: Self._mlir_type):
        """Constructs a VariadicPack from the internal representation.

        Args:
            value: The argument to construct the pack with.
        """
        self._value = value

    @inline(.nodebug)
    def __init__(out self, *, copy: Self):
        """Copy a non-owned pack.

        Args:
            copy: The pack to copy.
        """
        self._value = copy._value

    # The destructor for this type is trivial if not an "owned" pack.
    comptime __unsafe_is_trivially_deinitable: Bool = not Self.is_owned

    @inline(.nodebug)
    def __deinit__(deinit self):
        """Destructor that releases elements if owned."""

        comptime if Self.is_owned:
            comptime for i in reversed(range(Self.__len__())):
                comptime ElementType = Self.Ts[i]
                _constrained_conforms_to[
                    conforms_to(ElementType, Deinitable),
                    Parent=Self,
                    Element=ElementType,
                    parent_conforms_to="Deinitable",
                ]()
                comptime assert conforms_to(ElementType, Deinitable)

                # Safety: We own the elements in this pack.
                Pointer(to=self[i]).unsafe_mut_cast[
                    True
                ]().unsafe_deinit_pointee()

    def consume_elements[
        F: def[idx: Int](var elt: Self.Ts[idx])
    ](deinit self, elt_handler: F, /) where (
        Self.is_owned,
        "consume_elements may only be called on owned variadic packs",
    ):
        """Consume the variadic pack by transferring ownership of each element
        into the provided closure one at a time.  This is only valid on 'owned'
        variadic packs.

        Parameters:
            F: The type of the element handler closure.

        Args:
            elt_handler: A function that will be called for each element of the
                         pack.
        """

        comptime for i in range(Self.__len__()):
            var ptr = Pointer(to=self[i])
            # TODO: Cannot use Pointer.unsafe_take_pointee because it requires
            # the element to be Movable, which is not required here.
            elt_handler[i](
                __get_address_as_owned_value(ptr._get_kgen_pointer())
            )

    # ===-------------------------------------------------------------------===#
    # Trait implementations
    # ===-------------------------------------------------------------------===#

    @always_inline("builtin")
    @staticmethod
    def __len__() -> Int:
        """Return the VariadicPack length.

        Returns:
            The number of elements in the variadic pack.
        """
        return Self.Ts.length

    @inline(.always)
    def __len__(self) -> Int:
        """Return the VariadicPack length.

        Returns:
            The number of elements in the variadic pack.
        """
        return Self.__len__()

    # ===-------------------------------------------------------------------===#
    # Operator dunders
    # ===-------------------------------------------------------------------===#

    @inline(.always)
    def __getitem_param__[
        index: Int
    ](self) -> ref[Self.origin._get_element[index]] Self.Ts[index]:
        """Return a reference to an element of the pack.

        Parameters:
            index: The element of the pack to return.

        Returns:
            A reference to the element.  The Pointer's mutability follows the
            mutability of the pack argument convention.
        """
        var litref_elt = __mlir_op.`lit.ref.pack.extract`[
            index=index.__mlir_index__()
        ](self._value)
        return __get_litref_as_mvalue(litref_elt)

    # ===-------------------------------------------------------------------===#
    # C Pack Utilities
    # ===-------------------------------------------------------------------===#

    # FIXME: bound by AnyType
    comptime _kgen_element_types = rebind[
        _MLIR.KGENParamListType[__mlir_type.`!kgen.type`]
    ](Self.Ts.values)
    """This is the element_types list lowered to `variadic<type>` type for kgen.
    """

    # FIXME: bound by AnyType
    comptime _variadic_pointer_types = __mlir_attr[
        `#kgen.param.expr<variadic_ptr_map, `,
        Self._kgen_element_types,
        `, 0: index>: `,
        _MLIR.KGENParamListType[__mlir_type.`!kgen.type`],
    ]
    """Use variadic_ptr_map to construct the type list of the !kgen.struct that
    the !lit.ref.pack will lower to.  It exposes the pointers introduced by the
    references.
    """
    comptime _kgen_pack_with_pointer_type = __mlir_type[
        `!kgen.struct<:param_list<type> `,
        Self._variadic_pointer_types,
        `>`,
    ]
    """This is the !kgen.struct type with pointer elements."""

    @doc_hidden
    @inline(.nodebug)
    def get_as_kgen_pack(self) -> Self._kgen_pack_with_pointer_type:
        """This rebinds `in_pack` to the equivalent `!kgen.struct` with kgen
        pointers."""
        return rebind[Self._kgen_pack_with_pointer_type](self._value)

    # FIXME: bound by AnyType
    comptime _variadic_with_pointers_removed = __mlir_attr[
        `#kgen.param.expr<variadic_ptrremove_map, `,
        Self._variadic_pointer_types,
        `>: `,
        _MLIR.KGENParamListType[__mlir_type.`!kgen.type`],
    ]
    comptime _loaded_kgen_pack_type = __mlir_type[
        `!kgen.struct<:param_list<type> `,
        Self._variadic_with_pointers_removed,
        `>`,
    ]
    """This is the `!kgen.struct` type that happens if one loads all the elements
    of the pack.
    """

    # Returns all the elements in a kgen.pack.
    # Useful for FFI, such as calling printf. Otherwise, avoid this if possible.
    @doc_hidden
    @inline(.nodebug)
    def get_loaded_kgen_pack(self) -> Self._loaded_kgen_pack_type:
        """This returns the stored KGEN pack after loading all of the elements.
        """
        return __mlir_op.`kgen.struct.load_indirect`(self.get_as_kgen_pack())

    def _write_to[
        start_origin: ImmOrigin,
        end_origin: ImmOrigin,
        sep_origin: ImmOrigin,
        *,
        is_repr: Bool = False,
    ](
        self,
        mut writer: Some[Writer],
        start: StringSpan[start_origin] = StaticString(""),
        end: StringSpan[end_origin] = StaticString(""),
        sep: StringSpan[sep_origin] = StaticString(", "),
    ) where Self.Ts.all_conforms_to[Writable]():
        """Writes a sequence of writable values from a pack to a writer with
        delimiters.

        This function formats a variadic pack of writable values as a delimited
        sequence, writing each element separated by the specified separator and
        enclosed by start and end delimiters.

        Parameters:
            start_origin: The origin of the open `StringSpan`.
            end_origin: The origin of the close `StringSpan`.
            sep_origin: The origin of the separator `StringSpan`.
            is_repr: Whether to use repr formatting for elements.

        Args:
            writer: The writer to write to.
            start: The starting delimiter.
            end: The ending delimiter.
            sep: The separator between items.
        """
        writer.write_string(start)

        comptime for i in range(Self.__len__()):
            comptime if i != 0:
                writer.write_string(sep)

            comptime if is_repr:
                self[i].write_repr_to(writer)
            else:
                self[i].write_to(writer)
        writer.write_string(end)

    @inline(.never)
    def write_to(
        self,
        mut writer: Some[Writer],
    ) where Self.Ts.all_conforms_to[Writable]():
        """Writes the elements of this pack to a writer.

        Args:
            writer: The object to write to.
        """
        self._write_to(
            writer,
            start=StaticString("("),
            end=StaticString(")"),
        )

    @inline(.never)
    def write_repr_to(
        self,
        mut writer: Some[Writer],
    ) where Self.Ts.all_conforms_to[Writable]():
        """Writes the repr of the elements of this pack to a writer.

        Args:
            writer: The object to write to.
        """
        # Upstream's text: `FormatStruct(writer, "VariadicPack").params(
        # TypeNames[*Self.Ts]()).fields(fields)`.
        writer.write_string("VariadicPack[")
        comptime for i in range(Self.__len__()):
            comptime if i != 0:
                writer.write_string(", ")
            writer.write(_unqualified_type_name[Self.Ts[i]]())
        writer.write_string("]")
        self._write_to[is_repr=True](
            writer,
            start=StaticString("("),
            end=StaticString(")"),
        )
