# One private scenario in downstream CI

Use a trusted disposable x86_64 Linux runner as a regular user. Supply Python
3.11+, util-linux, iproute2, procfs, executable writable /tmp, Linux user,
network, PID and mount namespaces and child subreaper support. Allow at least
256 MiB scratch per small job in addition to build space and runner memory.
The pair alone occupies about 154 MiB. Fault scenarios have [extra
requirements](faults.md). See [isolation](isolation.md) for the shared
filesystem boundary.

## From a clean Berth checkout

Use the locked Nix development shell, Make and a Rust toolchain with
wasm32-unknown-unknown. The fixture is a standalone consumer in
[tests/contract](../tests/contract). Run from the checkout root.

    nix develop
    make release fixture
    python3 -I ci/run.py --scenario tests/contract/disappearance.toml --runtime ci/baseline.json --berth target/release/berth --timeout 120 --output target/first-run

Expect exit 0 and a summary on stderr. Nodes 1 and 3 must return 41 in hex,
then 42, then 42 again after node 2 crashes. The final graph check measures
connectivity separately. Reads can route or hit caches. Choose a fresh output
for each invocation. No down command is needed. Remove only the report
directory you created when finished.

For a downstream repository, place berth.toml beside the scenario. Build its
Wasm first. Run the same command with the path to the reviewed ci/run.py and
your scenario and pin paths. Use an unwrapped Cargo-built Berth executable
from the reviewed checkout. The Nix package wrapper would override runtime
selection. The runner copies both tools from absolute PATH entries or
exclusively from --runtime-bin DIR and verifies each against the JSON pin
before execution. The [baseline](../ci/baseline.json) pins the executable
bytes extracted by flake.nix. Verify candidate provenance and hashes
independently before provisioning a second pair. Keep pins read-only.

For a synthetic Yhteys topology, copy [examples/ci](../examples/ci) into
a fresh directory and put the built berth_counter.wasm there as counter.wasm.
Select yhteys.toml. Two publishers maintain separate revision counters and
the third peer reads both and checks a change. This covers the peer path
only. Yhteys signing, web publication and aggregation require separate tests.

## Reports and failure handling

* report.json schema 1 contains phase, scenario name once validated, verified
  hashes, probed versions, total duration_ms, indexed action timings and
  statuses when available, failure, cleanup, passed and exit_code.
* junit.xml represents the same steps. A failed preflight or interrupted job
  without a failed step gets a job failure case. summary.md includes a
  reproduction template. Set SCENARIO, PIN, BERTH, optional PAIR and
  NEW_OUTPUT locally to avoid publishing machine paths.
* Use public scenario names. Free-form details, CLI logs, environment,
  contract keys, payloads and [bundles](snapshots.md) stay out of reports.
  For a validation error use berth --file PATH test SCENARIO --check locally.
  Run berth doctor separately for full prerequisite diagnostics.
* Expect 1 for ordinary failures, 2 for usage or output creation errors
  before reporting, 124 for timeout, 130 for INT and 143 for TERM. In Bash
  use set -o pipefail when piping. Allow at least 60 seconds beyond the
  1–3600 second deadline for teardown and reporting, plus build time.
  On interruption the driver asks its child to stop, allows 25 seconds,
  then kills only that direct child if necessary. It waits up to 20 more
  seconds for adopted descendants. Failure to confirm exit or ownership
  leaves the workspace private and fails the job.

### Hard kills

A killed driver cannot guarantee reports or cleanup. Prefer destroying the
single-use runner. For manual recovery, first confirm the job ended and its
dedicated runner cgroup is empty. Match the exact /tmp/berth-ci-TOKEN
directory to the job, verify user ownership, mode 0700 and .owner contents
equal TOKEN. Check berth ps --json from each contained berth-trial directory
with a manifest. Require stopped and no live control socket. Only then
remove that single verified scratch tree. If uncertain, quarantine the
runner. Never use saved PIDs, wildcard deletion or a project-wide down.

## Two-host jobs

Run [Lighthouse](lighthouse.md) separately on trusted runners. Publish only reports/report.json and reports/junit.xml. Keep receipt.json private for recovery. The local composite action does not provision SSH hosts.

## Provider templates

Use the fixture directory as repository root. Preinstall the reviewed
unwrapped CLI on PATH and baseline tools on the runner. Provision the Rust
target, locked build dependencies and Bash. Run only reviewed branches in
single-use runners with read-only checkout access, no deployment secrets,
no privileged mode and no shared writable cache. Treat scenarios, Wasm,
tools and build scripts as executable. Exclude fork and untrusted PR code.

* [GitHub](../examples/ci/github.yml) uses the [composite action](../ci/action.yml).
  Replace REPLACE_WITH_REVIEWED_COMMIT in ducks/berth/ci@REPLACE_WITH_REVIEWED_COMMIT
  with the full 40-hex commit containing ci/action.yml when available.
  Provision /opt/pairs/{baseline,candidate} and matching /opt/pins/*.json.
  For just the baseline omit the matrix and both runtime inputs and give the
  artifact a fixed name. The action itself defaults to one job.
* [GitLab](../examples/ci/gitlab.yml) and [Forgejo](../examples/ci/forgejo.yml)
  use the same reviewed checkout at /opt/berth. Restrict runner access to
  trusted protected refs. Forgejo prints the summary. Configure private
  artifact storage separately if needed.

Run make test-ci-portable offline and make test-consumer in the development
shell for the live checks. Validate the GitHub example with
`actionlint -config-file examples/ci/actionlint.yaml examples/ci/github.yml`.
See [local evidence](reviews/ci-integration.md) for verification limits.
