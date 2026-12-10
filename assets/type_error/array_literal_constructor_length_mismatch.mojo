# A call passing `__list_literal__` binds `Array`'s own `__literal_size__` to
# its element count, which must be the `length` the brackets spell.
# expect: no constructor overload matches
def main():
    var c = Array[Int, 2](1, 2, 3, __list_literal__=None)
    print(c[0], c[1])
