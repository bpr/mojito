# A closure whose captures name the enclosing function's origins: a pointer
# over a declared one, and a collector over its own.


def pointer[o: ImmOrigin, r: ImmOrigin](ref[o] a: Int, ref[r] z: Int):
    var p = Pointer(to=z)

    def inner(b: Int) {var p} -> Int:
        return p[] + b

    print(inner(a))


def homogeneous(ref a: Int, *args: Int):
    def inner(b: Int) {imm} -> Int:
        return args[0] + b

    print(inner(a))


def heterogeneous[*Ts: Intable](*args: *Ts):
    def inner(b: Int) {imm} -> Int:
        return Int(args[0]) + b

    print(inner(2))


def main():
    var x = 4
    var y = 40
    pointer(x, y)
    homogeneous(x, 7, 8)
    heterogeneous(9, 10)
