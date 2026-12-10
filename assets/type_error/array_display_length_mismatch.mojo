# A fixed-size array display must supply exactly `length` elements: its
# literal constructor's call binds `__literal_size__` to the element count,
# which must be the `length` the context spells.
# expect: no constructor overload matches
def main():
    var a: Array[Int, 2] = [1, 2, 3]
    print(a[0])
