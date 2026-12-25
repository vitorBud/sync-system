fn main() {
    // Versões antigas do macOS não têm estas partes. O SYNC abre sem elas e só deixa de mostrar a
    // tela.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        for framework in ["ScreenCaptureKit", "VideoToolbox"] {
            println!("cargo:rustc-link-arg=-Wl,-weak_framework,{framework}");
        }
    }
    tauri_build::build()
}
