# expect: use of invalidated interior reference 'xs["element"]'
# A `Span(list)` view used after the list is cleared: the view carries the
# list's interior origin, which any mutation of the list invalidates.
def main():
    var xs: List[Int] = [1, 2, 3]
    var ys = Span(xs)
    xs.clear()
    print(len(ys))
