# The closures of an untaken `comptime if` arm are emitted though nothing builds
# the arm, each where its statement or its expression stands: the lambda of an
# `elif` condition after the `def` of the suite above it. A `def` there is emitted a
# statement at a time, over the index of the `comptime for` around it.

# RUN: mojito import-mojo %s | FileCheck %s


def call[F: def(Int) -> Int](f: F, x: Int) -> Int:
    return f(x)


# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "untaken"
# CHECK-NOT: kgen.call {{.*}}"call"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "untaken$$lambda${{[0-9]+}}$__storage.$lambda${{[0-9]+}}"
# CHECK: kgen.call {{.*}}"SIMD.__add__"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "untaken$above$__storage.above"
# CHECK: kgen.call {{.*}}"untaken$above$ov$Int$deep$__storage.deep"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "untaken$above$ov$Int$deep$__storage.deep"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "untaken$$lambda${{[0-9]+}}$__storage.$lambda${{[0-9]+}}"
# CHECK: kgen.call {{.*}}"SIMD.__sub__"
# CHECK-LABEL: kgen.generator {{.*}}mojito_symbol: builtin.string "untaken$each$__storage.each"
# CHECK: kgen.param_constant {{.*}}paramfor_next_value{{.*}}<"untaken$each$__storage", 0, "$iter">
def untaken(k: Int):
    comptime if False:
        if call(lambda (x: Int) {var k} -> Int: x + k, 1) > 3:
            def above(y: Int) {var k} -> Int:
                def deep(z: Int) {var k} -> Int:
                    return z * k

                return deep(y)

            print(above(1))
        elif call(lambda (x: Int) {var k} -> Int: x - k, 1) > 3:
            pass
        comptime for i in range(3):
            def each(x: Int) {var k} -> Int:
                return x + k + i

            print(each(1))


def main():
    untaken(3)
