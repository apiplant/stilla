// The projects UI is built by `pnpm -C web build` into web/plugins/projects/dist.
fn main() {
    let dist =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../web/plugins/projects/dist");
    println!("cargo:rerun-if-changed={}", dist.display());
    if !dist.exists() {
        std::fs::create_dir_all(&dist).expect("creating web/plugins/projects/dist");
    }
}
