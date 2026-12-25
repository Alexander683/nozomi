#!/usr/bin/env python3
"""Parses every `.nz` and `.nzi` file of the repository, and lists those that
the compiler reads without a syntax error and this grammar doesn't.

    cargo build
    editors/tree-sitter-nozomi/test/check.py

Needs the `tree-sitter` command. It first makes `src/parser.c` again, and says
so if the one in git was old.
"""

import json
import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

GRAMMAR = Path(__file__).resolve().parent.parent
REPOSITORY = GRAMMAR.parent.parent
NOZOMI = REPOSITORY / "target/debug/nozomi"

# These have no syntax error, but aren't Nozomi either.
KNOWN = {
    # `match slot with …)`, where the `…` stands for the arms.
    "crates/nozomi_syntax/tests/fixtures/loops-recursion-and-closures.nz",
    # `next if n == 1`, an old spelling that the compiler only knows to explain it.
    "tests/type-errors/old-next.nz",
}


def run(*command, **options):
    return subprocess.run(command, capture_output=True, text=True, **options)


def has_syntax_error(file):
    lines = run(NOZOMI, "check", "--json", file, cwd=REPOSITORY).stdout.splitlines()
    return any(error["code"] == "syntax" and error["file"] == file for error in map(json.loads, lines))


def main():
    if not NOZOMI.exists():
        sys.exit("there is no target/debug/nozomi: run `cargo build` first")
    parser = GRAMMAR / "src/parser.c"
    before = parser.read_bytes()
    subprocess.run(["tree-sitter", "generate"], cwd=GRAMMAR, check=True)
    is_old = before != parser.read_bytes()

    files = run("git", "ls-files", "*.nz", "*.nzi", cwd=REPOSITORY).stdout.split()
    with tempfile.TemporaryDirectory() as folder:
        paths = Path(folder) / "files"
        paths.write_text("".join(f"{REPOSITORY / file}\n" for file in files))
        # The built parser goes there too, not into the cache of the user.
        env = {**os.environ, "TREE_SITTER_LIBDIR": folder}
        output = run("tree-sitter", "parse", "--quiet", "--paths", paths, cwd=GRAMMAR, env=env)
    failed = {}
    for line in output.stdout.splitlines():
        if found := re.match(rf"{re.escape(str(REPOSITORY))}/(\S+)\s.*\((ERROR|MISSING.*?) \[(\d+), (\d+)\]", line):
            failed[found[1]] = f"{found[1]}:{int(found[3]) + 1}:{int(found[4]) + 1}: {found[2]}"
    if output.returncode != 0 and not failed:
        sys.exit(output.stdout + output.stderr)

    with ThreadPoolExecutor(4) as pool:
        broken = {file for file, is_broken in zip(failed, pool.map(has_syntax_error, failed)) if is_broken}
    valid = len(files) - len(broken)
    wrong = failed.keys() - broken
    print(f"{valid - len(wrong)} of {valid} files parse without an error")
    print(f"{len(broken)} more have a syntax error for the compiler as well")
    for file in sorted(wrong):
        print(failed[file], "(known)" if file in KNOWN else "")
    if is_old:
        print("src/parser.c was old: commit the new one")
    sys.exit(is_old or wrong != KNOWN)


main()
