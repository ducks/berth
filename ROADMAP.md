# Roadmap

## 0 · Foundation

Feasibility research, upstream compatibility and isolation decisions.

## 1 · Network lifecycle

Declarative private networks, node ownership, connectivity verification
and persistent state on Linux.

## 1.5 · Developer access (20261226.1.0)

Trusted exec, explicit local development relays, identity-aware peer
observations, topology export and lifecycle hardening. See docs/product-status.md.

## 2 · Application lifecycle (20261226.2.0)

Placeville exercises trusted builds, dependency ordering, verified private
state contracts, local preview and foreground rebuilds. See
examples/guestbook/README.md.

## 2.5 · Upstream applications (20261226.3.0)

Lab Firefox exercises real web containers. See docs/reviews/milestone-2.5.md
for Ping, Raven, native Placeville and River. Investigate an upstream
application-only listener before considering ordinary host browsers.
Keep the private API boundary. Dependency locks, migrations and a broader
fixture library remain open.

## 3 · Observability (20261226.3.0)

berth top joins process and peer diagnostics with recent attempts and
historical deployments. Plain and JSON snapshots use the same observations.
See docs/reviews/milestone-3.md. A cheaper upstream diagnostics API and
explicit application readiness evidence would enable richer views.
Traffic metrics, persistent monitoring and lifecycle controls stay out of scope.

## 3.5 · Fault injection and recovery (20261226.4.0)

Partition peer traffic, inject latency or packet loss, crash a peer and
verify recovery. See docs/faults.md.

## 4 · Declarative integration testing (20261226.4.0)

Versioned scenarios, convergence, publisher disappearance, application
invariants, CI reports and a reusable Rust testkit. See docs/scenarios.md.

## 4.5 · Snapshots and reproduction (20261226.4.0)

Stopped lab snapshots, verified restore, portable state, scenario bundles
and fresh experiment replay. See docs/snapshots.md.

## 5 · Developer onboarding and templates (20261227.0.0)

Guided setup, built-in project templates and reusable contract and failure
fixtures. See docs/templates.md.

## 6 · Performance benchmarking and compatibility (20261227.0.0)

Disposable scenario benchmarks, resource ceilings, baseline comparisons,
runtime pair matrices and a NixOS guest test. See docs/benchmarks.md.
Additional production backends remain deferred until a concrete workload
needs one and it can preserve isolation and cleanup guarantees.

## 7 · Declarative experiments (checkout)

Plan, run and compare sequential recovery trials. Keep client-specific
recovery in the optional Operation Lost Duck harness. See docs/experiments.md.
Parallel and multi-host execution remain deferred.

## 7 · CI integration (checkout)

Run a disposable downstream scenario with pinned tools and sanitized reports. See docs/ci.md.

## Two-host Lighthouse (checkout)

Run a fixed Placeville exercise with four peers on two Linux hosts over SSH. See docs/lighthouse.md.

## Longer term

Application registries, general multi-machine scheduling, MCP,
and contributions to Freenet upstream.
