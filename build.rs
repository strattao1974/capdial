fn main() {
    let here = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let (manifest, icons) = (here.join("capdial.manifest"), here.join("assets/icons.res"));
    println!("cargo:rerun-if-changed=capdial.manifest");
    println!("cargo:rerun-if-changed=assets/icons.res");
    println!("cargo:rustc-link-arg={}", icons.display());
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
}
