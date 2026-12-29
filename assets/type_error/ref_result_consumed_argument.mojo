# expect: use of uninitialized value
# A `ref` result over an argument the call consumes borrows storage that is
# gone when the call returns.
def f(var a: List[Int]) -> ref[a] List[Int]:
    return a


def main():
    var x: List[Int] = [1, 2]
    print(f(x^)[0])
