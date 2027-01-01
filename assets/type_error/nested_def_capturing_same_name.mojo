# expect: 'f' is already declared in this scope
# A function makes one closure storage of a name, whatever block and signature
# its second capturing nested `def` of that name has.
def outer(c: Bool, n: Int) -> Int:
    if c:
        def f(z: Int) {imm} -> Int:
            return z + n
        return f(n)
    def f(z: Int, w: Int) {imm} -> Int:
        return z * n
    return f(n, 1)


def main():
    print(outer(False, 9))
