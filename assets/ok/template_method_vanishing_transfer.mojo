# A generic method calls a method whose callee stores an argument outward. The
# struct's parameter may stand for a type that carries a loan, and the
# instances below hold plain data, whose type names none.
struct Bag[T: Copyable & Deinitable](Movable):
    var item: Self.T
    var items: List[Self.T]

    def __init__(out self, var item: Self.T):
        self.item = item^
        self.items = List[Self.T]()

    def push(mut self, var value: Self.T):
        self.items.append(value^)

    def push_first(mut self, var value: Self.T):
        self.items.insert(0, value^)

    def replace(mut self, var value: Self.T):
        self.items[0] = value^

    def count(self) -> Int:
        return len(self.items)


def main():
    var a = Bag[Int](1)
    var b = Bag[String](String("x"))
    a.push(2)
    a.push(3)
    a.push_first(1)
    a.replace(9)
    b.push(String("y"))
    b.push(String("z"))
    b.push_first(String("w"))
    b.replace(String("v"))
    print(a.count(), b.count(), a.items[0], a.items[2], b.items[0], b.items[2])
