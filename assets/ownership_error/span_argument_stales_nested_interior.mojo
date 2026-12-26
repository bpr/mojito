# expect: invalidated interior reference
# A `Span` of a list names the list's elements, so passing it ends the
# references below an element. A reference to an element itself stays live
# (assets/ok/carrier_calls_keep_interiors.mojo).
def main():
    var rows: List[List[Int]] = [[1, 2], [3]]
    var s = Span(rows)
    ref r = rows[0][1]
    print(len(s))
    print(r)
