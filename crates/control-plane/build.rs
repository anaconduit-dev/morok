// `sqlx::migrate!` embeds ../../migrations at compile time; rebuild when they change.
//
// `rust-embed` embeds ../../frontend/dist and refuses to compile if the folder is missing, so a
// placeholder page is written when the SPA has not been built yet (fresh clone, `cargo check`).
// Release builds must run `npm run build` in frontend/ first (CI does).

const PLACEHOLDER: &str = "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
<title>Xray Panel</title></head><body style=\"font-family:system-ui;max-width:40rem;margin:4rem auto;padding:0 1rem\">\
<h1>Admin UI is not built</h1>\
<p>This binary was compiled without <code>frontend/dist</code>. Run <code>cd frontend &amp;&amp; npm ci &amp;&amp; npm run build</code> \
and rebuild the control plane. The REST API under <code>/api/v1</code> works regardless.</p></body></html>";

fn main() {
    println!("cargo:rerun-if-changed=../../migrations");
    println!("cargo:rerun-if-changed=../../frontend/dist");

    let dist = std::path::Path::new("../../frontend/dist");
    let index = dist.join("index.html");
    if !index.exists() {
        // Best effort: if this fails, the derive macro reports the missing folder.
        let _ = std::fs::create_dir_all(dist);
        let _ = std::fs::write(&index, PLACEHOLDER);
    }
}
