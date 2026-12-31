# A generic method that stores its argument through a callee is checked once,
# with the struct's parameter symbolic, and runs at each instance: a `var`
# parameter moved into `self`, and a local moved into `self`. The instances
# hold plain data, whose type names no loan.
struct Bag[T: Copyable & Deinitable](Movable):
    var items: List[Self.T]

    def __init__(out self):
        self.items = List[Self.T]()

    def push(mut self, var value: Self.T):
        self.items.append(value^)

    def push_held(mut self, var value: Self.T):
        var held = value^
        self.items.append(held^)

    def count(self) -> Int:
        return len(self.items)


def main():
    var a = Bag[Int]()
    a.push(1)
    a.push_held(2)
    var s = Bag[String]()
    s.push(String("x"))
    s.push_held(String("y"))
    print(a.count(), s.count(), a.items[1], s.items[0])
