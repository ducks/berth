# Benchmarking a Freenet workload

Use the v20261227.0.0 checkout on x86_64 Linux. In nix develop, from the
repository root, use an optimized binary and a quiet machine.

    make release
    cd examples/distributed
    ../../target/release/berth bench
    ../../target/release/berth bench --runs 5 --warmup 1 --json > before.json
    ../../target/release/berth bench --runs 5 --warmup 1 --baseline before.json --budget budget.toml
    ../../target/release/berth bench recovery.toml --runs 3

Without a scenario the workload checks connectivity, restarts node 2,
then checks connectivity again. Each trial includes startup and shutdown.
Pass a scenario to measure your own workload. The selected manifest
supplies network settings. Use --file to override discovery. Scenario,
baseline and budget paths are relative to your shell. Contract paths
are relative to the manifest. To measure cross-peer state checks and
publisher disappearance from the repository root run

    make fixture release
    target/release/berth --file tests/contract/berth.toml bench tests/contract/disappearance.toml

Berth stages a network-only manifest, normalized scenario and any WASM
inputs once. It never runs application builds or alters the project's
active lab. Every trial starts fresh peers and uses the disposable scope
described in docs/scenarios.md. Use trusted fixtures. Time, host caches,
peer routing, identity generation and traffic faults can vary. No result
establishes deterministic execution or permanent replication.

## Reading results

Use 1–30 measured runs (default 3) and 0–5 optional warmups (default 0).
All trials are sequential. A failed assertion, startup or shutdown stops
the series and returns nonzero, including during warmup. JSON retains
partial trial evidence. Only successful measured runs enter statistics.
N counts available observations. Median averages the middle two values
for even counts. P95 is nearest rank, so it equals the maximum for small
samples. Use enough repetitions before interpreting tail latency.

| Metric | Meaning |
| --- | --- |
| startup_ms | Trial manifest and lock preparation, tool checks, bootstrap, readiness and owner verification, including any retry |
| step_1_connected_ms etc. | One-based scenario action timing including client launch, polling and retries |
| shutdown_ms | Stop, wait and verify the trial lease is released |
| total_ms | Elapsed trial from setup through shutdown, including the readiness memory probe. Excludes fixture staging, final disk scan and temporary directory deletion |
| child_cpu_ms | Change in Linux RUSAGE_CHILDREN user plus system time, rounded up to milliseconds. Covers waited children and descendants whose CPU time was passed up through waits. Excludes the measuring CLI itself |
| ready_rss_bytes | Sum of VmRSS for the verified supervisor's node children at startup. Shared pages can count multiple times. This is a single sample, not a peak |
| storage_bytes | Allocated file blocks under the stopped trial's node directory including logs. Filesystem and sparse allocation affect results |

Timings truncate to whole milliseconds. Missing OS observations are
omitted from the sample. Their summary count can be lower than the run
count. Missing budgeted observations always fail the check.

## Resource ceilings and comparisons

    schema_version = 1

    [max]
    startup_ms = 90000
    ready_rss_bytes = 536870912
    step_2_restart_ms = 35000

Use nonnegative integer limits. Unknown keys, actions at the wrong index
and empty budgets fail before provisioning. Each ceiling applies to the
maximum over measured runs. Equality passes. Budget violations return
nonzero with the measurements. These are reporting thresholds. They
do not configure cgroups or stop a trial from consuming resources.
Use CI timeouts for the complete command.

--baseline accepts a passing --json report (up to 8 MiB) with matching
platform, node count, runtime version labels and workload fingerprint.
The BLAKE3 fingerprint covers the staged filenames and bytes including
the project name and WASM fixtures. Berth checks summary consistency
against the stored samples. Median deltas are current minus previous,
in each metric's units. A positive delta alone does not fail CI.
Keep host hardware, kernel, build profile, toolchain, filesystem, load
and run counts comparable. The report cannot enforce these conditions.

JSON schema_version 1 includes berth, platform, kernel, parallelism,
scenario, nodes, workload, versions, runs, warmup, samples, metrics,
limits, median_delta, errors and passed. Each sample has warmup, values
and failure. Input errors go to stderr. See docs/research/milestone-6/
for measured examples. Do not redirect output over your baseline file.

## Compatibility matrix

    berth compat
    berth compat --nodes 3,5 --runtime-bin ./pair-a --runtime-bin ./pair-b --json

Without a directory, use the installed tools on PATH. With one or more
directories, select only those trusted pairs. Each directory must contain
executable freenet and fdev files or symlinks. Berth places only the pair
in a temporary bin directory ahead of PATH. Version probes run on the
host. Never supply untrusted binaries. Nothing is downloaded.

No project is needed. Each combination runs the default benchmark once
in a fresh project. A failed combination is recorded and the matrix
continues, returning nonzero overall. The default counts are 3 and 5.
Use 2–16 nodes per cell and at most 32 cells. JSON schema_version 1
contains passed and cells with runtime, nodes, versions, passed, error
and duration_ms. An early failure can leave version labels or duration
unavailable. A passing cell covers bootstrap, diagnostics, individual
restart and cleanup. Contract and browser compatibility need separate
tests. See docs/compatibility.md.

SIGINT or SIGTERM stops the matrix after the active child winds down.
Berth forwards cancellation to that child and waits for trial cleanup.
An in-progress startup or restart can delay exit. The command returns
nonzero and JSON includes the cells attempted so far.
