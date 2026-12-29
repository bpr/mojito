# expect: cannot infer origin for a function result
# A result's clause has no argument to infer `_` from.
def f(ref a: Int) -> ref[_] Int:
    return a


def main():
    var x = 1
    print(f(x))
