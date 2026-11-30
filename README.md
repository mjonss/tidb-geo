# tidb-geo

Deterministic, bit-identical dual-language (Go + Rust) geospatial kernels designed for TiDB (`tidb-server`) and TiKV coprocessor pushdown.

Both implementations use correctly rounded (0.5 ULP RN) transcendental math pinned to the exact same **CORE-MATH commit `b464d7d`** and enforce identical unfused IEEE 754 evaluation order ported from Boost.Geometry 1.77 (used by MySQL), ensuring **0 differing bits** between Go (`arm64`, `amd64 GOAMD64=v1/v3`) and Rust (`arm64`, `x86_64`).

## Layout

```text
.
├── go.mod                 # module github.com/mjonss/tidb-geo (uses github.com/mjonss/crmath v0.1.2)
├── wkb/                   # 0-alloc 2D Point codecs (TiDB stored v1, MySQL wire, OGC WKB)
├── sphere/                # ST_Distance_Sphere for SRID 0 and SRID 4326 (unfused Haversine + crmath)
├── ellipsoid/             # Parameterized Boost.Geometry Andoyer distance, ST_Length & spherical azimuth
├── include/tidb_geo.h     # C99/C++17 C ABI header for TiFlash
├── c/test_c_abi.c         # C ABI verification harness (links libtidb_geo_c.a)
├── internal/nofmalint/    # go/ast + go/types FMA lint AND compiled-code (go build -gcflags=-S) FMA check
├── rust/                  # Cargo workspace: `tidb-geo`, vendored `crmath-core`, and `tidb-geo-c` (staticlib/cdylib)
├── spec/SPEC.md           # Exact constants, byte layouts, C ABI, and evaluation order
├── testdata/              # Cross-language golden vectors, 100k bit-hashes, and MySQL 9.7.2 reference vectors
└── .github/workflows/     # Cross-language + cross-architecture CI matrix (Go 1.26 & 1.27, Rust)
```

## Design Notes

### Boost.Geometry Port & MySQL Compatibility

The geographic distance formulas and edge-case handling are ported from **Boost.Geometry 1.77** (BSL-1.0), which MySQL uses internally for geographic spatial functions. No MySQL (GPLv2) source code is used.

- **`ST_Distance_Sphere` (SRID 0):** converts degrees with `(deg * Pi) / 180.0` and defaults to `6370986.0` m (matching MySQL's SRID 0 sphere defaults).
- **`ST_Distance_Sphere` (SRID 4326 / WGS 84):** uses the EPSG:4326 degree unit (`0.017453292519943278`) and WGS 84 mean radius `(2*a + b) / 3 = 6371008.771415059` m.
- **`ST_Distance` & `ST_Length` (geographic ellipsoids, e.g. SRID 4326, 4267, 4807):** ported from Boost.Geometry 1.77's geographic strategy (`strategy::distance::geographic`, `meridian_inverse<double, 1>`, `andoyer_inverse`, and `math::equals`): Order-1 meridian-arc path for same/opposite meridians, `2^-52 * max(|a|, |b|, 1.0)` near-identical guard, and the `acos` Andoyer formulation with `b = a * (1 - 1/invF)`, `f = (a - b) / a`, `2^-52` near-antipode guard, and arbitrary ellipsoid/angular-unit parameters (`WGS84DistanceDeg` / `WGS84LengthDeg` as convenience wrappers for SRID 4326). `ST_Length` uses Neumaier compensated summation (`LengthAcc`, ~106-bit precision) so results are deterministic across platforms while matching Boost.Geometry's `long double` accumulator.
- **MySQL 9.7.2 black-box verification:** `testdata/mysql_9_7_reference.tsv` contains 98 vectors measured via black-box SQL queries against MySQL 9.7.2 (exact IEEE 754 bits extracted via WKB), tested in Go, Rust, and C (96/98 = 98.0% bit-identical, including 100% of all sphere, meridian, 1–2 ULP, and point-to-point Andoyer vectors; the remaining 2 are 50-segment `1e-5°` mixed-scale lines where 1 ULP from host glibc `libm` trig amplifies inside `acos`).

### Why `rust/crmath-core` Vendors CORE-MATH `b464d7d` Directly

Instead of depending on crates.io `core-math`, `rust/crmath-core` vendors the 14 binary64 C files from exact commit `b464d7d`:

1. **Zero `exit(1)` / `printf` calls:** Upstream CORE-MATH `atan2/tint.h` and `pow/pow.c` call `printf` + `exit(1)` on extreme worst-case ties (26 known `atan2` inputs reach it, which would terminate a TiKV process). `crmath-core` removes all `printf`/`exit` calls and dispatches extreme `atan2` ties to a 512-bit pure-Rust fallback matching Go `crmath.Atan2` bit-for-bit.
2. **Portable builds:** Compiles with `-O2 -ffp-contract=off -fno-math-errno` and **no `-march=native`**, avoiding host-ISA leakage (`SIGILL` risk) and FP contraction drift.
3. **Single pinned CORE-MATH revision:** Go `crmath` and Rust `crmath-core` both run exact commit `b464d7d`.

### Why `crmath` / `crmath-core` Use FMA While Outer Formulas Are Unfused

- **Inside elementary math (`crmath` in Go, `crmath-core` in Rust):** CORE-MATH relies on explicit FMA (`math.FMA` / `__builtin_fma`) for exact error-free product splits (`h = float64(a*b); l = fma(a, b, -h)`) needed to prove 0.5 ULP correct rounding on its fast path. Because explicit FMA has identical IEEE 754 semantics everywhere, both Go and Rust return the exact same 64 bits on every CPU.
- **In outer geospatial formulas (`sphere`, `ellipsoid`):** All outer arithmetic is intentionally **unfused** (two IEEE 754 roundings for `a*b + c`):
  1. Go silently fuses `a*b + c` into hardware FMA on `arm64` and `GOAMD64=v3`, while leaving it unfused on `GOAMD64=v1` (TiDB's default) and Rust never silently fuses `*` + `+`. Wrapping intermediate Go products in `float64(...)` (verified by both AST lint and compiled-code `-gcflags=-S` inspection) eliminates that 1 ULP drift across CPUs and languages at zero runtime cost.
  2. Forcing explicit FMA (`f64::mul_add` / `math.FMA`) in outer formulas adds no meaningful accuracy while hurting baseline `x86_64` performance.
  3. Unfused arithmetic stays idiomatic in Rust and matches Boost.Geometry's formulas.

### Role of `wkb/` Alongside TiDB's `pkg/util/geocodec`

TiDB's full geometry codec (`pkg/util/geocodec`) handles all OGC geometry types. `tidb-geo/rust/src/wkb.rs` provides the zero-allocation Rust decoder TiKV coprocessor needs for TiDB's 26-byte stored v1 `Point` layout (`[0x01][srid u32 LE][0x01][type=1 LE][x][y]`, i.e. version byte followed by the bare value), and `tidb-geo/wkb` mirrors it in Go so the shared `testdata/golden_wkb.tsv` corpus validates Go and Rust byte-for-byte standalone. `tidb-server` can continue using `pkg/util/geocodec` directly and call only `sphere` / `ellipsoid`.

## Testing

```bash
# Go tests (includes AST + compiled-code FMA checks, 0-alloc checks, golden vectors, and 100k cross-language hashes)
CGO_ENABLED=0 go test -v ./...

# Rust workspace tests (crmath-core 26 extreme atan2 tests + tidb-geo golden vectors, MySQL 9.7 vectors & 100k hashes)
cargo test --manifest-path rust/Cargo.toml --workspace --release

# C ABI staticlib build and C99 verification (TiFlash integration)
cargo build --manifest-path rust/Cargo.toml --release -p tidb-geo-c
cc -std=c99 -O2 -Wall -Wextra -Werror -Iinclude c/test_c_abi.c rust/target/release/libtidb_geo_c.a -lm -o /tmp/test_c_abi && /tmp/test_c_abi
```

## License

Apache License 2.0 (see [LICENSE](LICENSE) and [NOTICE](NOTICE)). Third-party attributions for Boost.Geometry 1.77 (BSL-1.0) and vendored CORE-MATH sources in `rust/crmath-core` (MIT) are listed in [THIRD_PARTY_LICENSES](THIRD_PARTY_LICENSES) and [rust/crmath-core/LICENSE](rust/crmath-core/LICENSE). No MySQL (GPLv2) source code is used.
