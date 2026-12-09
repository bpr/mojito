# A `for` loop over a user-defined reference-yielding iterator whose source is a
# *named* binding (`for x in nums`), not an owned temporary. The named source is
# borrowed (not copied/moved): its yielded references flow through the loop as
# handles, `nums` remains usable after the loop, and its `__deinit__` runs exactly
# once at enclosing-scope end (after the loop and the post-loop use).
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
    for x in nums:
        print(x)
    print(len(nums.items))
    print(-3)
