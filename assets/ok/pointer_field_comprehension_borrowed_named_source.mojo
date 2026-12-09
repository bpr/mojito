# A comprehension over a *named* user iterable borrows its source exactly like
# a `for` statement: the source is bound by reference (not copied/moved), stays
# usable after the comprehension, and its `__deinit__` runs exactly once at its
# ASAP last use — not the two drops a copy emits.
# An element read through the `Pointer[List[Int], Self.o]` field is the
# list's element interior below `o`, as the selected `List.__getitem__`'s
# result names it, so the reference is returned under
# `ref[Self.o._get_owned_interior["element"]]`, as the pin requires.
from std.iter import StopIteration


@fieldwise_init
struct NumbersIter[o: Origin[mut=False]]:
    var src: Pointer[List[Int], Self.o]
    var index: Int

    def __next__(mut self) raises StopIteration -> ref[Self.o._get_owned_interior["element"]] Int:
        if self.index >= len(self.src[]):
            raise StopIteration()
        var r = self.index
        self.index += 1
        return self.src[][r]


struct Numbers:
    var items: List[Int]

    def __init__(out self, n: Int):
        self.items = List[Int]()
        var i = 0
        while i < n:
            self.items.append(i * 10)
            i += 1

    def __deinit__(deinit self):
        print(-1)

    def __iter__(ref self) -> NumbersIter[origin_of(self.items)]:
        ref items = self.items
        return NumbersIter(Pointer(to=items), 0)


def main():
    print(-2)
    var nums = Numbers(3)
    var doubled = [x * 2 for x in nums]
    for d in doubled:
        print(d)
    print(len(nums.items))
    print(-3)
