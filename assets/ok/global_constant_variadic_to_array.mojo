# Upstream's `ParameterList.get_span` shape at user level: a pack's values
# as a `#pop.variadic_to_array`, mapped into static memory by
# `global_constant`, read through a pointer to its first element; and a
# `global_constant` of a closed `Array`.
from std.builtin.globals import global_constant


def second[*values: Int]() -> Int:
    comptime array = __mlir_attr[
        `#pop.variadic_to_array<:`,
        type_of(values)._mlir_type,
        ` `,
        +values.values,
        `>`,
    ]
    ref a = global_constant[array]()
    var first = Pointer(to=a).unsafe_bitcast[Int]()
    return Span(unsafe_ptr=first, length=3)[1]


def main():
    print(second[4, 5, 6]())
    comptime table: Array[Int, 3] = [7, 8, 9]
    print(global_constant[table]()[2])
