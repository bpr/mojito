# A function with a positional collector declares the origin its elements have,
# and the storage of a closure that captures the collector declares it too. In
# `collector_origin_undeclared`, the storage's field names an origin by a number
# it does not declare. No struct of the module keeps a conformance or a
# compile-time member.
def count[*Ts: AnyType](*args: *Ts):
    pass


def held[*Ts: AnyType](*args: *Ts):
    def inner() {imm}:
        count(*args)

    inner()


def main():
    held(1, True)
