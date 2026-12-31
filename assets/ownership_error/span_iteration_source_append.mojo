# The iterator of a loop over a span names the elements of the span's list, so
# growing the list in the loop makes the iterator stale.
# expect: use of invalidated interior reference
# requires: stdlib
def main():
    var xs: List[Int] = [1, 2, 3]
    var sp = Span(xs)
    for x in sp:
        print(x)
        xs.append(7)
