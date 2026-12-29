# expect: expression must be mutable in assignment
# A union of origins is as mutable as the `and` of its members.
def f[o1: MutOrigin, o2: ImmOrigin](ref[o1] a: Int, ref[o2] b: Int) -> ref[o2, o1] Int:
    return a


def main():
    var x = 1
    var y = 2
    f(x, y) = 5
    print(x)
