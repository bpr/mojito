# expect: use of invalidated interior reference 's["untagged_union"]'
# A `union` case's payload is the declaration's `untagged_union` interior,
# as upstream's `__Union` default declares it, so reassigning the subject
# invalidates a payload binding.
def main():
    var s = Shape.circle(String("round"))
    if case .circle(ref name) = s:
        s = Shape.square(3)
        print(name)


union Shape:
    case circle(String)
    case square(Int)
