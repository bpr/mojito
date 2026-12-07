# A runtime `guard` binds its names in the enclosing scope, so binding a
# name that scope already declares is a redefinition.
# expect: 'x' is already declared in this scope
def f(p: Tuple[Int, Int]) -> Int:
    var x = 5
    guard case (0, x) = p else:
        return -1
    return x


def main():
    print(f((0, 1)))
