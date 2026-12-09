//! Runs before the program is compiled: packs the files it contains.

fn main() {
    // The icons, so that the program has them wherever it runs.
    glib_build_tools::compile_resources(
        &["data"],
        "data/gitkrab.gresource.xml",
        "gitkrab.gresource",
    );
    // The icon of the .exe file. Windows reads it before the program runs.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=windows/gitkrab.ico");
        embed_resource::compile("windows/gitkrab.rc", embed_resource::NONE)
            .manifest_optional()
            .unwrap();
    }
}
