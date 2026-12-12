# Disk cache format v16

Experimental, best-effort cache format with no durability or compatibility guarantee.

## Overview

A backing file is divided into 1-MiB chunks. The first chunk holds the global header.
The remaining chunks are partitioned into shards, and each shard uses chunks of two kinds:

- **Metadata chunks** store entry records (key hash, payload length, payload address,
  and payload checksum) and link to the next metadata chunk in the shard.
- **Payload chunks** store cached bytes. Each entry's payload occupies a contiguous
  byte range, separate from metadata, and may span consecutive chunks.

Example: A and B share a payload chunk. C spans consecutive payload chunks.
Arrows show stored references.

```mermaid
flowchart TB
    subgraph M1["Metadata chunk 1 · 1 MiB"]
        A["Entry A record"]
        B["Entry B record"]
        NEXT["Next-chunk address"]
    end
    subgraph M2["Metadata chunk 2 · 1 MiB"]
        C["Entry C record"]
        LAST["Next-chunk address: none"]
    end
    subgraph P1["Payload chunk · 1 MiB"]
        PA["A bytes"]
        PB["B bytes"]
    end
    PC["<table border='1' cellspacing='0' cellpadding='8' style='border-collapse:collapse;white-space:nowrap'><tr><td colspan='3'>C payload — contiguous range</td></tr><tr><td>1 MiB chunk<br/>C bytes</td><td>1 MiB chunk<br/>C continued</td><td>1 MiB chunk<br/>C tail + unused</td></tr></table>"]
    NEXT --> M2
    A -.-> PA
    B -.-> PB
    C -.-> PC
    style PC fill:none,stroke:none
```

Solid arrows link metadata chunks. Dashed arrows locate payloads using each
record's address and length. Following metadata links discovers all entries
without reading payload chunks. Payload checksums are verified when entries are read.

## Files, encoding, and shards

- The backing filename defaults to `data` with lock file `.feuer.lock`.
  A custom filename uses `.feuer.<filename>.lock`.
- Integers are unsigned little-endian. Addresses are absolute byte offsets in the backing file.
- File capacity is a multiple of 1 MiB and at least 2 MiB (the header chunk plus at least one shard chunk).
- Chunks after the header are partitioned into `N = next_power_of_two(clamp((capacity / 1 MiB - 1) / 128, 1, 64))` shards.
  With `C = capacity / 1 MiB - 1`, shard `i` owns chunks `[1 + floor(C * i / N), 1 + floor(C * (i + 1) / N))`.
- Each shard's metadata chain starts at its first chunk. Keys map to shard `key_hash & (N - 1)`.
- Chunk roles and free space are derived from the metadata chains on open.

## Global header

The first 4 KiB of chunk 0 contain:

| Offset | Bytes | Field |
| --- | --- | --- |
| 0 | 8 | Seed-zero XXHash64 of header bytes `[8, 4096)` |
| 8 | 8 | ASCII format tag: `FEUHDR17` |
| 16 | 8 | Application payload version, default `0` |
| 24 | 8 | File capacity in bytes, aligned to 1 MiB |
| 32 | 16 | Random per-cache SipHash secret |
| 48 | 4048 | Reserved, written as zero |

The remaining bytes of chunk 0 are unused. The header checksum covers the SipHash secret
and reserved bytes. Readers ignore reserved byte values once the checksum passes.

A file is compatible when the header checksum is valid and the format tag, application
payload version, and file capacity all match. Compatible opens reuse the stored SipHash
secret so keys hash identically.

When the header is missing, corrupt, or has a different format tag, payload version, or
capacity, existing entries are discarded by resetting the file:

1. Zero the first 1-MiB chunk of every shard and sync the file.
2. Write a replacement header with a fresh 16-byte random SipHash secret and sync again.

Zeroing each shard's first chunk breaks old metadata chains before the new header becomes
visible, leaving payload chunks in place.

## Metadata chunks

Each 1-MiB metadata chunk contains 256 independently checksummed **4-KiB pages**:

| Pages | Contents |
| --- | --- |
| 0–254 | 101 entry records per page (25,755 records per chunk) |
| 255 | Next metadata chunk address, or `0xFFFF_FFFF_FFFF_FFFF` for end of chain |

### Page layout

Every 4-KiB page begins with a 32-byte header:

| Offset | Bytes | Field |
| --- | --- | --- |
| 0 | 8 | Seed-zero XXHash64 of page bytes `[8, 4096)` |
| 8 | 8 | Reserved, zero |
| 16 | 8 | Count: `101` for record pages, `1` for next-chunk pages |
| 24 | 8 | ASCII tag: `FEUDES15` for record pages, `FEUNXT15` for next-chunk pages |

A record page stores 101 consecutive 40-byte records after the header, followed by 24 zero
bytes. An all-zero record is unused.

A next-chunk page stores one 8-byte address after the header, followed by zero bytes.
The address is either a 1-MiB-aligned chunk offset within the same shard or
`0xFFFF_FFFF_FFFF_FFFF` to end the chain.

### Entry record layout

Offsets are relative to the start of the 40-byte record:

| Offset | Bytes | Field |
| --- | --- | --- |
| 0 | 16 | SipHash-1-3 128-bit object key hash using the header's secret (full key is omitted) |
| 16 | 8 | Object payload length in bytes |
| 24 | 8 | Payload address |
| 32 | 8 | Seed-zero XXHash64 of payload bytes, excluding alignment padding |

## Payload chunks

Payload chunks store plain bytes as contiguous 4-KiB-aligned byte ranges.

- Payload addresses are 4-KiB-aligned.
- On-disk storage length is rounded up to a 4-KiB multiple, with a minimum of 4 KiB
  (including empty payloads). Alignment padding is excluded from the payload checksum.
- Entries with aligned storage length below 512 KiB may share a single payload chunk.
- Entries with aligned storage length of 512 KiB or more start on a 1-MiB chunk boundary
  and occupy consecutive whole chunks exclusively.
- A payload lies completely within its shard's chunk range and separate from metadata chunks.

## Write ordering and reuse

- **Payload before metadata**: Payload bytes are written before any metadata record
  referencing them is persisted.
- **Initialize before link**: A new metadata chunk is written in full (all 256 pages,
  overwriting any stale pages from prior use) before its predecessor's next-chunk page
  is updated to point to it. Once linked, individual 4-KiB pages may be updated in place.
- **Record reuse and stale metadata**: Writing new records into the earliest free slot in
  recovery scan order places live records ahead of remaining stale records. Removing an
  entry leaves its on-disk record in place until overwritten. When payload chunks are later
  reused, surviving stale records fail payload checksum verification on read (subject to
  checksum collisions).
- **Durability**: Only incompatible-header resets issue `fsync`. Normal payload and
  metadata writes are un-synced, so persistence across crashes or power loss is best-effort.

## Recovery

For each shard, recovery starts at the shard's first chunk and follows next-chunk links
without reading payload chunks.

- **Chain termination**: A chain ends at `0xFFFF_FFFF_FFFF_FFFF`, an all-zero chunk,
  a read error, a corrupt next-chunk page, an unaligned or out-of-shard link, or a cycle.
- **Page validation**: Each page is validated independently by its tag and XXHash64
  checksum. Corrupt record pages are skipped without discarding the rest of the chunk.
  For valid pages, reserved fields, entry counts, and padding are accepted under the
  writer's format contract.
- **Record acceptance**: All metadata chunks in a shard are collected before entry records
  are decoded. Unused (all-zero) records are skipped. A record is accepted when its key
  hash maps to the shard, it is the first valid record for that key in scan order, and its
  payload chunks lie within the shard without overlapping metadata chunks or an
  incompatible earlier payload range.
- **Stale payloads**: Multiple records may reference overlapping payload chunks when stale
  records remain after chunk reuse. Payload integrity is checked against the record's
  checksum on read rather than during recovery.
