# A `ref` binding of a value `__getitem__` returned owns that value: it holds
# no loan of the collection, which can be moved while the binding is live.


struct Kid(Copyable):
    var name: String

    def __init__(out self, name: String):
        self.name = name


struct Names(Copyable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __getitem__(self, i: Int) -> Kid:
        return Kid(String("n") + String(i + self.n))

    def __getitem__(self, i: Int, *, by: Int) -> String:
        return String(i * by + self.n)


def element():
    var names = Names(1)
    ref r = names[0]
    var moved = names^
    print(r.name, moved.n)


def keyword():
    var names = Names(2)
    ref r = names[3, by=4]
    var moved = names^
    r += "!"
    print(r, moved.n)


def field():
    var names = Names(3)
    ref r = names[4].name
    var moved = names^
    r += "?"
    print(r, moved.n)


def main():
    element()
    keyword()
    field()
