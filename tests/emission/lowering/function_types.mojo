# RUN: mojito import-mojo %s | FileCheck %s --check-prefix=EMITTED
# RUN: mojito emit-mir %s | mojito opt -elaborate-generators | FileCheck %s --check-prefix=CONCRETE

# An instance's function types name no argument and hold no default, so two
# arrays of functions that differ there alone share one `Array` instance.


def use(x: Int = 3) -> Int:
    return x


def renamed(y: Int = 4) -> Int:
    return y * 2


# EMITTED-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "main"
# EMITTED: Array{{.*}}<"x", PosOrKw, NotVararg, Declared<"use" []>>
# EMITTED: Array{{.*}}<"y", PosOrKw, NotVararg, Declared<"renamed" []>>
# CONCRETE-NOT: Declared<
# CONCRETE-LABEL: kgen.func {{.*}}mojito_symbol: builtin.string "main"
# CONCRETE-NOT: Declared<
# CONCRETE: func_symbol <"use", []>
# CONCRETE-NOT: Declared<
# CONCRETE: func_symbol <"renamed", []>
# CONCRETE-NOT: Declared<
def main():
    var a = [use]
    var b = [renamed]
    print(a[0](), b[0]())
