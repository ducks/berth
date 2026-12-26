# 0007 · Keep the project namespace owner

Accepted for developer access. Extend PID 1. Its lifetime already matches
the project, and it can verify a live node, retain relay registrations and
reap adopted descendants. A separate berthd would duplicate the ownership
and failure paths. A CLI alone cannot keep direct node handles after exit.
fdev diagnostics and the upstream test harness supply no equivalent durable
project attachment. Manual nsenter by numeric PID leaves an identity race.

Use the existing socket inside the private 0700 directory. Validate the live
peer in the calling CLI and pin its pidfd before a version 1 Attach exchange
on that same connection. PID 1 checks saved intent and node liveness. No
command strings, shell, private key or executable dispatch pass through IPC.
A single-threaded client enters with setns, then spawns the exact argv.
The relay retains only the control connection and host listener across
entry into user and network namespaces. The host listener stays associated
with its creation namespace. A new connection always dials one fixed
private IPv4 loopback address.

One bounded JSON request per stream, 4096 byte read cap, two-second server
socket timeouts, serialized lifecycle work, bounded readiness deadlines and
at most 32 registered forwards. Relay EOF unregisters on the next request.
Project shutdown closes all links. A foreground command dies with its PID
namespace. Full restart requires reconnecting. No persistent relay records
or management TCP port. Older workers can still be stopped. Restart them
before using new access or peer identity fields.
