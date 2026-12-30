# Each parameter a body names is one declared around it, at the type it is
# declared with. The refused cases beside it are this module with one name
# edited by hand.
#
# A slot added to `lanes` holds a type the scope does not allow:
# - `foreign_binder`: another function's binder.
# - `undeclared_slot`: a binder of `lanes` it does not declare.
# - `struct_binder_outside_struct`: `View`'s own `mut`.
# - `binder_type_mismatch`: `flag`, spelled as an `Int`.
# - `lane_type_mismatch`: `flag` as a vector's lane.
# - `index_without_signature`: an index reference inside no signature.
# - `unsolved_mutability`: an unsolved `mut` slot.
# - `unbound_hole`: a hole left in an argument.
# - `application_to_no_value`: an application whose result is a type.
# - `undeclared_struct`: a struct the module does not declare.
# - `struct_argument_out_of_place`, `struct_argument_missing`,
#   `struct_argument_extra`, `struct_argument_type_mismatch`: arguments of
#   `View` that are not one per parameter, each at its own position and type.
#
# The origin of `view`'s argument type is edited in three:
# - `origin_undeclared`: a number `view` declares no origin parameter by.
# - `origin_argument_type_mismatch`: typed mutable, where the parameter's type
#   is as mutable as `m`.
# - `origin_use_type_mismatch`: `o` itself typed mutable, where it is declared
#   as mutable as `m`.
#
# `raw_origin_undeclared` links `o` to no raw origin, and
# `callee_argument_unbound` and `bracket_argument_unbound` name a missing
# binder in the call's compile-time and bracket arguments.
# `operator_not_canonical` binds the call's argument to `3 + width`, which the
# front end builds as `width + 3`.
struct Box[n: Int]:
    def __init__(out self):
        pass


struct View[mut: Bool, //, origin: Origin[mut=mut], n: Int]:
    def __init__(out self, ref[Self.origin] x: Mem):
        pass


struct Mem:
    def __init__(out self):
        pass


def named[n: Int]():
    pass


def lanes[dt: DType, flag: Bool, width: Int](v: SIMD[dt, width], b: Box[width]):
    named[width]()


def view[m: Bool, //, o: Origin[mut=m]](x: View[o, 3]):
    pass


def main():
    var m = Mem()
    lanes[DType.int32, True, 4](SIMD[DType.int32, 4](1), Box[4]())
    view(View[origin_of(m), 3](m))
