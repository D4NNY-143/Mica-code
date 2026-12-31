fn main() {
    println!("cargo:rerun-if-changed=../../assets/mica-code.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("../../assets/mica-code.ico")
            .compile()
            .expect("Mica-code Windows icon resource must compile");
    }
}
