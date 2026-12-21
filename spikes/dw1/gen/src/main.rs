//! Writes the DW-1 timelines and listening sheets into `spikes/dw1/timelines/`.
//! Run from anywhere: `cargo run --manifest-path spikes/dw1/gen/Cargo.toml`.

use std::path::PathBuf;

fn main() -> std::io::Result<()> {
    let gen_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo = gen_dir.join("../../..");
    let out = gen_dir.join("../timelines");
    std::fs::create_dir_all(&out)?;
    let source = dw1_gen::source_commit(&repo);
    for (name, contents) in dw1_gen::outputs(&source) {
        std::fs::write(out.join(&name), contents)?;
        println!("wrote spikes/dw1/timelines/{name}");
    }
    Ok(())
}
