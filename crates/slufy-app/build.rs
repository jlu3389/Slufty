fn main() {
    // Match macOS/Linux's standard 8 MiB main-thread stack size on Windows MSVC so deeply
    // nested GPUI element trees never exceed Windows' 1 MiB default stack in debug builds.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=/STACK:8388608");
    }
}
