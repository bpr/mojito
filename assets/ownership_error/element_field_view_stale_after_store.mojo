# expect: use of invalidated interior reference 'rows["element"].name["bytes"]'
# A view a method lends of an element's string borrows the string's bytes,
# so storing another string there invalidates it.


@fieldwise_init
struct Row(Copyable):
    var name: String


def main():
    var rows: List[Row] = [Row("one"), Row("two")]
    var v = rows[0].name.strip()
    rows[0].name = "three"
    print(v)
