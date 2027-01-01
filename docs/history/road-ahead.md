# Finished Steps Of The Road Ahead

Moved here from `docs/road-ahead.md`, newest first.

- **W9, final expressions** (`waist-w9b`): an expression takes no fact after its
  check ends, and a nested `def` is emitted a statement at a time. Landed
  2027-01-01.
- **W9, statements** (`waist-w9a`): the check emits each statement where the
  statement's check ends. Landed 2027-01-01.
- **W9, bodies** (`waist-w9-bodies`): the check hands each body to the emitter
  where the body's check ends. Landed 2026-12-31.
- **W7, constants** (`waist-w7d`): a closed value is an attribute of the class
  upstream has for its kind, as an expression is. Landed 2026-12-31.
- **W8** (`waist-w8`): a body is checked once and is then final, and
  `check-lifetimes` finds every value that must be explicitly destroyed and is
  not. Landed 2026-12-30.
- **W7, origins and parameters** (`waist-w7c`): an origin and an expression over
  parameters are attribute classes, as upstream's are. Landed 2026-12-30.
- **W7, first parts** (`waist-w7a`, `waist-w7b`, `waist-w7b2`): the checker
  uses the dialects' types.
- **W6** (`waist-w6a` to `waist-w6d`): everything below the check reads the
  dialects' types.
- **Ownership** (R3644, R3646, R3643, R3641, R3486, R2969): call aliasing, then
  stale references. Landed 2026-12-25 and 2026-12-26.
