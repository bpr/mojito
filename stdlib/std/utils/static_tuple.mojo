# Upstream's `std/utils/static_tuple.mojo`, in its order, with these
# departures:
# - The `DevicePassable` conformance, `_DeviceElementType`, `device_type`,
#   `_to_device_type`, and `get_type_name` are omitted with their
#   `std.builtin.device_passable` and `std.builtin.rebind` imports: a static
#   trait requirement is rejected (R942) and `downcast` is not bundled
#   (R223).
# - `String`, `index`, and `repr` are imported, which upstream's prelude
#   provides, since a module `std.simd` imports sees no prelude names (R894).
# - The `@__transparent_wrapper` decorator is omitted, since the checker
#   does not know it (R2957).
# - The deprecated `element_type` alias omits its `@doc_hidden` and
#   `@deprecated(use=T)` decorators (R1925).
# - `write_to` and `write_repr_to` write their text directly, as the
#   bundled `Array`'s do, rather than through `std.format._utils`'s
#   `write_sequence_to` and `FormatStruct` (R813), so `_write_elements_to`
#   and the `fmt` import are omitted.
"""Implements StaticTuple, a statically-sized uniform container.

You can import these APIs from the `utils` package. For example:

```mojo
from std.utils import StaticTuple
```
"""

from std.builtin.int import index
from std.format.repr import repr
from std.reflection import reflect
from std.reflection.type_info import _unqualified_type_name
from std.string import String
from std.traits import (
    IsTriviallyCopyable,
    IsTriviallyDeinitable,
    IsTriviallyMovable,
)
from std.builtin.len import len
from std.range import range

# ===-----------------------------------------------------------------------===#
# StaticTuple
# ===-----------------------------------------------------------------------===#

comptime _StaticTupleTraits = ImplicitlyCopyable & Deinitable & RegisterPassable
"""The required trait conformances for a StaticTuple's element type."""


def _static_tuple_construction_checks[T: _StaticTupleTraits, size: Int]():
    """Checks if the properties in `StaticTuple` are valid.

    Validity right now is just ensuring the number of elements is > 0.

    Parameters:
      T: The StaticTuple's element type.
      size: The number of elements.
    """
    comptime assert (
        IsTriviallyMovable[T]
        and IsTriviallyCopyable[T]
        and IsTriviallyDeinitable[T]
    ), String(
        (
            "`StaticTuple` element type must have a trivial move/copy"
            " constructor and destructor: "
        ),
        reflect[T].name(),
    )
    comptime assert (
        size >= 0
    ), "number of elements in `StaticTuple` must be >= 0"


struct StaticTuple[T: _StaticTupleTraits, size: Int](
    Defaultable,
    Sized,
    TrivialRegisterPassable,
    Writable where conforms_to(T, Writable),
):
    """A statically sized tuple type which contains elements of homogeneous types.

    Parameters:
        T: The type of the elements in the tuple.
        size: The size of the tuple.
    """

    comptime element_type = Self.T
    """Alias for `T`."""

    comptime _mlir_type = __mlir_type[
        `!pop.array<`, Self.size.__mlir_index__(), `, `, Self.T, `>`
    ]

    var _mlir_value: Self._mlir_type
    """The underlying storage for the static tuple."""

    @inline(.always)
    def __init__(out self):
        """Constructs an empty (undefined) tuple."""
        _static_tuple_construction_checks[Self.T, Self.size]()
        __mlir_op.`lit.ownership.mark_initialized`(__get_mvalue_as_litref(self))

    @inline(.always)
    def __init__(out self, *, mlir_value: Self._mlir_type):
        """Constructs from an array type.

        Args:
            mlir_value: Underlying MLIR array type.
        """
        _static_tuple_construction_checks[Self.T, Self.size]()
        self._mlir_value = mlir_value

    @inline(.always)
    def __init__(out self, *, fill: Self.T):
        """Constructs a static tuple given a fill value.

        Args:
            fill: The value to fill the tuple with.
        """
        _static_tuple_construction_checks[Self.T, Self.size]()
        self._mlir_value = __mlir_op.`pop.array.repeat`[
            _type=__mlir_type[
                `!pop.array<`,
                Self.size.__mlir_index__(),
                `, `,
                Self.T,
                `>`,
            ]
        ](fill)

    @inline(.always)
    def __init__(out self, *elems: Self.T):
        """Constructs a static tuple given a set of arguments.

        Args:
            elems: The element types.
        """
        _static_tuple_construction_checks[Self.T, Self.size]()
        if len(elems) == 1:
            return Self(fill=elems[0])

        assert Self.size == len(elems), "mismatch in the number of elements"
        self = Self()
        comptime for idx in range(Self.size):
            self[idx] = elems[idx]

    @inline(.always)
    def __init__[*values: Self.T](out self):
        """Creates a tuple constant using the specified values.

        Parameters:
            values: The list of values.
        """
        _static_tuple_construction_checks[Self.T, Self.size]()

        comptime num_values = values.length
        if num_values == 1:
            return Self(fill=values[0])

        comptime assert (
            Self.size == num_values
        ), "mismatch in the number of elements"
        self = Self()
        comptime for idx in range(Self.size):
            self[idx] = values[idx]

    @inline(.nodebug)
    def __len__(self) -> Int:
        """Returns the length of the array. This is a known constant value.

        Returns:
            The size of the list.
        """
        return Self.size

    @inline(.nodebug)
    def __getitem__[I: Indexer, //](self, idx: I) -> Self.T:
        """Returns the value of the tuple at the given dynamic index.

        Parameters:
            I: A type that can be used as an index.

        Args:
            idx: The index into the tuple.

        Returns:
            The value at the specified position.
        """
        assert Self.size > index(idx), "index must be within bounds"
        return self._unsafe_ref(index(idx))

    @inline(.nodebug)
    def __setitem__[I: Indexer, //](mut self, idx: I, val: Self.T):
        """Stores a single value into the tuple at the specified dynamic index.

        Parameters:
            I: A type that can be used as an index.

        Args:
            idx: The index into the tuple.
            val: The value to store.
        """
        assert Self.size > index(idx), "index must be within bounds"
        self._unsafe_ref(index(idx)) = val

    @inline(.nodebug)
    def get[index: Int](self) -> Self.T:
        """Returns the value of the tuple at the given index.

        Parameters:
            index: The index into the tuple.

        Returns:
            The value at the specified position.
        """
        comptime assert index < Self.size
        var val = __mlir_op.`pop.array.get`[
            _type=Self.T,
            index=index.__mlir_index__(),
        ](self._mlir_value)
        return val

    @inline(.nodebug)
    def _unsafe_ref(ref self, idx: Int) -> ref[self] Self.T:
        var ptr = __mlir_op.`pop.array.gep`(
            Pointer(to=self._mlir_value)._get_kgen_pointer(),
            idx._mlir_value,
        )
        return Pointer[origin=origin_of(self)](_mlir_value=ptr)[]

    @inline(.nodebug)
    def _replace[idx: Int](self, val: Self.T) -> Self:
        """Replaces the value at the specified index.

        Parameters:
            idx: The index into the tuple.

        Args:
            val: The value to store.

        Returns:
            A new tuple with the specified element value replaced.
        """
        comptime assert idx < Self.size

        var array = __mlir_op.`pop.array.replace`[
            _type=__mlir_type[
                `!pop.array<`,
                Self.size.__mlir_index__(),
                `, `,
                Self.T,
                `>`,
            ],
            index=idx.__mlir_index__(),
        ](val, self._mlir_value)

        return Self(mlir_value=array)

    @inline(.always)
    def __eq__(
        self, other: Self
    ) -> Bool where conforms_to(Self.T, Equatable & TrivialRegisterPassable):
        """Returns `True` if all elements are equal.

        Args:
            other: The tuple to compare with.

        Returns:
            True if all corresponding elements are equal.
        """
        # TODO(MOCO-4667): Compare `self[i] != other[i]` directly once a
        # subscript result used as an operand keeps the `where` refinement.
        comptime for i in range(Self.size):
            var lhs = self[i]
            var rhs = other[i]
            if lhs != rhs:
                return False
        return True

    @inline(.always)
    def __ne__(
        self, other: Self
    ) -> Bool where conforms_to(Self.T, Equatable & TrivialRegisterPassable):
        """Returns `True` if any element differs.

        Args:
            other: The tuple to compare with.

        Returns:
            True if any corresponding elements differ.
        """
        return not (self == other)

    @inline(.always)
    def __lt__(
        self, other: Self
    ) -> Bool where conforms_to(Self.T, Comparable & TrivialRegisterPassable):
        """Returns `True` if `self` is lexicographically less than `other`.

        Args:
            other: The tuple to compare with.

        Returns:
            True if `self` is lexicographically less than `other`.
        """
        # TODO(MOCO-4667): Compare `self[i] < other[i]` directly once a
        # subscript result used as an operand keeps the `where` refinement.
        comptime for i in range(Self.size):
            var lhs = self[i]
            var rhs = other[i]
            if lhs < rhs:
                return True
            if lhs != rhs:
                return False
        return False

    @inline(.always)
    def __le__(
        self, other: Self
    ) -> Bool where conforms_to(Self.T, Comparable & TrivialRegisterPassable):
        """Returns `True` if `self` is lexicographically less than or equal to
        `other`.

        Args:
            other: The tuple to compare with.

        Returns:
            True if `self` is lexicographically less than or equal to `other`.
        """
        return not (other < self)

    @inline(.always)
    def __gt__(
        self, other: Self
    ) -> Bool where conforms_to(Self.T, Comparable & TrivialRegisterPassable):
        """Returns `True` if `self` is lexicographically greater than `other`.

        Args:
            other: The tuple to compare with.

        Returns:
            True if `self` is lexicographically greater than `other`.
        """
        return other < self

    @inline(.always)
    def __ge__(
        self, other: Self
    ) -> Bool where conforms_to(Self.T, Comparable & TrivialRegisterPassable):
        """Returns `True` if `self` is lexicographically greater than or equal
        to `other`.

        Args:
            other: The tuple to compare with.

        Returns:
            True if `self` is lexicographically greater than or equal to
            `other`.
        """
        return not (self < other)

    def write_to(
        self, mut writer: Some[Writer]
    ) where conforms_to(Self.T, Writable):
        """Writes the elements in parentheses, such as `(1, 2, 3)`.

        Args:
            writer: The writer to write to.
        """
        writer.write("(")
        comptime for i in range(Self.size):
            comptime if i > 0:
                writer.write(", ")
            writer.write(self.get[i]())
        writer.write(")")

    def write_repr_to(
        self, mut writer: Some[Writer]
    ) where conforms_to(Self.T, Writable):
        """Writes the type and the elements' representations, such as
        `StaticTuple[SIMD[DType.int, 1], 2](Int(1), Int(2))`.

        Args:
            writer: The writer to write to.
        """
        writer.write(
            "StaticTuple[", _unqualified_type_name[Self.T](), ", ", Self.size, "]("
        )
        comptime for i in range(Self.size):
            comptime if i > 0:
                writer.write(", ")
            writer.write(repr(self.get[i]()))
        writer.write(")")
