# A `kgen.generator` whose entry block takes what its signature declares. The
# `generator_argument_*` error cases are this module with one argument of the
# entry block added or retyped. In `generator_argument_missing_from_its_signature`,
# `generator_argument_of_another_type`, and `generator_result_of_another_type`
# the entry block and the `functionType` still agree, and the
# `funcTypeGenerator` alone is edited. `generator_without_a_body_record` drops
# the `mojito_body`, and `generator_undeclared` the `mojito_fn_decl`.


struct Reg(TrivialRegisterPassable):
    def __init__(out self):
        pass


def takes(x: Reg):
    pass


def takes_none():
    pass


def main():
    takes(Reg())
    takes_none()
