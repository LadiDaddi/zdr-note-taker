#[path = "build/onnxruntime.rs"]
mod onnxruntime;
#[path = "build/llama.rs"]
mod llama;

fn main() {
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rustc-link-lib=framework=AVFoundation");
        println!("cargo:rustc-link-lib=framework=Cocoa");
        println!("cargo:rustc-link-lib=framework=Foundation");
    }

    onnxruntime::ensure_onnxruntime_runtime();
    llama::ensure_llama_server();

    tauri_build::build()
}
