#!/usr/bin/env python3
"""Run `docs/roadmap.md` tasks through Claude Code, one fresh session per task.

The loop carries each task out: a session takes the entry as it stands, does
the work, deletes the entry, and the loop commits what it left. Every task is a
new `claude -p` process, so no context carries over from one task to the next.
`--plan` asks for a plan file instead, leaving the entry and the code alone.

A session that cannot land its entry until other work does splits it: it
files that work (or finds the open entries that own it) and names it in the
entry's Depends bullet. The loop commits what the session left, runs the new
prerequisites, and then gives the entry to a fresh session, up to
`MAX_SPLITS` times per entry in one run. Under `--only`, which runs no
prerequisites, a split leaves the entry unfinished.

A session that ends with its entry unsettled (still on the roadmap, neither
split nor waiting), or a plan session that writes no plan, is not given up on
at once. Work it left in a git worktree is brought into the checkout. Failing
that, the session is resumed and told what is missing, and if that does not
settle the entry a fresh session finishes it from the tree as it stands.

The loop never stops on a bad task. A task those attempts leave unsettled, or
whose last session fails, is committed as it stands, and the next task starts; an entry that waits on one of those is skipped for the rest
of the run. Such a task could not be completed in this run, so the run exits 1
and prints, and writes to `target/claude-loop/<stamp>-unfinished.txt`, what is
needed to deal with each one: why it is unfinished, the commits holding its
work, its session and log, the end of the session's last message, the run's
entries it held back, and the command that reruns the loop. Chain runs with
`&&` so the next one waits for the entries this one could not finish. A session a usage limit
cuts off is not a bad task: the loop waits for the limit to reset and resumes
that session with its context, and if the reset is more than six hours away it
stops, leaving the session's work uncommitted and printing how to resume it.
Nor is a network outage: a session that ends on a transient API error, or
fails while `api.anthropic.com` is unreachable, is resumed once the host
answers again (rerun from its prompt if it never started), and an outage
longer than twelve hours stops the run the way a distant limit reset does.
Nor is an expired login: the loop asks for a `/login` in any terminal, checks
once a minute whether there has been one, and then resumes the session, under
the same twelve hours.
The other thing that does stop a run is three sessions in a row failing inside
a minute, which means the environment is refusing to work (expired
credentials, an exhausted rate limit) rather than the tasks being hard.
Uncommitted tracked changes present when the loop starts are committed on their
own first, so no task's commit sweeps them up, and `--no-commit` leaves
everything uncommitted.

A run moves itself into a systemd scope of its own, whose memory is capped at
`--memory-max` (60% of RAM by default) and `SWAP_MAX` of swap. A process that
runs away in a session or a smoke check is killed there alone: the session sees
its command die, and the loop and the terminal it was started from carry on.
Without the scope the terminal's unit stops whole, the loop with it, when the
kernel kills any process in it. `--memory-max none` runs uncapped.

Each task's commit takes every tracked change plus the files the session
created, except new files at the repository root (plan files, prompts,
`commit_msg.txt`), which stay untracked. The message is the session's
`commit_msg.txt`.

After each executed task the loop runs `scripts/smoke --suites`, a run of a
corpus cross-section on both backends plus a compile of every test target and
the dialect pass, emission, and Pliron backend suites, which takes about two
minutes, against a baseline
taken before the first task, so a task answers only for the failures it adds.
A task that adds one gets its own session resumed with the report to repair it
(`--smoke-fix N` times, once by default), each repair committed on its own; a
task that still fails it counts as having left work behind. `--no-smoke` turns
the check off and `--smoke-vm-only` skips the native backend.

Entries are named by their stable IDs (`R12`), which never change, and the
order is `scripts/roadmap.py`'s work order, recomputed before every task: the
open entries top-down, each preceded by its open prerequisites from any track.
An entry with a `Waits on` bullet, which names an outside event such as a
Pliron release, is never run, nor is any entry that depends on one. A session
whose entry needs such an event adds that bullet, which counts as finishing
the task for this run.
`--track` and `--task` narrow the entries the run is for; their prerequisites
still run first. `--only` runs exactly the named entries, in work order. A named
entry or track an earlier session already landed is skipped with a note, and one
the roadmap never had is an error. `--start` and
`--until` cut a range out of the work order as it stands at launch, and the run
keeps to that range: an entry filed while it runs waits for a later run, even
one that sorts inside the range.

Every task runs on `--model`, Opus unless it says otherwise; the model an
entry's `Model:` bullet names is not read. The bullet's `Planned|Not Planned`
says whether the task is planned first. A `Planned` entry with no
plan file at the repository root gets a plan session before the session that
carries it out, which is handed the plan; a plan pass that fails or writes no
plan file leaves the task unexecuted. `--no-auto-plan` skips that pass,
`--auto-plan-all` gives it to `Not Planned` entries too, and a plan file
already at the root is handed to the executing session either way. A plan
counts only while its name matches the entry's current title: one left under
the same ID by an entry since rewritten in place is stale, so the entry counts
as unplanned, and its plan pass reads the old plan as background.

Usage:
  scripts/claude_loop.py --list [--track pmir]
  scripts/claude_loop.py                      # carry out the next task
  scripts/claude_loop.py --track pmir -n 0    # everything pmir needs, in order
  scripts/claude_loop.py --task R8 -n 0       # R8 and its open prerequisites
  scripts/claude_loop.py --only R40 --only R41
  scripts/claude_loop.py --start R3 --until R9
  scripts/claude_loop.py --plan -n 3          # plan the next three instead
  scripts/claude_loop.py --no-auto-plan       # execute Planned entries unplanned
  scripts/claude_loop.py --auto-plan-all      # plan every entry, then execute it
  scripts/claude_loop.py --model claude-opus-5-5  # run on another model, by its ID
  scripts/claude_loop.py --dry-run -n 2       # print prompts, run nothing
  scripts/claude_loop.py --no-commit          # leave the work uncommitted
  scripts/claude_loop.py --no-smoke           # skip the smoke check after each task
  scripts/claude_loop.py --smoke-fix 0        # report smoke failures, never repair them
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import re
import shlex
import shutil
import socket
import subprocess
import sys
import threading
import time
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ROADMAP = ROOT / "docs" / "roadmap.md"
LOG_DIR = ROOT / "target" / "claude-loop"
COMMIT_MSG = ROOT / "commit_msg.txt"
TICK = 5
QUICK_FAIL = 60
QUICK_FAIL_LIMIT = 3
MAX_SPLITS = 3
FINISH_ATTEMPTS = 2
SUMMARY_LINES = 15
LIMIT_MAX_WAIT = 6 * 3600
LIMIT_SLACK = 90
API_HOST = ("api.anthropic.com", 443)
OUTAGE_POLL = 30
OUTAGE_MAX_WAIT = 12 * 3600
OUTAGE_RESUMES = 20
OUTAGE_BACKOFF_MAX = 900
LOGIN_POLL = 60
LOGIN_PROBE_MODEL = "claude-haiku-5-5"
SWAP_MAX = "4G"
SCOPED = "MOJITO_CLAUDE_LOOP_SCOPED"
BUILD_FAILED = "<the build>"
SMOKE_FIX_PROMPT = (
    "Your work on {task} is committed, and `scripts/smoke --suites` now fails "
    "where it passed before the task:\n\n{report}\n\nFind the cause in this "
    "task's change and fix it, keeping what the task set out to do. Rerun "
    "`scripts/smoke --suites` (about two minutes) until it passes. A failure "
    "this task's change caused is this task's to fix, never residue to file: "
    "when the change is right and a test input, snapshot, or golden encodes "
    "the old behavior, update that test the way the change requires "
    "(`UPDATE_EXPECT=1` for an `expect_file!` snapshot; `scripts/smoke "
    "--bless` for a golden, only when the new output is what the pinned Mojo "
    "prints), and say so. File a roadmap entry only for a fault that "
    "predates the change and that it merely exposed. Overwrite commit_msg.txt "
    "with one short paragraph describing the fix.\n"
)
RESUME_PROMPT = (
    "Your session was cut off by a usage limit, which has now reset. Continue "
    "the task from where you stopped, under the same instructions, and finish "
    "it.\n"
)
OUTAGE_RESUME_PROMPT = (
    "Your session was cut off by a network outage, which has now ended. A tool "
    "call in flight may not have finished: check the tree's state before relying "
    "on it. Continue the task from where you stopped, under the same "
    "instructions, and finish it.\n"
)

LOGIN_RESUME_PROMPT = (
    "Your session was cut off when the Claude login expired, and it has now "
    "been renewed. A tool call in flight may not have finished: check the "
    "tree's state before relying on it. Continue the task from where you "
    "stopped, under the same instructions, and finish it.\n"
)

FINISH_PROMPT = (
    "Your session on {task} ended, and the loop that started it finds the task "
    "unsettled: {missing}. The loop reads and commits only the checkout at "
    "{root}, so work left anywhere else, such as in a git worktree, does not "
    "count. This message overrides any earlier note telling you to stay out of "
    "that checkout: `cd {root}` first and work there from now on.\n\n"
    "{worktrees}"
    "If the work is done elsewhere, bring it into that checkout, new files and "
    "commit_msg.txt included. If it is not done, finish it. Everything the "
    "task's first instructions ask for still holds. Nobody will act on a "
    "command you leave in your last message, so run it yourself.\n"
)
FRESH_FINISH_NOTE = (
    "\nEarlier sessions on this task ended without settling it: {missing}. "
    "What they changed is uncommitted in the tree: read `git diff` and "
    "`git status` first and build on it. {worktrees}"
    "The last session's closing message was:\n\n{summary}\n"
)

MODELS = {"opus": "claude-opus-5-6[1m]"}

sys.path.insert(0, str(Path(__file__).resolve().parent))
import roadmap  # noqa: E402

Task = roadmap.Entry


@dataclass
class Unfinished:
    """A task this run could not complete, with what dealing with it needs."""
    task: Task
    reasons: list[str]
    session_id: str | None
    log: Path | None
    summary: str
    commits: list[str]


def pending(args, done: set[str], troubled: dict[str, Unfinished],
            fixed: set[str] | None = None) -> list[Task]:
    """The run's remaining tasks in work order, read afresh from the roadmap.

    Leaves out what this run already finished or gave up on and every entry
    that waits, directly or not, on a task that left work behind.
    """
    rm = roadmap.parse()
    blocked = held_back(rm, troubled)
    return [t for t in run_order(args, rm, fixed) if t.id not in done and t.id not in blocked]


def run_order(args, rm: roadmap.Roadmap, fixed: set[str] | None) -> list[Task]:
    """The open entries this run is for, in work order, kept to `fixed`, the
    `--start`/`--until` range, when there is one.

    A track whose section is gone has no entries: the session that landed its
    last one deletes the section. `main` rejects a track unknown at launch."""
    if args.only:
        named = [e for e in rm.open() if e.id in args.only]
        order = [e for e in rm.work_order(named) if e.id in args.only]
    elif args.task:
        order = rm.work_order([e for e in rm.open() if e.id in args.task])
    else:
        order = rm.work_order([e for e in rm.open() if args.track in (None, e.track)])
    return [t for t in order if fixed is None or t.id in fixed]


def held_back(rm: roadmap.Roadmap, troubled) -> dict[str, set[str]]:
    """Each troubled task, and each open entry that waits on one directly or
    not, mapped to the troubled tasks it waits on."""
    causes: dict[str, set[str]] = {t: {t} for t in troubled}
    for e in rm.work_order():
        waits = set().union(*(causes.get(d.id, set()) for d in rm.prerequisites(e)))
        if waits:
            causes[e.id] = causes.get(e.id, set()) | waits
    return causes


def on_roadmap(task: Task, path: Path = ROADMAP) -> bool:
    return any(e.id == task.id and not e.checked for e in roadmap.parse(path).entries)


def was_on_roadmap(text: str) -> bool:
    """Whether a commit ever added or removed `text` in the roadmap."""
    return bool(git("log", "-1", "--format=%h", f"-S{text}", "--", str(ROADMAP)))


def still_listed(rm: roadmap.Roadmap, idents: list[str]) -> list[str]:
    """The IDs of `idents` still on the roadmap, noting each that has landed
    and exiting on one the roadmap never had."""
    listed = []
    for ident in idents:
        ident = "R" + ident.upper().removeprefix("R")
        if ident not in rm.by_id() and was_on_roadmap(f"**{ident} "):
            print(f"claude_loop: {ident} has already landed; skipped", file=sys.stderr)
        else:
            listed.append(rm.find(ident).id)
    return listed


def waits(task: Task, path: Path = ROADMAP) -> bool:
    """Whether the session gave the entry a `Waits on` bullet, which takes
    it out of the work order until the event it names happens."""
    return task.id in roadmap.parse(path).waiting()


def open_prerequisites(task: Task, path: Path = ROADMAP) -> set[str]:
    """The IDs of the task's open prerequisites as the roadmap now has them."""
    rm = roadmap.parse(path)
    entry = rm.by_id().get(task.id)
    return {d.id for d in rm.prerequisites(entry)} if entry else set()


def settled(task: Task, before: set[str], path: Path = ROADMAP) -> bool:
    """Whether the roadmap at `path` has the entry landed, waiting on an outside
    event, or split into prerequisites it did not have in `before`."""
    return (not on_roadmap(task, path) or waits(task, path)
            or bool(open_prerequisites(task, path) - before))


def build_prompt(task: Task, mode: str, has_plan: bool | None = None,
                 waited_on: list[str] | None = None) -> str:
    """The session prompt; `has_plan` overrides looking for the plan file, so a
    dry run's execute prompt after a plan pass reads as the real one will.
    `waited_on` names the prerequisites earlier sessions in this run split the
    entry into."""
    retry = (
        "An earlier session in this run did not land this entry: it made the "
        f"entry wait on {', '.join(waited_on)}, which have since landed. Check "
        "what of the entry is still open against the code, and carry that "
        "out.\n\n"
        if waited_on else ""
    )
    header = (
        f"Roadmap task {task.id} from docs/roadmap.md (track `{task.track}`): "
        f"\"{task.title}\".\n\n"
        "The entry as it stands:\n\n"
        f"{task.body}\n\n"
        f"{retry}"
        "Read AGENTS.md first and follow it exactly: the in-session testing "
        "rule (cargo build plus `cargo run -- run` on the touched fixtures; no "
        "suite binaries, corpus filters, scripts/check, or manifest "
        "regeneration), and the documentation duties.\n"
        "\nEvery choice between following Mojo and diverging from it is "
        "already decided: follow Mojo, in semantics (match the pin) and in "
        "structure (resemble Mojo's own implementation), even when that is "
        "more work.\n"
        "\nThis is a one-shot unattended session: it ends when your turn ends, "
        "and nothing resumes it. Wait out every background command you start "
        "instead of ending the turn while one is still running, and never "
        "finish on an intention — \"I'll pick this up when it finishes\" picks "
        "up nothing.\n"
        f"\nDo all of the task's work in the checkout at {ROOT}: the loop reads "
        "and commits that tree alone. A git worktree is for a baseline to "
        "compare with and nothing else. Never `cd` into one, since that moves "
        "your session there for good: reach it from the checkout with "
        "`git -C DIR`, `cargo --manifest-path DIR/Cargo.toml`, a subshell, or "
        "the absolute path of its binary. If a note ever says your working "
        f"directory is a worktree, `cd {ROOT}` at once.\n"
    )
    if mode == "plan":
        stale = stale_plans(task)
        background = (
            "\nAn older plan under this ID, "
            + ", ".join(f"`{p.name}`" for p in stale)
            + ", was written before the entry was rewritten in place; part of "
            "it has likely landed. Read it as background only, check against "
            "the code what is still open, and leave it alone.\n"
            if stale else ""
        )
        return header + background + (
            "\nPlan this task; do not carry it out. Investigate the code the "
            f"entry names, then write the plan to `{plan_path(task).name}` at "
            "the repository root, sliced so each slice has a stop condition and "
            "names the files and symbols it touches. Size the task so one "
            "execute session can land all of it; if it needs more, say so in "
            "the plan and name the slices that should become their own "
            "roadmap entries. If the task enforces a rule that holds across "
            "many sites (a verifier check, a pass invariant, an operand or "
            "calling convention), list every site it reaches, found by "
            "running the check or searching the code for every construct "
            "that reaches the rule, not only the sites the entry names, and "
            "size the task by that list. State what you verified "
            "against the code and what the entry gets wrong, if anything. "
            "The plan must move Mojito closer to Mojo; where an option would "
            "diverge, plan the Mojo-shaped one, and file any unavoidable gap "
            "as a roadmap divergence rather than adopting it.\n"
            "\nNobody will answer a question, so do not check in between "
            "steps. Reading the tree, and building or running "
            "a probe to test a premise, is fine, but the plan file must be the "
            "only change you leave behind: revert any edit you made while "
            "probing, keep probe sources outside the repository, leave the "
            "roadmap entry in place, and touch neither docs/features.md, "
            "CHANGELOG.md, nor commit_msg.txt. Do not commit. If the task turns "
            "out not to be doable, say so in the plan file and explain why. "
            "The plan file is the only thing that makes this task count as "
            "done, so write it before you finish whatever else is unresolved: "
            "if a probe never came back, plan from what you already know and "
            "say what stayed unverified.\n"
        )
    plan = plan_path(task)
    opening = (
        (
            f"\nA plan for this task is already at `{plan.name}`, from an "
            "earlier session. Read it first and follow it where it still holds "
            "against the code; where it does not, do the right thing and say "
            "so. Where the plan picked a Mojito-only option, follow Mojo "
            "instead. Leave the plan file itself alone.\n"
        )
        if (plan.exists() if has_plan is None else has_plan)
        else "\nCarry this task out as-is; there is no plan file for it.\n"
    )
    return header + opening + (
        "\nRun the task to completion without checking in between steps; "
        "nobody will answer a question. When the "
        f"work lands, delete the {task.id} entry from docs/roadmap.md: IDs "
        "are stable, nothing is renumbered, and a Depends bullet naming a "
        "landed ID needs no edit. If the change also fixes another open "
        "entry, confirm it with that entry's probe and delete that entry "
        "too. Record the outcome in docs/features.md and CHANGELOG.md.\n"
        "\nSites before fixes: when the task enforces a rule that holds across "
        "many sites (a verifier check, a pass invariant, an operand or calling "
        "convention), find every site it reaches before fixing any. Put the "
        "check in place first and run `scripts/smoke --suites` and "
        "`scripts/focused` over it (this is the one use the in-session testing "
        "rule allows them), or search the code for every construct that "
        "reaches the rule, and write the sites down. Then fix them. Sites "
        "discovered one session at a time are how residue outgrows the work.\n"
        "\nBreakage is not residue: if the change makes an existing test, "
        "pass case, snapshot, golden, or fixture fail, fix the code or update "
        "that test as the change requires, in this task. After the task the "
        "loop runs `scripts/smoke --suites`, which compiles every test target "
        "and runs the dialect pass, emission, and Pliron backend suites, and "
        "hands any new failure back to this session.\n"
        "\nResidues: the roadmap must shrink as work lands, so file causes, "
        "not shapes. For each shape the change leaves unhandled, name the "
        "representation gap or pass rule that makes it special. If an open "
        "entry already names that gap (search docs/roadmap.md for the pass, "
        "function, or construct), add the shape to it as a probe bullet "
        "instead of filing a new entry. Otherwise file one entry for the "
        "gap, stating it in Mojo's terms and listing every shape it causes "
        "as a probe, never one entry per shape. A new entry gets its ID from "
        "`scripts/roadmap.py new-id`, sits in the track that owns its fix at "
        "the position its importance earns, carries a Depends bullet naming "
        "IDs and a Model bullet, and is sized so one session can land it "
        "and delete it. Then run `scripts/roadmap.py lint`.\n\nOverwrite "
        "commit_msg.txt with one short paragraph. If the task turns out not "
        "to be doable, "
        "leave the code honest and say so. If only part of it lands, delete "
        f"the {task.id} entry anyway and file what remains as one entry per "
        "cause, each listing every remaining site of its cause as a probe "
        "bullet: never one entry per site, construct, or operand kind. Chain "
        "them by Depends bullets only where one must land before another. "
        "Never rewrite the entry as one larger entry that no session can "
        "close. If none of it can "
        "land until other work does, file that work as new entries (or find "
        "the open entries that own it) and add their IDs to the "
        f"{task.id} entry's Depends bullet: the loop runs them next and then "
        "hands the entry to a fresh session. If none of it can land until "
        "something outside Mojito happens, such as a Pliron release carrying "
        "an API or fix, add a `  - Waits on <that event>.` bullet just before "
        "its Depends bullet: the loop then leaves the entry alone until the "
        "owner deletes the bullet. If none of it can land at all, "
        "rewrite the entry to state why. Before finishing: cargo fmt --all, git diff --check, "
        "a clean cargo build, and a clean `cargo clippy --workspace --exclude "
        "mojito-pliron --lib -- -D warnings`. Do not commit: the loop commits "
        "this task's work on its own, with commit_msg.txt as the message.\n"
    )


def plan_path(task: Task) -> Path:
    """Where the task's plan is: `R12-<slug>-plan.md` named after the entry's
    current title, or a plan named by the title alone, from before IDs."""
    legacy = ROOT / f"{task.slug}-plan.md"
    return legacy if legacy.exists() else ROOT / f"{task.id}-{task.slug}-plan.md"


def stale_plans(task: Task) -> list[Path]:
    """Plans under the task's ID written for an earlier title: the entry was
    rewritten in place since, so they plan work that may already have landed."""
    current = plan_path(task)
    return [p for p in sorted(ROOT.glob(f"{task.id}-*-plan.md")) if p != current]


def plan_written(task: Task, since: float) -> bool:
    """Whether the session left a plan file, rather than an older run's."""
    try:
        return plan_path(task).stat().st_mtime >= since - 1
    except OSError:
        return False


@dataclass
class Outcome:
    ok: bool
    session_id: str | None
    limit_reset: float | None
    """When a usage limit cut the session off, the epoch second it resets."""
    log: Path | None = None
    summary: str = ""
    """The session's last message."""
    outage: bool = False
    """Whether the session failed on the network rather than on the task."""
    logged_out: bool = False
    """Whether the session failed because the Claude login expired."""


def run_claude(args, task: Task, model: str, label: str, prompt: str,
               resume: str | None = None) -> Outcome:
    """Run one session, showing only the task and a ticking elapsed-seconds count.

    The session's stream goes to the log alone; the task's line is rewritten in
    place every `TICK` seconds and left showing the total when the session ends.
    `resume` continues an earlier session, its context intact, with `prompt`.
    """
    LOG_DIR.mkdir(parents=True, exist_ok=True)
    stamp = dt.datetime.now().strftime("%Y%m%d-%H%M%S")
    log_path = LOG_DIR / f"{stamp}-{task.id}-{task.slug}.jsonl"
    # The prompt goes on stdin, not argv: it names `scripts/smoke` and
    # `scripts/focused`, so a session cleaning up with `pkill -f` or
    # `ps | grep | xargs kill` on those names would otherwise kill itself.
    cmd = [
        args.claude,
        "-p",
        "--model",
        model,
        "--permission-mode",
        args.permission_mode,
        "--output-format",
        "stream-json",
        "--verbose",
        *(["--resume", resume] if resume else []),
        *args.claude_arg,
    ]
    result: dict = {}
    rejected_until: list[float] = []
    session_ids: list[str] = []

    def drain(stdout) -> None:
        with log_path.open("w") as log:
            for line in stdout:
                log.write(line)
                log.flush()
                try:
                    event = json.loads(line)
                except json.JSONDecodeError:
                    continue
                if event.get("type") == "result":
                    result.update(event)
                if event.get("session_id"):
                    session_ids.append(event["session_id"])
                info = event.get("rate_limit_info") or {}
                if info.get("status") == "rejected" and info.get("resetsAt"):
                    rejected_until.append(float(info["resetsAt"]))

    began = time.monotonic()
    with log_path.with_suffix(".stderr").open("w") as err, subprocess.Popen(
        cmd, cwd=ROOT, stdout=subprocess.PIPE, stderr=err, stdin=subprocess.PIPE, text=True
    ) as proc:
        reader = threading.Thread(target=drain, args=(proc.stdout,), daemon=True)
        reader.start()
        proc.stdin.write(prompt)
        proc.stdin.close()
        while True:
            show_progress(task, label, time.monotonic() - began)
            try:
                code = proc.wait(timeout=TICK)
                break
            except subprocess.TimeoutExpired:
                pass
        reader.join()
    ok = code == 0 and not result.get("is_error", False)
    limited = not ok and (result.get("api_error") == "usage_limit_reached"
                          or result.get("api_error_status") == 429)
    reset = (max(rejected_until) if rejected_until else time.time() + 3600) if limited else None
    logged_out = not ok and not limited and login_expired(result)
    outage = (not ok and not limited and not logged_out
              and (transient_api_error(result) or not api_reachable()))
    suffix = ("" if ok else "  USAGE LIMIT" if limited else "  LOGIN EXPIRED" if logged_out
              else "  NETWORK OUTAGE" if outage else "  FAILED")
    show_progress(task, label, time.monotonic() - began, suffix)
    print(flush=True)
    session_id = result.get("session_id") or (session_ids[0] if session_ids else None)
    return Outcome(ok, session_id, reset, log_path, result.get("result") or "", outage,
                   logged_out)


def run_session(args, task: Task, model: str, label: str, prompt: str,
                resume: str | None = None, limit_attempts: int = 3) -> Outcome:
    """Run one session, carrying it through usage limits, network outages, and
    expired logins.

    A session one of these cuts off is resumed with its context once the limit
    resets, `API_HOST` answers again, or the owner has logged in, so the task carries on
    rather than starting over on a tree holding half its work; one an outage
    stopped before it began is run again from `prompt`. A limit that resets
    more than `LIMIT_MAX_WAIT` away, one still in force after
    `limit_attempts` resumptions, an outage longer than `OUTAGE_MAX_WAIT`, or
    more than `OUTAGE_RESUMES` outages or logins, is returned as it stands for
    the caller to stop on. An outage that ends a session inside `QUICK_FAIL`
    while the host answers is waited out, twice as long each time.
    """
    began = time.monotonic()
    outcome = run_claude(args, task, model, label, prompt, resume=resume)
    limits = outages = quick = 0
    while True:
        if (outcome.outage or outcome.logged_out) and outages < OUTAGE_RESUMES:
            outages += 1
            quick = quick + 1 if time.monotonic() - began < QUICK_FAIL else 0
            if outcome.logged_out:
                if not wait_for_login(args, task):
                    return outcome
            else:
                if not wait_for_network(task):
                    return outcome
                if quick:
                    time.sleep(min(OUTAGE_POLL * 2 ** (quick - 1), OUTAGE_BACKOFF_MAX))
            again = LOGIN_RESUME_PROMPT if outcome.logged_out else OUTAGE_RESUME_PROMPT
            began = time.monotonic()
            if outcome.session_id:
                outcome = run_claude(args, task, model, f"{label} (resumed)",
                                     again, resume=outcome.session_id)
            else:
                outcome = run_claude(args, task, model, label, prompt, resume=resume)
        elif (outcome.limit_reset is not None and outcome.session_id
              and limits < limit_attempts):
            limits += 1
            wait = outcome.limit_reset + LIMIT_SLACK - time.time()
            if wait > LIMIT_MAX_WAIT:
                return outcome
            until = dt.datetime.fromtimestamp(time.time() + max(wait, 0)).strftime("%H:%M")
            print(f"claude_loop: usage limit; resuming {task.id}'s session at {until}",
                  file=sys.stderr, flush=True)
            time.sleep(max(wait, 0))
            began = time.monotonic()
            outcome = run_claude(args, task, model, f"{label} (resumed)", RESUME_PROMPT,
                                 resume=outcome.session_id)
        else:
            return outcome


def finish_session(args, task: Task, mode: str, label: str, prompt: str, outcome: Outcome,
                   head: str, before: set[str], began: float) -> Outcome:
    """Hand a task its session left unsettled back, until it is settled.

    Work stranded in a worktree is brought over first, which needs no session.
    Then the session itself is resumed, and after it a fresh one is started
    from `prompt`, up to `FINISH_ATTEMPTS` in all. A session that failed inside
    `QUICK_FAIL` is the environment refusing to work, so nothing is retried.
    """
    def is_settled() -> bool:
        if mode == "plan":
            return adopt_plan(task, began) or plan_written(task, began)
        return settled(task, before) or adopt_worktree(task, head, before)

    missing = (f"`{plan_path(task).name}` was not written at the repository root"
               if mode == "plan" else
               f"{task.id} is still an open entry of docs/roadmap.md, with no new entry in its "
               "Depends bullet and no `Waits on` bullet")
    started = began
    for attempt in range(FINISH_ATTEMPTS):
        if stopped(outcome) or is_settled():
            return outcome
        if not outcome.ok and time.time() - started < QUICK_FAIL:
            return outcome
        listed = ", ".join(str(tree) for tree in session_worktrees(head))
        worktrees = f"Worktrees that may hold the work: {listed}.\n\n" if listed else ""
        resume = outcome.session_id if attempt == 0 else None
        print(f"claude_loop: {task.id} is unsettled: {missing}; "
              + ("resuming its session" if resume else "starting a fresh session")
              + " to finish it", file=sys.stderr, flush=True)
        handed = (FINISH_PROMPT.format(task=task.id, missing=missing, root=ROOT,
                                       worktrees=worktrees)
                  if resume else
                  prompt + FRESH_FINISH_NOTE.format(missing=missing, worktrees=worktrees,
                                                    summary=outcome.summary or "(none)"))
        started = time.time()
        outcome = run_session(args, task, args.model, f"{label}, finish", handed, resume=resume)
    if not stopped(outcome):
        is_settled()
    return outcome


def session_worktrees(head: str) -> list[Path]:
    """The other worktrees that hold `head`, the commit the task started from,
    and so may hold the task's work."""
    trees = [Path(line.removeprefix("worktree "))
             for line in git("worktree", "list", "--porcelain").splitlines()
             if line.startswith("worktree ")]
    return [t for t in trees if t != ROOT and t.is_dir() and subprocess.run(
        ["git", "-C", str(t), "merge-base", "--is-ancestor", head, "HEAD"],
        capture_output=True).returncode == 0]


def adopt_worktree(task: Task, head: str, before: set[str]) -> bool:
    """Bring the task's work over from the one worktree whose roadmap settles
    it, if there is one, and say whether that was done.

    Only a checkout with no tracked change and still at `head` takes it, so
    nothing is merged here: anything less simple is a session's to sort out.
    """
    if tracked_changes() or git("rev-parse", "HEAD").strip() != head:
        return False
    trees = [t for t in session_worktrees(head)
             if (t / "docs" / "roadmap.md").exists()
             and settled(task, before, t / "docs" / "roadmap.md")]
    if len(trees) != 1:
        return False
    tree = trees[0]
    created = [f for f in untracked_files(tree) if "/" in f]
    if any((ROOT / f).exists() for f in created):
        return False
    patch = LOG_DIR / f"{dt.datetime.now():%Y%m%d-%H%M%S}-{task.id}-worktree.patch"
    git("-C", str(tree), "diff", "--binary", f"--output={patch}", head)
    if patch.stat().st_size:
        try:
            git("apply", str(patch))
        except subprocess.CalledProcessError:
            return False
    for name in created:
        (ROOT / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(tree / name, ROOT / name)
    if (tree / COMMIT_MSG.name).exists():
        shutil.copy2(tree / COMMIT_MSG.name, COMMIT_MSG)
    print(f"claude_loop: {task.id}'s session did its work in the worktree {tree}; "
          "brought it into the checkout", file=sys.stderr, flush=True)
    return True


def adopt_plan(task: Task, since: float) -> bool:
    """Bring the task's plan over from a worktree its session wrote it in."""
    plan = plan_path(task)
    for tree in session_worktrees(git("rev-parse", "HEAD").strip()):
        written = tree / plan.name
        if (written.exists() and written.stat().st_mtime >= since - 1
                and not plan_written(task, since)):
            shutil.copy2(written, plan)
            return True
    return False


def stopped(outcome: Outcome) -> bool:
    """Whether a limit, an outage, or an expired login outlasted
    `run_session`'s patience, so the run stops with the session's work
    uncommitted."""
    return outcome.limit_reset is not None or outcome.outage or outcome.logged_out


def show_progress(task: Task, label: str, seconds: float, suffix: str = "") -> None:
    line = f"[{seconds:6.0f}s] {label}  {task.title}"
    width = shutil.get_terminal_size().columns - 1 - len(suffix)
    if len(line) > width:
        line = line[: max(width - 3, 0)] + "..."
    print(f"\r\033[K{line}{suffix}", end="", flush=True)


def transient_api_error(result: dict) -> bool:
    """Whether the session ended on an API failure a retry may clear: a lost
    connection, a timeout, or a server-side error, as opposed to a refusal."""
    status = result.get("api_error_status")
    return (result.get("terminal_reason") == "api_error"
            and (status is None or status == 408 or status >= 500))


def login_expired(result: dict) -> bool:
    """Whether the session ended because the API refused its login. The result
    carries no status for a login `claude` could not renew, only the message."""
    message = result.get("result") or ""
    return (result.get("api_error_status") == 401
            or (result.get("terminal_reason") == "api_error"
                and ("authenticat" in message.lower() or "/login" in message)))


def wait_for_login(args, task: Task) -> bool:
    """Wait until `claude` can answer again, up to `OUTAGE_MAX_WAIT`; whether it did."""
    began = time.monotonic()
    print(f"\aclaude_loop: the Claude login expired during {task.id}; run `claude` in any "
          "terminal and type /login. The run carries on by itself after that",
          file=sys.stderr, flush=True)
    while not logged_in(args):
        if time.monotonic() - began > OUTAGE_MAX_WAIT:
            return False
        time.sleep(LOGIN_POLL)
    print(f"claude_loop: logged in after {time.monotonic() - began:.0f}s; "
          f"resuming {task.id}", file=sys.stderr, flush=True)
    return True


def logged_in(args) -> bool:
    """Whether a one-word session gets past the login. `claude auth status`
    cannot tell: it reads the stored login without trying it."""
    try:
        done = subprocess.run(
            [args.claude, "-p", "--model", LOGIN_PROBE_MODEL, "--output-format", "json",
             "--no-session-persistence"],
            cwd=ROOT, input="Reply with just: ok", capture_output=True, text=True, timeout=120)
        return done.returncode == 0 and not json.loads(done.stdout).get("is_error", False)
    except (subprocess.TimeoutExpired, json.JSONDecodeError):
        return False


def api_reachable() -> bool:
    try:
        socket.create_connection(API_HOST, timeout=10).close()
        return True
    except OSError:
        return False


def wait_for_network(task: Task) -> bool:
    """Wait until `API_HOST` answers, up to `OUTAGE_MAX_WAIT`; whether it did."""
    began = time.monotonic()
    print(f"claude_loop: network outage during {task.id}; waiting for "
          f"{API_HOST[0]} to answer", file=sys.stderr, flush=True)
    while not api_reachable():
        if time.monotonic() - began > OUTAGE_MAX_WAIT:
            return False
        time.sleep(OUTAGE_POLL)
    print(f"claude_loop: network back after {time.monotonic() - began:.0f}s; "
          f"resuming {task.id}", file=sys.stderr, flush=True)
    return True


def git(*argv: str, stdin: str | None = None) -> str:
    return subprocess.run(
        ["git", *argv], cwd=ROOT, input=stdin, text=True, capture_output=True, check=True
    ).stdout


def untracked_files(tree: Path = ROOT) -> set[str]:
    return set(git("-C", str(tree), "ls-files", "--others", "--exclude-standard",
                   "-z").split("\0")) - {""}


def tracked_changes() -> str:
    return git("status", "--porcelain", "--untracked-files=no")


def read_commit_msg() -> str:
    try:
        return COMMIT_MSG.read_text().strip()
    except OSError:
        return ""


def commit_stray() -> None:
    """Commit the tracked changes already in the tree, before the first task.

    Nothing is discarded and no untracked file is touched; the changes simply
    stop being something a task's own commit would sweep up.
    """
    git("add", "--update")
    if git("diff", "--cached", "--name-only"):
        git("commit", "--quiet", "--file", "-",
            stdin="Work already in the tree when the loop started\n\n"
                  "Committed by scripts/claude_loop.py so the first task's commit "
                  "stays its own.\n")


def commit_task(task: Task, untracked_before: set[str], msg_before: str, finished: bool,
                fallback: str | None = None) -> None:
    """Commit the session's work for `task` as one commit.

    Stages every tracked change and each file the session created below the
    repository root; new root-level files are scratch and stay untracked.
    The message is the session's `commit_msg.txt`, or `fallback` (by default
    one naming the task) when the session left it unchanged.
    """
    created = sorted(untracked_files() - untracked_before)
    staged = [f for f in created if "/" in f]
    git("add", "--update")
    if staged:
        git("add", "--", *staged)
    if not git("diff", "--cached", "--name-only"):
        return
    msg = read_commit_msg()
    if not msg or msg == msg_before:
        msg = fallback or f"Roadmap {task.id}: {task.title}"
        if not finished:
            msg += "\n\nThe session ended without removing the roadmap entry."
    git("commit", "--quiet", "--file", "-", stdin=msg + "\n")


class Smoke:
    """`scripts/smoke --suites` around each executed task.

    A baseline run before the first task records what already fails, so a
    task answers only for the failures it adds; after each task the failing
    set becomes the next task's baseline. A task that adds a failure gets
    `--smoke-fix` resumptions of its own session, handed the report, to
    repair it, each committed on its own.
    """

    def __init__(self, args):
        self.args = args
        self.failing: set[str] = set()
        self.enabled = True
        self.added: set[str] = set()
        self.log: Path | None = None

    def start(self) -> None:
        failing, report, seconds = self.run()
        if failing == {BUILD_FAILED}:
            print("claude_loop: the smoke check cannot build the tree, so the run "
                  f"goes without it:\n{report}", file=sys.stderr)
            self.enabled = False
            return
        self.failing = failing
        listed = "".join(f"\n  {path}" for path in sorted(failing))
        print(f"claude_loop: smoke baseline ({seconds:.0f}s): {len(failing)} failing{listed}",
              file=sys.stderr, flush=True)

    def after(self, args, task: Task, model: str, label: str, outcome: Outcome,
              committing: bool) -> bool:
        """Whether `task` left the smoke check no worse than it found it."""
        if not self.enabled:
            return True
        for attempt in range(self.args.smoke_fix + 1):
            failing, report, seconds = self.run()
            LOG_DIR.mkdir(parents=True, exist_ok=True)
            log = LOG_DIR / f"{dt.datetime.now():%Y%m%d-%H%M%S}-{task.id}-smoke.log"
            log.write_text(report)
            added = failing - self.failing
            self.added, self.log = added, log
            if not added:
                print(f"claude_loop: smoke after {task.id} passed ({seconds:.0f}s)",
                      file=sys.stderr, flush=True)
                self.failing = failing
                return True
            print(f"claude_loop: smoke after {task.id} has {len(added)} new failure(s) "
                  f"({log.relative_to(ROOT)}):" + "".join(f"\n  {p}" for p in sorted(added)),
                  file=sys.stderr, flush=True)
            if attempt == self.args.smoke_fix or not outcome.session_id:
                break
            untracked_before = untracked_files() if committing else set()
            msg_before = read_commit_msg()
            prompt = SMOKE_FIX_PROMPT.format(task=task.id, report=report)
            outcome = run_session(args, task, model, f"{label}, smoke fix", prompt,
                                  resume=outcome.session_id)
            if committing:
                commit_task(task, untracked_before, msg_before, True,
                            fallback=f"Fix the smoke failures {task.id} left")
        self.failing = failing
        return False

    def run(self) -> tuple[set[str], str, float]:
        """The failing fixtures, the report, and the seconds it took."""
        command = [str(ROOT / "scripts" / "smoke"), "--suites"]
        if self.args.smoke_vm_only:
            command.append("--vm-only")
        began = time.monotonic()
        done = subprocess.run(command, cwd=ROOT, capture_output=True, text=True,
                              stdin=subprocess.DEVNULL)
        report = done.stdout + done.stderr
        if done.returncode == 2:
            return {BUILD_FAILED}, report, time.monotonic() - began
        failing = {line.split()[2] for line in report.splitlines() if line.startswith("FAIL ")}
        return failing, report, time.monotonic() - began


def modes_for(args, task: Task) -> list[str]:
    """The task's sessions in order: `"plan"` writes the plan file only,
    `"execute"` carries the task out. A `Planned` entry (any entry, under
    `--auto-plan-all`) with no plan file yet is planned before it is carried
    out."""
    if args.plan:
        return ["plan"]
    wants_plan = task.planned or args.auto_plan_all
    if wants_plan and not args.no_auto_plan and not plan_path(task).exists():
        return ["plan", "execute"]
    return ["execute"]


def model_id(name: str) -> str:
    """The claude model ID `--model` names: a `MODELS` name or an ID itself."""
    if ident := MODELS.get(name.lower()):
        return ident
    if name.startswith("claude-"):
        return name
    raise argparse.ArgumentTypeError(
        f"{name!r} is neither {' nor '.join(MODELS)} nor a claude-… model ID")


def main() -> int:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("-n", "--count", type=int,
                   help="tasks to run; 0 means no limit (default 1, or no limit with --until or --only)")
    p.add_argument("--track", help="only the entries of this track, and what they need")
    p.add_argument("--task", action="append", metavar="ID",
                   help="only this entry and its open prerequisites (repeatable)")
    p.add_argument("--only", action="append", metavar="ID",
                   help="exactly this entry, prerequisites or not (repeatable)")
    p.add_argument("--start", metavar="ID", help="begin the run at this entry of the launch-time work order")
    p.add_argument("--until", metavar="ID", help="stop after this entry")
    p.add_argument("--list", action="store_true", help="list the work order and exit")
    p.add_argument("--dry-run", action="store_true", help="print each prompt instead of running it")
    p.add_argument("--model", metavar="opus|ID", type=model_id, default="opus",
                   help="the model every task runs on: opus (the default, any case) "
                        "or a claude model ID")
    p.add_argument("--plan", action="store_true",
                   help="write each task's plan file instead of carrying the task out")
    auto_plan = p.add_mutually_exclusive_group()
    auto_plan.add_argument("--no-auto-plan", action="store_true",
                           help="carry Planned entries out without a plan session first")
    auto_plan.add_argument("--auto-plan-all", action="store_true",
                           help="give every entry without a plan file a plan session first, "
                                "Not Planned ones included")
    p.add_argument("--permission-mode", default="bypassPermissions")
    p.add_argument("--claude", default="claude", help="claude executable")
    p.add_argument("--claude-arg", action="append", default=[],
                   help="extra argument passed to claude (repeatable)")
    p.add_argument("--no-commit", action="store_true",
                   help="do not commit each finished task")
    p.add_argument("--no-smoke", action="store_true",
                   help="do not run scripts/smoke after each executed task")
    p.add_argument("--smoke-vm-only", action="store_true",
                   help="run the smoke check on the VM alone (no LLVM build)")
    p.add_argument("--smoke-fix", type=int, default=1, metavar="N",
                   help="resume a task's session up to N times to fix the smoke "
                        "failures it added (default 1; 0 only reports them)")
    p.add_argument("--memory-max", default="60%", metavar="SIZE",
                   help="memory the run may use, sessions and smoke checks included: a "
                        "size (18G), a share of RAM (default 60%%), or none for no cap")
    args = p.parse_args()
    if args.count is None:
        args.count = 0 if args.until or args.only else 1
    if sum(map(bool, (args.track, args.task, args.only))) > 1:
        sys.exit("claude_loop: --track, --task, and --only exclude each other")
    if not (args.list or args.dry_run or args.memory_max == "none"):
        enter_memory_scope(args.memory_max)
    rm = roadmap.parse()
    if args.track and args.track not in {t.slug for t in rm.tracks} and was_on_roadmap(
            f"Track: `{args.track}`"):
        print(f"claude_loop: track {args.track} has already landed; nothing to run")
        return 0
    rm.track_roots(args.track)  # exits when there is no such track
    named = bool(args.task or args.only)
    args.task = still_listed(rm, args.task or [])
    args.only = still_listed(rm, args.only or [])
    if named and not (args.task or args.only):
        print("claude_loop: every named entry has already landed; nothing to run")
        return 0
    args.start, args.until = (rm.find(i).id if i else None for i in (args.start, args.until))
    held = rm.waiting()
    for ident in [i for i in args.task + args.only if i in held]:
        print(f"claude_loop: {ident} waits on "
              f"{rm.find(ident).waits_on or 'held entries ' + ', '.join(held[ident])}; "
              "skipped (scripts/roadmap.py waiting)", file=sys.stderr)

    done: set[str] = set()
    troubled: dict[str, Unfinished] = {}
    tasks = pending(args, done, troubled)
    if args.list:
        for t in tasks:
            print(t.describe())
        return 0
    ids = [t.id for t in tasks]
    for flag, ident in (("--start", args.start), ("--until", args.until)):
        if ident and ident not in ids:
            sys.exit(f"claude_loop: {flag} {ident} is not in this run's work order")
    until = args.until
    fixed = None
    if args.start or until:
        first = ids.index(args.start) if args.start else 0
        last = ids.index(until) if until else len(ids) - 1
        if last < first:
            sys.exit(f"claude_loop: --until {until} comes before the start task {args.start}")
        fixed = set(ids[first:last + 1])
    if not tasks:
        print("claude_loop: no open tasks")
        return 0

    commit = not (args.no_commit or args.dry_run) and not args.plan
    if commit and (dirty := tracked_changes()):
        print("claude_loop: committing the changes already in the tree on their own, so "
              f"the first task's commit stays its own:\n{dirty}", file=sys.stderr)
        commit_stray()

    smoke = None
    if not (args.no_smoke or args.dry_run or args.plan):
        smoke = Smoke(args)
        smoke.start()

    ran = 0
    quick = 0
    splits: dict[str, int] = {}
    waited: dict[str, list[str]] = {}
    stopped_by: tuple[Task, Outcome] | None = None
    while tasks := pending(args, done, troubled, fixed):
        current = tasks[0]
        modes = modes_for(args, current)
        for stale in stale_plans(current):
            print(f"claude_loop: {stale.name} was written for an earlier title of "
                  f"{current.id}; not handing it to the session as its plan",
                  file=sys.stderr)
        head = git("rev-parse", "HEAD").strip()
        before = open_prerequisites(current)
        reasons: list[str] = []
        split: list[str] = []
        outcome: Outcome | None = None
        for mode in modes:
            prompt = build_prompt(current, mode, True if "plan" in modes else None,
                                  waited.get(current.id))
            if args.dry_run:
                print(f"== {current.describe()}\n== model {args.model} ({mode})\n{prompt}")
                continue
            committing = commit and mode == "execute"
            untracked_before = untracked_files() if committing else set()
            msg_before = read_commit_msg()
            label = f"{current.id} {args.model}, {mode}"
            began = time.time()
            outcome = run_session(args, current, args.model, label, prompt)
            outcome = finish_session(args, current, mode, label, prompt, outcome, head,
                                     before, began)
            if stopped(outcome):
                # Marked for `git add --update`, so the rerun's first commit has them.
                created = [f for f in untracked_files() - untracked_before if "/" in f]
                if committing and created:
                    git("add", "--intent-to-add", "--", *sorted(created))
                stopped_by = (current, outcome)
                break
            ok = outcome.ok
            fast = time.time() - began < QUICK_FAIL
            quick = quick + 1 if not ok and fast else 0
            if not ok:
                reasons.append(f"the {mode} session failed"
                               + (f" inside {QUICK_FAIL}s" if fast else "")
                               + "; the end of its log says why")
            if mode == "plan":
                if ok and not plan_written(current, began):
                    reasons.append(f"the plan session wrote no {plan_path(current).name}, "
                                   "so the entry was not carried out")
            else:
                landed = not on_roadmap(current) or waits(current)
                if ok and not landed:
                    split = sorted(open_prerequisites(current) - before, key=lambda i: int(i[1:]))
                if committing:
                    commit_task(current, untracked_before, msg_before,
                                ok and (landed or bool(split)))
                if ok and not landed and not split:
                    reasons.append(f"its sessions, {FINISH_ATTEMPTS} of them asked to finish "
                                   f"it, left {current.id} on the roadmap without "
                                   "naming new work in its Depends bullet: land it, split it "
                                   "into entries it depends on, give it a `Waits on` bullet "
                                   "naming the outside event it needs, or rewrite it as not "
                                   "doable")
                if smoke and not smoke.after(args, current, args.model, label, outcome, committing):
                    reasons.append(f"`scripts/smoke --suites` fails on {', '.join(sorted(smoke.added))}, "
                                   f"which passed before the task, after {args.smoke_fix} "
                                   f"repair session(s); see {smoke.log.relative_to(ROOT)}")
            if reasons:
                break

        if stopped_by:
            break
        ran += 1
        if split and not reasons:
            ids = ", ".join(split)
            if args.only:
                reasons.append(f"the session made it wait on {ids}, which --only does not "
                               f"run: rerun with --task {current.id}, or name them with "
                               "--only too")
            elif splits.get(current.id, 0) >= MAX_SPLITS:
                reasons.append(f"it was split {MAX_SPLITS} times in this run and now waits "
                               f"on {ids} as well: read its sessions' logs before running "
                               "it again")
        if reasons:
            troubled[current.id] = Unfinished(
                current, reasons, outcome and outcome.session_id, outcome and outcome.log,
                outcome.summary if outcome else "",
                git("rev-list", "--abbrev-commit", f"{head}..HEAD").split())
            for reason in reasons:
                print(f"claude_loop: {current.id} is unfinished: {reason}", file=sys.stderr)
            done.add(current.id)
        elif split:
            splits[current.id] = splits.get(current.id, 0) + 1
            waited.setdefault(current.id, []).extend(split)
            if fixed is not None:
                rm = roadmap.parse()
                fixed |= {e.id for e in rm.work_order([rm.find(i) for i in split])}
            print(f"claude_loop: {current.id} now waits on {', '.join(split)}; "
                  "it runs again once they land", file=sys.stderr)
        else:
            done.add(current.id)
        if quick >= QUICK_FAIL_LIMIT:
            print(f"claude_loop: {quick} sessions in a row failed inside "
                  f"{QUICK_FAIL}s, which is the environment rather than the "
                  "tasks; stopping with the rest of the run untouched",
                  file=sys.stderr)
            break
        if (current.id == until and current.id in done) or (args.count and ran >= args.count):
            break
        if until and not args.dry_run and not any(t.id == until for t in roadmap.parse().open()):
            break

    if troubled:
        report_unfinished(args, troubled, fixed, ran)
    if stopped_by:
        task, outcome = stopped_by
        if outcome.logged_out:
            cause = (f"the Claude login expired during {task.id}'s session and was not "
                     f"renewed within {OUTAGE_MAX_WAIT // 3600} hours")
        elif outcome.outage:
            cause = (f"a network outage of over {OUTAGE_MAX_WAIT // 3600} hours, or "
                     f"more than {OUTAGE_RESUMES} outages, stopped {task.id}'s session")
        else:
            reset = dt.datetime.fromtimestamp(outcome.limit_reset).strftime("%Y-%m-%d %H:%M")
            cause = f"a usage limit stopped {task.id}'s session until {reset}"
        resume = (f"Continue that session with `claude --resume {outcome.session_id}`, or "
                  "rerun" if outcome.session_id else "Rerun")
        print(f"claude_loop: {cause}; its work is left uncommitted in the tree. {resume} "
              "the loop, which commits the tree on its own first and starts the task "
              "afresh.", file=sys.stderr)
        return 1
    return 1 if troubled else 0


def enter_memory_scope(memory_max: str) -> None:
    """Re-exec this run in a memory-capped systemd scope, unless it is in one.

    `OOMPolicy=continue` keeps the rest of the scope running when the kernel
    kills a process in it."""
    if os.environ.get(SCOPED):
        return
    if not shutil.which("systemd-run"):
        sys.exit("claude_loop: systemd-run is not installed, so the run's memory cannot be "
                 "capped; pass --memory-max none to run without a cap")
    os.environ[SCOPED] = "1"
    sys.stdout.flush()
    os.execvp("systemd-run", [
        "systemd-run", "--user", "--scope", "--quiet",
        "-p", f"MemoryMax={memory_max}", "-p", f"MemorySwapMax={SWAP_MAX}",
        "-p", "OOMPolicy=continue",
        sys.executable, *sys.argv,
    ])


def report_unfinished(args, troubled: dict[str, Unfinished], fixed: set[str] | None,
                      ran: int) -> None:
    """Print, and write beside the session logs, what dealing with each task
    this run could not complete needs."""
    rm = roadmap.parse()
    causes = held_back(rm, troubled)
    order = run_order(args, rm, fixed)
    named = {*args.task, *args.only, *([args.until] if args.until else [])}
    lines = [f"claude_loop: {ran} task(s) ran; {len(troubled)} could not be completed "
             "in this run."]
    for u in sorted(troubled.values(), key=lambda u: int(u.task.id[1:])):
        lines += ["", f"{u.task.id} {u.task.title}"]
        lines += [f"  why: {reason}" for reason in u.reasons]
        if u.commits:
            lines.append(f"  work: committed as {', '.join(u.commits)}")
        else:
            lines.append("  work: nothing committed"
                         + (" (--no-commit left it in the tree)" if args.no_commit else ""))
        if u.session_id:
            lines.append(f"  session: claude --resume {u.session_id}")
        if u.log:
            lines.append(f"  log: {u.log.relative_to(ROOT)}")
        held = [t.id + (" (named by this run)" if t.id in named else "") for t in order
                if t.id != u.task.id and u.task.id in causes.get(t.id, set())]
        if held:
            lines.append(f"  holds back: {', '.join(held)}")
        if summary := u.summary.strip().splitlines()[-SUMMARY_LINES:]:
            lines.append("  the session's last message ends:")
            lines += [f"    {line}" for line in summary]
    lines += ["", f"Once each is dealt with, rerun: {shlex.join(sys.argv)}"]
    text = "\n".join(lines)
    LOG_DIR.mkdir(parents=True, exist_ok=True)
    path = LOG_DIR / f"{dt.datetime.now():%Y%m%d-%H%M%S}-unfinished.txt"
    path.write_text(text + "\n")
    print(f"{text}\n\nThis report is also at {path.relative_to(ROOT)}.", file=sys.stderr)

if __name__ == "__main__":
    sys.exit(main())
