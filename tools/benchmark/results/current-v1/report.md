# Small PHP–Rust benchmark

All outputs passed independent expected-value checks, including every selected ledger row and transfer link.

| Workload | PHP µs/op (median) | Rust µs/op (median) | PHP time / Rust time |
| --- | ---: | ---: | ---: |
| arithmetic | 2.588 | 0.466 | 5.55× |
| deposit_withdraw | 580.065 | 209.170 | 2.77× |
| transfer_pair | 1073.387 | 340.043 | 3.16× |

7 independent processes per package/workload; 300 wallet cycles or 20000 arithmetic cycles per sample; 30 warmup cycles excluded.
One arithmetic cycle has four operations; each wallet cycle has two public operations. A transfer internally writes two transaction legs plus its transfer record.

Rust release build; PHP CLI OPcache enabled, JIT disabled, detected Brick Math calculator recorded in summary.json. Timings exclude process/app startup, migrations, seed funding, warmup, validation and JSON output.
Both use private in-memory SQLite, foreign_keys=ON, journal_mode=memory, synchronous=FULL, a one-day process-local balance cache and one-second process-local locks. Native package schemas and default event handling are retained.
SQLite library versions may differ: {"php": {"brick_math_calculator": "Brick\\Math\\Internal\\Calculator\\GmpCalculator", "foreign_keys": 1, "jit": "disable", "journal_mode": "memory", "opcache_enabled": true, "php_version": "8.3.27", "sqlite_version": "3.53.3", "synchronous": 2}, "rust": {"foreign_keys": 1, "journal_mode": "memory", "sqlite_version": "3.54.1", "synchronous": 2}}.

Interpretation: an exploratory local package/framework-stack comparison. Existing IDE/background load, different SQL clients, native schemas and SQLite library builds can affect timings. This does not measure disk durability, concurrent/distributed throughput, cold startup, memory use, all features or complete parity.
A ratio above 1 means Rust used less time; below 1 means PHP used less time. Raw samples, ranges, median absolute deviations and exact source identities are retained in summary.json and the worker files.
