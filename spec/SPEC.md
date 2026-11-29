# tidb-geo Bit-Identity Specification

This document defines the exact binary formats, IEEE 754 constants, evaluation order, and edge-case rules shared by the Go (`tidb-server`) and Rust (`tikv` coprocessor) implementations in this repository.

## 1. Elementary Math Contract

All transcendental calls must be correctly rounded to 0.5 ULP under IEEE 754 round-to-nearest-even (`RN`):

- **Go:** [`github.com/mjonss/crmath`](https://github.com/mjonss/crmath) (pure-Go port of CORE-MATH, `CGO_ENABLED=0`)
- **Rust:** [`core-math`](https://crates.io/crates/core-math) (CORE-MATH C via zero-overhead static FFI)

## 2. Unfused Outer Arithmetic

All composite formulas outside elementary functions must use unfused IEEE 754 binary64 `+`, `-`, `*`, `/`, and `sqrt` in the exact parenthesized order specified below:

- **Go:** Every `float64` multiplication feeding `+` or `-` is wrapped in `float64(...)` and enforced by `internal/nofmalint`.
- **Rust:** Uses standard Rust `*` / `+` / `-` (never `mul_add`) with default IEEE rounding.
- **C++ (future TiFlash):** Compile scalar geospatial kernels with `-ffp-contract=off`.

**Rationale:** Elementary math (`crmath` / `core-math`) requires explicit FMA internally for error-free splits to prove 0.5 ULP rounding. Outer geospatial formulas do not benefit meaningfully from FMA, and forcing unfused avoids Rust `f64::mul_add` calling `libm` `fma()` on baseline `x86_64` (no `+fma`), avoids `GOAMD64=v1` `runtime.x86HasFMA` branches, keeps Rust code readable, and matches MySQL / Boost.Geometry's unfused formulas.

## 3. Binary64 Constants (Pinned IEEE 754 Bit Patterns)

Irrational and non-terminating constants (`Pi`, `TwoPi`, `DegToRad`, `WGS84.F`) use their correctly rounded binary64 values pinned by exact IEEE 754 bit pattern so Go and Rust agree on every bit:

| Constant | Value | IEEE 754 Hex Bits |
| --- | --- | --- |
| `Pi` | `0x1.921fb54442d18p+1` | `0x400921fb54442d18` |
| `TwoPi` | `0x1.921fb54442d18p+2` | `0x401921fb54442d18` |
| `DegToRad` | `0x1.1df46a2529d39p-6` | `0x3f91df46a2529d39` |
| `DefaultSphereRadius` | `6370986.0` m | `0x41584daa80000000` |
| `WGS84.A` | `6378137.0` m | `0x415854a640000000` |
| `WGS84.F` | `1.0 / 298.257223563` | `0x3f6b775a84f3e128` |

## 4. Point Binary Codecs (`wkb`)

On geographic SRS (such as SRID 4326), coordinates are stored longitude-first (`X = lon`, `Y = lat`). Non-finite coordinates (`NaN`, `±Inf`) are rejected on both encode and decode.

- **Bare / MySQL wire (25 bytes):** `[srid u32 LE][0x01][type=0x00000001 LE][x f64 LE][y f64 LE]` (little-endian required; EWKB Z/M flags allowed in the general bare format, no EWKB SRID flag)
- **Stored v1 (26 bytes):** `[0x01][bare (25 bytes)]` = `[0x01][srid u32 LE][0x01][type=0x00000001 LE][x f64 LE][y f64 LE]` (`stored[1:]` is byte-for-byte identical to the bare format)
- **Plain OGC WKB (21 bytes):** `[byteOrder 0x00|0x01][type=1][x f64][y f64]` (accepts LE and BE; encodes LE)

## 5. Edge Cases & Canonicalization

- Identical finite points return `+0.0` for distance and `NaN` for azimuth.
- Negative zero outputs are normalized to `+0.0`.
- Non-positive or infinite radius / semi-major axis returns `NaN`.
- Any `NaN` input returns `NaN`.
- Upgrading a formula's mathematical definition in the future requires introducing a new versioned function/opcode rather than silently mutating existing bit outputs.
