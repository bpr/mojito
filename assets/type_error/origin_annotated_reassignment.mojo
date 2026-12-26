# expect: lacking evidence to prove correctness
# An explicit origin argument in a local's annotation is a demand on every
# assignment, not only the initializer: `Span[Int, origin_of(xs["element"])]`
# rejects a later value that borrows a different list, as it rejects such an
# initializer.
def main():
    var xs: List[Int] = [1]
    var ys: List[Int] = [2]
    var v: Span[Int, origin_of(xs)._get_owned_interior["element"]] = xs
    v = ys
    print(v[0])
