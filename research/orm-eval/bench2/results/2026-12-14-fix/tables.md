
#### sqlite — pinned to one core (`taskset -c 0`) — µs/op, ratio vs raw sqlx in brackets

| stack | b1 find by pk | b2 list 100 | b3 insert | b4 update | b5 eager 100x10 |
|---|---:|---:|---:|---:|---:|
| sqlx 0.9.1 (raw) | 14.1 (1.00×) | 153 (1.00×) | 39.5 (1.00×) ±11% | 21.4 (1.00×) | 1,801 (1.00×) |
| loco-orm | 6.4 (0.45×) | 151 (0.98×) | 32.0 (0.81×) | 19.8 (0.93×) | 2,952 (1.64×) |

#### Concurrency — postgres, b1 from N tasks/threads, pool of 32, ops/s (higher is better; ratio vs raw sqlx)

| stack | N=1 | N=8 | N=32 |
|---|---:|---:|---:|
