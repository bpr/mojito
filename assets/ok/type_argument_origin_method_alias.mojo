# An origin a method receives only through a type argument does not conflict
# under `@__unsafe_nested_origins_read_only`: the receiver's
# `List[Span[Int, origin_of(xs["element"])]]` and the inserted `Span[Int,
# origin_of(xs["element"])]` both reach `xs`, and upstream declares `append`
# and `insert` so, so both calls run, as at the pin.
def main():
    var xs: List[Int] = [1, 2, 3]
    var l = List[Span[Int, origin_of(xs)._get_owned_interior["element"]]]()
    l.append(Span(xs))
    l.insert(0, Span(xs))
    print(len(l))
