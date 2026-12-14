# Upstream's `std/builtin/rebind.mojo`: the two `rebind` overloads, by value
# over `TrivialRegisterPassable` types and by `ref[src]` over any other, and
# `rebind_var`, which moves an owned value into the type a parameter
# refinement names.
#
# Upstream imports the `std.memory` package and calls
# `std.memory.forget_deinit`; that package reaches `std.sys`, which imports
# `List`, whose `List(iterable)` imports this module, and a module constant
# read across that cycle is undefined (R592). This imports the declaring
# module instead.

from std.memory.memory import forget_deinit
from std.memory.pointer import Pointer


@__unsafe_nested_origins_read_none
@always_inline("builtin")
def rebind[
    SrcType: TrivialRegisterPassable,
    //,
    DestType: TrivialRegisterPassable,
](src: SrcType) -> DestType:
    """Statically assert that a parameter input type `SrcType` resolves to the
    same type as a parameter result type `DestType` after function
    instantiation and "rebind" the input to the result type.

    This function is meant to be used in uncommon cases where a parametric type
    depends on the value of a constrained parameter in order to manually refine
    the type with the constrained parameter value.

    Parameters:
        SrcType: The original type.
        DestType: The type to rebind to.

    Args:
        src: The value to rebind.

    Returns:
        The rebound value of `DestType`.
    """
    return __mlir_op.`kgen.rebind`[_type=DestType](src)


@__unsafe_nested_origins_read_none
@inline(.nodebug)
def rebind[
    SrcType: AnyType,
    //,
    DestType: AnyType,
](ref src: SrcType) -> ref[src] DestType:
    """Statically assert that a parameter input type `SrcType` resolves to the
    same type as a parameter result type `DestType` after function
    instantiation and "rebind" the input to the result type, returning a
    reference to the input value with an adjusted type.

    This function is meant to be used in uncommon cases where a parametric type
    depends on the value of a constrained parameter in order to manually refine
    the type with the constrained parameter value.

    Parameters:
        SrcType: The original type.
        DestType: The type to rebind to.

    Args:
        src: The value to rebind.

    Returns:
        A reference to the value rebound as `DestType`.
    """
    var lit = __get_mvalue_as_litref(src)
    var rebound = rebind[Pointer[DestType, origin_of(src)]._mlir_lit_ref](lit)
    return __get_litref_as_mvalue(rebound)


@__unsafe_nested_origins_read_none
@inline(.nodebug)
def rebind_var[
    SrcType: AnyType,
    //,
    DestType: Movable,
](var src: SrcType, out dest: DestType):
    """Statically assert that a parameter input type `SrcType` resolves to the
    same type as a parameter result type `DestType` after function
    instantiation and "rebind" the input to the result type, returning a
    owned variable with an adjusted type.

    Unlike `rebind`, this function takes an owned variable and returns an owned
    variable via moving the value from the input to the output.

    Parameters:
        SrcType: The original type.
        DestType: The type to rebind to.

    Args:
        src: The value to rebind.

    Returns:
        An owned value rebound as `DestType`.
    """
    ref dest_ref = rebind[DestType](src)
    dest = Pointer(to=dest_ref).unsafe_take_pointee()
    forget_deinit(src^)
