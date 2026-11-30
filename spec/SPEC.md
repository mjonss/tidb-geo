# tidb-geo Bit-Identity Specification

This document defines the exact binary formats, IEEE 754 constants, evaluation order, and edge-case rules shared by the Go (`tidb-server`) and Rust (`tikv` coprocessor) implementations in this repository.

## 1. Elementary Math Contract

All transcendental calls must be correctly rounded to 0.5 ULP under IEEE 754 round-to-nearest-even (`RN`), pinned to the exact same upstream **CORE-MATH commit `b464d7d`**:

- **Go:** [`github.com/mjonss/crmath`](https://github.com/mjonss/crmath) (`v0.1.2`, pure-Go port of CORE-MATH `b464d7d`, `CGO_ENABLED=0`, 0 heap allocations on all paths)
- **Rust:** `rust/crmath-core` (workspace crate vendoring CORE-MATH `b464d7d` C sources compiled with `-O2 -ffp-contract=off -fno-math-errno`, no `-march=native`, and zero `printf`/`exit(1)` calls; extreme 151-bit-tie `atan2` inputs dispatch to a 512-bit pure-Rust fallback matching Go `crmath.Atan2` bit-for-bit)

## 2. Unfused Outer Arithmetic

All composite formulas outside elementary functions must use unfused IEEE 754 binary64 `+`, `-`, `*`, `/`, and `sqrt` in the exact parenthesized order specified below:

- **Go:** Every runtime `float64` multiplication (`*` and `*=`) is wrapped in `float64(...)`, enforced by both AST/typecheck lint (`internal/nofmalint/nofmalint_test.go`) and compiled-code verification (`go build -gcflags=-S` on `arm64` and `amd64-v3` in `internal/nofmalint/objdump_test.go`).
- **Rust:** Uses standard Rust `*` / `+` / `-` (never `mul_add`) with default IEEE rounding.
- **C++ (future TiFlash):** Compile scalar geospatial kernels with `-ffp-contract=off`.

**Rationale:** Elementary math (`crmath` / `crmath-core`) requires explicit FMA internally for error-free splits to prove 0.5 ULP rounding. Outer geospatial formulas do not benefit meaningfully from FMA, and forcing unfused avoids Rust `f64::mul_add` calling `libm` `fma()` on baseline `x86_64` (no `+fma`), avoids `GOAMD64=v1` `runtime.x86HasFMA` branches, keeps Rust code readable, and matches Boost.Geometry's unfused formulas (used by MySQL).

## 3. Binary64 Constants (Pinned IEEE 754 Bit Patterns)

Constants follow Boost.Geometry 1.77 (used by MySQL) and public EPSG/OGC SRS definitions, pinned by exact IEEE 754 bit pattern so Go, Rust, and C agree on every bit (no MySQL source code is used):

| Constant | Value / Formula | IEEE 754 Hex Bits |
| --- | --- | --- |
| `Pi` | `0x1.921fb54442d18p+1` | `0x400921fb54442d18` |
| `HalfPi` | `0x1.921fb54442d18p+0` | `0x3ff921fb54442d18` |
| `TwoPi` | `0x1.921fb54442d18p+2` | `0x401921fb54442d18` |
| `DegToRad4326` | MySQL EPSG:4326 `UNIT["degree", 0.017453292519943278]` | `0x3f91df46a2529d34` |
| `DefaultRadiusSRID0` | `6370986.0` m (MySQL SRID 0 default) | `0x41584daa80000000` |
| `DefaultRadiusWGS84` | `(2*WGS84.A + WGS84.B) / 3` (`6371008.771415059` m, MySQL SRID 4326 default) | `0x41584db0315edd45` |
| `WGS84.A` | `6378137.0` m | `0x415854a640000000` |
| `WGS84.B` | `A * (1 - 1 / 298.257223563)` (`6356752.314245179` m) | `0x41583fc4141c97d0` |
| `WGS84.F` | `(A - B) / A` (`0.0033528106647475126`, Boost `formula::flattening`) | `0x3f6b775a84f3e172` |

### Degree-to-Radian Conversion & Formulas

- **`ST_Distance_Sphere` on SRID 0:** converts degrees via `(deg * Pi) / 180.0` and defaults to `DefaultRadiusSRID0` (`6370986.0` m).
- **`ST_Distance_Sphere` on SRID 4326 (WGS 84):** converts degrees via `deg * DegToRad4326` and defaults to `DefaultRadiusWGS84` (`(2*a + b) / 3 = 6371008.771415059` m).
- **`ST_Distance` on geographic SRS (ported from Boost.Geometry 1.77, used by MySQL):** converts angular coordinates via `coord * degToRad` (for SRID 4326, `DegToRad4326`), then:
  1. Checks Boost's Order-1 meridian-arc path (`meridian_inverse<double, 1>`): normalizes `diff = lon2 - lon1` into `(-Pi, Pi]`, orders `loLat <= hiLat`, and uses `meridianArc(lat) = (a / (1 + n)) * (lat + (-1.5 * n) * sin(2 * lat))` with `n = f / (2 - f)` when `fpEquals(diff, 0)` (or opposite poles `loLat ≈ -Pi/2 && hiLat ≈ Pi/2`) or `fpEquals(|diff|, Pi)`.
  2. Checks Boost's near-identical guard `fpEquals(lon1, lon2) && fpEquals(lat1, lat2)` (where `fpEquals(a, b)` is `|a - b| <= 2^-52 * max(|a|, |b|, 1.0)`), returning `0.0` instead of `acos(1 - eps)` cancellation noise (~13.5 cm on 1–2 ULP pairs).
  3. Evaluates Boost.Geometry 1.77's `acos` Andoyer formulation (`cosD = sinLat1*sinLat2 + (cosLat1*cosLat2)*cosDLon`, `d = acos(clamp(cosD, -1, 1))`, `H = (d + 3*sin(d))/(1 - cosD)` when `1 - cosD > 2^-52` else `0`, `G = (d - 3*sin(d))/(1 + cosD)` when `1 + cosD > 2^-52` else `0`, `dd = -(f/4)*(H*K + G*L)`, `res = a*(d + dd)`).
- **`ST_Length` on geographic SRS (`AndoyerLengthUnitDeg`, `WGS84LengthDeg`, `LengthAcc`):** parameterized by any ellipsoid `Params{A, B, F}` and angular unit `degToRad` (not hardcoded to SRID 4326). Evaluates consecutive segment distances with `AndoyerDistanceRad` and accumulates them using Neumaier compensated summation (`sum`, `comp`; ~106-bit effective precision, pure binary64 `+`/`-`). This avoids platform-dependent `long double` divergence (80-bit on Linux `x86_64`, 128-bit on Linux `aarch64`, 64-bit on macOS `arm64`) while matching Boost.Geometry / MySQL `ST_Length` even on mixed-scale polylines.
- **Forward Azimuth (`ellipsoid.AzimuthRad`):** spherical initial forward azimuth in `[0, 2*pi)` clockwise from north.

## 4. C ABI (`include/tidb_geo.h` & `rust/tidb-geo-c`)

For TiFlash and other C/C++ consumers, `rust/tidb-geo-c` builds a static/shared library (`libtidb_geo_c.a`) exporting the C99/C++17-compatible API declared in `include/tidb_geo.h`, covering sphere distance, parameterized Andoyer distance and `ST_Length` (slice and streaming `tidb_geo_length_acc_t`), spherical azimuth, WKB 2D point codecs, and all 14 pinned CORE-MATH `b464d7d` elementary math functions.

## 5. Point Binary Codecs (`wkb`)

On geographic SRS (such as SRID 4326), coordinates are stored longitude-first (`X = lon`, `Y = lat`). Non-finite coordinates (`NaN`, `±Inf`) are rejected on both encode and decode.

- **Bare / MySQL wire (25 bytes):** `[srid u32 LE][0x01][type=0x00000001 LE][x f64 LE][y f64 LE]` (little-endian required; EWKB Z/M flags allowed in the general bare format, no EWKB SRID flag)
- **Stored v1 (26 bytes):** `[0x01][bare (25 bytes)]` = `[0x01][srid u32 LE][0x01][type=0x00000001 LE][x f64 LE][y f64 LE]` (`stored[1:]` is byte-for-byte identical to the bare format)
- **Plain OGC WKB (21 bytes):** `[byteOrder 0x00|0x01][type=1][x f64][y f64]` (accepts LE and BE; encodes LE)

## 6. Edge Cases & Canonicalization

- Identical finite points return `+0.0` for distance and `NaN` for azimuth.
- Negative zero outputs are normalized to `+0.0`.
- Non-positive or infinite radius / semi-major axis returns `NaN`.
- Any `NaN` input returns `NaN`.
- Upgrading a formula's mathematical definition in the future requires introducing a new versioned function/opcode rather than silently mutating existing bit outputs.
