# When a conformer's method suppresses a trait default

Book destination: chapter 15 (Traits, Bounds, and Associated Facts), as a
worked case of how a conformer's overload set grows a generated member.

## What upstream does

A struct that conforms to a trait inherits each default it does not
provide. Upstream decides "does not provide" by *satisfaction*: while the
struct's conformances resolve (`signatureResolveDefaultTraitFnStubs`,
`Traits.cpp`), each defaulted trait function is checked against the
struct's own overload set (`filterOverloadSetForValueType`). Only a member
that satisfies the default's signature suppresses it. Otherwise
`StructEmitter::synthesizeDefaultTraitMethodWrapper` builds the wrapper
beside whatever the struct spelled, from the trait function's resolved
signature.

So, at the pin:

```mojo
trait T:
    def f(self) -> Int:
        return 1

struct S(T, Movable):
    var x: Int
    def __init__(out self):
        self.x = 0
    def f(self) -> String:
        return "s"

def use[X: T](x: X) -> Int:
    return x.f()
```

is accepted: `S` has two `f`s, its own returning `String` and the default's
wrapper returning `Int`. `use(S())` reaches the wrapper and returns `1`;
`S().f()` is rejected as an ambiguous call, since both take no argument.

The same holds when the own member raises where the default does not,
takes `mut self` where the default reads it, or is constrained by a
`where` clause its conformance cannot prove. Three further rules decide
what happens next:

- A call on the conformer tied between the two selects the one that does
  not raise, when exactly one does not (`p.risky()` beside a raising own
  `risky` runs the default); otherwise it is ambiguous.
- The conformance's own witness lookup is the same selection over the
  requirement's signature: an own candidate whose constraint it cannot
  prove blocks the wrapper ("candidate is valid but cannot be selected
  until other candidates are disproved"), so `struct Box[T](Writable)` with
  only `def write_to(...) where conforms_to(Self.T, Writable)` is rejected.
- A member of another parameter shape that still satisfies the default
  (one renaming a positional parameter, or `rhs: StringSpan` taking any
  origin where the default takes `Self`) suppresses it.

## What Mojito does

The same. `Checker::register_default_wrappers` drops a stub only when
`default_is_provided` finds an own member that satisfies the default's
requirement at the conformer, by the conformance check's own
`method_satisfies_requirement_under`, under the conditional conformance
the default is inherited through.

A surviving wrapper beside an own member of its parameter shape would
share that member's symbol: `SignatureKey` spells parameters, not results
or effects. The wrapper's signature is therefore marked
`MethodSig::generated`, which `SignatureKey::with_generated` spells as a
`$gen` segment (`S.f$ov$` beside `S.f$ov$$gen`), the one member of a
conformer whose identity names that it is generated. Every call site that
spells a selected method's symbol from its signature spells the segment
too. `select_method_overload_index` breaks a tie by the sole non-raising
candidate, and `verify_conformance` fails a lookup that a constrained
candidate of the requirement's signature leaves undecided.
