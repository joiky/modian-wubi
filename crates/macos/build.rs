fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos" {
        println!("cargo:rerun-if-changed=InputSource.h");
        for file in ["Services.m", "Studio.m"] {
            println!("cargo:rerun-if-changed={file}");
        }
        cc::Build::new()
            .files(["Services.m", "Studio.m"])
            .flag("-fobjc-arc")
            .compile("mac_services");
        for framework in ["Cocoa", "Carbon", "CoreText", "UniformTypeIdentifiers"] {
            println!("cargo:rustc-link-lib=framework={framework}");
        }
    }
}
