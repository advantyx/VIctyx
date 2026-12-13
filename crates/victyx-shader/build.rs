// With the `agility-tests` feature, the package's test programs export the Agility SDK's
// version and path (`src/agility_tests.rs`), as victyx-engine.exe does (apps/victyx/build.rs).
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_FEATURE_AGILITY_TESTS").is_some()
        && std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
    {
        // (/INCLUDE: a test program that names nothing of the module still links it.)
        for name in ["D3D12SDKVersion", "D3D12SDKPath"] {
            println!("cargo:rustc-link-arg=/INCLUDE:{name}");
            println!("cargo:rustc-link-arg=/EXPORT:{name},DATA");
        }
    }
}
