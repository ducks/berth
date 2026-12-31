# Placeville without P or W · 31 December 2026 UTC

A new peer discovered the bulletin and verified the publisher with both
the publishing peer and the original warm gateway offline. All seven
trials reaching this outage succeeded. **Seven of eight measured trials
passed overall.** The eighth failed before shutdown and remains in the
denominator.

[Run the control](../../lighthouse-suite.md#stop-the-publisher-and-the-warm-bootstrap) ·
[Timing report](report.md) · [Product outcomes](results.json) ·
[A receipts](dual-a-1/events.json) · [B receipts](dual-b-1/events.json) ·
[Failure](dual-b-2/events.json)

| Final revision | Completed trials | Cold verification ms in trial order |
|---|---:|---|
| A, bridge closed | 4/4 | 3722, 3569, 3560, 4146 |
| B, bridge reopened | 3/4 | 35230, unrun, 3503, 3943 |

These are separate local trials with fresh identities. In the B series,
W first verified A then B at the same address, and the signed directory
advanced from revision 1 to 2. The B reader started only after both
shutdowns. It received no copy of A. The first B retrieval took four
feed attempts. The second B trial reached signed directory submission
but the warm subscriber did not confirm the update within 32.666 s.
The receipt does not establish why. No result was inferred for that
trial's cold path. The last pair repeated the walkthrough in the Nix
Lighthouse shell. Rebuilding the aggregate deliberately exits 1 for
the failed trial.

## What this rules out

Neither the still-running publisher nor the live warm gateway was necessary
at retrieval. Both were reaped and both APIs refused connections before and
after each cold read. The directory peer D on node 3 and a second gateway on
node 4 remained available. The latter had joined before publication. Its only
application-independent probe was a connection diagnostic. No prior article
or directory read was issued through node 4. C bootstrapped solely through 4,
verified the signed directory, then verified the signed feed and exact
[article bytes](../../../experiments/lighthouse/fixture/README.md).

W's earlier reads may have seeded other peers. D may have supplied bytes
through 4 or directly after routing. This test cannot attribute storage
to node 4 alone. All peers shared one isolated Linux host. A stronger
control would remove D too and require a fresh lookup with only 4 surviving.

## Development probes

Before these eight trials, both attempts to use an ordinary non-gateway
node 4 failed at cold startup after about 34.6 s. These were bootstrap
failures, with no evidence of article loss. Two further probes failed
launching the standby while another Berth command was starting. The
controller now waits for the second gateway's positive connection
diagnostic before continuing. All four preliminary labs and the eight
measured labs reported successful teardown. The measured trials used the
same role placement. After the first pair the gateway's lifecycle was
changed to close on controller pipe EOF as well as normal cleanup.
