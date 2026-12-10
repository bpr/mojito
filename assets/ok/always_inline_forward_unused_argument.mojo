# An `@always_inline` callee whose argument it only forwards to a callee
# that ignores it loses that argument too; a statement call splicing it
# passes the inner call no operand for it.

@no_inline
def sink(a: Float64):
    pass


@always_inline
def forward(x: Float64):
    sink(x)


@always_inline
def forward_and_return(x: Float64) -> Float64:
    sink(x)
    return x


def main():
    var y: Float64 = 2.0
    forward(y)
    forward(1.0)
    print(forward_and_return(y + 1.0))
    print("ok")
