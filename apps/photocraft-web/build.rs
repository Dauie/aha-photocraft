// No read of an upstream channel variable. Missing means the stable developer target.
fn main() {
    println!("cargo:rerun-if-env-changed=AHA_STUDIO_CHANNEL");
    let id = match std::env::var_os("AHA_STUDIO_CHANNEL") {
        None => "com.ahaos.studio.chroma",
        Some(value) if value == "stable" => "com.ahaos.studio.chroma",
        Some(value) if value == "nightly" => "com.ahaos.studio.chroma.nightly",
        _ => panic!("AHA_STUDIO_CHANNEL must be stable or nightly"),
    };
    println!("cargo:rustc-env=AHA_STUDIO_ID={id}");
}
