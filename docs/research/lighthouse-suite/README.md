# Placeville after shutdown · 31 December 2026 UTC

A new peer found and verified the closure and reopening while the publisher
was offline in **five of five planned local trials**. Two of four measured guest runs also
carried the precise destination through two Tributary terminals and returned
the article bytes through Everyware. Updates were less reliable in extended
experiments. A working read is a short observation of a warm ring.

[Ordered guest receipts](guests/events.json) · [versions and topology](guests/manifest.json) ·
[all measured outcomes](results.json) · [statistics](report.md) ·
[reproduction and controls](../../lighthouse-suite.md)

All 24 recorded runs ended cleanly, including intentional interruption.
The aggregate has 13 complete core observations in 20 eligible runs across
different controls. The four guest attempts occurred during development.
The first and fourth passed. The second stopped at B publication, the third
at directory discovery. The initial pre-schema forward smoke is separate.
The [final guest run](guests-4/events.json) took 3892 and 3682 ms for the
two cold reads and 1324 and 1327 ms for the application reads. It passed
the additional signed feed replay check. Neither directory fetch needed
a retry in that run, so it does not establish that waiting fixed the earlier
failure. The retry-on-ambiguous-submission branch remains unconfirmed live.

## What crossed the boundaries

Run `88de1c7e1d6011d2137703f8` lasted 136.413 s. The directory
`5E63uWUZgTye1AEEFLyLQkHHyLWburaSAKzdRqqYcvQM` changed from signed
revision 1 to 2. Both resolved moist/news to
`693okpPxPd2BjJQn3rGiNfFbJEyoucitkWJCmurfaJW5/news/flood.html`.
The alias stayed fixed. A reader trusting only the location would not
have distinguished the two. Synthetic addresses here are historical evidence.

| Observation | A · closed | B · reopened |
|---|---:|---:|
| Authenticated HTML length | 227 | 211 |
| Cold directory and feed read | 4515 ms | 3632 ms |
| Tributary delivery including River checks | 64115 ms | 41248 ms |
| Everyware application read | 2970 ms | 1939 ms |

Article SHA-256 values in revision order are
`abc0c2fb4bb0b08f3dbed8286174ec2dbe500628a94499a4236cd155dc6061a9`
and `4b829254ec3b209676183688717b4c2f73622c74460281f8b0dab03c35727b9b`.
The cold clients validated signatures using an independently supplied DID.
Everyware transported matching bytes through W. It did no independent
publisher verification. The directory signer authorizes the mapping only.
T1 sent the public target through River and the
controller checked Bob's view against Alice's message. C learned its target
solely from the signed directory. There is no automatic chat-to-feed import.

## Sampling and controls

The planned series comprises local-1 through local-5, followed by local-6
without shutdown. Each used a new lab, publication, directory and reader.
Time from launching C through successful verification, in ms, was
3766, 3872, 3949, 3735, 3844 for A (median 3844, range 3735–3949) and
3691, 3745, 3636, 3594, 3517 for B (median 3636, range 3517–3745).
Four restores reached the six-second CLI diagnostic limit before the
independent managed-graph check passed. No outage trial was dropped.
Additional runs in the aggregate include deliberate failures, evolving
controls and walkthrough repetitions. Do not interpret pooled counts as a
reliability estimate. The aggregate report deliberately exits nonzero.

* All four managed peers lived on east in guest mode, with independent
  C processes created after each crash. W, D and node 4 survived. West
  contained only the isolated SSH client path. W's pre-outage verification
  can populate its cache. No specific peer other than W is proven to have
  served a copy. The strongest competing explanation is a single warm
  bootstrap cache. Next, stop W as well as P and bootstrap C from node 4
  without any prior application reads on that peer.
* The unknown destination and an unconnected fresh reader both returned
  HTTP 503. The early crash still allowed retrieval. The directory publisher
  crash left cached resolution, direct retrieval and a fresh subscription
  working. Replicas can still supply D's data.
* Holding a cut through the entire B submit timed out in both cut-p and
  cut-w. With the cut healed during publication, W saw A during isolation,
  21 packets were dropped, then B verified. The original A directory replay
  was refused. The later feed-replay and restarted runs additionally checked
  Yhteys high-water state against an HTTP simulation serving captured signed A.
  Wrong-signer and modified-body challenges failed in quarantine. The old
  signed state remained readable and B removed the detour asset.
* Interrupted is a deliberate SIGTERM during publish. Concurrent finished
  under a distinct generation. Two subsequent down calls per run succeeded.
  All recorded trials have final cleanup receipts. No long-lived pilot,
  physical deployment, separate chat-seeded cold client or 24-hour retention
  test was performed.

## Failure notes

Repeat with `make lighthouse-suite-local CASE=chat` or
`make lighthouse-suite-guests` using the recorded revisions. On local
chat-timeout and restart-timeout the signed directory update through
Majakka 656500b and fdev 0.3.344 returned a node error at about 30 s.
An updated snapshot was expected. A submission timeout leaves the remote
commit uncertain. New runs check the delivered bytes before retrying the
identical signed envelope once, only when the previous bytes remain.
Guests-2 stopped at Yhteys B publication after 30.3 s. Guests-3 submitted
both updates but failed at subscriber discovery. The failing command did
not identify the incoming revision. The current subscriber waits for a
newer signed preview before applying it. An upstream improvement would be
a structured submission outcome with accepted sequence, observed contract
version and retryability instead of a generic node error.

The first developmental guest smoke failed setting up the forward after
A had reached C and chat. Reading the forward's JSON readiness line fixed
the race. Earlier local prototype failures included a helper name collision,
a stale extra-peer diagnostic, a missing verify-delivery gate and a directory
update timeout. A separate room-setup variant also timed out at B directory
submission. These development probes predate or differ from the recorded
protocol. Their failures are disclosed separately from measured trials.
All used synthetic ephemeral state. The independent fixed Lighthouse VM
control passed when run serially after a virtual LAN startup conflict.
Baseline checks also passed for the Yhteys vectors, Majakka portable suite,
Tributary fixtures and Everyware's 12 pilot tests and two-sample simulation
in a temporary copy. These baselines do not contribute to a live verdict.

Host tools were Python 3.14.10 and rustc 1.100.1. Berth started at 4ff789b
with the suite under development. The versioned receipts give the exact
sibling commits and hashes of the input executables for each trial.

The [follow-up control](../lighthouse-dual/README.md) now tests the
warm-cache explanation by removing W and P before the first cold read.
