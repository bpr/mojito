# PROBE (re-pin tracking): does the audited head keep Tuple's public
# parameter spelled `*Ts`?
#
# Context: upstream `std/builtin/tuple.mojo` declares `struct Tuple[*Ts:
# Movable]`, exactly Mojito's spelling (`stdlib/std/builtin/tuple.mojo`).
# Its `comptime element_types = Self.Ts` alias was removed at the
# `ef5ce7a4dd` pin, and Mojito removed it too (R2920), so `values.Ts[i]` is
# the one spelling. Re-run at every re-pin; Mojito accepts and prints 2
# then 7.
#
# Run:    mojo run tuple_element_types_public_spelling.mojo
#         cargo run -- run conformance/probes/tuple_element_types_public_spelling.mojo
#
# If Mojo matches (accepts, prints 2 then 7): no action.
# If Mojo renames the parameter: update stdlib/std/builtin/tuple.mojo, the
#   checker's hardcoded `Ts` site
#   (crates/mojito-checker/src/checker/type_resolution.rs
#   `dependent_type_sequence`), and parity rows types.tuples /
#   generics.constraints.
def main():
    var pair = (3, True)
    print(len(pair))
    var boxed: Tuple[Int] = Tuple[Int](7)
    print(boxed[0])
