// The shell is built by `pnpm -C web build` into web/shell/dist and embedded.
// A checkout that has not built it yet still compiles: it gets a page saying
// how to.
fn main() {
    let dist = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/shell/dist");
    println!("cargo:rerun-if-changed={}", dist.display());
    if !dist.join("index.html").exists() {
        std::fs::create_dir_all(&dist).expect("creating web/shell/dist");
        std::fs::write(
            dist.join("index.html"),
            "<!doctype html><meta charset=utf-8><title>Stilla</title>\
             <p>The web app is not built. Run <code>pnpm -C web install && pnpm -C web build</code>, \
             then rebuild Stilla.</p>",
        )
        .expect("writing a placeholder index.html");
    }
}
