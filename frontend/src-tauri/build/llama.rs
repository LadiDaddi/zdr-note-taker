//! Puts the pinned llama.cpp server, which answers questions about a meeting, in binaries/llama.
//! The release archive is checked by size and SHA-256 before anything is taken from it.

use sha2::{Digest, Sha256};
use std::{env, fs, io::Read, path::Path};

const RELEASE: &str = "https://github.com/ggml-org/llama.cpp/releases/download/b13842";

struct Server {
    target: &'static str,
    archive: &'static str,
    size: u64,
    sha256: &'static str,
    /// Name in the app, then name in the archive.
    files: &'static [(&'static str, &'static str)],
}

const SERVERS: [Server; 3] = [
    Server {
        target: "x86_64-pc-windows-msvc",
        archive: "llama-b13842-bin-win-cpu-x64.zip",
        size: 27_846_331,
        sha256: "a6c9d4ab72451987e386e99ea1c44e8770eff8ae1593cbfd57e2b52ec0691a01",
        files: &[
            ("LICENSE-LLVM-OpenMP", "LICENSE-LLVM-OpenMP"),
            ("ggml-base.dll", "ggml-base.dll"),
            ("ggml-cpu-alderlake.dll", "ggml-cpu-alderlake.dll"),
            ("ggml-cpu-cannonlake.dll", "ggml-cpu-cannonlake.dll"),
            ("ggml-cpu-cascadelake.dll", "ggml-cpu-cascadelake.dll"),
            ("ggml-cpu-cooperlake.dll", "ggml-cpu-cooperlake.dll"),
            ("ggml-cpu-haswell.dll", "ggml-cpu-haswell.dll"),
            ("ggml-cpu-icelake.dll", "ggml-cpu-icelake.dll"),
            ("ggml-cpu-ivybridge.dll", "ggml-cpu-ivybridge.dll"),
            ("ggml-cpu-piledriver.dll", "ggml-cpu-piledriver.dll"),
            ("ggml-cpu-sandybridge.dll", "ggml-cpu-sandybridge.dll"),
            ("ggml-cpu-sapphirerapids.dll", "ggml-cpu-sapphirerapids.dll"),
            ("ggml-cpu-skylakex.dll", "ggml-cpu-skylakex.dll"),
            ("ggml-cpu-sse42.dll", "ggml-cpu-sse42.dll"),
            ("ggml-cpu-x64.dll", "ggml-cpu-x64.dll"),
            ("ggml-cpu-zen4.dll", "ggml-cpu-zen4.dll"),
            ("ggml.dll", "ggml.dll"),
            ("libomp.dll", "libomp.dll"),
            ("llama-common.dll", "llama-common.dll"),
            ("llama-server-impl.dll", "llama-server-impl.dll"),
            ("llama-server.exe", "llama-server.exe"),
            ("llama.dll", "llama.dll"),
            ("mtmd.dll", "mtmd.dll"),
        ],
    },
    Server {
        target: "aarch64-apple-darwin",
        archive: "llama-b13842-bin-macos-arm64.tar.gz",
        size: 17_992_012,
        sha256: "521315441466304bd7af15533003b6f95eb5e0ef6e204c7c5f1b9327a756b3bd",
        files: &[
            ("llama.cpp-LICENSE.txt", "llama-b13842/LICENSE"),
            ("libggml-base.1.dylib", "llama-b13842/libggml-base.1.3.0.dylib"),
            ("libggml-blas.1.dylib", "llama-b13842/libggml-blas.1.3.0.dylib"),
            ("libggml-cpu.1.dylib", "llama-b13842/libggml-cpu.1.3.0.dylib"),
            ("libggml-metal.1.dylib", "llama-b13842/libggml-metal.1.3.0.dylib"),
            ("libggml-rpc.1.dylib", "llama-b13842/libggml-rpc.1.3.0.dylib"),
            ("libggml.1.dylib", "llama-b13842/libggml.1.3.0.dylib"),
            ("libllama-common.1.dylib", "llama-b13842/libllama-common.1.2.0.dylib"),
            ("libllama-server-impl.dylib", "llama-b13842/libllama-server-impl.dylib"),
            ("libllama.1.dylib", "llama-b13842/libllama.1.2.0.dylib"),
            ("libmtmd.1.dylib", "llama-b13842/libmtmd.1.2.0.dylib"),
            ("llama-server", "llama-b13842/llama-server"),
        ],
    },
    Server {
        target: "x86_64-unknown-linux-gnu",
        archive: "llama-b13842-bin-ubuntu-x64.tar.gz",
        size: 24_914_138,
        sha256: "77d2cc20229571c4cbd219449eff19c3e3cd19bb414bff5e78327c066fbe22f4",
        files: &[
            ("llama.cpp-LICENSE.txt", "llama-b13842/LICENSE"),
            ("libggml-base.so.1", "llama-b13842/libggml-base.so.1.3.0"),
            ("libggml-cpu-alderlake.so", "llama-b13842/libggml-cpu-alderlake.so"),
            ("libggml-cpu-cannonlake.so", "llama-b13842/libggml-cpu-cannonlake.so"),
            ("libggml-cpu-cascadelake.so", "llama-b13842/libggml-cpu-cascadelake.so"),
            ("libggml-cpu-cooperlake.so", "llama-b13842/libggml-cpu-cooperlake.so"),
            ("libggml-cpu-haswell.so", "llama-b13842/libggml-cpu-haswell.so"),
            ("libggml-cpu-icelake.so", "llama-b13842/libggml-cpu-icelake.so"),
            ("libggml-cpu-ivybridge.so", "llama-b13842/libggml-cpu-ivybridge.so"),
            ("libggml-cpu-piledriver.so", "llama-b13842/libggml-cpu-piledriver.so"),
            ("libggml-cpu-sandybridge.so", "llama-b13842/libggml-cpu-sandybridge.so"),
            ("libggml-cpu-sapphirerapids.so", "llama-b13842/libggml-cpu-sapphirerapids.so"),
            ("libggml-cpu-skylakex.so", "llama-b13842/libggml-cpu-skylakex.so"),
            ("libggml-cpu-sse42.so", "llama-b13842/libggml-cpu-sse42.so"),
            ("libggml-cpu-x64.so", "llama-b13842/libggml-cpu-x64.so"),
            ("libggml-cpu-zen4.so", "llama-b13842/libggml-cpu-zen4.so"),
            ("libggml.so.1", "llama-b13842/libggml.so.1.3.0"),
            ("libllama-common.so.1", "llama-b13842/libllama-common.so.1.2.0"),
            ("libllama-server-impl.so", "llama-b13842/libllama-server-impl.so"),
            ("libllama.so.1", "llama-b13842/libllama.so.1.2.0"),
            ("libmtmd.so.1", "llama-b13842/libmtmd.so.1.2.0"),
            ("llama-server", "llama-b13842/llama-server"),
        ],
    },
];

pub fn ensure_llama_server() {
    println!("cargo:rerun-if-changed=binaries/llama");
    let target = env::var("TARGET").expect("TARGET environment variable not set");
    let server = SERVERS.iter().find(|s| s.target == target).unwrap_or_else(|| panic!("llama.cpp is not bundled for {target}"));
    let manifest = env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR environment variable not set");
    stage(server, &Path::new(&manifest).join("binaries").join("llama"))
        .unwrap_or_else(|error| panic!("Failed to stage llama.cpp: {error}"));
}

fn stage(server: &Server, destination: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let cached = Path::new(&env::var("OUT_DIR")?).join(server.archive);
    let good = |bytes: &[u8]| bytes.len() as u64 == server.size && format!("{:x}", Sha256::digest(bytes)) == server.sha256;
    let data = match fs::read(&cached) {
        Ok(bytes) if good(&bytes) => bytes,
        _ => {
            let response = reqwest::blocking::Client::builder()
                .timeout(std::time::Duration::from_secs(600))
                .build()?
                .get(format!("{RELEASE}/{}", server.archive))
                .send()?
                .error_for_status()?;
            let mut bytes = Vec::new();
            response.take(server.size + 1).read_to_end(&mut bytes)?;
            if !good(&bytes) {
                return Err(format!("{} does not match its expected checksum", server.archive).into());
            }
            fs::write(&cached, &bytes)?;
            bytes
        }
    };

    // Rebuilt from the checked archive every time, so nothing else can be left in it.
    if destination.exists() {
        fs::remove_dir_all(destination)?;
    }
    fs::create_dir_all(destination)?;
    let mut found = 0;
    if server.archive.ends_with(".zip") {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(data))?;
        for (name, inside) in server.files {
            write(&mut archive.by_name(inside)?, &destination.join(name))?;
            found += 1;
        }
    } else {
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(data.as_slice()));
        for entry in archive.entries()? {
            let mut entry = entry?;
            let path = entry.path()?.to_string_lossy().trim_start_matches("./").to_string();
            if let Some((name, _)) = server.files.iter().find(|(_, inside)| *inside == path) {
                write(&mut entry, &destination.join(name))?;
                found += 1;
            }
        }
    }
    if found != server.files.len() {
        return Err("the archive is missing files".into());
    }
    Ok(())
}

fn write(source: &mut impl Read, path: &Path) -> std::io::Result<()> {
    std::io::copy(source, &mut fs::File::create(path)?)?;
    #[cfg(unix)]
    fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    Ok(())
}
