# std.memory.address_space — upstream's `AddressSpace`, ported with these
# departures. Its `EnumLike` conformance is spelled through the bundled
# `SumType` members (`_sum_case_names`, `_get_sum_discriminant`), as
# `FastMathFlag`'s is; `_enum_case_types` and `_unsafe_get_enum_payload` are
# omitted. `StaticString` imports from `std.string`, as the bundled modules
# on the `std.sys.info` import cycle spell it. The uppercase aliases
# (`GENERIC`, ...) lack upstream's `@deprecated(use=…)`, which a `comptime`
# member cannot carry yet (R1925).
"""Implements `AddressSpace`, the memory address space of a pointer.

You can import this API from the `memory` package. For example:

```mojo
from std.memory import AddressSpace
```
"""

from std.builtin.enum_like import EnumLike
from std.builtin.variadics import ParameterList
from std._plugin import CurrentPlugin
from std.string import StaticString


struct AddressSpace(
    EnumLike,
    Equatable,
    ImplicitlyCopyable,
    Intable,
    TrivialRegisterPassable,
    Writable,
):
    """Address space of the pointer.

    This type represents memory address spaces for both CPU and GPU targets.
    On CPUs, typically only `generic` is used. On GPUs (NVIDIA/AMD), various
    address spaces provide access to different memory regions with different
    performance characteristics.
    """

    var _value: SIMDLength

    # CPU address space
    comptime generic = AddressSpace(
        __mlir_attr[`#lit.struct<{_mlir_value = 0}> : `, SIMDLength]
    )
    """Generic address space. Used for CPU memory and default GPU memory."""

    # GPU address spaces
    # See https://docs.nvidia.com/cuda/nvvm-ir-spec/#address-space
    # And https://llvm.org/docs/AMDGPUUsage.html#address-spaces
    # `global` is a keyword, so this declaration needs backticks. Uses such
    # as `AddressSpace.global` and `.global` do not.
    comptime `global` = AddressSpace(
        __mlir_attr[`#lit.struct<{_mlir_value = 1}> : `, SIMDLength]
    )
    # Address space numbers are required to align with LLVM IR.
    """Global GPU memory address space."""
    comptime shared = AddressSpace(3)
    """Shared GPU memory address space (per thread block/workgroup)."""
    comptime constant = AddressSpace(4)
    """Constant GPU memory address space (read-only)."""
    comptime local = AddressSpace(5)
    """Local GPU memory address space (per thread, private)."""
    comptime shared_cluster = AddressSpace(7)
    """Shared cluster GPU memory address space (NVIDIA-specific)."""
    comptime buffer_resource = AddressSpace(8)
    """Buffer resource GPU memory address space (AMD-specific)."""

    comptime GENERIC = Self.generic
    """Deprecated: The former name of `generic`."""

    comptime GLOBAL = Self.global
    """Deprecated: The former name of `global`."""

    comptime SHARED = Self.shared
    """Deprecated: The former name of `shared`."""

    comptime CONSTANT = Self.constant
    """Deprecated: The former name of `constant`."""

    comptime LOCAL = Self.local
    """Deprecated: The former name of `local`."""

    comptime SHARED_CLUSTER = Self.shared_cluster
    """Deprecated: The former name of `shared_cluster`."""

    comptime BUFFER_RESOURCE = Self.buffer_resource
    """Deprecated: The former name of `buffer_resource`."""

    comptime _sum_case_names = ParameterList.of[
        "generic".value,
        "global".value,
        "shared".value,
        "constant".value,
        "local".value,
        "shared_cluster".value,
        "buffer_resource".value,
    ].values
    comptime _enum_is_exhaustive = False

    @inline(.always)
    def _get_sum_discriminant(self) -> Int:
        match Int(self._value):
            case 0:
                return 0
            case 1:
                return 1
            case 3:
                return 2
            case 4:
                return 3
            case 5:
                return 4
            case 7:
                return 5
            case 8:
                return 6
            case _:
                return -1

    @inline(.nodebug)
    @staticmethod
    def __getattr_param__[name: StaticString]() -> AddressSpace:
        """Resolves a target-specific named address space.

        The address spaces above (`generic`, `global`, `shared`, ...) are the
        built-in GPU set. Accessing any *other* name as `AddressSpace.<NAME>`
        routes here, which consults the active `PluginHooks` backend. This
        keeps the set of valid names open and target-extensible — for example
        an accelerator backend can provide scratchpad-style spaces that do not
        exist on GPUs — instead of a fixed portable enum.

        Parameters:
            name: The address-space name being accessed.

        Returns:
            The `AddressSpace` the active backend defines for `name`.

        Constraints:
            `name` must be defined by the active `PluginHooks` backend;
            otherwise this is a compile-time error.
        """
        comptime if case .some(space) = CurrentPlugin.address_space_fn[name]:
            return space
        else:
            comptime assert False, "unknown address space: '" + name + "'"

    @always_inline("builtin")
    def __init__(out self, value: SIMDLength):
        """Initializes the address space from the underlying integral value.

        Args:
          value: The address space value.
        """
        self._value = value

    @always_inline("builtin")
    def value(self) -> SIMDLength:
        """The integral value of the address space.

        Returns:
          The integral value of the address space.
        """
        return self._value

    @always_inline("builtin")
    def __int__(self) -> Int:
        """The integral value of the address space.

        Returns:
          The integral value of the address space.
        """
        return Int(self._value)

    @always_inline("builtin")
    def __eq__(self, other: Self) -> Bool:
        """Checks if the two address spaces are equal.

        Args:
          other: The other address space value.

        Returns:
          True if the two address spaces are equal and False otherwise.
        """
        return self._value == other._value

    @inline(.nodebug)
    def write_to(self, mut writer: Some[Writer]):
        """Formats the address space to the provided Writer.

        Args:
            writer: The object to write to.
        """
        match self:
            case .generic:
                writer.write("AddressSpace.generic")
            case .global:
                writer.write("AddressSpace.global")
            case .shared:
                writer.write("AddressSpace.shared")
            case .constant:
                writer.write("AddressSpace.constant")
            case .local:
                writer.write("AddressSpace.local")
            case .shared_cluster:
                writer.write("AddressSpace.shared_cluster")
            case _:
                writer.write("AddressSpace(", Int(self.value()), ")")

    def write_repr_to(self, mut writer: Some[Writer]):
        """Write the string representation of the AddressSpace.

        Args:
            writer: The object to write to.
        """
        self.write_to(writer)
