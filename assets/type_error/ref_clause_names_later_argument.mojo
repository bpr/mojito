# expect: Undefined variable 'b'
# A clause names only an argument declared before it.
def f(ref[b] a: Int, ref b: Int) -> Int:
    return a


def main():
    var x = 1
    print(f(x, x))
