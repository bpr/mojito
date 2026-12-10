# expect: expression must be mutable in assignment
# A `Span` over a temporary `List` is `mut=False`: the rvalue is lent
# immutably to the constructor's `ref` argument, so a store through the
# view is rejected, as at the pin.
def main():
    var s = Span(List[Int](1, 2, __list_literal__=None))
    s[0] = 9
    print(s[0])
