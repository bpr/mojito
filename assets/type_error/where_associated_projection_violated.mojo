# expect: violated constraint
# A `where` equality over an associated projection applied to an origin
# argument is decided once the call binds the projection's base: here the
# member's element is `Int`, not `Bool`, so the clause is false.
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


struct Track(Walkable):
    comptime WalkerType[
        mut: Bool, //, origin: Origin[mut=mut]
    ]: Walker = Steps[origin]

    def __init__(out self):
        pass

    def walk(ref self) -> Self.WalkerType[origin_of(self)]:
        return Steps[origin_of(self)](0)


def walked_bool[T: Walkable](ref a: T) -> Int where (
    T.WalkerType[origin_of(a)].Element == Bool
):
    return 2


def main():
    var track = Track()
    print(walked_bool(track))
