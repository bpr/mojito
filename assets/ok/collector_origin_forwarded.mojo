# A forwarded pack gives the callee's `args.origin` the caller's own, so a
# reference to an element passes through both.


def first[*Ts: Writable](*args: *Ts) -> ref[args.origin] Ts[0]:
    return args[0]


def outer[*Us: Writable](*args: *Us) -> ref[args.origin] Us[0]:
    return first(*args)


struct Counter[*Ts: Writable]:
    def __init__(out self):
        pass

    @staticmethod
    def count(*b: *Self.Ts) -> Int:
        return len(b)

    def own(self, *b: *Self.Ts) -> Int:
        return Self.count(*b)

    def applied(self, *b: *Self.Ts) -> Int:
        return Counter[*Self.Ts].count(*b)


def main():
    var s = String("hi")
    print(first(s, 3))
    print(outer(s, 3))
    print(Counter[String, Int]().own(s, 3))
    print(Counter[String, Int]().applied(s, 3))
