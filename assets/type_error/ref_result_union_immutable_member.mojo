# expect: expression must be mutable in assignment
# A reference over a union of origins is mutable only when every member is, so
# `x`, lent immutably, makes the result read-only.
def pick(ref a: List[Int], ref b: List[Int]) -> ref[a, b] List[Int]:
    return a


def go(x: List[Int], mut y: List[Int]):
    pick(x, y).append(1)


def main():
    var x: List[Int] = [1]
    var y: List[Int] = [2]
    go(x, y)
    print(len(x), len(y))
