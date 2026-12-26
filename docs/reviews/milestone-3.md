# Milestone 3 · Watch a Freenet lab run

Baseline 9cc4906 on main, DateVer 20261226.2.0. The checkout had ps, peers, topology,
apps, logs and watch, with no top command. Before editing, make ci passed (21 tests)
and make demo passed with five real nodes (1545 ms startup).

## Observation budget

|Field|Evidence and meaning|Cost and freshness|Unavailable|
|---|---|---|---|
|Project, path digest, requested nodes, app names|Validated selected manifest and hash of canonical filename|Once on open|Invalid project exits|
|Generation and lab state|Verified supervisor lifetime digest and Inspect, saved state when inactive|One bounded local socket call per cycle|Unknown runtime, no cached liveness|
|Process, role, peer ID, response, reported count, adjacency, reciprocal and one-sided links|Supervisor child status, launch index, fdev network diagnostics and Graph identity checks|Parallel subprocess per node inside existing lab per Inspect, wall timestamp per row|No answer differs from zero links. Incomplete graph has unknown connectivity|
|Build index, unfinished marker|Recorded artifact digest and attempt marker|Small local metadata per app each cycle|No artifact revalidation, missing index is unknown|
|Last deployment, mode, independent reader, time, pending revision|Deployment journal, with verification scoped to that revision and contract|Historical metadata each cycle|Current availability unknown. Pending never inherits proof|
|Preview listener present|Supervisor live preview entry|Included in Inspect|No browser probe|
|Attempts, result, category, exit code|Bounded local writer journal|96 recent attempts, best effort, elapsed milliseconds|Started without finish is unconfirmed|
|Node activity|Viewer changes and counts of complete log records by severity|32 KiB per node per cycle, timestamp at collection|Missing file reported, skipped bytes counted|
|Sample time, duration, age|Unix milliseconds and local monotonic clock|Per collection, age advances during freeze|Stale display after three seconds|

No source establishes request rates, replication, message delivery, traffic, browser
success or application latency. No application content is requested.

## Reproduce

From this checkout on x86_64 Linux with the usual namespace capabilities,
run make test-top for the shortest disposable exercise. For the interactive
version use two terminals as in docs/getting-started.md. Run berth top in the
second terminal while the first runs berth stop, then berth start. Use q
to return to the shell. Check berth ps before berth down --volumes in the
disposable lab. docs/reviews/top.json is an actual three-node capture.
It shows two mutual edges in a connected chain.

For the application demo review examples/upstream/README.md and the fetch
script first. From the root, enter nix develop .#guestbook -c nu and run
make fetch-raven. Review the pinned tree and host build scripts before
make test-raven. The fixture uses a temporary clone and local trust record.
For manual edits use the retained-lab instructions in the Raven README,
run berth watch, and open top in the same project in a second shell.
For River follow examples/upstream/river/README.md including dx and the
separate review step, then make test-river. Neither browser needs a host
node API. These builds use ordinary host network access.

## What changed

The supervisor already reaped diagnostic children and authenticated project
access. Its socket supports Inspect, but normal discovery can create lease
files. The viewer checks ownership without creating them. No long-held
lifecycle or app lock, browser, approval, publisher or new daemon is involved.
The existing apps command also hashes artifacts. The dashboard instead
checks the index digest against its file map, validates public IDs, and
compares the saved gateway with the local identity. Manifest names are
strictly validated. No invitation, authority, CLI argument, environment
value, raw error or log line is used for display. Local metadata is evidence
from a trusted project, not a signed record.

One worker sends at most one request at a time, normally every second.
Inspect runs up to 16 parallel per-node diagnostics under a shared one-second
budget. A failed probe leaves the other rows available. The nonblocking
viewer caps the reply at 1 MiB and waits up to 1450 ms, checking cancellation
at most 40 ms apart during reads. It drops the last live rows on failure
and backs off to four seconds. A command queued behind a busy supervisor
can time out. Already accepted work can finish inside the supervisor.
Local file reads use size and type checks. There is no hard deadline against
a hung kernel filesystem. Use local storage.

The worker keeps only the latest sample and coalesces refresh requests.
Freeze affects display only. The 64-entry node event queue and log cursors
reset across namespace changes. Replacing a child resets that node's cursor
and events. A new cursor can see historical records still present in the
current file. A 32-byte overlap detects most copy-truncation. Rotation can
lose intervening records. Only the first 96 bytes of a split line are kept
for classification. The first pass reads the latest tail. The journal is
separate from deployment state. Watch stdout previously carried completion
messages only. The writer now keeps one row per attempt, initially started
and then updated in place by atomic replacement. A failed write can leave
an earlier or incomplete observation. Only host builds and attempts from
the active namespace appear. A failed build has no new artifact ID.

## Real application evidence

Raven at 64af2f6c4adc37545f626f233329273bb0c0e839 passed three times. Lab Firefox
posted, a separate node-3 GET found the marker, a heading changed under
watch, and an intentionally invalid Svelte script failed. The viewer
reported syntax and exit 1. The prior page still opened with the original
post in a fresh browser. Restoring the file produced a new successful check.
The original marker survived a persistent restart and a second peer read.
That last claim comes from the integration test, never from top.

These 120×36 tmux captures show the third run in light mode during
failure and after repair and persistent restart. The project digest
stays fixed while the generation changes. Old log records are explicitly
historical. Styling and trailing blank rows were removed.

```text
running  14ms  raven  8ff328788644  75ms
1 Overview   2 Nodes   3 Apps   4 Events     [Overview]
connected yes   3 reciprocal   0 one-sided   0 unmatched    3 requested    e9cdc757ddd6cec487fb5d2d   16:32:03 UTC
raven  Build Failed · syntax error in build input (exit 1)
  NODE     ROLE    PROCESS PROBE   N  AGE       OBSERVED
› node-1   gateway running ok      2  18ms      node-2,node-3
  node-2   peer    running ok      2  24ms      node-1,node-3
  node-3   peer    running ok      2  20ms      node-1,node-2
  APP          BUILD      LAST VERIFIED / MODE / READER
  raven        Failed     ce3e147d38 web-container / node-3 16:31:38 UTC
RECENT UTC   0 dropped   170661 bytes skipped
16:31:58 error raven      Build Failed · syntax error in build input (exit 1)
16:31:38 info  raven      Deploy Ok
16:31:36 info  raven      Build Ok
16:31:20 info  raven      Deploy Ok
16:31:20 info  raven      Build Ok



















j/k move  Enter detail  / filter  Space freeze  ?  q quit
```

```text
running  11ms  raven  8ff328788644  63ms
1 Overview   2 Nodes   3 Apps   4 Events     [Overview]
connected yes   3 reciprocal   0 one-sided   0 unmatched    3 requested    85bdbbe507283e4ec749cfdf   16:32:36 UTC
  NODE     ROLE    PROCESS PROBE   N  AGE       OBSERVED
› node-1   gateway running ok      2  16ms      node-2,node-3
  node-2   peer    running ok      2  17ms      node-1,node-3
  node-3   peer    running ok      2  16ms      node-1,node-2
  APP          BUILD      LAST VERIFIED / MODE / READER
  raven        Ok         8ca2aed7db web-container / node-3 16:32:35 UTC
RECENT UTC   0 dropped   458002 bytes skipped
16:32:35 info  raven      Deploy Ok
16:32:34 info  raven      Build Ok
16:32:26 error node-3     2 historical log records
16:32:26 warn  node-3     7 historical log records
16:32:26 error node-2     2 historical log records




















j/k move  Enter detail  / filter  Space freeze  ?  q quit
```

River at ad75507b8433136b85c9cbf2cb077a912076f3f8 built with dx 0.7.10.
Two disposable identities on different peers exchanged a random message
and reply. A fresh browser recovered the reply. A snapshot after the
exchange excluded both test names and the generated marker. The real
website test interrupted a reader after signing an update. The displayed
pending revision had no reader or verification timestamp. Retry reconciled
the journal. Native Placeville passed its shared-register check. The separate
Chromium and Firefox preview suite passed watch recovery, persistence,
independent projects and shutdown during a build.

## Cost

Manjaro x86_64, Linux 6.6.162-2, Intel i7-7700K, 32 GiB, tmpfs lab,
Rust 1.100.1 release, Nix 2.24.9, Node 24.14.1, Python 3.14.1,
Freenet 1.0.0 (7907b3fce619), fdev 0.3.344. Other compilation work ran
concurrently in the first trial. These are local observations.

make measure-top samples /proc every 100 ms for 60 seconds off and 60 on.
CPU uses user and system ticks including waited children, divided by wall
time and expressed as a percentage of one core. RSS sums resident pages of
the supervisor, three nodes and viewer when present. Shared pages can count
twice. Process samples include supervisor children and viewer. Short probes
may run entirely between samples. PTY timings use monotonic time from spawn
to the initial Sampling text and the first node-3 row. Sample durations
come from seven one-shot snapshots just before each trial.

|Trial|First frame / complete (ms)|Collection median (range) ms|CPU off / on|Median lab RSS off / on (MiB)|Viewer RSS min / median / max (MiB)|
|---|---|---|---|---|---|
|1|4.27 / 99.24|106 (90–151)|0.28% / 2.11%|123.70 / 131.61|5.95 / 5.99 / 5.99|
|2|5.12 / 93.12|72 (60–81)|0.22% / 3.33%|125.37 / 133.35|5.89 / 5.93 / 5.95|
|3|8.08 / 99.27|56 (56–58)|0.23% / 2.20%|123.52 / 131.30|5.89 / 5.92 / 5.92|

In all three trials the sampled process count stayed at four off and five on.
Brief fdev helpers were missed by this sampling interval. A stalled control
request left help usable in 0.26, 1.47 and 0.25 ms from key write to observed
output. A synthetic 8 MiB rotated file alongside real nodes took 57 ms
for the whole snapshot in trial two. The viewer skipped over 8 million
bytes and excluded the embedded clipboard sequence and canary. The first two
trials predate the generation digest fix below. Trial three repeated the
large log check in 65 ms after that change.

## Findings and verification

A repeat of make test-top exposed immediate reuse of a network namespace
number across stop/start. Correlating solely on that inode could attach
prior attempts to a new session. The observer and app writers now share
an opaque digest of boot ID, authenticated supervisor PID, start ticks
and network namespace. The live owner still has to pass the existing
credential, pidfd, lease, working directory and namespace checks.
A deterministic test varies each process lifetime input on a reused inode.
The field is for correlation only.

* make fmt, make ci (30 tests including portable CLI coverage), make release,
  make test-top, make measure-top and cargo package --locked --offline
  --allow-dirty were exercised. Initial tests caught a selection anchor
  that refreshed only on keypress and an absolute-path test fixture outside
  the relative directory policy. Both were corrected. All 30 tests
  also passed from the unpacked crate. The Nushell PATH setup,
  JSON pipeline and restart were exercised with the release binary. Tests cover projection
  with missing diagnostics, a changed pending ID, backward wall timestamps,
  rotation, invalid bytes, filter editing and cancellation.
* The PTY suite drives a real three-peer lab, stop/start, q, Ctrl-C,
  SIGTERM, a resize hint and a blocked supervisor. It compares terminal
  attributes, checks alternate-screen exit and probes again. A second
  same-name project verifies --file isolation, public identities and an
  independent journal counter. The viewer does not signal either lab.
* nix flake check initially exhausted the daemon's nearly full tmpfs.
  A client build-directory override was ignored. The flake now links
  the pinned read-only vendor tree via cargoDepsHook, avoiding a writable
  copy. The first link location disagreed with Cargo's expected vendor
  root. Correcting the path allowed nix flake check and nix build --no-link
  to pass. nix develop -c make test-freenet passed lifecycle A–H, cross-peer
  PUT/GET/UPDATE/GET, HTTP and WebSocket relays and failure recovery.
* The upstream.py raven, river and native suites and website.py ran with
  real runtime binaries and disposable checkouts. All three Raven
  runs included the expected compiler failure. The reader outage is a
  controlled fdev client failure against an actual private publication.
  River ran before the generation digest change. The final Raven and
  reader outage tests ran after it. make site-test passed in Chromium and Firefox, both themes and eight
  viewport sizes. No public node API, release, deployment or push was needed.

## Next decision

Determine whether upstream can provide a stable, private, read-only
structured neighbor snapshot without launching fdev for each node.
Measure that before increasing cadence. Application-specific readiness
would require an explicit opt-in probe and a separate privacy contract.
Fault injection, control actions, remote monitoring and host-browser
changes remain outside this milestone.
