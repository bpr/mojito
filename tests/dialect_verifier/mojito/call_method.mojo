# A `mojito.call_method` through a `def(...)` bound, and one resolved to a
# declared method. The `kgen.call` the emitter builds in `member` is written
# as the `mojito.call_method` it stands for. `call_method_inflated` is `bound`
# with its receiver retyped as the inflated type of `same`, as the elaborator
# types its instance. The `call_method_*` error cases are these modules with
# one operand, type, or attribute edited.


struct Reg(TrivialRegisterPassable):
    def __init__(out self):
        pass


struct Mem:
    var reg: Reg

    def __init__(out self):
        self.reg = Reg()

    def reads(self, reg: Reg, other: Mem) -> Reg:
        return reg


def bound[F: def(Reg) -> Reg](f: F, x: Reg) -> Reg:
    return f(x)


def generic_bound[F: def[T: AnyType](Reg) -> Reg](f: F, x: Reg) -> Reg:
    return f[Mem](x)


def member(m: Mem, x: Reg) -> Reg:
    return m.reads(x, m)


def same(x: Reg) -> Reg:
    return x


def generic[T: AnyType](x: Reg) -> Reg:
    return x


def main():
    var x = Reg()
    _ = bound(same, x)
    _ = generic_bound(generic, x)
    _ = member(Mem(), x)
