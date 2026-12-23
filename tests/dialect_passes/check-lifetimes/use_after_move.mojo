# The case holds this program's `main` as `mojito import-mojo` prints it,
# with one operand edited: the `lit.load_consume` of the second `take`
# reads `a`, which the first moved, in place of `b`. No program that
# compiles prints the module, since `import-mojo` prints a checked one.
@fieldwise_init
struct Noisy(Movable):
    var id: Int

    def __deinit__(deinit self):
        pass


def take(var n: Noisy):
    pass


def main():
    var a = Noisy(1)
    var b = Noisy(2)
    take(a^)
    take(b^)
