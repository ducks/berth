# recovery

x86_64-linux · 6.6.162-2-MANJARO · Berth 20261227.0.0

v1: first reciprocal graph probe after confirmed heal, milliseconds

| Case | Attempts / planned | Passed | Failed | Blocked | Timed out | Canceled | Unstarted | Cleanup failures | Samples | Median ms | Range ms | Raw lines |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| n5-h2000 | 2 / 2 | 2 | 0 | 0 | 0 | 0 | 0 | 0 | 2 | 75.5 | 74–77 | [1](trials.jsonl#L1), [3](trials.jsonl#L3) |
| n5-h500 | 2 / 2 | 2 | 0 | 0 | 0 | 0 | 0 | 0 | 2 | 84.5 | 81–88 | [2](trials.jsonl#L2), [4](trials.jsonl#L4) |

Phase medians in ms, with range and sample count

| Case | Startup | Exposure | Restart | Shutdown |
|---|---|---|---|---|
| n5-h2000 | 2430 (1476–3384, n=2) | 2155 (2139–2171, n=2) | 374 (273–475, n=2) | 2048.5 (2048–2049, n=2) |
| n5-h500 | 1433.5 (1408–1459, n=2) | 663 (649–677, n=2) | 4282 (4216–4348, n=2) | 2049 (2048–2050, n=2) |

Samples cover completed recovery probes only. See [trial evidence](trials.jsonl) for startup, fault exposure, restart and shutdown.
