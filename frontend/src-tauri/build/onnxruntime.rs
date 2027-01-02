use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    process,
};

#[cfg(windows)]
use std::os::windows::fs::MetadataExt;

const RELEASE: &str = "https://github.com/microsoft/onnxruntime/releases/download/v1.28.3";

struct Artifact {
    archive_path: &'static str,
    output_name: &'static str,
    size: u64,
    sha256: &'static str,
}

struct Runtime {
    target: &'static str,
    archive: &'static str,
    archive_size: u64,
    archive_sha256: &'static str,
    artifacts: &'static [Artifact],
}

const RUNTIMES: [Runtime; 3] = [
    Runtime {
        target: "x86_64-pc-windows-msvc",
        archive: "onnxruntime-win-x64-1.28.3.zip",
        archive_size: 78_606_946,
        archive_sha256: "1d6fab48e85f948436af7c8c971d2c145cf224e2c444755dec894f8b0de11a83",
        artifacts: &[
            Artifact {
                archive_path: "onnxruntime-win-x64-1.28.3/lib/onnxruntime.dll",
                output_name: "onnxruntime.dll",
                size: 15_828_832,
                sha256: "4d2774a5f64e4a230b16b74b167171e92f65b0683c19680c1d04fb284b92a6e2",
            },
            Artifact {
                archive_path: "onnxruntime-win-x64-1.28.3/lib/onnxruntime_providers_shared.dll",
                output_name: "onnxruntime_providers_shared.dll",
                size: 21_856,
                sha256: "6582418469facb25b33bc212d8efdc8f7ee57d0c8161e57a59434377780a38b4",
            },
            Artifact {
                archive_path: "onnxruntime-win-x64-1.28.3/LICENSE",
                output_name: "onnxruntime-LICENSE.txt",
                size: 1_094,
                sha256: "c250d6278f0b47a6439fb7592b08b58a55eb9f535aa49a1db63211c3f982b674",
            },
        ],
    },
    Runtime {
        target: "aarch64-apple-darwin",
        archive: "onnxruntime-osx-arm64-1.28.3.tgz",
        archive_size: 33_057_743,
        archive_sha256: "c436bd9f47dbce6f6311ccc21de97f829b3c862c09d24aa321958cb72f0a1d32",
        artifacts: &[
            Artifact {
                archive_path: "onnxruntime-osx-arm64-1.28.3/lib/libonnxruntime.1.28.3.dylib",
                output_name: "libonnxruntime.dylib",
                size: 39_350_024,
                sha256: "0c8707e83b3389849d03a3264308e905169b94b546f84df6bf662649bd89c3bb",
            },
            Artifact {
                archive_path: "onnxruntime-osx-arm64-1.28.3/LICENSE",
                output_name: "onnxruntime-LICENSE.txt",
                size: 1_073,
                sha256: "2f07c72751aed99790b8a4869cf2311df85a860b22ded05fa22803587a48922c",
            },
        ],
    },
    Runtime {
        target: "x86_64-unknown-linux-gnu",
        archive: "onnxruntime-linux-x64-1.28.3.tgz",
        archive_size: 9_130_098,
        archive_sha256: "db14e4863bd37893fc59729d986ab2a0d043d10b7d44da1913c4982b7e3d009c",
        artifacts: &[
            Artifact {
                archive_path: "onnxruntime-linux-x64-1.28.3/lib/libonnxruntime.so.1.28.3",
                output_name: "libonnxruntime.so",
                size: 24_301_616,
                sha256: "5a1ce74e56e8c4b278d5a9e9d12b7192d9f70811084dde9616da4fa1710efc5a",
            },
            Artifact {
                archive_path: "onnxruntime-linux-x64-1.28.3/LICENSE",
                output_name: "onnxruntime-LICENSE.txt",
                size: 1_073,
                sha256: "2f07c72751aed99790b8a4869cf2311df85a860b22ded05fa22803587a48922c",
            },
        ],
    },
];

pub fn ensure_onnxruntime_runtime() {
    println!("cargo:rerun-if-changed=binaries/onnxruntime");

    let target = env::var("TARGET").expect("TARGET environment variable not set");
    let runtime = RUNTIMES.iter().find(|runtime| runtime.target == target).unwrap_or_else(|| {
        let targets = RUNTIMES.map(|runtime| runtime.target).join(", ");
        panic!("ONNX Runtime is bundled only for {targets}; got {target}")
    });

    let manifest_dir =
        env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR environment variable not set");
    let destination = Path::new(&manifest_dir)
        .join("binaries")
        .join("onnxruntime");

    match verify_staged_runtime(runtime, &destination) {
        Ok(()) => {
            println!(
                "cargo:warning=Using verified bundled ONNX Runtime from {}",
                destination.display()
            );
            return;
        }
        Err(verification_error) => match fs::symlink_metadata(&destination) {
            Ok(metadata) if is_link_or_reparse_point(&metadata) => {
                panic!(
                    "Refusing to replace linked or reparse-point ONNX Runtime stage at {}: {verification_error}",
                    destination.display()
                );
            }
            Ok(metadata) if metadata.is_dir() => {
                println!(
                    "cargo:warning=Replacing invalid bundled ONNX Runtime: {verification_error}"
                );
                fs::remove_dir_all(&destination).unwrap_or_else(|remove_error| {
                    panic!(
                        "Failed to remove invalid ONNX Runtime directory at {}: {remove_error}",
                        destination.display()
                    )
                });
            }
            Ok(metadata) if metadata.is_file() => {
                println!(
                    "cargo:warning=Replacing invalid bundled ONNX Runtime: {verification_error}"
                );
                fs::remove_file(&destination).unwrap_or_else(|remove_error| {
                    panic!(
                        "Failed to remove invalid ONNX Runtime file at {}: {remove_error}",
                        destination.display()
                    )
                });
            }
            Ok(_) => {
                panic!(
                    "Refusing to replace special ONNX Runtime stage at {}: {verification_error}",
                    destination.display()
                );
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                panic!(
                    "Failed to inspect invalid ONNX Runtime stage at {}: {error}",
                    destination.display()
                );
            }
        },
    }

    fs::create_dir_all(
        destination
            .parent()
            .expect("ONNX Runtime destination has no parent"),
    )
    .expect("Failed to create ONNX Runtime binaries directory");

    let temporary_archive = env::temp_dir().join(format!(
        "zdr-note-taker-onnxruntime-{}-{}",
        process::id(),
        target
    ));
    let temporary_destination =
        destination.with_file_name(format!(".onnxruntime-{}-{}", process::id(), target));
    let _ = fs::remove_file(&temporary_archive);
    let _ = fs::remove_dir_all(&temporary_destination);

    let result = stage_runtime(runtime, &temporary_archive, &temporary_destination);
    let _ = fs::remove_file(&temporary_archive);

    if let Err(error) = result {
        let _ = fs::remove_dir_all(&temporary_destination);
        panic!("Failed to stage bundled ONNX Runtime: {error}");
    }

    fs::rename(&temporary_destination, &destination).unwrap_or_else(|error| {
        let _ = fs::remove_dir_all(&temporary_destination);
        panic!(
            "Failed to finalize bundled ONNX Runtime at {}: {error}",
            destination.display()
        );
    });

    verify_staged_runtime(runtime, &destination).unwrap_or_else(|error| {
        panic!("Bundled ONNX Runtime verification failed after staging: {error}")
    });
    println!(
        "cargo:warning=Bundled verified ONNX Runtime at {}",
        destination.display()
    );
}

fn stage_runtime(runtime: &Runtime, archive_path: &Path, destination: &Path) -> Result<(), String> {
    download_archive(runtime, archive_path)?;
    verify_file(archive_path, runtime.archive, runtime.archive_size, runtime.archive_sha256)?;

    fs::create_dir_all(destination)
        .map_err(|error| format!("failed to create {}: {error}", destination.display()))?;

    if runtime.archive.ends_with(".zip") {
        let mut archive = zip::ZipArchive::new(open(archive_path)?)
            .map_err(|error| format!("failed to read ONNX Runtime archive: {error}"))?;
        for artifact in runtime.artifacts {
            let mut source = archive.by_name(artifact.archive_path).map_err(|error| {
                format!("missing {} in ONNX Runtime archive: {error}", artifact.archive_path)
            })?;
            extract(&mut source, artifact, destination)?;
        }
    } else {
        let read_error = |error| format!("failed to read ONNX Runtime archive: {error}");
        let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(open(archive_path)?));
        for entry in archive.entries().map_err(read_error)? {
            let mut entry = entry.map_err(read_error)?;
            let path = entry.path().map_err(read_error)?.to_string_lossy().into_owned();
            let path = path.trim_start_matches("./");
            if let Some(artifact) = runtime.artifacts.iter().find(|a| a.archive_path == path) {
                extract(&mut entry, artifact, destination)?;
            }
        }
    }

    // Also catches a file the archive did not have.
    verify_staged_runtime(runtime, destination)
}

fn open(path: &Path) -> Result<File, String> {
    File::open(path).map_err(|error| format!("failed to open {}: {error}", path.display()))
}

fn extract(source: &mut impl Read, artifact: &Artifact, destination: &Path) -> Result<(), String> {
    let output = destination.join(artifact.output_name);
    let mut file = File::create(&output)
        .map_err(|error| format!("failed to create {}: {error}", output.display()))?;
    std::io::copy(source, &mut file)
        .map_err(|error| format!("failed to extract {}: {error}", artifact.archive_path))?;
    Ok(())
}

fn download_archive(runtime: &Runtime, destination: &Path) -> Result<(), String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|error| format!("failed to create download client: {error}"))?;
    let mut response = client
        .get(format!("{RELEASE}/{}", runtime.archive))
        .send()
        .map_err(|error| format!("failed to download ONNX Runtime: {error}"))?
        .error_for_status()
        .map_err(|error| format!("ONNX Runtime download failed: {error}"))?;
    let mut file = File::create(destination)
        .map_err(|error| format!("failed to create {}: {error}", destination.display()))?;
    copy_exact(&mut response, &mut file, runtime.archive_size)
}

fn copy_exact<R: Read, W: Write>(
    source: &mut R,
    destination: &mut W,
    expected_size: u64,
) -> Result<(), String> {
    let copied = std::io::copy(
        &mut source.by_ref().take(expected_size),
        destination,
    )
    .map_err(|error| format!("failed to copy ONNX Runtime download: {error}"))?;
    if copied != expected_size {
        return Err(format!(
            "downloaded ONNX Runtime archive has size {copied}, expected {expected_size}"
        ));
    }

    let mut probe = [0_u8; 1];
    if source
        .read(&mut probe)
        .map_err(|error| format!("failed to copy ONNX Runtime download: {error}"))?
        != 0
    {
        return Err(format!(
            "downloaded ONNX Runtime archive exceeds expected size {expected_size}"
        ));
    }

    Ok(())
}

fn is_link_or_reparse_point(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }

    #[cfg(windows)]
    {
        return metadata.file_attributes() & 0x0000_0400 != 0;
    }

    #[cfg(not(windows))]
    false
}

fn verify_staged_runtime(runtime: &Runtime, destination: &Path) -> Result<(), String> {
    let metadata = fs::symlink_metadata(destination)
        .map_err(|error| format!("failed to inspect runtime stage: {error}"))?;
    if is_link_or_reparse_point(&metadata) {
        return Err("runtime stage is a link or reparse point".to_string());
    }
    if !metadata.file_type().is_dir() {
        return Err("runtime stage is not a directory".to_string());
    }

    let entries = fs::read_dir(destination)
        .map_err(|error| format!("failed to enumerate runtime stage: {error}"))?;
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("failed to enumerate runtime stage entry: {error}"))?;
        let entry_metadata = fs::symlink_metadata(entry.path()).map_err(|error| {
            format!(
                "failed to inspect runtime stage entry {}: {error}",
                entry.path().display()
            )
        })?;
        if is_link_or_reparse_point(&entry_metadata) {
            return Err(format!(
                "runtime stage entry {} is a link or reparse point",
                entry.path().display()
            ));
        }
        if !entry_metadata.file_type().is_file() {
            return Err(format!(
                "runtime stage entry {} is not a regular file",
                entry.path().display()
            ));
        }

        let name = entry.file_name();
        if !runtime
            .artifacts
            .iter()
            .any(|artifact| name.as_os_str() == artifact.output_name)
        {
            return Err(format!(
                "runtime stage contains undeclared entry {}",
                entry.path().display()
            ));
        }
    }

    for artifact in runtime.artifacts {
        verify_file(
            &destination.join(artifact.output_name),
            artifact.output_name,
            artifact.size,
            artifact.sha256,
        )?;
    }
    Ok(())
}

fn verify_file(
    path: &Path,
    name: &str,
    expected_size: u64,
    expected_sha256: &str,
) -> Result<(), String> {
    let metadata =
        fs::metadata(path).map_err(|error| format!("failed to inspect {name}: {error}"))?;
    if metadata.len() != expected_size {
        return Err(format!(
            "{name} has size {}, expected {expected_size}",
            metadata.len()
        ));
    }

    let mut file = File::open(path).map_err(|error| format!("failed to open {name}: {error}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("failed to hash {name}: {error}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }

    let actual_sha256 = format!("{:x}", hasher.finalize());
    if actual_sha256 != expected_sha256 {
        return Err(format!(
            "{name} has SHA-256 {actual_sha256}, expected {expected_sha256}"
        ));
    }

    Ok(())
}
