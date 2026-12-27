# Initial measurements

One development run on Linux 6.6.162-2-MANJARO x86_64, 8 visible CPUs,
31 GiB RAM, Rust 1.100.1 and the release musl runtimes. Both networks
started concurrently under temporary directories. The CLI was a debug
build unless specified. The host was shared with other workloads.

| Observation | 3 nodes | 5 nodes |
|---|---:|---:|
| First up through connected diagnostics | 0.497 s | 1.438 s |
| Sum of node RSS | 124129280 B | 208379904 B |
| Node CPU over a 2 s idle sample, one core = 100% | 1.5% | 0.5% |
| Allocated regular file blocks before contract PUT | 237568 B | 446464 B |
| Shutdown via down | 2.238 s | 2.300 s including volumes |

Three-node repeated up took 0.123 s. Stop took 2.195 s and start took
0.431 s. Five-node full restart took 3.682 s and recovery of a killed
peer took 1.427 s. See tests/integration/real.py for monotonic timers,
proc ticks, resident pages and block accounting. RSS double counts shared
mappings. Samples exclude supervisors and historical logs. Short intervals
are noisy and unsuitable for capacity planning.

The release binary's --version took a median 0.835 ms over 50 Python
subprocess launches with stdout discarded. Two fresh five-node release
runs timed by Bash took 1.405 s and 1.242 s for up. Each included a
separate subsequent restart, stop, start, down and down --volumes.

## Milestone 1.5

Same host and tool versions. Before changes the concurrent debug suite
took 469 and 1388 ms for three and five peers. Two five-peer ps probes
took 171 and 119 ms. Down took 2224 and 2300 ms. After adding access the
release suite measured 122966016 and 207708160 bytes of total peer RSS,
1% and 0% of one CPU over two seconds and 237568 and 450560 allocated
file bytes. Baseline RSS was 123371520 and 207355904 bytes. Zero ticks
does not imply zero CPU cost. No additional supervisor was introduced.

Separate release sampling, Python monotonic elapsed milliseconds, on a
shared host during development. Three fresh pairs started in sequence
with the smaller lab still running during five-peer startup. The smaller
lab was removed first and the other rechecked each time. Each pair used
four runs of each foreground CLI command. The HTTP test alternated
one-request connections to the same Python handler directly on the host
and via the private project service.

| Operation | Samples | Median ms | Range ms |
|---|---:|---:|---:|
| up, 3 peers | 3 | 452.2 | 441.2–502.6 |
| up, 5 peers | 3 | 1417.2 | 1405.1–1442.5 |
| inspect | 12 | 65.1 | 59.4–83.8 |
| peers | 12 | 62.6 | 59.0–83.9 |
| exec -- true | 12 | 2.75 | 2.43–11.04 |
| Direct loopback HTTP | 30 | 0.429 | 0.337–1.960 |
| Forwarded HTTP | 30 | 0.537 | 0.463–0.800 |
| down --volumes, 3 peers | 3 | 2047.6 | 2011.7–2052.0 |
| down, 5 peers | 3 | 2053.9 | 2046.4–2056.5 |

These are smoke measurements. The setups differ and do not establish
a causal speedup. Watch command latency outliers and upstream diagnostics
cost at larger node counts. The subsequent SIGCHLD retry fix affects
interrupted waits. Normal request handling uses the same poll path.

## Milestone 2 · Placeville local preview

One paired smoke run of make test-guestbook on Manjaro Linux 6.6.162-2,
Intel i7-7700K, 8 logical CPUs and 31 GiB RAM, Rust 1.100.1, Node 24.14.1,
Chromium 159.0.8154.6, Freenet 1.0.0 and fdev 0.3.344. Release CLI.
Two fresh five-peer labs shared one temporary Cargo target. Registry
sources, CLI, browsers and runtime binaries were already provisioned.
Cold means empty contract target. Warm means cached target and another
live lab. The warm run deliberately lost the PUT acknowledgement and
confirmed by GET. Neither run measures a full software installation.

| Phase (ms) | Cold | Warm |
|---|---:|---:|
| up --network-only | 1454 | 1348 |
| Host build and promotion | 13850 | 246 |
| Private deployment and verification | 1229 | 1432 |
| open through first rendered list, browser already running | 271 | 253 |

Submit to decoded node-3 observation took 283 ms. A fresh Firefox 159
session opened the same register in 275 ms. Samples exclude inter-command
overhead and are unsuitable as latency guarantees. Earlier development
runs included a setup timeout during heavy disk activity and a graph
timeout after relay rejections. Keep these failures visible when assessing
future readiness changes.

## Milestone 6 · Disposable release benchmarks

Measured 2026-12-26 on Manjaro Linux 6.6.162-2, Intel Core i7-7700K,
8 logical CPUs, 31 GiB RAM. Native namespaces, temporary labs on tmpfs,
Freenet 1.0.0 and fdev 0.3.344 from the pinned Nix pair. Release build of
the Milestone 6 checkout, still reporting the preceding Cargo version.
Each column is the median of three sequential trials without warmup,
with the full observed range in parentheses. No other Berth workload
ran concurrently. The host was shared. These are descriptive samples.

| Metric | Three peers | Five peers |
| --- | ---: | ---: |
| Startup ms | 530 (475–536) | 1485 (1466–1522) |
| Restart node 2 ms | 2312 (2305–6266) | 2324 (2323–2325) |
| Shutdown ms | 2049 (2007–2049) | 2050 (2049–2057) |
| Total ms | 5044 (4967–8960) | 6015 (5991–6058) |
| Waited child CPU ms | 836 (623–2155) | 1897 (1789–1909) |
| Ready RSS bytes | 119812096 (119300096–120053760) | 200630272 (200445952–200921088) |
| Allocated bytes | 327680 (327680–356352) | 585728 (585728–606208) |

One slow restart dominated the three-node range. The sample cannot
establish whether retries, routing or host activity caused it. Separately,
the three-peer counter scenario took 4192 ms (4108–4386). GETs through
both surviving readers after the publisher exited took 146 ms (142–157).

    make release fixture
    target/release/berth --file tests/contract/berth.toml bench --json
    target/release/berth --file examples/distributed/berth.toml bench --budget examples/distributed/budget.toml --json
    target/release/berth --file tests/contract/berth.toml bench tests/contract/disappearance.toml --json
    target/release/berth compat --json

Raw reports are three.json, five.json, contract.json and matrix.json under
docs/research/milestone-6/. See docs/benchmarks.md for definitions.
