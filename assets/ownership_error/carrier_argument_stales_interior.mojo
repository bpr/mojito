# expect: invalidated interior reference
# Passing a pointer to a mutable list is a mutable access of the list, however
# the callee takes the pointer and whatever its body does.
def head(p: Pointer[List[Int], _]) -> Int:
    return p[][0]


def main():
    var xs: List[Int] = [1, 2]
    ref r = xs[1]
    print(head(Pointer(to=xs)))
    print(r)
