# Eviction and admission

Feuer evicts entries to minimize expected future retrieval cost within each tier's capacity.
When a tier needs space, it samples candidate entries and evicts the lowest-scoring one.

Both tiers share the same decayed request history, so disk retains valuable fallback objects
even while memory serves them. You can configure memory and disk scorers independently and
express costs in any consistent unit (latency, S3 request fees, CPU time, or bandwidth).

## Retention scoring

### Fetch cost (default)

`FetchCostScorer` estimates the cost of fetching an object again and treats cache reads as free:

```text
fetch_cost = cost_per_request + payload_len × cost_per_byte
score = decayed_request_count × fetch_cost / payload_len
```

The defaults are `cost_per_request = 0` and `cost_per_byte = 1`, which cancels out size and
reduces to decayed request frequency. A positive `cost_per_request` favors smaller objects at
equal demand because each hit avoids a fixed round-trip or request fee:

```rust
use std::sync::Arc;
use feuer::{Cache, FetchCostScorer};

let scorer = Arc::new(FetchCostScorer {
    cost_per_request: 256_000.0,
    cost_per_byte: 1.0,
});

let cache = Cache::builder()
    .memory_capacity(64 << 20)
    .disk_capacity(1 << 30)
    .with_memory_retention_scorer(scorer.clone())
    .with_disk_retention_scorer(scorer)
    .open()?;
```

Adjust candidate sampling for both tiers with `.reclaim_sample_size(n)` (default `64`).

### Cache read savings

`CacheReadSavingsScorer` accounts for the cost of reading from the cache tier itself:

```text
fallback_cost = fallback_cost_per_request + payload_len × fallback_cost_per_byte
cache_read_cost = cache_read_cost_per_request + payload_len × cache_read_cost_per_byte
score = decayed_request_count × (fallback_cost − cache_read_cost) / payload_len
```

When reading from the cache costs more than fetching from the fallback, the score turns
negative and the entry is evicted first.

### Custom scorers

When a linear size-based formula is not enough (for example, per-object compute cost or
non-linear disk alignment and buffer-pool costs), implement `RetentionScorer`. A scorer
receives the key hash, payload length, and shared request history.

Use `cache.hash_key(&key)` to index per-object metadata with the cache's secret SipHash key.
Scoring runs under shard locks, so keep it fast and avoid I/O or calling back into the cache.

## Admission filters

Configure independent admission filters with `.with_memory_admission_filter(...)` and
`.with_disk_admission_filter(...)`. Both accept all objects by default.

Each filter receives the key hash, payload length, and shared request history:

- Rejecting an object from memory still allows disk admission.
- The memory filter also runs when promoting a disk hit into memory.
- Fetched bytes are always returned to the caller regardless of admission.
- Filters run synchronously outside shard locks.

## Access history

Every lookup records the key once in `feuer-historian` before checking memory or disk.
History survives cache eviction and resets on restart.

- **Half-life:** `262,144` requests by default (`.access_count_half_life(n)`).
- **Entry limit:** `10,000,000` entries per cache by default (`.history_entry_limit(n)`).
  Oldest keys are trimmed in the background when the limit is exceeded. Set to `0` to disable
  history.

See [environment variables](../README.md#environment-variables) for tuning settings.
