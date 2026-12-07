# `Dict.keep_if` keeps the entries its predicate accepts, in order, and the
# predicate may update the values it keeps; `get_or_insert` is the pin's
# name for `setdefault`, which stays as its deprecated alias.
def keep_even(key: String, mut value: Int) -> Bool:
    value *= 10
    return value % 20 == 0


def main() raises:
    var my_dict = {"a": 1, "b": 2, "c": 3, "d": 4}
    my_dict.keep_if(keep_even)
    print(my_dict)
    print(my_dict["b"], len(my_dict), "a" in my_dict)
    my_dict["e"] = 60
    print(my_dict)

    var d = Dict[String, Int]()
    d["a"] = 1
    print(d.get_or_insert("a", 99))
    print(d.get_or_insert("b", 99))
    ref r = d.get_or_insert("c", 0)
    r += 7
    print(d)
