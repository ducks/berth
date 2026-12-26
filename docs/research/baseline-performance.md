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
