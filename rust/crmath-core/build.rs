fn main() {
    let sources = [
        "vendor/src/binary64/acos/acos.c",
        "vendor/src/binary64/asin/asin.c",
        "vendor/src/binary64/atan/atan.c",
        "vendor/src/binary64/atan2/atan2.c",
        "vendor/src/binary64/atanh/atanh.c",
        "vendor/src/binary64/cos/cos.c",
        "vendor/src/binary64/exp/exp.c",
        "vendor/src/binary64/log/log.c",
        "vendor/src/binary64/log2/log2.c",
        "vendor/src/binary64/log10/log10.c",
        "vendor/src/binary64/pow/pow.c",
        "vendor/src/binary64/sin/sin.c",
        "vendor/src/binary64/sincos/sincos.c",
        "vendor/src/binary64/tan/tan.c",
    ];

    println!("cargo:rerun-if-changed=vendor/src/binary64");

    let mut build = cc::Build::new();
    for src in sources {
        build.file(src);
    }

    // Portable optimization flags:
    // - No -march=native so binaries run on any CPU matching the target triple.
    // - -ffp-contract=off so only CORE-MATH's explicit __builtin_fma() calls
    //   fuse, matching Go crmath and IEEE 754 evaluation order.
    // - CORE_MATH_SUPPORT_ERRNO is intentionally left undefined so errno is
    //   never mutated.
    build
        .opt_level(2)
        .flag_if_supported("-ffp-contract=off")
        .flag_if_supported("-fno-math-errno")
        .warnings(false)
        .compile("crmath_core_c");

    #[cfg(unix)]
    println!("cargo:rustc-link-lib=m");
}
