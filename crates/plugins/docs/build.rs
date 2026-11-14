// The editor UI is built by `pnpm -C web build` into web/plugins/docs/dist.
// A checkout that has not built it still compiles (the plugin then has no UI).
fn main() {
    let dist =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../web/plugins/docs/dist");
    println!("cargo:rerun-if-changed={}", dist.display());
    if !dist.exists() {
        std::fs::create_dir_all(&dist).expect("creating web/plugins/docs/dist");
    }
}
