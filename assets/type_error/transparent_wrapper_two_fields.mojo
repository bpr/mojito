# `@__transparent_wrapper` presents a struct as its one field, so the pin
# rejects it on a struct of two.
# expect: @__transparent_wrapper is only valid on structs with a single field
@__transparent_wrapper
struct Pair(TrivialRegisterPassable):
    var x: Int
    var y: Int


def main():
    pass
