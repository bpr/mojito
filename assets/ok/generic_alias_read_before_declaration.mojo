# A struct shell, a module alias, and a function signature reading a
# generic `comptime` declared after them register it on first use, as the
# pin emits a declaration when a use first needs it.
struct Box[n: Width[3]]:
    @staticmethod
    def get() -> Int:
        return Self.n


comptime Two = Width[2]


def pick(x: Width[1]) -> Int:
    return x + 10


comptime Width[k: Int] = Int


def main():
    print(Box[5].get())
    var t: Two = 6
    print(t)
    print(pick(7))
