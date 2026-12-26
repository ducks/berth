# 0001 · Native execution on Linux

Accepted after the three-node experiment. Choose A, native subprocesses.
Keep the Freenet adapter separate from orchestration in the same library.
The released binaries worked, including contract propagation.

B, embedding freenet-test-network, couples process lifetime to a test
harness and still needs supervision. C, Docker, could provide filesystem
separation with a purpose-built internal network. The published Compose
example uses host networking. Engine privileges, DNS and image maintenance
add work without improving this loopback experiment. A multi-stage CLI
Dockerfile could build the CLI but nested namespace permissions and state
ownership would still need a tested use case. No Dockerfile is shipped.
D, a hybrid, is deferred until there is a second verified backend.
