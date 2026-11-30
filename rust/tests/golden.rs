use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use tidb_geo::{ellipsoid, sphere, wkb};

struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn next_unit(&mut self) -> f64 {
        ((self.next() >> 11) as f64) * f64::from_bits(0x3ca0_0000_0000_0000) // 2^-53
    }
}

struct Fnv1a64(u64);

impl Fnv1a64 {
    fn new() -> Self {
        Self(14695981039346656037)
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(1099511628211);
        }
    }
    fn finish(self) -> u64 {
        self.0
    }
}

fn canon_bits(x: f64) -> u64 {
    if x.is_nan() {
        0x7ff8_0000_0000_0000
    } else {
        x.to_bits()
    }
}

fn testdata_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("testdata")
        .join(name)
}

fn decode_hex(s: &str) -> Vec<u8> {
    assert_eq!(s.len() % 2, 0);
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn pinned_constants_match_formulas() {
    let p = ellipsoid::Params::new(6378137.0, 298.257223563);
    assert_eq!(p.a.to_bits(), ellipsoid::WGS84.a.to_bits());
    assert_eq!(p.b.to_bits(), ellipsoid::WGS84.b.to_bits());
    assert_eq!(p.f.to_bits(), ellipsoid::WGS84.f.to_bits());
    let mr = sphere::mean_radius(ellipsoid::WGS84.a, ellipsoid::WGS84.b);
    assert_eq!(mr.to_bits(), sphere::DEFAULT_RADIUS_WGS84.to_bits());
}

#[test]
fn golden_geo_vectors_match_go_bit_for_bit() {
    let content = fs::read_to_string(testdata_path("golden_geo.tsv")).unwrap();
    let mut rows = 0;
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        assert_eq!(cols.len(), 9);
        let label = cols[0];
        let lon1 = f64::from_bits(u64::from_str_radix(cols[1], 16).unwrap());
        let lat1 = f64::from_bits(u64::from_str_radix(cols[2], 16).unwrap());
        let lon2 = f64::from_bits(u64::from_str_radix(cols[3], 16).unwrap());
        let lat2 = f64::from_bits(u64::from_str_radix(cols[4], 16).unwrap());
        let want_sph0 = u64::from_str_radix(cols[5], 16).unwrap();
        let want_sph4 = u64::from_str_radix(cols[6], 16).unwrap();
        let want_and = u64::from_str_radix(cols[7], 16).unwrap();
        let want_az = u64::from_str_radix(cols[8], 16).unwrap();

        let got_sph0 = canon_bits(sphere::distance_srid0_default_deg(lon1, lat1, lon2, lat2));
        let got_sph4 = canon_bits(sphere::distance_wgs84_deg(lon1, lat1, lon2, lat2));
        let got_and = canon_bits(ellipsoid::wgs84_distance_deg(lon1, lat1, lon2, lat2));
        let got_az = canon_bits(ellipsoid::azimuth_deg(lon1, lat1, lon2, lat2));

        assert_eq!(
            got_sph0, want_sph0,
            "{label} sphere_srid0 mismatch: got {got_sph0:016x}, want {want_sph0:016x}"
        );
        assert_eq!(
            got_sph4, want_sph4,
            "{label} sphere_wgs84 mismatch: got {got_sph4:016x}, want {want_sph4:016x}"
        );
        assert_eq!(
            got_and, want_and,
            "{label} andoyer mismatch: got {got_and:016x}, want {want_and:016x}"
        );
        assert_eq!(
            got_az, want_az,
            "{label} azimuth mismatch: got {got_az:016x}, want {want_az:016x}"
        );
        rows += 1;
    }
    assert!(rows >= 15);
}

#[test]
fn golden_wkb_vectors_match_go_byte_for_byte() {
    let content = fs::read_to_string(testdata_path("golden_wkb.tsv")).unwrap();
    let mut rows = 0;
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        assert_eq!(cols.len(), 7);
        let label = cols[0];
        let srid: u32 = cols[1].parse().unwrap();
        let x = f64::from_bits(u64::from_str_radix(cols[2], 16).unwrap());
        let y = f64::from_bits(u64::from_str_radix(cols[3], 16).unwrap());
        let want_stored = decode_hex(cols[4]);
        let want_mysql = decode_hex(cols[5]);
        let want_wkb = decode_hex(cols[6]);

        let p = wkb::Point { srid, x, y };
        let got_stored = wkb::encode_stored_point(p).unwrap();
        let got_mysql = wkb::encode_mysql_point(p).unwrap();
        let got_wkb = wkb::encode_wkb_point(x, y).unwrap();

        assert_eq!(&got_stored[..], &want_stored[..], "{label} stored mismatch");
        assert_eq!(&got_mysql[..], &want_mysql[..], "{label} mysql mismatch");
        assert_eq!(
            &got_stored[1..],
            &got_mysql[..],
            "{label} stored[1..] != bare/mysql"
        );
        assert_eq!(&got_wkb[..], &want_wkb[..], "{label} wkb mismatch");

        let dp = wkb::decode_stored_point(&want_stored).unwrap();
        assert_eq!(dp.srid, srid);
        assert_eq!(dp.x.to_bits(), x.to_bits());
        assert_eq!(dp.y.to_bits(), y.to_bits());

        assert_eq!(
            &wkb::stored_to_mysql_point(&want_stored).unwrap()[..],
            &want_mysql[..]
        );
        assert_eq!(
            &wkb::mysql_to_stored_point(&want_mysql).unwrap()[..],
            &want_stored[..]
        );
        rows += 1;
    }
    assert!(rows >= 4);
}

#[test]
fn cross_language_100k_bit_hashes_match_go() {
    let content = fs::read_to_string(testdata_path("golden_hashes.tsv")).unwrap();
    let mut want: HashMap<String, u64> = HashMap::new();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        want.insert(
            cols[0].to_string(),
            u64::from_str_radix(cols[1], 16).unwrap(),
        );
    }

    let mut hs0 = Fnv1a64::new();
    let mut hs4 = Fnv1a64::new();
    let mut ha = Fnv1a64::new();
    let mut hz = Fnv1a64::new();
    let mut hl = Fnv1a64::new();
    let mut hw = Fnv1a64::new();
    let mut line_buf = [0.0f64; 20];

    let mut rng = SplitMix64 {
        state: 0x2026_1129_71db_6e00,
    };
    for i in 0..100_000 {
        let lon1 = (rng.next_unit() * 2.0 - 1.0) * 180.0;
        let lat1 = (rng.next_unit() * 2.0 - 1.0) * 90.0;
        let lon2 = (rng.next_unit() * 2.0 - 1.0) * 180.0;
        let lat2 = (rng.next_unit() * 2.0 - 1.0) * 90.0;

        let d_sph0 = sphere::distance_srid0_default_deg(lon1, lat1, lon2, lat2);
        hs0.write(&canon_bits(d_sph0).to_le_bytes());

        let d_sph4 = sphere::distance_wgs84_deg(lon1, lat1, lon2, lat2);
        hs4.write(&canon_bits(d_sph4).to_le_bytes());

        let d_and = ellipsoid::wgs84_distance_deg(lon1, lat1, lon2, lat2);
        ha.write(&canon_bits(d_and).to_le_bytes());

        let az = ellipsoid::azimuth_deg(lon1, lat1, lon2, lat2);
        hz.write(&canon_bits(az).to_le_bytes());

        if i < 10_000 {
            let n_pts = 2 + (i % 9);
            for j in 0..n_pts {
                line_buf[2 * j] = (rng.next_unit() * 2.0 - 1.0) * 180.0;
                line_buf[2 * j + 1] = (rng.next_unit() * 2.0 - 1.0) * 90.0;
            }
            let d_len = ellipsoid::wgs84_length_deg(&line_buf[..2 * n_pts]);
            hl.write(&canon_bits(d_len).to_le_bytes());
        }

        if i < 2000 {
            let st = wkb::encode_stored_point(wkb::Point {
                srid: 4326,
                x: lon1,
                y: lat1,
            })
            .unwrap();
            hw.write(&st);
        }
    }

    let got_s0 = hs0.finish();
    let got_s4 = hs4.finish();
    let got_a = ha.finish();
    let got_z = hz.finish();
    let got_l = hl.finish();
    let got_w = hw.finish();

    assert_eq!(
        got_s0, want["sphere_srid0_100k"],
        "sphere_srid0_100k hash mismatch"
    );
    assert_eq!(
        got_s4, want["sphere_wgs84_100k"],
        "sphere_wgs84_100k hash mismatch"
    );
    assert_eq!(got_a, want["andoyer_100k"], "andoyer_100k hash mismatch");
    assert_eq!(got_z, want["azimuth_100k"], "azimuth_100k hash mismatch");
    assert_eq!(got_l, want["length_10k"], "length_10k hash mismatch");
    assert_eq!(got_w, want["wkb_2k"], "wkb_2k hash mismatch");
}

fn ulp_diff(a: f64, b: f64) -> u64 {
    if a.is_nan() && b.is_nan() {
        return 0;
    }
    if a == 0.0 && b == 0.0 {
        return 0;
    }
    let ua = a.to_bits();
    let ub = b.to_bits();
    if (ua >> 63) != (ub >> 63) {
        return u64::MAX;
    }
    ua.abs_diff(ub)
}

fn parse_hex_f64(s: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(s, 16).unwrap())
}

fn parse_coords_hex(s: &str) -> Vec<f64> {
    s.split(',').map(parse_hex_f64).collect()
}

#[test]
fn mysql_9_7_reference_vectors_match() {
    let content = fs::read_to_string(testdata_path("mysql_9_7_reference.tsv")).unwrap();
    let mut total = 0usize;
    let mut bit_exact = 0usize;
    let mut max_ulp = 0u64;

    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        assert_eq!(cols.len(), 10);
        let kind = cols[0];
        let label = cols[1];
        let a = parse_hex_f64(cols[3]);
        let inv_f = parse_hex_f64(cols[4]);
        let unit = parse_hex_f64(cols[5]);
        let radius = parse_hex_f64(cols[6]);
        let want = parse_hex_f64(cols[8]);

        let got = match kind {
            "sphere_srid0" => {
                let xy = parse_coords_hex(cols[7]);
                sphere::distance_srid0_deg(xy[0], xy[1], xy[2], xy[3], radius)
            }
            "sphere_4326" => {
                let xy = parse_coords_hex(cols[7]);
                sphere::distance_wgs84_deg(xy[0], xy[1], xy[2], xy[3])
            }
            "andoyer_dist" => {
                let xy = parse_coords_hex(cols[7]);
                let p = ellipsoid::Params::new(a, inv_f);
                ellipsoid::andoyer_distance_unit_deg(xy[0], xy[1], xy[2], xy[3], unit, p)
            }
            "andoyer_len" => {
                let xy = parse_coords_hex(cols[7]);
                let p = ellipsoid::Params::new(a, inv_f);
                ellipsoid::andoyer_length_unit_deg(&xy, unit, p)
            }
            "andoyer_mlen" => {
                let p = ellipsoid::Params::new(a, inv_f);
                let mut acc = ellipsoid::LengthAcc::new();
                for part in cols[7].split('|') {
                    let xy = parse_coords_hex(part);
                    acc.add_line_unit_deg(&xy, unit, p);
                }
                acc.result()
            }
            other => panic!("unknown kind: {other}"),
        };

        let u = ulp_diff(got, want);
        total += 1;
        if u == 0 {
            bit_exact += 1;
        }
        if u > max_ulp {
            max_ulp = u;
        }
        if kind == "sphere_srid0" || kind == "sphere_4326" || kind == "andoyer_dist" {
            assert!(
                u <= 2,
                "{kind}/{label}: got={:016x} ({got}), mysql={:016x} ({want}), ulp_diff={u}",
                got.to_bits(),
                want.to_bits()
            );
        } else {
            let rel = if want != 0.0 {
                (got - want).abs() / want.abs()
            } else if got != 0.0 {
                f64::INFINITY
            } else {
                0.0
            };
            assert!(
                u <= 2 || rel <= 1e-9,
                "{kind}/{label}: got={:016x} ({got}), mysql={:016x} ({want}), rel={rel:.3e}, ulp_diff={u}",
                got.to_bits(),
                want.to_bits()
            );
        }
    }
    assert!(total >= 95);
    assert!(
        bit_exact * 100 >= total * 95,
        "expected >= 95% bit-identical with MySQL 9.7.2, got {bit_exact}/{total}"
    );
    println!(
        "Rust vs MySQL 9.7.2: {bit_exact}/{total} bit-identical ({:.1}%), max ULP diff = {max_ulp}",
        100.0 * (bit_exact as f64) / (total as f64)
    );
}

#[test]
fn wkb_error_cases_match_go() {
    assert_eq!(wkb::decode_stored_point(&[]), Err(wkb::WkbError::Invalid));

    let mut bad_ver = [0u8; wkb::STORED_POINT_SIZE];
    bad_ver[0] = 0x02;
    assert_eq!(
        wkb::decode_stored_point(&bad_ver),
        Err(wkb::WkbError::UnsupportedVersion)
    );

    let mut be_mysql = [0u8; wkb::MYSQL_POINT_SIZE];
    be_mysql[4] = wkb::BYTE_ORDER_BIG_ENDIAN;
    assert_eq!(
        wkb::decode_mysql_point(&be_mysql),
        Err(wkb::WkbError::BigEndianNotAllowed)
    );

    let mut with_srid_flag = [0u8; wkb::STORED_POINT_SIZE];
    with_srid_flag[0] = wkb::VERSION1;
    with_srid_flag[5] = wkb::BYTE_ORDER_LITTLE_ENDIAN;
    with_srid_flag[6..10].copy_from_slice(&(wkb::TYPE_POINT | wkb::FLAG_SRID).to_le_bytes());
    assert_eq!(
        wkb::decode_stored_point(&with_srid_flag),
        Err(wkb::WkbError::Invalid)
    );

    let mut point_z = [0u8; wkb::STORED_POINT_SIZE];
    point_z[0] = wkb::VERSION1;
    point_z[5] = wkb::BYTE_ORDER_LITTLE_ENDIAN;
    point_z[6..10].copy_from_slice(&(wkb::TYPE_POINT | 0x8000_0000).to_le_bytes());
    assert_eq!(
        wkb::decode_stored_point(&point_z),
        Err(wkb::WkbError::NotPoint)
    );

    assert_eq!(
        wkb::encode_stored_point(wkb::Point {
            srid: 4326,
            x: f64::NAN,
            y: 0.0
        }),
        Err(wkb::WkbError::NonFiniteCoord)
    );
}
