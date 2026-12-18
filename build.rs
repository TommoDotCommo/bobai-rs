fn main() {
    println!("cargo:rerun-if-changed=bobai.rc");
    println!("cargo:rerun-if-changed=assets/bobai.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile_for("bobai.rc", ["bobai", "bobai-overlay"], embed_resource::NONE);
    }
}
