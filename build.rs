fn main() {
    println!("cargo:rerun-if-changed=mechabob.rc");
    for icon in ["mechabob", "asleep", "paused"] {
        println!("cargo:rerun-if-changed=assets/{icon}.ico");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile_for(
            "mechabob.rc",
            ["mechabob", "mechabob-overlay"],
            embed_resource::NONE,
        );
    }
}
