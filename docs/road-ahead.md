# The Road Ahead

What to run next, in order. A track that has landed is skipped. Entries are in
`docs/roadmap.md`, and finished steps move to `docs/history/road-ahead.md`.

## Now

No track of the waist is left that runs before a Pliron release has bytecode, but for
R3612, the first entry of `waist-w9c`.

## When a Pliron release has bytecode

```sh
scripts/claude_loop.py --model opus --track waist-w5 -n 0   # packages hold ops
scripts/claude_loop.py --model opus --track waist-w9c -n 0  # the check emits expressions
scripts/claude_loop.py --model opus --track waist-w10a -n 0 # declarations are ops
scripts/claude_loop.py --model opus --track waist-w10b -n 0 # CheckedProgram is deleted
```
