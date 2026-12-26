# Core iteration protocols, homed at `std.iter` as in current Mojo, whose
# prelude also exports `Iterator`, `Iterable`, `IterableOwned`, and
# `StopIteration`. A `for` loop advances through `__next__`, which raises
# `StopIteration` at exhaustion.
#
# The owned contract uses current Mojo's monomorphic `IteratorOwnedType`: a
# consuming iterator owns its storage, so it needs no origin parameter.
#
# The borrowed contract uses current Mojo's origin-parameterized
# `IteratorType[iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]]`
# with `__iter__(ref self) -> Self.IteratorType[origin_of(self)]`. Every
# bundled borrowed iterator borrows its source through a parametric-mut origin
# and yields element references at `_get_owned_interior["element"]`
# granularity (`List`'s iterator is itself at that interior, and `Array`'s
# yields at its source's own origin, as upstream's),
# resolved to the source's mutability at each loop site; mapping
# mutation during iteration lazily invalidates the iteration generation, and
# `keys`/`values`/`items` return self-iterable, non-indexable borrowing
# views that hold a loan on their source while they live.
#
# `Iterator` declares upstream's `bounds` default. Its `nth`, `count`,
# `reduce`, and `fold` defaults are not declared: `nth` and `count` assert
# `conforms_to(Self.Element, Deinitable)` over a projection (R792, R2091),
# `nth` and `reduce` return `Optional[Self.Element]` (R2090), and a
# conformer cannot be called through `fold`, whose `Some[def(...)]` bound
# names `Self.Element` (R2965). `filter` is not declared, since its
# `_FilterIterator` and both overloads bound the element by `conforms_to`
# over a projection (R792).

from std.builtin.rebind import rebind_var
from std.collections.optional import Optional

@fieldwise_init
struct StopIteration(TrivialRegisterPassable, Writable):
    def write_to(self, mut writer: Some[Writer]):
        writer.write("StopIteration")

trait Iterator(Deinitable, Movable):
    comptime Element: Movable

    def __next__(mut self) raises StopIteration -> Self.Element:
        ...

    # Bounds `[lower, upper]` on the remaining length, a pre-allocation hint
    # only; `None` means unknown (or above `Int.max`).
    def bounds(self) -> Tuple[Int, Optional[Int]]:
        return (0, None)

trait Iterable:
    # Borrowed iteration yields element references whose ordinary value reads
    # copy, so the borrowed protocol's element is Copyable — matching the
    # bundled conformers' existing conditional conformances. (The consuming
    # `IterableOwned` protocol keeps `Movable` so owned iteration can move
    # non-Copyable elements.)
    comptime Element: Copyable & Movable
    comptime IteratorType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ]: Iterator

    def __iter__(ref self) -> Self.IteratorType[origin_of(self)]:
        ...

trait IterableOwned:
    comptime Element: Movable
    comptime IteratorOwnedType: Iterator

    def __iter__(var self) -> Self.IteratorOwnedType:
        ...


# `iter(iterable)`: the builtin spelling of `__iter__`. The owned overload
# consumes an `IterableOwned` source; the borrowed one borrows an `Iterable`
# at the argument's origin, as upstream declares them.
@inline(.always)
def iter(
    var iterable: Some[IterableOwned],
) -> type_of(iterable).IteratorOwnedType:
    return iterable^.__iter__()


@inline(.always)
def iter[
    IterableType: Iterable
](ref iterable: IterableType) -> IterableType.IteratorType[origin_of(iterable)]:
    return iterable.__iter__()


# `next(iterator)`: the builtin spelling of `__next__`. Exhaustion raises
# `StopIteration`, which a plain `raises` caller converts to `Error` through
# its `@implicit` initializer, as upstream's does.
@inline(.always)
def next[
    IteratorType: Iterator
](mut iterator: IteratorType) raises StopIteration -> IteratorType.Element:
    return iterator.__next__()


# `map(iterable, function)`: a lazy iterator applying `function` to each
# element of `iterable`, as upstream's `_MapIterator`, which stores the
# function value it was given.
@fieldwise_init
struct _MapIterator[
    OutputType: Copyable,
    InnerIteratorType: Iterator,
    //,
    Function: def(var InnerIteratorType.Element) -> OutputType,
](
    Copyable where conforms_to(InnerIteratorType, Copyable) and conforms_to(
        Function, Copyable
    ),
    Iterable where conforms_to(InnerIteratorType, Copyable) and conforms_to(
        Function, Copyable
    ),
    IterableOwned,
    Iterator,
):
    comptime Element = Self.OutputType
    comptime IteratorType[
        iterable_mut: Bool, //, iterable_origin: Origin[mut=iterable_mut]
    ]: Iterator = Self
    comptime IteratorOwnedType: Iterator = Self

    var _inner: Self.InnerIteratorType
    var _function: Self.Function

    def __iter__(
        ref self,
    ) -> Self.IteratorType[origin_of(self)] where conforms_to(
        Self.InnerIteratorType, Copyable
    ) and conforms_to(Self.Function, Copyable):
        return self.copy()

    @inline(.always)
    def __iter__(var self) -> Self.IteratorOwnedType:
        return self^

    def __next__(mut self) raises StopIteration -> Self.Element:
        return self._function(next(self._inner))

    def bounds(self) -> Tuple[Int, Optional[Int]]:
        return self._inner.bounds()


@inline(.always)
def map[
    origin: ImmOrigin,
    IterableType: Iterable,
    ResultType: Copyable,
    //,
    Function: def(var IterableType.IteratorType[origin].Element) -> ResultType,
](ref[origin] iterable: IterableType, var function: Function) -> _MapIterator[
    Function
]:
    return {
        rebind_var[_MapIterator[Function].InnerIteratorType](iter(iterable)),
        function^,
    }


@inline(.always)
def map[
    IterableType: IterableOwned,
    ResultType: Copyable,
    //,
    Function: def(var IterableType.IteratorOwnedType.Element) -> ResultType,
](var iterable: IterableType, var function: Function) -> _MapIterator[Function]:
    return {iter(iterable^), function^}
