# P3: parametric-mut origin param on a struct; application without explicit Bool.
# The source is stored through a `Pointer[T, Self.o]` field.
# An element read through the `Pointer[List[Int], Self.o]` field is the
# list's element interior below `o`, as the selected `List.__getitem__`'s
# result names it, so the reference is returned under
# `ref[Self.o._get_owned_interior["element"]]`, as the pin requires.
from std.iter import StopIteration


struct PIter[m: Bool, //, o: Origin[mut=m]]:
    var src: Pointer[List[Int], Self.o]
    var index: Int

    def __init__(out self, ref[Self.o] xs: List[Int], index: Int):
        self.src = Pointer(to=xs)
        self.index = index

    def __next__(mut self) raises StopIteration -> ref[Self.o._get_owned_interior["element"]] Int:
        if self.index >= len(self.src[]):
            raise StopIteration()
        var r = self.index
        self.index += 1
        return self.src[][r]


struct Numbers:
    var items: List[Int]

    def __init__(out self):
        self.items = [4, 5, 6]

    def __iter__(ref self) -> PIter[origin_of(self.items)]:
        ref items = self.items
        return PIter(items, 0)


def main():
    var nums = Numbers()
    var total = 0
    for x in nums:
        total += x
    print(total)
