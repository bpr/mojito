# PROBE: a pointer handed to a struct's constructor, read through the struct after the pointee's last direct use.
#
# **Matches.** Both print 2, 2, 2 and 3: the type of the cell names `xs`, which
# keeps it alive. `docs/roadmap.md` R3589 promotes this file to `assets/ok/`
# with its manifest rows.
#
# Observed 2026-12-30 against `Mojo 1.4.0.dev2026122505 (4a28708a)`.
#
# Run:    mojo run pointer_copied_into_struct_keeps_loan.mojo
struct Cell[T: Copyable & Deinitable](Movable):
    var item: Self.T

    def __init__(out self, var first: Self.T):
        self.item = first^

    def get(self) -> Self.T:
        return self.item.copy()


def main():
    var xs: List[Int] = [1, 2, 3]
    var p: Pointer[List[Int], ImmOrigin(origin_of(xs))] = Pointer(to=xs)
    var c = Cell[Pointer[List[Int], ImmOrigin(origin_of(xs))]](p)
    print(c.item[][1])
    print(c.get()[][1])
    var q = c.get()
    print(q[][1])
    print(len(c.item[]))
