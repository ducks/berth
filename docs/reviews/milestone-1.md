# Milestone 1 implementation audit

Baseline 9131182 on x86_64 Manjaro Linux 6.6.162-2. Both make ci and
nix develop -c make test-freenet passed before changes. Observations below
distinguish source review from reproduced failures. See the original ADRs
and docs/research/baseline-performance.md for context.

## Findings and verification

| Severity and location | Evidence or reproduction | Expected behavior and implemented remedy | Regression and limits |
|---|---|---|---|
| High, src/state.rs and runtime.rs | In a disposable stopped project put a sibling file beside node-1 and request volume removal. The old recursive remove checked only its parent. Editing saved persistent to false could also authorize implicit deletion. | Preserve foreign resources and persistent intent. Check node names and types, known top-level contents, private directories, links and file ownership before deletion. Require matching current intent for automatic ephemeral deletion. | tests/cli.rs refuse_unexpected_volume_and_changed_policy. Real cleanup revealed upstream .cache and .local directories, now permitted. Files inside reserved data trees are managed contents. No protection against an adversarial same-user writer. |
| High, src/state.rs and runtime.rs | Moving lease while active let active() create an unlocked replacement. The old RPC accepted a socket without matching it to the project. | Preserve ownership across accidental metadata damage. Hold a second lock on owner, detect live endpoints, match peer credentials, cwd, open lease or owner inode, supervisor invocation and namespace PID 1. Pin the live process with pidfd. | developer.py moves both lease and control, attempts execution and deletion, restores them and verifies continued operation. Losing the whole directory or replacing every witness still requires manual recovery. |
| Medium, src/freenet.rs and graph.rs | A fabricated table with a correct local port but conflicting identifier passed the old port-only check. Unknown, incomplete and asymmetric observations were hard to explain. | Match diagnostic identity to both endpoint and reported peer ID. Share one ordered graph, deduplicate edges, identify absent evidence, reject conflicting identities and require a reciprocal path to every node. | Unit chain, ring, split, missing, duplicate, escaping and parser cases. Sequential snapshots can still disagree. During development a real contract exposed a second table that broke strict parsing. A blank line now ends the network section. Real tests restart after PUT. |
| Medium, src/runtime.rs | PID 1 previously checked only direct node handles. Run an exec shell that backgrounds a short sleep and exits. During implementation wait_timeout's SIGCHLD handler interrupted the new poll and shut down the network with EINTR. | Reap adopted processes without consuming a managed child's status, retry interrupted waits and accept calls. Poll on requests instead of sleeping before accept. | developer.py checks the orphan disappears from private procfs. real.py kills one node by verified pidfd and restarts it. Reaping pauses during bounded synchronous RPCs. |
| Medium, src/main.rs and freenet.rs | Remove both tools from PATH. Doctor returned only the first error. A strict literal banner rejected newer patch releases. | Collect independent checks, return a failing JSON report and classify tested versus unverified versions. Keep actual readiness probes. | tests/cli.rs and banners test. Combined namespace creation failure can mask later probe stages. New upstream output may still require adapter changes. |
| Usability, src/main.rs and flake.nix | Node ports were private with instructions to manually select a host PID. nix develop supplied dependencies without the wrapped CLI. | Offer verified entry, explicit restricted loopback forwarding, structured inspection, generated completions and the wrapped binary in the shell. | tests/integration/developer.py, CLI snapshots and Nix smoke checks. Actual Freenet browser authorization remains untested. |

## Checks retained

* Detached setsid and unshare survive CLI exit. PID 1 owns Child handles.
  TERM targets only unreaped direct children, then a deadline permits kill
  and wait. Linux destroys namespace residents on PID 1 loss. A stopped
  record conveys saved intent only. No disk PID influences a signal.
* The canonical manifest path in owner distinguishes equal names. An exclusive
  file lock serializes transitions. Dropping it on failure releases the lock.
  Schema 1 compares the entire resolved manifest. Temporary file sync, rename
  and directory sync protect metadata. Malformed records block destructive
  work. Stop can still contact a live owner. Data and keys survive stop and
  ordinary persistent down. Logs are local, with bounded reads and retention
  dependent on upstream rotation.
* CLI pipe loss before startup acknowledgement rolls provisioning back.
  After acknowledgement a successful detached environment may remain.
  An accepted shutdown proceeds even when its client disconnects. Interrupt
  before submitting the request can leave the environment running. Retry
  stop. failure.py exercises cancellation with TERM, failed spawn, collision,
  timeout, concurrent commands, PID 1 loss and ephemeral cleanup. Signal
  delivery at every possible instruction boundary has not been tested.
* Inspected the real loopback interface, empty route table, distinct namespace
  inodes, generated configuration and scrubbed environments. real.py uses
  unrelated user configuration and a host UDP sentinel. Gateway discovery
  uses node-1's public transport key. An explicit relay creates one host
  listener without adding any network link.
* Process presence, successful fdev diagnostics and reciprocal graph reachability
  are different observations. No separate bare TCP liveness claim is made.
  The Wasm test checks actual state on distinct peers. It does not demonstrate
  durable replication on every node or general application readiness.
