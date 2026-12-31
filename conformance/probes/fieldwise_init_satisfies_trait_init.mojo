# Pin gap probe (Mojo 1.4.0.dev2026122505): a `@fieldwise_init` initializer
# satisfies a trait's `__init__` requirement of its own signature, `var v` for
# a field `v`. The pin prints `8`; Mojito reports "declares conformance to
# trait 'Make' but is missing method '__init__'". Roadmap entry R284.
trait Make:
    def __init__(out self, var v: Int):
        ...

    def val(self) -> Int:
        ...


@fieldwise_init
struct A(Make, Movable):
    var v: Int

    def val(self) -> Int:
        return self.v * 2


def main():
    print(A(4).val())
