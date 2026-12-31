# Changelog

## Unreleased

* Run the opt-in two-host Placeville Lighthouse exercise with SSH workers, private UDP relay and cleanup receipts.

* Verify pinned Freenet tools and publish sanitized downstream scenario reports with ci/run.py and a composite action.
* Plan and run bounded recovery experiments. Compare sanitized journals offline.
* Add an opt-in Tributary identity recovery drill using private synthetic rooms.

## 20261227.0.0 · 2026-12-27 UTC · Milestones 5 and 6

* Benchmark disposable scenarios with berth bench, compare reports and enforce resource ceilings. Verify selected runtime pairs with berth compat. Add an opt-in NixOS VM smoke test.

* Create network, recovery, counter and guestbook projects offline with berth new. List starters with berth templates and check prerequisites with berth doctor --template NAME.

## 20261226.4.0 · 2026-12-26 UTC · Milestones 3.5, 4 and 4.5

* Save and verify stopped labs, restore private state in empty projects and replay self-contained scenario bundles. See docs/snapshots.md.
* Run isolated TOML scenarios with berth test. Verify peer recovery and contract state, and export JSON or JUnit reports. See docs/scenarios.md.
* Inject scoped UDP partitions, delay and loss, inspect kernel counters, heal traffic and crash managed nodes. See docs/faults.md.

## 20261226.3.0 · 2026-12-26 UTC · Milestones 2.5 and 3

### Dashboard

* Add a read-only Ratatui viewer and plain and JSON snapshots via berth top.
* Report directional diagnostics, recent log severity counts and build
  outcomes alongside revision-specific independent checks. Keep build
  failure categories and exit codes in a bounded project journal.
* Add real two-lab and terminal tests plus Raven recovery and River privacy checks.

### Upstream applications

* Stage websites and optional packaged delegates. Reconcile private signed
  publications and compare retrieved assets through two peers.
* Add disposable lab Firefox, a headless frame check and separate browser
  and artifact observations. Keep the host preview and relay policy intact.
* Reapprove changed review files and block deploy after incomplete builds.
  Preserve host build exit codes. Add Ping, Raven, River and native Placeville tests.

## 20261226.2.0 · 2026-12-26 UTC · Milestone 2

* Add optional schema 1 applications, explicit host trust, ordered builds,
  private deployment, apps, open and foreground watch. Use up --network-only
  to skip reconciliation. Network identity stays independent of app inputs.
* Add Placeville, an isolated state contract and a project-owned browser
  preview with real peer read-back tests. Restart existing supervisors before
  using open. Native web containers remain outside this release.

## 20261226.1.0 · 2026-12-26 UTC · Milestone 1.5

* Add trusted namespace exec, node-aware fdev settings and foreground
  loopback app forwarding with list and stop.
* Add inspect, peers and topology, including DOT and Mermaid exports.
  Doctor JSON now returns a structured report instead of a string array.
* Cross-check peer IDs, verify live owner handles, reap adopted processes,
  tighten volume deletion and include the wrapped CLI in nix develop.
* Keep manifest and state version 1. Restart older environments before
  using developer access. See docs/compatibility.md.

## 20261226.0.0 · 2026-12-26 UTC

* Adopt daily UTC DateVer for the CLI and Nix package. The network
  configuration and runtime state formats remain at version 1.

## 0.1.0 · 2026-12-26 UTC

Install the freenet-berth package to get the berth executable.

* Introduced schema 1, project discovery, validation, doctor and completions.
* Added private Linux network lifecycle and live peer diagnostics.
* Added Nix packaging and real Wasm propagation, recovery and isolation tests.
