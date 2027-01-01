# expect: expression must be mutable
# A comprehension clause's place target is stored into, so it must be mutable.
def last(q: List[Int]) -> Int:
    var seen = [q[0] for q[0] in [7, 8]]
    return seen[1]


def main():
    print(last([0]))
