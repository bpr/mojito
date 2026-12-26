# RUN: mojito import-mojo %s | FileCheck %s

# A place read by value into a register-passable `read` parameter is used once
# more after the call, as upstream's `emitRegisterBorrowUses` keeps the source
# of a register borrow live through it (`ownership_opzns.mojo`,
# `borrow_noncopyable_field`).


struct Value(RegisterPassable):
    var value: Int

    def __init__(out self, value: Int):
        self.value = value


struct Trivial(TrivialRegisterPassable):
    var value: Int

    def __init__(out self, value: Int):
        self.value = value


struct Owner:
    var value: Value

    def __init__(out self):
        self.value = Value(42)

    def __deinit__(deinit self):
        pass


def borrow(value: Value) -> Int:
    return value.value


def borrow_trivial(value: Trivial) -> Int:
    return value.value


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "borrow_local"
# CHECK: [[SOURCE:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"source"
# CHECK: [[LOADED:[a-z0-9_]+]] = lit.ref_load ([[SOURCE]])
# CHECK-NEXT: kgen.call ([[LOADED]]) [] [callee: kgen.func_symbol <"borrow"
# CHECK-NEXT: lit.ownership_use ([[SOURCE]])
def borrow_local() -> Int:
    var source = Value(42)
    return borrow(source)


# A field is referenced again, which keeps its owner live.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "borrow_field"
# CHECK: [[OWNER:[a-z0-9_]+]] = lit.var_decl () [] [mojito_var: mojito.var <"owner"
# CHECK: [[FIELD:[a-z0-9_]+]] = lit.ref_struct_ger ([[OWNER]]) [] [field: builtin.string "value"]
# CHECK-NEXT: [[LOADED:[a-z0-9_]+]] = lit.ref_load ([[FIELD]])
# CHECK-NEXT: kgen.call ([[LOADED]]) [] [callee: kgen.func_symbol <"borrow"
# CHECK-NEXT: [[AGAIN:[a-z0-9_]+]] = lit.ref_struct_ger ([[OWNER]]) [] [field: builtin.string "value"]
# CHECK-NEXT: mojito.ref_make ([[AGAIN]])
def borrow_field() -> Int:
    var owner = Owner()
    return borrow(owner.value)


# Nothing moves out of a `TrivialRegisterPassable` place, so none is used
# again.
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "borrow_trivial_local"
# CHECK: kgen.call ({{.*}}) [] [callee: kgen.func_symbol <"borrow_trivial"
# CHECK-NOT: lit.ownership_use
# CHECK: hlcf.return
def borrow_trivial_local() -> Int:
    var source = Trivial(42)
    return borrow_trivial(source)


def main():
    print(borrow_local(), borrow_field(), borrow_trivial_local())
