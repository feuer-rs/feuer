# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0] - 2026-12-09

### Added

- `feuer_insert_size_bytes` histogram metric recording inserted payload sizes in bytes.
- Support for setting memory capacity to `0` to disable memory caching and operate disk-only.

### Changed

- Updated repository URLs for the `feuer-rs` organization transfer and logo paths under `logo/`.
- Removed `CacheConfigError::InvalidMemoryCapacity` now that zero memory capacity is valid.
- Removed wrapper closures from the cache fetch path.

## [0.1.0] - 2026-11-28

### Added

- Initial release of `feuer`, `feuer-memory`, `feuer-storage`, and `feuer-utils`.
- Tiered in-memory and Linux `io_uring` direct-I/O disk cache for immutable objects.
- Cost-aware sampled eviction and per-tier admission filters.
- Aligned buffer pooling, 1-MiB chunked disk layout, separate read and write `io_uring` queues, source fallthrough under disk pressure, and in-flight fetch sharing.
- `mixtrics` metrics integration and `FETR v1` access-trace capture for offline replay.

[Unreleased]: https://github.com/feuer-rs/feuer/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/feuer-rs/feuer/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/feuer-rs/feuer/releases/tag/v0.1.0
