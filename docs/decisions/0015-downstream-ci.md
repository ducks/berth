# 0015 · One scenario per CI job

The December 27 and 29 briefs both call their work Milestone 7. The former
varies conditions within a recovery experiment. The latter distributes
individual application checks across CI runners. Keep both on the same
scenario engine.

| Existing interface | Responsibility |
| --- | --- |
| test --check, doctor | Validate fixtures and probe installed tools and Linux isolation |
| test --json | Own the disposable network, observe exact bytes, shut down and report steps |
| test --junit | Direct local XML for a single invocation |
| bench, compat, experiment | Local timing, pair checks and planned repetitions |
| snapshot, replay | Private reproduction with sensitive state |

A standard-library Python entry point verifies executable hashes and
supervises one CLI child at a time. Derive sanitized XML and Markdown from
the same JSON so publishing multiple formats never repeats a trial. Keep
the provider matrix, build and artifact retention outside the CLI. No
change to scenario syntax, release packaging or the manifest schema.
