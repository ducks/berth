# Recovery experiments · Milestone 7 checkout

Use the current checkout on x86_64 Linux. Run `nix develop` from the
repository root and `make release`. The following commands work in Bash
and Nushell. Use new output names each time.

    target/release/berth experiment plan examples/distributed/experiment.toml
    target/release/berth experiment run examples/distributed/experiment.toml --output target/run-a
    target/release/berth experiment run examples/distributed/experiment.toml --output target/run-b
    target/release/berth experiment compare target/run-a target/run-b
    target/release/berth experiment report target/run-a

Add `--json` to any command. To regenerate Markdown in Bash redirect
report stdout with `> target/run-a/report.md`. In Nushell pipe it to
`save --force target/run-a/report.md`. The report and comparison commands
read only run.json and trials.jsonl and work without Git, peers or River.

## Before execution

Planning reads TOML only. The manifest defaults to the nearest berth.toml
starting at the experiment directory. Pass `--file PATH` relative to the
calling shell to override it. The scenario must be a regular file below
the experiment directory. No parent components, absolute paths or links.
As elsewhere in Berth use trusted directories and tools. Use
`--expect-plan DIGEST` on run to require the reviewed plan fingerprint.
A run always parses and validates again. No project build, helper, saved
approval or credentials are needed. Application definitions are excluded.

The example takes the two minimum partition holds (500 ms and 2 s) through
two repetitions on five peers. For a larger sweep copy the TOML beside
the original, change nodes to [5, 7], partition_duration to ["2s", "10s"],
repetitions to 3 and max_trials to 12. Plan it first. The seventh peer
joins the complement, as does the sixth. All peers take part in both
reciprocal connectivity checks. To change the workload use the underlying
scenario. Version 1 supports the following shape only.

1. Partition a proper group from all remaining peers.
2. Hold the partition for the selected time. The planner inserts this
   wait. Independently require positive kernel drops via the traffic step.
3. Confirm healing and check the entire diagnostic graph.
4. Crash the declared peer, restart that peer and check the graph again.

A graph may retain old links. The recovery metric is the elapsed time
of the first connected step immediately following successful heal,
including retries, truncated to ms. It measures time to obtain evidence.
It cannot date the actual change in reachability or establish delivery.
Exposure sums the hold, traffic observation and heal step durations.
Startup, restart, shutdown and outer elapsed times are separate.

## Limits and repeatability

Use 2–16 peers, positive integer durations in ms or s up to 60 s, at most
64 total trials, parallelism 1 and a trial deadline of 1–900 seconds.
The optional max_recovery_ms is an inclusive ceiling on every measured
trial. A missing required observation fails. It cannot exceed either
the scenario probe timeout or the trial deadline. More general resource
budgets are available in [bench](benchmarks.md).

Node counts and durations sort numerically. Equivalent durations collapse
to the same millisecond value and duplicates are errors. The case label
n5-h500 means five peers and a 500 ms hold. Each repetition gets an rN
suffix. Sort by BLAKE3 of the decimal seed, slash and trial ID to get
the recorded order. Peer timing, routing and message order can vary.

Trial execution requires the same namespaces as [up](isolation.md),
the tested Freenet 1.0.0 and fdev 0.3.344 pair, util-linux, iproute2
and the [traffic control modules](faults.md). Resolve the six tools
once per trial on absolute PATH entries. A separate test CLI uses that
selection and fresh HOME and TMPDIR. The supervisor verifies private
networking before starting peers. No application client runs here.
The existing probe and restart timeouts apply. A deadline or signal
requests cancellation and allows the current operation and owned cleanup
to drain. The scheduling budget excludes that extra time. An unconfirmed
cleanup stops scheduling. Do not force-kill a runner to interrupt it.

## Evidence

run.json holds the effective plan, kernel, platform, CLI digest, version
and invoking checkout HEAD and dirty flag when Git can supply them.
trials.jsonl records completed attempts, selected tool hashes, observed
versions, booleans, phase times and short reason codes. There are no
snapshots, full logs or keys. Review any project labels before sharing.
The BLAKE3 record checksums detect accidental changes. They cannot
authenticate untrusted evidence. summary.json and report.md are derived.
An interrupted run can be read from a complete prefix of the journal.
Missing trials stay unstarted. A malformed line fails validation.
Use a new directory to retry. No resume or overwrite is supported.

Each row shows all outcomes and the sample denominator. The median and
range use completed post-heal probes, including probes before a later
failure. Cleanup failures overlap failed trials. A strict run or report
exits nonzero unless every planned trial passed. Compare requires matching
platform, kernel, workload, deadlines, ceiling and measurement definition.
Version and binary differences are reported. New, missing, incomplete
and incompatible cases fail comparison. A newly failed check against a
passing baseline is a regression. A positive timing delta alone is
informational. Deltas are candidate minus baseline in ms even at zero.

See the [review](reviews/milestone-7.md) for measured costs and the
[optional identity drill](../examples/lost-duck/README.md) for client loss.
