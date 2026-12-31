# The Road Ahead

What to run next, in order. A track that has landed is skipped. Entries are in
`docs/roadmap.md`, and finished steps move to `docs/history/road-ahead.md`.

## Now

```sh
scripts/claude_loop.py --model opus --track waist-w7d -n 0  # constants become attribute classes
scripts/claude_loop.py --model opus --track waist-w9a -n 0  # the check emits statements
scripts/claude_loop.py --model opus --track waist-w9b -n 0  # an expression is final when checked
```

`waist-w9a` needs `waist-w7d`.

## When a Pliron release has bytecode

```sh
scripts/claude_loop.py --model opus --track waist-w5 -n 0   # packages hold ops
scripts/claude_loop.py --model opus --track waist-w9c -n 0  # the check emits expressions
scripts/claude_loop.py --model opus --track waist-w10a -n 0 # declarations are ops
scripts/claude_loop.py --model opus --track waist-w10b -n 0 # CheckedProgram is deleted
```
