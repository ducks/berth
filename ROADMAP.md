# Roadmap

The first release focuses on local Linux networks. Future directions follow.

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

## 4 · Distributed testing

Scenario manifests, partitions, delayed delivery, churn, failure injection,
convergence, publisher disappearance, application invariants, CI reports
and a reusable Rust testkit.

## 5 · Portability

Snapshots and restore, state import/export, shareable environments, project
templates, reusable fixtures, additional runtimes and NixOS integration tests.

## Longer term

Application registries, remote development, multi-machine labs, MCP,
reusable GitHub Actions and contributions to Freenet upstream.
