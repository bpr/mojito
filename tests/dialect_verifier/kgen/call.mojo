# A `kgen.call` for each way a function's signature takes an argument or
# returns its result. The `call_*` error cases are this module with one
# operand, type, or attribute edited.


struct Reg(TrivialRegisterPassable):
    def __init__(out self):
        pass

    def itself(self) -> Reg:
        return self


struct Other(TrivialRegisterPassable):
    def __init__(out self):
        pass


struct Mem:
    var reg: Reg

    def __init__(out self, reg: Reg):
        self.reg = reg

    def member(self, reg: Reg) -> Reg:
        return reg


struct Grid[length: Int]:
    def __init__(out self):
        pass

    def grown(self) -> Grid[Self.length + 1]:
        return Grid[Self.length + 1]()

    def joined(self, other: Grid[Self.length]) -> Grid[Self.length]:
        return Grid[Self.length]()


def keyword(x: Reg, *, by: Other) -> Reg:
    return x


def collects(*xs: Reg, var **ys: Reg) -> Reg:
    return Reg()


def collects_then_takes(*xs: Reg, by: Other) -> Other:
    return by


def owns(var x: Reg) -> Reg:
    return x


def by_type[T: AnyType](x: T):
    pass


def generic[T: AnyType](x: Reg) -> Reg:
    return x


def by_address(imm m: Mem, mut n: Mem):
    pass


def reference(ref m: Mem) -> ref[m] Mem:
    return m


def raises_other() raises Other -> Reg:
    raise Other()


def calls_keyword(x: Reg, y: Other) -> Reg:
    return keyword(x, by=y)


def calls_collector(x: Reg) -> Reg:
    return collects(x, a=x)


def calls_collector_then_keyword(x: Reg, y: Other) -> Other:
    return collects_then_takes(x, by=y)


def calls_owns(x: Reg) -> Reg:
    return owns(x)


def calls_by_type(x: Reg):
    by_type(x)


def calls_register_receiver(x: Reg) -> Reg:
    return x.itself()


def calls_generic(x: Reg) -> Reg:
    return generic[Mem](x)


def calls_by_address(m: Mem, mut n: Mem):
    by_address(m, n)


def calls_reference(mut m: Mem) -> Reg:
    ref r = reference(m)
    return r.reg


def calls_member(m: Mem, x: Reg) -> Reg:
    return m.member(x)


def calls_grown[n: Int](s: Grid[n]) -> Grid[n + 2]:
    return Grid[n + 1]().grown()


def calls_joined[n: Int](s: Grid[n + 1]) -> Grid[n + 1]:
    return s.joined(s)


def calls_raising() raises Other -> Reg:
    return raises_other()


def main():
    var x = Reg()
    _ = calls_keyword(x, Other())
    _ = calls_collector(x)
    _ = calls_collector_then_keyword(x, Other())
    _ = calls_owns(x)
    calls_by_type(x)
    _ = calls_register_receiver(x)
    _ = calls_generic(x)
    var m = Mem(x)
    var n = Mem(x)
    calls_by_address(m, n)
    _ = calls_reference(m)
    _ = calls_member(m, x)
    _ = calls_grown(Grid[1]())
    _ = calls_joined[1](Grid[2]())
    try:
        _ = calls_raising()
    except:
        pass


# `extern_generator_ref_result_by_value` is `reference` with the type of its
# result edited.
