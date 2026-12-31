# expect: '(reference value)' abandoned without being explicitly destroyed: unhandled explicitly destroyed type 'AnyType'
# Discarding the value `__get_address_as_owned_value` takes destroys it, which a
# `T` not proven `Deinitable` cannot be implicitly.
def end[T: Movable](p: MutPointer[T, _]):
    _ = __get_address_as_owned_value(p._get_kgen_pointer())


def main():
    var x = 1
    end(Pointer(to=x))
