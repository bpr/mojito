# A copy out of the reference an element access or a `ref` method returns,
# of a register-passable type whose copy is trivial (`Tuple[Int, Int]`,
# `Optional[Int]`), takes that reference, as upstream's `__copyinit__`
# does: the container outlives the copy, and the copy is its own value.
def element_copy():
    var l = [(5, 6)]
    var u = l[0]
    u[0] = 50
    print(u[0], u[1], l[0][0])


def ref_binding_copy():
    var l = [(7, 8)]
    ref r = l[0]
    var u = r
    u[1] = 80
    print(u[0], u[1], r[1])


def optional_value_copy():
    var o = Optional((3, 4))
    if o:
        var u = o.value()
        print(u[0], u[1])


def optional_element_copy():
    var l = [Optional(1), Optional[Int](None)]
    var first = l[0]
    var second = l[1]
    print(first.value(), Bool(second))


def main():
    element_copy()
    ref_binding_copy()
    optional_value_copy()
    optional_element_copy()
