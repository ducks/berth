# Downstream CI verification · 2026-12-29

Local checkout based on b998616 with the existing Milestone 7 experiment
changes. See [the reuse decision](../decisions/0015-downstream-ci.md).
The separate Lost Duck drill belongs to the December 27 work.

## Local measurements

On x86_64 Linux with 8 logical CPUs and 31 GiB RAM, an export of
HEAD:tests/contract with no build output took 12.44 s to build offline
from cached Cargo dependencies. Executing the composite Bash step locally
took 4799 ms on the first run and 4746 ms on repeat, excluding the already
built Berth CLI. Cold here means a fresh consumer directory. OS caches
were warm. Maximum individual child RSS including compilation was
506164 KiB. This does not measure total concurrent memory. The pinned
pair used 154 MiB scratch before trial state.

The following are observed make test-consumer results with Freenet 1.0.0
and fdev 0.3.344 from the locked Nix inputs.

| Case | ms | Exit | Observation |
| --- | ---: | ---: | --- |
| Publisher disappearance | 4711 | 0 | Three convergence checks |
| Repeat | 4654 | 0 | Same assertions |
| Wrong byte through Bash pipefail | 6683 | 1 | Step 3 converge failed, shutdown passed |
| Empty PATH for runtime | 0 | 1 | Missing freenet before launch |
| Two-second deadline | 4158 | 124 | Includes teardown |
| TERM after control socket appeared | 3052 | 143 | Trial and parent directory removed |
| Concurrent disappearance | 4770 | 0 | Default pair |
| Concurrent synthetic Yhteys revisions | 3859 | 0 | Explicit second installation of identical verified binaries |

All cases checked exit status, JSON and JUnit, synthetic secret absence,
unchanged host TCP listeners and UDP bindings for the three peers, and
cleanup. Cleanup requires no remaining child or adopted descendant before
removing the token-owned directory. The existing scenario suite separately
exercises abrupt CLI loss and verifies a control lab. Portable tests inject
private report details, a changed executable and an ownership mismatch.

The GitHub workflow passed actionlint with the custom runner label.
Forgejo and GitLab examples were parsed locally as YAML. No provider,
remote lab, distinct candidate build or Yhteys application ran. Next,
run the same counter fixture against an independently authenticated
candidate on a disposable protected runner and inspect its failure artifacts.
