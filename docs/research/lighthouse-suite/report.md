# Lighthouse observations

Core 13/20 · suite 2/4 · physical untested

Run | Case | Failure | Clean | Total ms
---|---|---|---|---
3ead1c1fcfb845d52ccaed50 | chat | announce | True | 111923
8949e98db0a2aa8568d136f8 | loss | none | True | 22465
683350b13ff4cd13b58a260d | partition | publish | True | 45956
879b44e4c58e77f84453d0a7 | partition | publish | True | 47696
b6a10dd89bd8501cf5db7fef | directory | none | True | 10028
fd773fdc16c2fc69d6ea5539 | early | none | True | 5611
2c1d31e71cff5ede20db1be3 | empty | none | True | 9610
89727bb049406d832da568c3 | loss | none | True | 20314
88de1c7e1d6011d2137703f8 | chat | none | True | 136413
fe839a9faf93722aaaef665e | chat | publish | True | 114280
d7e23adab929de224cf12bcc | chat | discover | True | 87551
3f8e84ae8978e0c6e298daae | chat | none | True | 136520
0742a641982fdc42454a21ec | loss | publish | True | 5304
c60fddd9f432286fff76656b | loss | none | True | 22319
d0b12293f8d18d94a8c7c1f3 | loss | none | True | 21914
592afc95913df11ecb92870d | loss | none | True | 22996
a2ac5f9833626188ba270e00 | loss | none | True | 22927
05c3c1d785c4e2ef7bb1cc59 | loss | none | True | 22715
1bad427a9fab5146b4b13c4c | baseline | none | True | 15630
ce26ce85ed3fc484fe8fa8fa | loss | none | True | 22957
ce6412893285131e00693e19 | partition | none | True | 21264
32a5487691ff356038614ea9 | restart | announce | True | 51712
930758e2bafbf8783d445e0d | restart | none | True | 28594
2dd7f48e81e12342a4c00d3f | loss | none | True | 22066

## baseline · 1/1 completed

- cold1 ms [3651] · median 3651 · range 3651–3651
- cold2 ms [3535] · median 3535 · range 3535–3535
- publish1 ms [1526] · median 1526 · range 1526–1526
- publish2 ms [550] · median 550 · range 550–550
- warm1 ms [494] · median 494 · range 494–494
- warm2 ms [344] · median 344 · range 344–344

## chat · 2/5 completed

- chat1 ms [62403, 64115, 63384, 63555, 63305] · median 63384 · range 62403–64115
- chat2 ms [41248, 45958] · median 43603.0 · range 41248–45958
- cold1 ms [3741, 4515, 3668, 4251, 3892] · median 3892 · range 3668–4515
- cold2 ms [3632, 3682] · median 3657.0 · range 3632–3682
- connect1 ms [2970, 2264, 3150, 1324] · median 2617.0 · range 1324–3150
- connect2 ms [1939, 1327] · median 1633.0 · range 1327–1939
- publish1 ms [1457, 1664, 1819, 2043, 1702] · median 1702 · range 1457–2043
- publish2 ms [897, 656, 685, 553] · median 670.5 · range 553–897
- survivor1 ms [238, 510, 202, 487, 213] · median 238 · range 202–510
- survivor2 ms [246, 204] · median 225.0 · range 204–246
- warm1 ms [405, 222, 424, 410, 350] · median 405 · range 222–424
- warm2 ms [598, 560, 513, 245] · median 536.5 · range 245–598

## directory · 1/1 completed

- cold1 ms [3569] · median 3569 · range 3569–3569
- publish1 ms [1489] · median 1489 · range 1489–1489
- warm1 ms [487] · median 487 · range 487–487

## early · 1/1 completed

- publish1 ms [243] · median 243 · range 243–243
- survivor1 ms [474] · median 474 · range 474–474

## empty · 1/1 completed

- publish1 ms [1615] · median 1615 · range 1615–1615
- survivor1 ms [263] · median 263 · range 263–263
- warm1 ms [378] · median 378 · range 378–378

## loss · 9/10 completed

- cold1 ms [3819, 3899, 3766, 3872, 3949, 3735, 3844, 3632, 3702] · median 3819 · range 3632–3949
- cold2 ms [3577, 3510, 3691, 3745, 3636, 3594, 3517, 3500, 3577] · median 3577 · range 3500–3745
- publish1 ms [1476, 1455, 1468, 1466, 1467, 1735, 1410, 2014, 1509] · median 1468 · range 1410–2014
- publish2 ms [562, 440, 496, 574, 581, 576, 543, 468, 550] · median 550 · range 440–581
- survivor1 ms [211, 244, 246, 196, 269, 224, 272, 208, 165] · median 224 · range 165–272
- survivor2 ms [263, 216, 216, 258, 251, 191, 236, 238, 219] · median 236 · range 191–263
- warm1 ms [369, 450, 415, 444, 452, 483, 486, 451, 450] · median 450 · range 369–486
- warm2 ms [261, 262, 349, 287, 285, 287, 303, 278, 274] · median 285 · range 261–349

## partition · 1/3 completed

- cold1 ms [3921, 3632, 3609] · median 3632 · range 3609–3921
- cold2 ms [3717] · median 3717 · range 3717–3717
- publish1 ms [1532, 1493, 1517] · median 1517 · range 1493–1532
- publish2 ms [2467] · median 2467 · range 2467–2467
- survivor1 ms [282, 213, 211] · median 213 · range 211–282
- survivor2 ms [252] · median 252 · range 252–252
- warm1 ms [457, 425, 404] · median 425 · range 404–457
- warm2 ms [267] · median 267 · range 267–267

## restart · 1/2 completed

- cold1 ms [3956, 3835] · median 3895.5 · range 3835–3956
- cold2 ms [3664] · median 3664 · range 3664–3664
- publish1 ms [1429, 1563] · median 1496.0 · range 1429–1563
- publish2 ms [439, 571] · median 505.0 · range 439–571
- survivor1 ms [256, 219] · median 237.5 · range 219–256
- survivor2 ms [213] · median 213 · range 213–213
- warm1 ms [481, 512] · median 496.5 · range 481–512
- warm2 ms [265, 347] · median 306.0 · range 265–347

See manifest.json for placement and events.json for ordered assertions. Reproduce using docs/lighthouse-suite.md.
