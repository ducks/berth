# five-node

Run these commands from this directory with Berth on PATH. Expect 5 peers including one gateway. The last command discards the example data.

```sh
berth validate
berth doctor
berth up
berth ps
berth logs --node node-1 --tail 5
berth down --volumes
```
