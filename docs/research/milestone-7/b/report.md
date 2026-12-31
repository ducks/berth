# recovery

x86_64-linux · 6.6.162-2-MANJARO · Berth 20261227.0.0

v1: first reciprocal graph probe after confirmed heal, milliseconds

| Case | Attempts / planned | Passed | Failed | Blocked | Timed out | Canceled | Unstarted | Cleanup failures | Samples | Median ms | Range ms | Raw lines |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| n5-h2000 | 2 / 2 | 2 | 0 | 0 | 0 | 0 | 0 | 0 | 2 | 71.5 | 67–76 | [1](trials.jsonl#L1), [3](trials.jsonl#L3) |
| n5-h500 | 2 / 2 | 2 | 0 | 0 | 0 | 0 | 0 | 0 | 2 | 81.5 | 79–84 | [2](trials.jsonl#L2), [4](trials.jsonl#L4) |

Phase medians in ms, with range and sample count

| Case | Startup | Exposure | Restart | Shutdown |
|---|---|---|---|---|
| n5-h2000 | 1412 (1383–1441, n=2) | 2134 (2118–2150, n=2) | 1631.5 (504–2759, n=2) | 2048 (2048–2048, n=2) |
| n5-h500 | 1456 (1454–1458, n=2) | 670.5 (662–679, n=2) | 4641.5 (4333–4950, n=2) | 2048 (2045–2051, n=2) |

Samples cover completed recovery probes only. See [trial evidence](trials.jsonl) for startup, fault exposure, restart and shutdown.
