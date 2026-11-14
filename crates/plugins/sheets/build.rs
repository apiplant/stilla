// The Sheets UI is built by `pnpm -C web build` into web/plugins/sheets/dist.
fn main() {
    let dist =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../web/plugins/sheets/dist");
    println!("cargo:rerun-if-changed={}", dist.display());
    if !dist.exists() {
        std::fs::create_dir_all(&dist).expect("creating web/plugins/sheets/dist");
    }
}
