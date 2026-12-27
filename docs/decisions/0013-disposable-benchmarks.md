# 0013 · Measure disposable scenarios and check local tool pairs

Reuse the trial ownership and cleanup protocol in ADR 0011. Stage the
network intent, scenario and contract bytes once, then run sequentially
in fresh labs. Include startup and verified shutdown in each measurement.
Keep the developer's running network and persistent state outside the
experiment. A warmup exercises the same checks and can fail the series.

Compare medians only across matching staged inputs, platform and runtime
labels. Keep raw samples so summaries can be recomputed. Host load and
kernel behavior vary, so a delta is informational. Explicit ceilings gate
the maximum of each requested metric. Missing observations fail that gate.
Resource sampling does not impose kernel limits.

Run each compatibility cell in a child CLI with its own tool selection.
Forward cancellation to the owned, unreaped child and wait for cleanup
before returning partial results. A restart smoke test establishes only
the tested lifecycle and connectivity behavior. Contract propagation and
browser behavior require their own scenarios.

Keep the namespace backend until a workload requires another backend
and it can preserve private networking, process ownership and cleanup.
The NixOS guest exercises the packaged CLI under another host policy
using this same backend.
