# The Road Ahead

Details are in `docs/roadmap.md`. Run each line in order. An entry that has
already landed is skipped.

## 1. Ownership: 6 entries

Call aliasing first, then stale references.

```sh
scripts/claude_loop.py --model opus --only R3644 --only R3646 --only R3643
scripts/claude_loop.py --model opus --only R3641 --only R3486 --only R2969
```

## 2. W6: everything below the check reads the dialects' types

```sh
scripts/claude_loop.py --model opus --track waist-w6a -n 0
scripts/claude_loop.py --model opus --track waist-w6b -n 0
scripts/claude_loop.py --model opus --track waist-w6c -n 0
scripts/claude_loop.py --model opus --track waist-w6d -n 0
```

## 3. W7: the checker uses the dialects' types

```sh
scripts/claude_loop.py --model opus --track waist-w7a -n 0
scripts/claude_loop.py --model opus --track waist-w7b -n 0
scripts/claude_loop.py --model opus --track waist-w7b2 -n 0
scripts/claude_loop.py --model opus --track waist-w7c -n 0
```

## 4. W8: a body is final when its check ends

```sh
scripts/claude_loop.py --model opus --track waist-w8 -n 0
```

## 5. W9: the checker emits ops, and the HIR goes

`waist-w9c` needs a Pliron release with bytecode.

```sh
scripts/claude_loop.py --model opus --track waist-w9a -n 0
scripts/claude_loop.py --model opus --track waist-w9b -n 0
scripts/claude_loop.py --model opus --track waist-w9c -n 0
```

## 6. W10: declarations are ops, and `CheckedProgram` goes

```sh
scripts/claude_loop.py --model opus --track waist-w10a -n 0
scripts/claude_loop.py --model opus --track waist-w10b -n 0
```
