# 0009 · Run the browser on the private side

Accepted for 2.5. Extend ADR 0008 without changing its preview transport.

Freenet 1.0.0 serves a web shell, permission routes and an unrestricted
node protocol on a shared listener. Its gateway role supplies peer
bootstrap. We found no supported app-only host listener. A full TCP relay
would expose unrelated operations. A request filter would need to mediate
cookies, redirects, grants, upgrades and protocol state. Neither is an
acceptable host boundary.

Keep node HTTP and WebSockets private. Reuse verified exec with the lab
session pinned and launch Playwright Firefox only on explicit request.
Use a separate temporary HOME and TMPDIR even for a nonpersistent browser.
Keep the browser in the foreground. No extra daemon, profile reuse,
sandbox overrides or dynamic host listener. The headless check requires
the real shell and its same-site application frame. Browser authority,
contract replication and application success require separate evidence.

Use fdev website and its own local signing key for standard web bundles.
Treat the website directory and optional packaged delegate as one build.
Reuse the deployment journal and compare the retrieved file map with the
staged files. Keep build order, legacy contracts and explicit preview
behavior. Directory and delegate names express the handoff without a
second manifest language. App-specific preparation, SDK calls and
browser tests stay outside Berth. Only review files need a new manifest
field because argv alone cannot pin changing helper contents.

Consequences include extra browser tooling, a shared filesystem, X display
requirements for graphical use, and no ordinary host URL. Revisit only
after a supported scoped upstream path can demonstrate both permitted
operations and denial of unrelated requests. See
docs/research/milestone-2.5-native.md.
