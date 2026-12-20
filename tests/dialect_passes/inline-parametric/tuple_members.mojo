def tuple_members(t: Tuple[Int, Bool]) -> Int:
    var n = len(t)
    if t[1]:
        return t[0] + n
    return n


def main():
    print(tuple_members((4, True)), tuple_members((4, False)))
