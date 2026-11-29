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

## Design Notes

### Why `crmath` / `core-math` use FMA while outer formulas are unfused

- **Inside elementary math (`crmath` in Go, `core-math` in Rust):** CORE-MATH relies on explicit FMA (`math.FMA` / `__builtin_fma`) for exact error-free product splits (`h = float64(a*b); l = fma(a, b, -h)`) needed to prove 0.5 ULP correct rounding on its fast path. Because explicit FMA has identical IEEE 754 semantics everywhere, both Go and Rust return the exact same 64 bits on every CPU.
- **In outer geospatial formulas (`sphere`, `ellipsoid`):** All outer arithmetic is intentionally **unfused** (two IEEE 754 roundings for `a*b + c`):
  1. Go silently fuses `a*b + c` into hardware FMA on `arm64` and `GOAMD64=v3`, while leaving it unfused on `GOAMD64=v1` (TiDB's default) and Rust never silently fuses `*` + `+`. Wrapping intermediate Go products in `float64(...)` (enforced by `internal/nofmalint`) eliminates that 1 ULP drift across CPUs and languages at zero runtime cost.
  2. Forcing explicit FMA (`f64::mul_add` / `math.FMA`) in outer formulas would add no meaningful accuracy to sphere/Andoyer models while hurting baseline `x86_64` performance: Rust's `f64::mul_add` does not perform runtime CPUID dispatch and calls external `libm` `fma()` unless built with `-C target-feature=+fma`, and Go's `GOAMD64=v1` adds a runtime `x86HasFMA` check on every `math.FMA`.
  3. Unfused arithmetic stays idiomatic in Rust and aligns closely with MySQL / Boost.Geometry's reference formulas.

### Role of `wkb/` alongside TiDB's `pkg/util/geocodec`

TiDB's full geometry codec (`pkg/util/geocodec`) handles all OGC geometry types. `tidb-geo/rust/src/wkb.rs` provides the zero-allocation Rust decoder TiKV coprocessor needs for TiDB's 26-byte stored v1 `Point` layout (`[0x01][srid u32 LE][0x01][type=1 LE][x][y]`, i.e. version byte followed by the bare value), and `tidb-geo/wkb` mirrors it in Go so the shared `testdata/golden_wkb.tsv` corpus validates Go and Rust byte-for-byte standalone. `tidb-server` can continue using `pkg/util/geocodec` directly and call only `sphere` / `ellipsoid`.

### TiKV `x86_64` build note (`core-math`)

When integrating `tidb-geo` into TiKV on `x86_64`, check whether `core-math-sys` builds its C sources with `-mfma` (or TiKV enables `-C target-feature=+fma` / `x86-64-v3`). Without `-mfma`, C `fma()` inside `core-math` remains bit-identical but dispatches through `libm` `fma()` rather than inline `VFMADD231SD`.

## Testing

```bash
# Go tests (includes nofmalint, 0-alloc checks, golden vectors, and 100k cross-language hashes)
CGO_ENABLED=0 go test -v ./...

# Rust tests (verifies the exact same testdata/ vectors and 100k hashes against Go)
cargo test --manifest-path rust/Cargo.toml
```

## License

Apache License 2.0. See [LICENSE](LICENSE).
