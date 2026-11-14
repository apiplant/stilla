fn main() {
    let dist =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../web/plugins/bases/dist");
    if !dist.exists() {
        std::fs::create_dir_all(&dist).expect("creating web/plugins/bases/dist");
        std::fs::write(
            dist.join("index.js"),
            "export default { id: 'bases', apps: {} };",
        )
        .expect("writing placeholder app");
    }
    println!("cargo:rerun-if-changed=../../../web/plugins/bases/dist");
}
