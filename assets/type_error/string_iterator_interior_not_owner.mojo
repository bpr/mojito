# A String's codepoint iterator views the string's `s["bytes"]` interior, an
# origin distinct from the string's own, so it does not convert to an
# iterator annotated at `origin_of(s)`.
# expect: cannot implicitly convert
from std.collections.string.iterators import CodepointSliceIter


def main():
    var s = String("héllo")
    var it: CodepointSliceIter[origin_of(s)] = s.codepoint_slices()
    for c in it:
        print(c)
