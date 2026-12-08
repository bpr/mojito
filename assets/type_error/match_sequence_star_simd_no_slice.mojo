# expect: cannot be indexed here
# A star's slice needs a slice `__getitem__`, which `SIMD` does not have.
def main():
    var v = SIMD[DType.int32, 4](1, 2, 3, 4)
    match v:
        case [a, *m, d]:
            print(a, d)
        case _:
            pass
