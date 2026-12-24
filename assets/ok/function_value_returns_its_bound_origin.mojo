# A function value whose type declares its own origin returns a reference at
# the origin each call binds.


def same[o: MutOrigin](ref[o] value: Int) -> ref[o] Int:
    return value


def bump(f: def[o: MutOrigin](ref[o] Int) thin -> ref[o] Int, mut n: Int):
    f(n) += 1
    ref kept = f(n)
    kept += 10


def main():
    var n = 1
    bump(same, n)
    print(n)
