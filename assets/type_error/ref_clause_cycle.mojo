# expect: Undefined variable 'b'
# Two clauses cannot name each other.
def f(ref[b] a: Int, ref[a] b: Int) -> Int:
    return a


def main():
    var x = 1
    print(f(x, x))
