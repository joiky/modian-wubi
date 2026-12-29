fn main() {
    println!("cargo:rerun-if-changed=resources.rc");
    println!("cargo:rerun-if-changed=../../assets");
    println!("cargo:rustc-cdylib-link-arg=/guard:cf");
    // MSVC's warning concerns linking the generated import library. COM
    // consumers resolve these four exports dynamically via GetProcAddress.
    println!("cargo:rustc-cdylib-link-arg=/IGNORE:4104");
    embed_resource::compile("resources.rc", embed_resource::NONE)
        .manifest_required()
        .expect("resource compiler");
}
