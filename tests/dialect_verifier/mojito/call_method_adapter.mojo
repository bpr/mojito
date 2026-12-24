# A `mojito.call_method` whose adapter copies the element its method refers
# to. The `kgen.call` the emitter builds in `steps`, and the copy of what it
# refers to, are written as the `mojito.call_method` that `inline-parametric`
# leaves of a loop's step. `call_method_adapter_member_missing` is this
# module with the member edited.


struct Mem(ImplicitlyCopyable, Movable):
    var x: Int

    def __init__(out self, x: Int):
        self.x = x

    def __init__(out self, *, copy: Self):
        self.x = copy.x


struct Each:
    var mem: Mem

    def __init__(out self):
        self.mem = Mem(1)

    def __next__(self) -> ref[self.mem] Mem:
        return self.mem


def steps(each: Each) -> Mem:
    return each.__next__()


def main():
    print(steps(Each()).x)
