# 0014 · Bind a small recovery matrix to the existing scenario runner

Plan from b998616. First validate the typed recovery workload offline.
Then run independent trials, save only public observations and compare
them offline. Test application recovery separately through private exec.

| Existing behavior | Missing behavior and decision |
| --- | --- |
| testkit::Scenario validates concrete peers, actions and order. No substitutions. | Bind only peer count and a minimum partition hold to the existing recovery shape. Recheck both groups and the crash target. |
| testkit::execute and runtime::Trial own the temporary network, fault counters and restart. | Add a cooperative trial deadline and record the first connected probe after confirmed heal. Use the same worker and shutdown check. |
| bench repeats one workload and gates maxima. compat varies local tools. | Order a bounded product, reuse the median calculation and apply a recovery ceiling. Compare matching cases across versions. |
| top observes live diagnostics. replay bundles can include keys. | Store an allowlisted journal independent of the live project. Never capture node state. |
| apps::build::approve binds host builds to reviewed files. exec runs trusted commands inside an authenticated lab. | Experiment TOML cannot supply executables. Keep the optional client driver outside the planner. Bind review to exact candidate, River and adapter bytes. |
| River browser fixture verifies a web exchange. Tributary documents private CLI and PTY flows. | Use a separate installed client per profile and independent peer observations. Measure profile loss on a surviving network. |

Keep the planner sequential. Do not add a shell, plugin loader, daemon or
second supervisor. A seeded order cannot control peer traffic or routing.
