use flate2::{Compression, write::ZlibEncoder};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

fn pack(out: &Path, key: &str, input: Option<PathBuf>, src: &mut String) {
    let data = if let Some(p) = input {
        println!("cargo:rerun-if-changed={}", p.display());
        let buf = fs::read(&p).expect("unable to read payload");
        assert!(!buf.is_empty() && buf.len() < 64 * 1024 * 1024);
        if key != "NOTICE" {
            assert_eq!(&buf[..2], b"MZ");
            let pe = u32::from_le_bytes(buf[60..64].try_into().unwrap()) as usize;
            assert_eq!(&buf[pe..pe + 4], b"PE\0\0");
            let machine = u16::from_le_bytes(buf[pe + 4..pe + 6].try_into().unwrap());
            assert_eq!(machine, if key == "X64" { 0x8664 } else { 0x014c });
        }
        buf
    } else {
        vec![]
    };
    let mut z = ZlibEncoder::new(Vec::new(), Compression::best());
    z.write_all(&data).unwrap();
    fs::write(out.join(format!("{key}.z")), z.finish().unwrap()).unwrap();
    src.push_str(&format!(
        "const {key}:Blob=Blob{{packed:include_bytes!(\"{key}.z\"),size:{},digest:\"{:X}\"}};\n",
        data.len(),
        Sha256::digest(&data)
    ));
}
fn main() {
    println!("cargo:rerun-if-env-changed=MODIAN_PAYLOAD_DIR");
    println!("cargo:rerun-if-changed=resources.rc");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=../../assets/app.ico");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows" {
        embed_resource::compile("resources.rc", embed_resource::NONE)
            .manifest_required()
            .expect("resource compiler");
        println!("cargo:rustc-link-arg-bins=/guard:cf");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:NO");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let folder = env::var_os("MODIAN_PAYLOAD_DIR").map(PathBuf::from);
    let mut src = format!("pub const PACKAGED:bool={};\n", folder.is_some());
    for (name, file) in [
        ("X64", "x64.dll"),
        ("X86", "x86.dll"),
        ("NOTICE", "NOTICE.txt"),
    ] {
        pack(&out, name, folder.as_ref().map(|d| d.join(file)), &mut src);
    }
    fs::write(out.join("payload.rs"), src).unwrap();
}
