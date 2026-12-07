# A runtime `guard`'s binding belongs to the enclosing scope, so a later
# declaration of the same name in that scope is a redefinition.
# expect: 'x' is already declared in this scope
def f(p: Tuple[Int, Int]) -> Int:
    guard case (0, x) = p else:
        return -1
    var x = 3
    return x


def main():
    print(f((0, 1)))
