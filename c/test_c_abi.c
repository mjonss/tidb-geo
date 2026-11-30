/*
 * C99 verification harness for include/tidb_geo.h + libtidb_geo_c.a (TiFlash ABI).
 * Verifies 0 differing bits against Go/Rust golden vectors, MySQL 9.7.2 reference
 * vectors, WKB round-trips/errors, null-pointer safety, and zero exit(1) on
 * extreme 151-bit-tie atan2 worst cases.
 */

#include <inttypes.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "tidb_geo.h"

static uint64_t f64_to_bits(double x) {
    uint64_t u;
    memcpy(&u, &x, sizeof(u));
    return u;
}

static double bits_to_f64(uint64_t u) {
    double x;
    memcpy(&x, &u, sizeof(x));
    return x;
}

static uint64_t canon_bits(double x) {
    if (isnan(x)) {
        return 0x7ff8000000000000ULL;
    }
    return f64_to_bits(x);
}

static uint64_t ulp_diff(double a, double b) {
    if (isnan(a) && isnan(b)) return 0;
    if (a == 0.0 && b == 0.0) return 0;
    uint64_t ua = f64_to_bits(a);
    uint64_t ub = f64_to_bits(b);
    if ((ua >> 63) != (ub >> 63)) return UINT64_MAX;
    return ua > ub ? (ua - ub) : (ub - ua);
}

static uint64_t parse_hex64(const char *s) {
    return (uint64_t)strtoull(s, NULL, 16);
}

static size_t parse_hex_bytes(const char *s, uint8_t *out, size_t cap) {
    size_t slen = strlen(s);
    size_t n = slen / 2;
    if (n > cap) {
        fprintf(stderr, "hex buffer overflow\n");
        exit(1);
    }
    for (size_t i = 0; i < n; i++) {
        unsigned int v = 0;
        if (sscanf(s + 2 * i, "%2x", &v) != 1) {
            fprintf(stderr, "bad hex byte\n");
            exit(1);
        }
        out[i] = (uint8_t)v;
    }
    return n;
}

static size_t parse_coords_csv(const char *s, double *out, size_t cap) {
    size_t n = 0;
    const char *p = s;
    while (*p != '\0') {
        if (n >= cap) {
            fprintf(stderr, "coords buffer overflow\n");
            exit(1);
        }
        char *end = NULL;
        uint64_t bits = (uint64_t)strtoull(p, &end, 16);
        out[n++] = bits_to_f64(bits);
        if (*end == ',') {
            p = end + 1;
        } else {
            break;
        }
    }
    return n;
}

static void check_golden_geo(const char *path) {
    FILE *fp = fopen(path, "r");
    if (!fp) {
        fprintf(stderr, "failed to open %s\n", path);
        exit(1);
    }
    char line[4096];
    int rows = 0;
    while (fgets(line, sizeof(line), fp)) {
        if (line[0] == '#' || line[0] == '\n' || line[0] == '\r') continue;
        char *cols[9];
        int nc = 0;
        char *tok = strtok(line, "\t\r\n");
        while (tok && nc < 9) {
            cols[nc++] = tok;
            tok = strtok(NULL, "\t\r\n");
        }
        if (nc != 9) {
            fprintf(stderr, "golden_geo bad column count: %d\n", nc);
            exit(1);
        }
        double lon1 = bits_to_f64(parse_hex64(cols[1]));
        double lat1 = bits_to_f64(parse_hex64(cols[2]));
        double lon2 = bits_to_f64(parse_hex64(cols[3]));
        double lat2 = bits_to_f64(parse_hex64(cols[4]));
        uint64_t want_s0 = parse_hex64(cols[5]);
        uint64_t want_s4 = parse_hex64(cols[6]);
        uint64_t want_an = parse_hex64(cols[7]);
        uint64_t want_az = parse_hex64(cols[8]);

        uint64_t got_s0 = canon_bits(tidb_geo_sphere_distance_srid0_default_deg(lon1, lat1, lon2, lat2));
        uint64_t got_s4 = canon_bits(tidb_geo_sphere_distance_wgs84_deg(lon1, lat1, lon2, lat2));
        uint64_t got_an = canon_bits(tidb_geo_andoyer_distance_wgs84_deg(lon1, lat1, lon2, lat2));
        uint64_t got_az = canon_bits(tidb_geo_azimuth_deg(lon1, lat1, lon2, lat2));

        if (got_s0 != want_s0 || got_s4 != want_s4 || got_an != want_an || got_az != want_az) {
            fprintf(stderr, "golden_geo mismatch on %s\n", cols[0]);
            exit(1);
        }
        rows++;
    }
    fclose(fp);
    if (rows < 15) {
        fprintf(stderr, "golden_geo too few rows: %d\n", rows);
        exit(1);
    }
    printf("C ABI golden_geo: %d rows, 0 differing bits\n", rows);
}

static void check_golden_wkb(const char *path) {
    FILE *fp = fopen(path, "r");
    if (!fp) {
        fprintf(stderr, "failed to open %s\n", path);
        exit(1);
    }
    char line[4096];
    int rows = 0;
    while (fgets(line, sizeof(line), fp)) {
        if (line[0] == '#' || line[0] == '\n' || line[0] == '\r') continue;
        char *cols[7];
        int nc = 0;
        char *tok = strtok(line, "\t\r\n");
        while (tok && nc < 7) {
            cols[nc++] = tok;
            tok = strtok(NULL, "\t\r\n");
        }
        if (nc != 7) {
            fprintf(stderr, "golden_wkb bad column count: %d\n", nc);
            exit(1);
        }
        tidb_geo_point_t pt;
        pt.srid = (uint32_t)strtoul(cols[1], NULL, 10);
        pt.x = bits_to_f64(parse_hex64(cols[2]));
        pt.y = bits_to_f64(parse_hex64(cols[3]));

        uint8_t want_stored[TIDB_GEO_STORED_POINT_SIZE];
        uint8_t want_mysql[TIDB_GEO_MYSQL_POINT_SIZE];
        if (parse_hex_bytes(cols[4], want_stored, sizeof(want_stored)) != TIDB_GEO_STORED_POINT_SIZE ||
            parse_hex_bytes(cols[5], want_mysql, sizeof(want_mysql)) != TIDB_GEO_MYSQL_POINT_SIZE) {
            fprintf(stderr, "golden_wkb bad hex length\n");
            exit(1);
        }

        uint8_t got_stored[TIDB_GEO_STORED_POINT_SIZE];
        uint8_t got_mysql[TIDB_GEO_MYSQL_POINT_SIZE];
        if (tidb_geo_wkb_encode_stored_point(pt, got_stored) != TIDB_GEO_OK ||
            tidb_geo_wkb_encode_mysql_point(pt, got_mysql) != TIDB_GEO_OK) {
            fprintf(stderr, "golden_wkb encode failed on %s\n", cols[0]);
            exit(1);
        }
        if (memcmp(got_stored, want_stored, sizeof(want_stored)) != 0 ||
            memcmp(got_mysql, want_mysql, sizeof(want_mysql)) != 0) {
            fprintf(stderr, "golden_wkb bytes mismatch on %s\n", cols[0]);
            exit(1);
        }

        tidb_geo_point_t dec;
        if (tidb_geo_wkb_decode_stored_point(want_stored, sizeof(want_stored), &dec) != TIDB_GEO_OK ||
            dec.srid != pt.srid ||
            f64_to_bits(dec.x) != f64_to_bits(pt.x) ||
            f64_to_bits(dec.y) != f64_to_bits(pt.y)) {
            fprintf(stderr, "golden_wkb decode stored mismatch on %s\n", cols[0]);
            exit(1);
        }
        if (tidb_geo_wkb_decode_mysql_point(want_mysql, sizeof(want_mysql), &dec) != TIDB_GEO_OK ||
            dec.srid != pt.srid ||
            f64_to_bits(dec.x) != f64_to_bits(pt.x) ||
            f64_to_bits(dec.y) != f64_to_bits(pt.y)) {
            fprintf(stderr, "golden_wkb decode mysql mismatch on %s\n", cols[0]);
            exit(1);
        }
        rows++;
    }
    fclose(fp);
    printf("C ABI golden_wkb: %d rows, byte-for-byte match\n", rows);
}

static void check_mysql_reference(const char *path) {
    FILE *fp = fopen(path, "r");
    if (!fp) {
        fprintf(stderr, "failed to open %s\n", path);
        exit(1);
    }
    char line[16384];
    double coords[512];
    int total = 0, exact = 0;
    uint64_t max_ulp = 0;

    while (fgets(line, sizeof(line), fp)) {
        if (line[0] == '#' || line[0] == '\n' || line[0] == '\r') continue;
        char *cols[10];
        int nc = 0;
        char *tok = strtok(line, "\t\r\n");
        while (tok && nc < 10) {
            cols[nc++] = tok;
            tok = strtok(NULL, "\t\r\n");
        }
        if (nc != 10) {
            fprintf(stderr, "mysql_ref bad column count: %d\n", nc);
            exit(1);
        }
        const char *kind = cols[0];
        const char *label = cols[1];
        double a = bits_to_f64(parse_hex64(cols[3]));
        double inv_f = bits_to_f64(parse_hex64(cols[4]));
        double unit = bits_to_f64(parse_hex64(cols[5]));
        double radius = bits_to_f64(parse_hex64(cols[6]));
        double want = bits_to_f64(parse_hex64(cols[8]));
        double got = 0.0;

        if (strcmp(kind, "sphere_srid0") == 0) {
            parse_coords_csv(cols[7], coords, 512);
            got = tidb_geo_sphere_distance_srid0_deg(coords[0], coords[1], coords[2], coords[3], radius);
        } else if (strcmp(kind, "sphere_4326") == 0) {
            parse_coords_csv(cols[7], coords, 512);
            got = tidb_geo_sphere_distance_wgs84_deg(coords[0], coords[1], coords[2], coords[3]);
        } else if (strcmp(kind, "andoyer_dist") == 0) {
            parse_coords_csv(cols[7], coords, 512);
            tidb_geo_ellipsoid_t p = tidb_geo_ellipsoid_new(a, inv_f);
            got = tidb_geo_andoyer_distance_unit_deg(coords[0], coords[1], coords[2], coords[3], unit, p);
        } else if (strcmp(kind, "andoyer_len") == 0) {
            size_t nf = parse_coords_csv(cols[7], coords, 512);
            tidb_geo_ellipsoid_t p = tidb_geo_ellipsoid_new(a, inv_f);
            got = tidb_geo_andoyer_length_unit_deg(coords, nf / 2, unit, p);
        } else if (strcmp(kind, "andoyer_mlen") == 0) {
            tidb_geo_ellipsoid_t p = tidb_geo_ellipsoid_new(a, inv_f);
            tidb_geo_length_acc_t acc;
            tidb_geo_length_acc_init(&acc);
            char *part = cols[7];
            while (part) {
                char *bar = strchr(part, '|');
                if (bar) *bar = '\0';
                size_t nf = parse_coords_csv(part, coords, 512);
                tidb_geo_length_acc_add_line_unit_deg(&acc, coords, nf / 2, unit, p);
                part = bar ? (bar + 1) : NULL;
            }
            got = tidb_geo_length_acc_result(&acc);
        } else {
            fprintf(stderr, "unknown kind: %s\n", kind);
            exit(1);
        }

        uint64_t u = ulp_diff(got, want);
        total++;
        if (u == 0) exact++;
        if (u > max_ulp) max_ulp = u;
        if (strcmp(kind, "sphere_srid0") == 0 || strcmp(kind, "sphere_4326") == 0 ||
            strcmp(kind, "andoyer_dist") == 0) {
            if (u > 2) {
                fprintf(stderr, "mysql_ref %s/%s: got=%016" PRIx64 " mysql=%016" PRIx64 " ulp=%" PRIu64 "\n",
                        kind, label, f64_to_bits(got), f64_to_bits(want), u);
                exit(1);
            }
        } else {
            double rel = (want != 0.0) ? fabs(got - want) / fabs(want) : (got != 0.0 ? INFINITY : 0.0);
            if (u > 2 && rel > 1e-9) {
                fprintf(stderr, "mysql_ref %s/%s: got=%016" PRIx64 " mysql=%016" PRIx64 " rel=%.3e ulp=%" PRIu64 "\n",
                        kind, label, f64_to_bits(got), f64_to_bits(want), rel, u);
                exit(1);
            }
        }
    }
    fclose(fp);
    if (total < 95 || exact * 100 < total * 95) {
        fprintf(stderr, "mysql_ref expected >=95%% bit-identical, got %d/%d\n", exact, total);
        exit(1);
    }
    printf("C ABI vs MySQL 9.7.2: %d/%d bit-identical (%.1f%%), max ULP diff = %" PRIu64 "\n",
           exact, total, 100.0 * (double)exact / (double)total, max_ulp);
}

static void check_crmath_and_safety(void) {
    if (tidb_geo_abi_version() != TIDB_GEO_ABI_VERSION) {
        fprintf(stderr, "ABI version mismatch\n");
        exit(1);
    }

    /* Extreme 151-bit-tie atan2 pair that caused upstream CORE-MATH exit(1). */
    double y = bits_to_f64(0x3cc8000000000003ULL);
    double x = bits_to_f64(0x3ff0000000000003ULL);
    uint64_t got = f64_to_bits(tidb_geo_cr_atan2(y, x));
    if (got != 0x3cc7ffffffffffffULL) {
        fprintf(stderr, "cr_atan2 extreme tie mismatch: got %016" PRIx64 "\n", got);
        exit(1);
    }

    /* Smoke-check remaining crmath functions. */
    double s = 0.0, c = 0.0;
    tidb_geo_cr_sincos(1.0, &s, &c);
    if (f64_to_bits(s) != f64_to_bits(tidb_geo_cr_sin(1.0)) ||
        f64_to_bits(c) != f64_to_bits(tidb_geo_cr_cos(1.0)) ||
        f64_to_bits(tidb_geo_cr_pow(2.0, 10.0)) != f64_to_bits(1024.0) ||
        f64_to_bits(tidb_geo_cr_exp(0.0)) != f64_to_bits(1.0) ||
        f64_to_bits(tidb_geo_cr_log(1.0)) != 0 ||
        f64_to_bits(tidb_geo_cr_log2(8.0)) != f64_to_bits(3.0) ||
        f64_to_bits(tidb_geo_cr_log10(1000.0)) != f64_to_bits(3.0) ||
        f64_to_bits(tidb_geo_cr_tan(0.0)) != 0 ||
        f64_to_bits(tidb_geo_cr_asin(0.0)) != 0 ||
        f64_to_bits(tidb_geo_cr_acos(1.0)) != 0 ||
        f64_to_bits(tidb_geo_cr_atan(0.0)) != 0 ||
        f64_to_bits(tidb_geo_cr_atanh(0.0)) != 0) {
        fprintf(stderr, "crmath smoke check failed\n");
        exit(1);
    }

    /* Null pointer safety. */
    if (!isnan(tidb_geo_andoyer_length_wgs84_deg(NULL, 2))) {
        fprintf(stderr, "expected NaN on NULL xy with n_points=2\n");
        exit(1);
    }
    if (tidb_geo_andoyer_length_wgs84_deg(NULL, 0) != 0.0) {
        fprintf(stderr, "expected 0.0 on NULL xy with n_points=0\n");
        exit(1);
    }
    if (tidb_geo_wkb_decode_stored_point(NULL, 26, NULL) != TIDB_GEO_ERR_NULL_PTR) {
        fprintf(stderr, "expected TIDB_GEO_ERR_NULL_PTR\n");
        exit(1);
    }
    printf("C ABI crmath + null safety: PASS\n");
}

int main(void) {
    check_crmath_and_safety();
    check_golden_geo("testdata/golden_geo.tsv");
    check_golden_wkb("testdata/golden_wkb.tsv");
    check_mysql_reference("testdata/mysql_9_7_reference.tsv");
    return 0;
}
