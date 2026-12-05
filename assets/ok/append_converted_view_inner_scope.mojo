# A method call on an outer list taking `String(span)`, where the span borrows
# a local of an inner scope: the `String` holds no loan, so `append` leaves
# `names` holding none, and `entry` ends with its scope. The pin prints `1`.
def main():
    var names = List[String]()
    if True:
        var entry = List[UInt8]()
        entry.append(65)
        entry.append(65)
        var name_str = StringSpan(unsafe_from_utf8=Span(entry))
        names.append(String(name_str))
    print(len(names))
