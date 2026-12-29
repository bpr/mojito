# expect: expression must be mutable in assignment
# A reference over a `read` argument's implicit origin is immutable, as the
# argument is, whatever else the clause names.
def f(mut a: List[Int], c: List[Int], ref [a, c] b: Int):
    b = 3


def main():
    pass
