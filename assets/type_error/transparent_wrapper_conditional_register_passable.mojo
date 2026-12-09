# `@__transparent_wrapper` needs the struct to be register-passable
# whatever its arguments, so a conditional conformance is rejected.
# expect: @__transparent_wrapper is only valid on structs that unconditionally conform to 'RegisterPassable'
@__transparent_wrapper
struct Box[T: Copyable](RegisterPassable where conforms_to(T, RegisterPassable)):
    var x: Int


def main():
    pass
