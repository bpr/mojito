# expect: expression must be mutable in assignment
# A conditional is mutable only where both its arms are.
def set(a: List[Int], mut b: List[Int], c: Bool):
    (a if c else b).append(1)


def main():
    var a: List[Int] = [1]
    var b: List[Int] = [2]
    set(a, b, True)
