Source from [TinyASR 388ffb2](https://github.com/dkaraush/tinyasr/tree/388ffb2eb7d3ba39d9c6b39272f2d6a47b1dc454).
Only Cargo.toml, LICENSE, README.md and src/ are copied.
The trailing blank line in src/lid/gemm.rs is trimmed.
The Git dependency also fetches every model. The showcase instead installs
one language on demand. Keep the revision and asset digests in
speech/src/models.rs in sync when updating. The crates.io 0.1.0 release
has a different API and license.
