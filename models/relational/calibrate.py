#!/usr/bin/env python3
"""Check the Alloy models in this directory and measure whether their checks test anything.

For each model:
  1. Run every command and compare the result with its `expect`. The `Attack_*` runs show an attack
     tried and stopped, the `Limit_*` runs what the design does not prevent, and the
     `KnownFailure_*` checks must fail until the issue they name is settled.
  2. Plant each fault of mutants.json in a copy of the model and run the checks that should hold.
     The checks named there must fail, and no others.
  3. Run tauten's alloy-referee, which generates its own mutants, with the accepted findings
     of referee-allow.json, each with a reason. Any other finding fails this script.

Needs Python 3.10+ and Alloy 6.2. Alloy is $ALLOY_BIN, or `alloy` on PATH. Several hundred solver
runs can starve a machine: set $ALLOY_BIN to tauten's tools/alloy-referee/alloy-capped, which bounds
their memory and CPU. The referee is $ALLOY_REFEREE, or tools/alloy-referee/referee.py in a tauten
checkout next to this repository. Output goes to --out (default: target/alloy, which is ignored by
git). The referee caches its results there, so a second run is cheap; the first one takes hours.
Passing does not show that a property is the right one: read the asserts and the "NOT MODELLED"
part of each header.

Exit codes: 0 all good, 1 a result or finding to look at, 2 a tool is missing or broken.
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
COMMAND = re.compile(r"^(?:check|run)\s+(\w+)(.*?)(?=^(?:check|run|assert|pred|fun|fact|sig)\b|\Z)", re.M | re.S)
EXPECT = re.compile(r"\bexpect\s+([01])\s*\Z")


def die(message):
    print(f"calibrate: {message}", file=sys.stderr)
    sys.exit(2)


def expectations(model):
    """{command name: expected to be satisfiable}, read from the model source."""
    text = re.sub(r"/\*.*?\*/|//[^\n]*|--[^\n]*", "", model.read_text(), flags=re.S)
    found = {}
    for name, rest in COMMAND.findall(text):
        expect = EXPECT.search(rest)
        if not expect:
            die(f"{model.name}: command {name} has no `expect`")
        found[name] = expect.group(1) == "1"
    if not found:
        die(f"{model.name}: no commands")
    return found


def execute(alloy, model, out, names, args):
    """Run the named commands of a model and return {command name: satisfiable}.

    Each has an Alloy process of its own: one process for all of them keeps the memory of each.
    """
    solver = ["-s", args.solver] if args.solver else []
    found = {}
    for name in names:
        folder = out / name
        shutil.rmtree(folder, ignore_errors=True)
        folder.mkdir(parents=True)
        try:
            proc = subprocess.run(
                [alloy, "exec", "-f", "-t", "none", *solver, "-c", name, "-o", str(folder), str(model)],
                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=args.timeout)
        except subprocess.TimeoutExpired:
            die(f"{model.name}, {name}: no result after {args.timeout} s")
        receipt = folder / "receipt.json"
        # Alloy exits 1 when a result contradicts `expect`; a model that does not compile also
        # exits 1, but leaves no receipt.
        if proc.returncode not in (0, 1) or not receipt.exists():
            die(f"{model.name}, {name}: Alloy failed (exit {proc.returncode})\n{proc.stdout[-2000:]}")
        # Only whether there is a solution is read, never its fields.
        results = json.loads(receipt.read_text())["commands"]
        if set(results) != {name}:
            die(f"{model.name}, {name}: the receipt has {', '.join(results) or 'nothing'}")
        found[name] = "solution" in results[name]
    return found


def run_commands(alloy, model, out, args):
    """Return the list of problems after running every command of the model."""
    expected = expectations(model)
    problems = []
    for name, sat in expected.items():
        got = execute(alloy, model, out, [name], args)[name]
        mark = "ok" if got == sat else "WRONG"
        print(f"  {mark:5} {name}: {'SAT' if got else 'UNSAT'}")
        if got != sat:
            problems.append(f"{name}: {'SAT' if got else 'UNSAT'}, expected the opposite")
    return problems


def run_mutants(alloy, model, out, mutants, args):
    """Return the list of problems after planting each fault meant for this model."""
    source = model.read_text()
    checks = {name for name in re.findall(r"^check\s+(\w+)", source, re.M)
              if not name.startswith("KnownFailure_")}
    problems = []
    for mutant in mutants:
        text = source
        for old, new in mutant["edits"]:
            if text.count(old) != 1:
                die(f"mutant {mutant['name']}: the text to replace occurs {text.count(old)} times")
            text = text.replace(old, new)
        # Only the checks that should hold: the rest says nothing about a faulty model.
        text = re.sub(r"^run\s+\w+\s*\{.*?^\}[^\n]*$", "", text, flags=re.M | re.S)
        text = re.sub(r"^check\s+KnownFailure_[^\n]*$", "", text, flags=re.M)
        folder = out / mutant["name"]
        folder.mkdir(parents=True, exist_ok=True)
        planted = folder / model.name
        planted.write_text(text)
        results = execute(alloy, planted, folder / "out", sorted(checks), args)
        caught = {name for name in checks if results[name]}
        good = caught == set(mutant["caught_by"])
        print(f"  {'ok' if good else 'WRONG':5} fault {mutant['name']}: caught by "
              f"{', '.join(sorted(caught)) or 'nothing'}")
        if not good:
            problems.append(f"fault {mutant['name']}: expected {', '.join(mutant['caught_by'])}")
    return problems


def run_referee(alloy, referee, model, out, allow, args):
    """Return the list of problems from a referee run."""
    out.mkdir(parents=True, exist_ok=True)
    clauses = [{k: v for k, v in entry.items() if k != "model"}
               for entry in allow if entry["model"] == model.stem]
    allow_file = out / "allow.json"
    allow_file.write_text(json.dumps(clauses, indent=2))
    solver = ["--solver", args.solver] if args.solver else []
    proc = subprocess.run(
        [sys.executable, str(referee), str(model), "--out", str(out), "--alloy", alloy,
         "--jobs", str(args.jobs), "--timeout", str(args.timeout), "--allow", str(allow_file),
         *solver],
        stdout=subprocess.PIPE, text=True)
    if proc.returncode not in (0, 1):
        return [f"referee exit {proc.returncode} (tool error or inconclusive), see {out}"]
    return [f"referee: {line}" for line in proc.stdout.splitlines() if line.strip()]


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("models", nargs="*", help="model names, such as UpdateLife (default: all)")
    parser.add_argument("--out", type=Path, default=REPO / "target" / "alloy")
    parser.add_argument("--jobs", type=int, default=1, help="parallel Alloy processes of the referee")
    parser.add_argument("--timeout", type=int, default=900, help="seconds per command")
    parser.add_argument("--solver", help="SAT solver, such as glucose (default: Alloy's own)")
    parser.add_argument("--skip-referee", action="store_true", help="only run the commands and the faults")
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)

    # alloy-capped reads $ALLOY_BIN too, as the Alloy to start: it must not find itself there.
    wanted = os.environ.pop("ALLOY_BIN", "alloy")
    alloy = shutil.which(wanted)
    if not alloy:
        die(f"no Alloy at `{wanted}`: set $ALLOY_BIN or put `alloy` on PATH")
    referee = Path(os.environ.get("ALLOY_REFEREE",
                                  REPO.parent / "tauten/tools/alloy-referee/referee.py"))
    if not args.skip_referee and not referee.is_file():
        die(f"no referee at {referee}: set $ALLOY_REFEREE")
    allow = json.loads((HERE / "referee-allow.json").read_text())
    mutants = json.loads((HERE / "mutants.json").read_text())

    available = {p.stem: p for p in sorted(HERE.glob("*.als"))}
    for entry in allow + mutants:
        if entry["model"] not in available:
            die(f"referee-allow.json or mutants.json names an unknown model: {entry['model']}")
    unknown = set(args.models) - set(available)
    if unknown:
        die(f"unknown model: {', '.join(sorted(unknown))}")

    failed = False
    for name in args.models or available:
        print(f"{name}", flush=True)
        problems = run_commands(alloy, available[name], args.out.resolve() / name / "base", args)
        problems += run_mutants(alloy, available[name], args.out.resolve() / name / "faults",
                                [m for m in mutants if m["model"] == name], args)
        if not problems and not args.skip_referee:
            problems = run_referee(alloy, referee, available[name],
                                   args.out.resolve() / name / "referee", allow, args)
        for problem in problems:
            print(f"  FAIL  {problem}")
        failed |= bool(problems)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
