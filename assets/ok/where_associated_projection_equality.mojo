# A call proves a `where` equality whose operand is an associated projection
# of a type binder: the projection closes once the call binds its base, and
# a parameterized member's origin argument (`origin_of(a)`, or a declared
# origin binder) takes the origin the call binds, as upstream's
# `Counter.__init__` and `Dict.fromkeys` over an iterable spell it.
trait HasElement:
    comptime E: Movable


trait Walker:
    comptime Element: Movable


trait Walkable:
    comptime WalkerType[
        walk_mut: Bool, //, walk_origin: Origin[mut=walk_mut]
    ]: Walker

    def walk(ref self) -> Self.WalkerType[origin_of(self)]:
        ...


struct Steps[mut: Bool, //, origin: Origin[mut=mut]](Walker):
    comptime Element = Int
    var at: Int

    def __init__(out self, at: Int):
        self.at = at


struct Track(HasElement, Walkable):
    comptime E = Int
    comptime WalkerType[
        mut: Bool, //, origin: Origin[mut=mut]
    ]: Walker = Steps[origin]

    def __init__(out self):
        pass

    def walk(ref self) -> Self.WalkerType[origin_of(self)]:
        return Steps[origin_of(self)](0)


def element_is_int[T: HasElement](a: T) -> Int where T.E == Int:
    return 1


def walked_int[T: Walkable](ref a: T) -> Int where (
    T.WalkerType[origin_of(a)].Element == Int
):
    return 2


def walked_declared[
    T: Walkable, am: Bool, //, ao: Origin[mut=am]
](ref[ao] a: T) -> Int where T.WalkerType[ao].Element == Int:
    return 3


def main():
    var track = Track()
    print(element_is_int(track))
    print(walked_int(track))
    print(walked_declared(track))
