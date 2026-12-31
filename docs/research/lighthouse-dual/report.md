# Lighthouse observations

Both publisher and warm gateway offline · 7/8 trials passed · physical untested

Run | Case | Failure | Clean | Total ms
---|---|---|---|---
d901ea4e227bec366c03b47f | dual-a | none | True | 12690
ab98e7bc7bc0c4d71918b033 | dual-a | none | True | 12108
ac81458e0b071d5cda0c63e3 | dual-a | none | True | 12681
69b69f6859dd741a5da15863 | dual-a | none | True | 16264
1189a64f99f8d94417630c4c | dual-b | none | True | 45990
39e95129cc22e1b0a5379df5 | dual-b | discover | True | 42089
7e7de9da661c581ec3cc3bc1 | dual-b | none | True | 13826
4ab90235305cf3211ec7784e | dual-b | none | True | 17693

## dual-a · 4/4 completed

- cold1 ms [3722, 3569, 3560, 4146] · median 3645.5 · range 3560–4146
- publish1 ms [1792, 1647, 2039, 3355] · median 1915.5 · range 1647–3355
- warm1 ms [419, 401, 432, 386] · median 410.0 · range 386–432

## dual-b · 3/4 completed

- cold2 ms [35230, 3503, 3943] · median 3943 · range 3503–35230
- publish1 ms [1796, 1818, 2005, 3284] · median 1911.5 · range 1796–3284
- publish2 ms [516, 482, 494, 746] · median 505.0 · range 482–746
- warm1 ms [401, 416, 412, 477] · median 414.0 · range 401–477
- warm2 ms [267, 225, 307, 424] · median 287.0 · range 225–424

See manifest.json for placement and events.json for ordered assertions. Reproduce using docs/lighthouse-suite.md.
