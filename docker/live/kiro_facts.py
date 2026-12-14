# THE ONE PARSER of kiro-cli's engine and version (board #226; board #258, ruling 258-K3 (a)): kiro-v3.sh's and
# kiro-ctx.sh's reports both read it. Its answers are words of a closed set or a version's digits; no command, argument
# or other text is ever printed.
#   version(text): the first version number in 'kiro-cli --version's output (one to three numbers of one to three
#     digits), absent for no text, unreadable for none found (kiro-v3's kiro-version, unchanged).
#   engine(line): v3 for '--v3' or '--agent-engine v3', v2 for '--v2' or '--agent-engine v2', none for neither,
#     absent for no line (kiro-v3's line-engine, unchanged).
#   observed(pid, ps): the engine of the kiro-cli chat process in the pane's process tree. ps is the text of
#     'ps -axo pid=,ppid=,pgid=,tpgid=,args=' and pid the pane's own process. Every process of the tree (the pane's
#     process and all its descendants) whose program is kiro-cli (its first argument's base name begins with
#     kiro-cli) and whose arguments hold the word chat is read; a process whose arguments name no engine (a
#     wrapper) does not decide. One engine named: that word; no kiro-cli chat process: absent; only processes that
#     name none: none; two engines named: unreadable.
#   python3 kiro_facts.py observed <pane-pid file> <ps file> | launch <launch.json> | version <file>: the word on stdout
#     (a version file that does not exist is absent).
import json
import os
import re
import sys


def version(text):
    if text is None: return "absent"
    m = re.search(r"(?<![\d.])(\d{1,3}(?:\.\d{1,3}){0,2})(?![\d.])", text)
    return m.group(1) if m else "unreadable"


def engine(line):
    if line is None: return "absent"
    t = line.split()
    if "--v3" in t or any(a == "--agent-engine" and b == "v3" for a, b in zip(t, t[1:])): return "v3"
    if "--v2" in t or any(a == "--agent-engine" and b == "v2" for a, b in zip(t, t[1:])): return "v2"
    return "none"


def observed(pid, ps):
    kids, args = {}, {}
    for row in ps.splitlines():
        f = row.split(None, 4)
        if len(f) < 5 or not f[0].isdigit() or not f[1].isdigit(): continue
        args[f[0]] = f[4]
        kids.setdefault(f[1], []).append(f[0])
    if pid not in args: return "unreadable"
    tree, todo = [], [pid]
    while todo:
        p = todo.pop()
        if p in tree: continue
        tree.append(p)
        todo.extend(kids.get(p, []))
    words = set()
    for p in tree:
        t = args[p].split()
        if t and os.path.basename(t[0]).startswith("kiro-cli") and "chat" in t[1:]: words.add(engine(args[p]))
    if not words: return "absent"
    named = words - {"none"}
    if len(named) > 1: return "unreadable"
    return named.pop() if named else "none"


def main(argv):
    try:
        if len(argv) == 3 and argv[0] == "observed":
            with open(argv[1], encoding="utf-8") as f: pid = f.read().strip()
            with open(argv[2], encoding="utf-8", errors="replace") as f: ps = f.read()
            return observed(pid, ps) if pid.isdigit() else "unreadable"
        if len(argv) == 2 and argv[0] == "version":
            try:
                with open(argv[1], encoding="utf-8", errors="replace") as f: return version(f.read())
            except FileNotFoundError: return "absent"
        if len(argv) == 2 and argv[0] == "launch":
            try:
                with open(argv[1], encoding="utf-8") as f: text = f.read()
            except FileNotFoundError: return "absent"
            cmd = json.loads(text).get("cmd")
            return engine(cmd) if isinstance(cmd, str) else "unreadable"
    except Exception:
        return "unreadable"
    return "unreadable"


if __name__ == "__main__":
    print(main(sys.argv[1:]))
