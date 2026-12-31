# Lighthouse field test · 2026-12-30

Checkout based on 3bacfa8 with the earlier experiment edits intact. A
release build ran on two independent NixOS KVM guests on one x86_64
machine. The harness adjusted the ELF interpreter and library paths for
NixOS. Both guests used Freenet 1.0.0 and fdev 0.3.344. Their executable
SHA-256 values are in every report. East ran the controller and an SSH
worker. West ran a second SSH worker and a separate control lab.

## Observations

| Run | Elapsed ms | Observed result |
| --- | ---: | --- |
| [Normal](../research/lighthouse/normal.json) | 9278 | A and B on west, B again after publisher exit, B through fresh east reader |
| [Interruption](../research/lighthouse/interruption.json) | 13867 | Same checks with 2 ms relay delay and 3500 ms cut, seven dropped datagrams |
| [SSH interrupted](../research/lighthouse/transport.json) | 8035 | Killed the guest adapter's own SSH client during isolation, partial startup rolled back |
| [Worker crash](../research/lighthouse/crash.json) | 9182 | Killed the adapter's own unshare child during isolation, worker disconnected |
| [Runtime mismatch](../research/lighthouse/mismatch.json) | 4373 | Wrong fdev on west rejected by hash at preflight |
| [Cancellation](../research/lighthouse/cancellation.json) | 21883 | Both leases active, TERM during publication, failed job and cleanup |

All six reported both directories absent. The driver repeated down twice
after each positive run. It compared management routes, the control
generation, connectivity and fault state between cases. During the live
cancellation case it checked both hosts for exposed API TCP and peer UDP
listeners. The namespace guard on every launch required PID 1, a new
network namespace, only loopback and a failed external route lookup.
No public request was sent. These are sampled checks, not packet capture.

The first exploratory run reached B but timed out after publisher loss.
Node 2 had been the only reciprocal path between 1 and 3. The runner now
requires 1–3 before adding 2 and before publication. In the two positive
reports the graph before PUT was 1–2 and 1–3. After killing 2 and adding
4 it was 1–3 and 3–4. The 150 second deadline includes SSH setup.
GET assertions used 30 second windows and topology used 40 seconds.

## Synthetic destination

Both successful runs returned this full Freenet contract instance ID.

    CABTRAGHZGTBAgnSm21NckykeM9NX2vdJoR9XGyt9VZ7

| SHA-256 input | Digest |
| --- | --- |
| Placeville Wasm | 0821dbd5cb49305e0ea5cb6c46277885d7d6211d50a68e8a5881e201474ef493 |
| Complete A state | dd0be89496da0da02417c587cbcbaacb9e22e205c65f6e3fca5c9751bfff5e1e |
| Complete B state | ce5f24068eb428b16542d60909247b29bf85c0e47c68ed79533781553490b039 |

The existing Placeville contract merged the two entries under one ID.
The independent GET digest agrees with the [handoff](../../examples/lighthouse/README.md).
This proves retrieval through the specified peers for these trials. No
external recipient, physical machines, persistent storage after shutdown,
public bootstrap, or downstream delivery was tested. Repeat the
[operator walkthrough](../lighthouse.md) on two physical machines next.
