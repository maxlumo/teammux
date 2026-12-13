  # The ONE reader of an agent's idle (ruling 285-16 (3)), moved out of long-echo-lib.sh byte for byte; live-check.sh
  # reads this file once, before any check, so every check and every file it reads calls it.
  # idle <agent>: the product's structured answer (tmm agent list's JSON), the agent's NAME compared exactly (ruling
  # 285-16 (3): a pattern over the printed list matched another agent's name suffix): 0 its state is idle, 1 it is
  # another of the product's five states (telemetry's derive: running, waiting, idle; projects/exited.rs: starting,
  # exited; a row in scripts/long-echo.test.ts holds this list equal to the product's), 2 the read failed, the
  # answer is not the list, the product says its own observation is not conclusive (hub_rpc.rs roster_with: 'panes'
  # is 'ok' only then; 'failed' or 'absent' means its rows are no reading), the agent is not in it exactly once, or its
  # state is no word of the five.
  idle() { local l; l=$(tmm agent list --project live --output json) || return 2; node -e 'let j; let a; try { j = JSON.parse(require("node:fs").readFileSync(0, "utf8")); a = j.agents; } catch { process.exit(2); } if (j === null || typeof j !== "object" || j.panes !== "ok") process.exit(2); const m = Array.isArray(a) ? a.filter((x) => x !== null && typeof x === "object" && x.name === process.argv[1]) : []; if (m.length !== 1 || !["running", "waiting", "idle", "starting", "exited"].includes(m[0].state)) process.exit(2); process.exit(m[0].state === "idle" ? 0 : 1);' "$1" <<<"$l"; }
