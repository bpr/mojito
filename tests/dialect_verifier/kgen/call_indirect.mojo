# A `kgen.call_indirect` of a function value, for each way its type takes an
# argument or raises. The `call_indirect_*` error cases are this module with
# one operand, type, or attribute edited.


struct Reg(TrivialRegisterPassable):
    def __init__(out self):
        pass


struct Other(TrivialRegisterPassable):
    def __init__(out self):
        pass


struct Mem:
    def __init__(out self):
        pass


def indirect(f: def(Reg) thin -> Reg, x: Reg) -> Reg:
    return f(x)


def by_address(f: def(Mem) thin -> None, m: Mem):
    f(m)


def returns_reference(
    f: def[o: MutOrigin](ref[o] Mem) thin -> ref[o] Mem, mut m: Mem
):
    _ = f(m)


def raising(f: def(Reg) raises Other thin -> Reg, x: Reg) raises Other -> Reg:
    return f(x)


def same(x: Reg) -> Reg:
    return x


def reads(m: Mem):
    pass


def same_mem[o: MutOrigin](ref[o] m: Mem) -> ref[o] Mem:
    return m


def fails(x: Reg) raises Other -> Reg:
    raise Other()


def main():
    var x = Reg()
    _ = indirect(same, x)
    by_address(reads, Mem())
    var m = Mem()
    returns_reference(same_mem, m)
    try:
        _ = raising(fails, x)
    except:
        pass
