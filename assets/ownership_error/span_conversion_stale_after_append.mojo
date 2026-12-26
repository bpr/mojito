# expect: use of invalidated interior reference 'l["element"]'
# The implicit conversion of a list to a `Span` borrows the list's elements
# as `Span(l)` does.
def main():
    var l: List[Int] = [1, 2, 3]
    var s: Span[Int, _] = l
    l.append(4)
    print(len(s))
