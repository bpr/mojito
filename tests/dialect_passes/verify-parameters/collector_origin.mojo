# A function with a positional collector names the origin its elements have,
# which no parameter declares, and so does the storage of a closure that
# captures the collector. No struct of the module keeps a conformance or a
# compile-time member.
def count[*Ts: AnyType](*args: *Ts):
    pass


def held[*Ts: AnyType](*args: *Ts):
    def inner() {imm}:
        count(*args)

    inner()


def main():
    held(1, True)
