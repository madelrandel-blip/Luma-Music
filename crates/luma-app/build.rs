fn main() {
    println!("cargo:rerun-if-changed=assets/luma.ico");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        embed_resource::compile("luma.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("no se pudo incluir el icono");
    }
}
