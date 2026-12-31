# Milestone 7 · Declarative experiments and Operation Lost Duck

Fieldwork on x86_64 Manjaro Linux, kernel 6.6.162-2, 8 logical CPUs,
31 GiB RAM, private namespaces and tmpfs. Baseline Berth
b998616cf78d4fc96bc366d8ae0cef893d677813, version 20261227.0.0.
The experiment CLI is local working-tree code on that revision.
The journals identify the actual binary. No release version change.

## Scope

[ADR 0014](../decisions/0014-experiment-matrix.md) records the reuse
decision. Before edits make ci passed 42 Rust tests. A separate
five-peer bench invocation of recovery.toml took 5380 ms. The scenario
runner already validated concrete peer references, launched a fresh
network, checked kernel counters and reciprocal diagnostics and waited
for shutdown. Bench already measured steps, repeated a frozen workload,
computed medians and enforced maxima. Compat exercised tool pairs.
The planner adds typed binding, order, separate trial evidence and
offline comparison. It invokes the existing test CLI for each trial.
Snapshots and replay bundles were excluded because they can contain keys.

## Application inputs

* The local candidate came from Tributary's dist directory. The sibling
  checkout was at a95a63cfbc6081c0d08f32d077bd7b367298b1f2 at inspection.
  The checkout advanced during the drill. The archive digest stayed fixed.
  No signature or build-to-commit attestation was available in the local
  media. We do not equate the candidate with a signed release.
* River 10ec0f3344aee0a57b1c58210c8d5bcbae8a7915 was copied with git
  archive and built offline under Berth's ignored target directory.
  The embedded room contract SHA-256 was
  2ef3c926c0488f1379f0d287bc48573212cc0bf523f09c81134d0383c7acebe1.
  The published upstream CLI available locally had SHA-256
  db730c82ba39073bdd8f879a5052b8dcb5e66a111ad480d16331371317aaf7d9.
  Both reported River 0.2.37. Only the source build offered message
  stdin and neither offered DM stdin. No compatibility switch was used.
* Berth 20261227.0.0, Freenet 1.0.0, fdev 0.3.344, Python 3.14 and
  pyte 0.8.2 drove the client cases. No personal profile or upstream
  source changes were required. The live experiment used the existing
  Berth release binary throughout to keep client and orchestrator
  changes separate.

## What survived

[Lost Duck report](../research/milestone-7/duck/report.md) ·
[per-case observations](../research/milestone-7/duck/trials.jsonl) ·
[input digests](../research/milestone-7/duck/run.json)

All five controls ran in separate four-peer labs. The drill took about
13 minutes in total. Scratch files occupied 46–50 MiB per case after
shutdown, before final removal. Live usage sampled at about 60 MiB.
This excludes toolchain, dependency caches and source builds.

* Bob saw fresh markers attributed to Alice's full per-room verifying
  keys before loss. A blank replacement had no rooms. Joining Builders
  again as Alice without a backup yielded a different signer.
* General alone restored only General. Importing Builders separately
  recovered its owner and member keys. Bob independently saw a new
  PTY-originated marker under Alice's original full key in each restored
  room. The replacement could read an earlier marker in each room.
  That single observation does not establish complete history.
* Removing the replacement executable produced the specific preflight
  failure. Backup hashes were unchanged and no import was attempted.
* The CLI lacked protected DM input. No protected DM was sent, received
  or replied to. Prior sent DM history was unverified. Builders was the
  intended DM carrier. No fallback to message text in arguments was used.

The original client terminated. Its disposable HOME and River profile
were removed. Alice's replacement ran a separately installed binary
with the same inventory digest, fresh HOME, XDG and River directories,
on node 4. An explicit blank-membership check preceded imports.
Bob on node 3 remained available, and the original peer on node 2 and
the rest of the private network survived. The application still needed
the backup for each room, the installer and candidate files, a compatible
River CLI, loader and system libraries, and access to the surviving
Freenet state. No backup was needed for a new signer to rejoin by
invitation. There was no snapshot restore.

This rules out ordinary reuse of the old profile under the tested
procedure. The driver and trusted programs shared a host filesystem.
A separate machine, loss of a peer, personal browser storage, a gateway
session and browser-to-CLI identity export were never tested. Synthetic
bootstrap invitations were positional in River. No invitation, message
body, profile or secret export is part of these results. Each case
verified shutdown, volume removal and deletion of private scratch.

The smallest next step is to test a reviewed River CLI with protected
DM input. Require an independent incoming observation and reply through
Builders, then check outgoing history separately.

## Distributed recovery observations

[Run A](../research/milestone-7/a/report.md) ·
[Run B](../research/milestone-7/b/report.md) ·
[Raw A](../research/milestone-7/a/trials.jsonl) ·
[Raw B](../research/milestone-7/b/trials.jsonl)

Five peers, partition [1, 3] against [2, 4, 5], seed 42, two repetitions
of each hold in each run. Both runs used the same release-profile binary
and schedule on a shared machine. Other builds and isolated tests ran on
the host during measurement. This checks repeatability of the procedure.

| Minimum hold | A median exposure | B median exposure | A probe median | B probe median | B minus A |
| --- | ---: | ---: | ---: | ---: | ---: |
| 500 ms | 663 ms | 670.5 ms | 84.5 ms | 81.5 ms | −3 ms |
| 2000 ms | 2155 ms | 2134 ms | 75.5 ms | 71.5 ms | −4 ms |

Changing hold time changed measured exposure. The longer hold had a
shorter median post-heal probe and faster subsequent restart in these
samples. The seed alternated long and short cases in a fixed order.
With two samples per cell, host load and routing variability, no causal
speedup can be inferred. There was no pass/fail difference. All eight
attempts observed kernel drops, confirmed healing, obtained a reciprocal
graph, crashed and restarted node 2, checked the graph again and shut
down. A graph can retain stale links during a partition. No application
state recovery or replication follows from these observations.

Summed outer trial times were 32.6 and 33.7 seconds. Each output was
about 11 KiB. One five-peer disposable .berth directory sampled during
the smoke run occupied 384 KiB. Neither observation is a peak bound.
Use the larger twelve-trial specification in docs/experiments.md to
exercise seven peers. That expansion was checked offline only.

## Reproduce

In a development shell at the Berth root run the commands in
[the experiment guide](../experiments.md). To inspect the recorded pair
without tools on PATH, use the built CLI.

    target/release/berth experiment compare docs/research/milestone-7/a docs/research/milestone-7/b
    target/release/berth experiment report docs/research/milestone-7/a
    python3 examples/lost-duck/report.py docs/research/milestone-7/duck

For the exact local inputs reviewed here, from nix develop in Bash after
make release, using the existing pyte dependency directory read-only,
run the following once with a new output directory.

    PYTHONPATH="$PWD/../tributary/target/py" make lost-duck ARCHIVE=../tributary/dist/tributary-20261227.0.0-linux-x86_64.tar.gz RIVERCTL=target/duck-river/target/debug/riverctl APPROVE=bac094d66a67de4678e961778739828b02454ccd8d3f519d080581f9bdb4a6a1 OUTPUT=target/duck-rerun

For Nushell, set the variable with
`$env.PYTHONPATH = ($env.PWD | path join ../tributary/target/py)`
and run the same make command without the Bash environment prefix.
For a different candidate or River build use the
[review procedure](../../examples/lost-duck/README.md) first.

## Validation on 2026-12-27 UTC

* Passed make fmt, make ci (47 Rust tests and three portable adapter tests),
  make release, cargo package --locked --allow-dirty --offline, nix flake
  check and nix develop -c make test-freenet. Nix used
  --extra-experimental-features 'nix-command flakes' on this host.
* Passed make test-experiments in a temporary project. Four trials ran
  while a control lab stayed connected with the same generation and no
  faults. SIGTERM during an observed partition left a readable journal
  with one cancellation and one unstarted trial. A separate one-second
  deadline produced a timeout. Cleanup succeeded and no trial directories
  remained. The real scenario and benchmark Python suites passed, including
  their expected failure and interrupt checks.
* Passed make site-test in Chromium and Firefox, day and night, eight
  viewports. The first run found a narrow-screen overflow. Shortening the
  example path fixed it. Nushell regenerated the same Markdown as Bash.
* The adapter checked synthetic canaries and token lines before writing
  observations. Public files were scanned again for sensitive markers and
  machine paths. SHA-256 checks matched the tested candidate, adapter
  and River executable after the run. The [inventory](../research/milestone-7/duck/inventory.json)
  records the candidate's two supplied reference environments and
  separately measured local library hashes. We did not boot those two
  reference images. The installed candidate matched the inventory on
  every trial. No missing dependency was treated as a successful control.

The optional NixOS VM suite, full upstream browser suites and larger
matrix were outside this run. There was no public Freenet access or
external publication.
