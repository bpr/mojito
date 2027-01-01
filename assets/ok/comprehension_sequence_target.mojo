# A comprehension clause's sequence target destructures each element as a `for`
# statement's does: the length checked, a star's rest sliced, leaves of each
# mode, a later clause over a leaf, and a wrong length raised past the
# comprehension.
def joined(rows: List[List[String]]) raises -> List[String]:
    return [last + first for [first, *_, last] in rows]


def main() raises:
    var rows: List[List[Int]] = [[1, 2, 3], [4, 5]]
    var firsts = [f for [f, *_] in rows]
    print(len(firsts), firsts[0], firsts[1])
    var lengths = [len(rest) for [_, *rest] in rows if len(rest) > 1]
    print(len(lengths), lengths[0])
    var sums = [a + b for [a, *rest] in rows for b in rest]
    print(len(sums), sums[0], sums[1], sums[2])
    var owned = [a * b for [var a, ref b, *_] in rows]
    print(owned[0], owned[1], rows[0][0])
    for word in joined([["a", "b"], ["c", "d", "e"]]):
        print(word)
    try:
        var pairs = [a for [a, _] in rows]
        print(len(pairs))
    except e:
        print(e)
