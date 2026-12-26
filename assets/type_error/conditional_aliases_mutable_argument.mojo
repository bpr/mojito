# expect: aliasing values passed mutably to 'a' argument and passed immutably to 'b' argument
# A conditional over two places may be either, so it aliases a mutable
# argument that is one of them, as a call returning `ref[a, b]` does.
def yes() -> Bool:
    return True


def two(mut a: List[Int], b: List[Int]):
    a.append(b[0])


def main():
    var a: List[Int] = [1]
    var b: List[Int] = [2]
    two(a, a if yes() else b)
