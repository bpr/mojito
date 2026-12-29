# expect: operand origin 'origin_of(x)' doesn't match expected origin 'a'
# A `ref` clause naming a `mut` argument names its implicit origin, which no
# place of the caller has, the argument's own included.
def f(mut a: Int, ref [a] b: Int) -> Int:
    return b


def main():
    var x = 1
    var y = 2
    print(f(y, x))
