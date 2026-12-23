# A nested function spreads the `*args` pack it captures: whole, among other
# operands, and from a function nested deeper still.


struct Noted(Copyable, Movable, Writable):
    var n: Int

    def __init__(out self, n: Int):
        self.n = n

    def __init__(out self, *, copy: Self):
        print("copy", copy.n)
        self.n = copy.n

    def __deinit__(deinit self):
        print("del", self.n)

    def write_to(self, mut writer: Some[Writer]):
        writer.write("N", self.n)


def count[*Ts: Writable](*args: *Ts) -> Int:
    return args.__len__()


def show[*Ts: Writable](*args: *Ts, sep: String = " "):
    comptime for i in range(args.__len__()):
        print(args[i], end=sep)
    print()


def by_default[*Ts: Writable](*args: *Ts):
    def held() {imm} -> Int:
        return count(*args) + count(0, *args)

    print(held())


def by_name[*Ts: Writable](*args: *Ts):
    def held() {args} -> Int:
        return count(*args)

    print(held())


def mixed[*Ts: Writable](k: Int, *args: *Ts):
    var x = Noted(3)

    def held() {imm}:
        show(*args)
        show(k, *args, x, Noted(4), *args)

        def deep() {imm}:
            show(*args, x)

        deep()

    held()
    held()


def main():
    by_default(1, "b")
    by_name(1, "b")
    mixed(9, 1, Noted(5))
