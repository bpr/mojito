# A bare place in a `ref [...]` clause is judged as `origin_of` is: even a
# `mut` `Int` argument has no memory a result could borrow.
# expect: cannot return 'x's origin, because it has RegisterPassable type 'Int'
def bump(mut x: Int) -> ref [x] Int:
    x += 1
    return x


def main():
    var a = 1
    print(bump(a))
