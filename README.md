# tidb-geo

Deterministic, bit-identical dual-language (Go + Rust) geospatial kernels designed for TiDB (`tidb-server`) and TiKV coprocessor pushdown.

Both implementations use correctly rounded (0.5 ULP RN) transcendental math from CORE-MATH and enforce identical unfused IEEE 754 evaluation order, ensuring **0 differing bits** between Go (`arm64`, `amd64 GOAMD64=v1/v3`) and Rust (`arm64`, `x86_64`).

## Layout

```text
.
├── go.mod                 # module github.com/mjonss/tidb-geo (uses github.com/mjonss/crmath)
├── wkb/                   # 0-alloc 2D Point codecs (TiDB stored v1, MySQL wire, OGC WKB)
├── sphere/                # ST_Distance_Sphere (unfused Haversine + crmath)
├── ellipsoid/             # WGS84 Andoyer distance & forward azimuth (unfused + crmath)
├── internal/nofmalint/    # go/ast + go/types check forbidding unintended FMA contraction
├── rust/                  # Rust crate `tidb-geo` (uses `core-math` from crates.io)
├── spec/SPEC.md           # Exact constants, byte layouts, and evaluation order
├── testdata/              # Shared cross-language golden vectors & 100k bit-hashes
└── .github/workflows/     # Cross-language + cross-architecture CI matrix
```

## Testing

```bash
# Go tests (includes nofmalint, 0-alloc checks, golden vectors, and 100k cross-language hashes)
CGO_ENABLED=0 go test -v ./...

# Rust tests (verifies the exact same testdata/ vectors and 100k hashes against Go)
cargo test --manifest-path rust/Cargo.toml
```

## License

Apache License 2.0. See [LICENSE](LICENSE).
