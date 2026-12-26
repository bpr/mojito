# `__accesses("__unsafe_nested_origins_read_none")` promises what the decorator
# of that name does: the callee reaches none of the origins its argument types
# carry, so a pointer into a place may stand beside a `mut` argument naming it.
# Neither compiler checks the body against the promise.
def bump(p: Pointer[Int, _], mut x: Int) -> Int __accesses(
    "__unsafe_nested_origins_read_none"
):
    x += 1
    return x


struct Counter:
    var hits: Int

    def __init__(out self):
        self.hits = 0

    # Two arguments may carry one mutable origin that the call only reads.
    def add(
        mut self, a: Pointer[Int, _], b: Pointer[Int, _]
    ) __accesses("__unsafe_nested_origins_read_only"):
        self.hits += a[] + b[]

    @staticmethod
    def step(p: Pointer[Int, _], mut x: Int) raises __accesses(
        "__unsafe_nested_origins_read_none"
    ):
        x += 10


def main() raises:
    var x = 1
    print(bump(Pointer(to=x), x))
    var counter = Counter()
    counter.add(Pointer(to=x), Pointer(to=x))
    print(counter.hits)
    Counter.step(Pointer(to=x), x)
    print(x)
