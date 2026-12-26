# Roadmap

The first release focuses on local Linux networks. Future directions follow.

## 1.5 · Developer access (20261226.1.0)

Trusted exec, explicit local development relays, identity-aware peer
observations, topology export and lifecycle hardening. See docs/product-status.md.

## 2 · Application lifecycle

Define applications, ordered builds, dependency locks and local contract and
web app publishing. Start with one isolated build, publish, read-back and
readiness flow. Verify a web application's origin, CSP, WebSocket,
authentication and delegate grants before adding browser launch. Add fixtures, file watching and automatic rebuilds later.

## 3 · Observability

Explore stats and contracts commands, richer live topology, metrics,
structured diagnostics and a Ratatui dashboard.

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
