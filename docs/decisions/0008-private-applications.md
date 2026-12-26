# 0008 · Private state contracts and a supervised local preview

Accepted for Milestone 2. Retain the project PID 1, version 1 network
record and attach protocol. Add one local operation for a bound listener.
Use separate, versioned build and deployment records. Schema 1 applications
are optional. Older clients reject them explicitly. Keep the previous
network record byte-compatible when absent. This refines ADRs 0006 and 0007.

A native Freenet web container would exercise actual shell and authorization
semantics. Freenet 1.0.0 serves unrelated WebSocket commands on the same
listener. Forwarding it grants more access than intended. A reverse proxy
would need to understand the security boundary across shell, app, grants
and protocol upgrades. We could not verify such a boundary. The existing
foreground relay is useful for the spike, but requires a second live CLI.

Instead, the CLI hands a fresh loopback socket to PID 1 using SCM_RIGHTS.
The project's trusted adapter runs as a direct child with that socket on
stdin. The CLI validates the origin and probes HTTP before returning.
No host relay daemon, node API listener on the host or new outbound route.
The adapter implements only the selected application's operations. Its
behavior is part of the code the user approves. New deployments swap an
atomic revision pointer. Changing a live adapter requires a restart.

Use a separate app lock and pin every private command to the original
namespace. Never initialize over a known deployment. Preserve a journal
before the first write and check independently after any acknowledgement.
Content identifiers come from fdev. A new key needs an explicit migration.
Automatic rollback of distributed writes would be misleading.

See docs/research/milestone-2-browser.md for evidence and open questions.
