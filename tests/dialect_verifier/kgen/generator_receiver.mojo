# A method that declares the type of its `self`, whose signature holds that type
# as its first input. In `generator_receiver_of_another_type` the
# `funcTypeGenerator` alone declares another.


struct Mark:
    pass


struct Held[T: AnyType]:
    def __init__(out self):
        pass

    @__allow_legacy_custom_self_type
    def touch(self: Held[Mark]):
        pass


def main():
    Held[Mark]().touch()
