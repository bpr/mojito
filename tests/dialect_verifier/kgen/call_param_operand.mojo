# A `kgen.call_param` of a requirement whose arguments have concrete types,
# one of them a keyword's. `call_param_operand_type` is this module with the
# keyword's operand swapped for a value of another type.


struct Reg(TrivialRegisterPassable):
    def __init__(out self):
        pass


struct Other(TrivialRegisterPassable):
    def __init__(out self):
        pass


trait Sink:
    def put(self, x: Reg, *, by: Other):
        ...


def puts[S: Sink](s: S, x: Reg, y: Other):
    s.put(x, by=y)


struct Box(Sink):
    def __init__(out self):
        pass

    def put(self, x: Reg, *, by: Other):
        pass


def main():
    puts(Box(), Reg(), Other())
