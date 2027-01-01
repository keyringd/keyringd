use anyhow::{Context, Result};
use std::{
    ffi::{OsStr, OsString},
    io::Write,
    path::Path,
    process::{Command, ExitStatus},
};

/// Implements Cargo's RUSTC_WORKSPACE_WRAPPER protocol without a shell.
pub(crate) fn run(arguments: &[OsString], active: bool) -> Result<Option<ExitStatus>> {
    let Some(mut compiler) = command(arguments, active)? else {
        return Ok(None);
    };
    if !cfg!(windows) {
        return Ok(Some(compiler.status()?));
    }

    // Coverage flags can push Cargo's command past the Windows command-line limit.
    // Keep the file alive until rustc exits.
    let mut writer = std::io::BufWriter::new(tempfile::NamedTempFile::new()?);
    for arg in compiler.get_args() {
        let arg = arg.to_str().context("non-UTF-8 rustc argument")?;
        anyhow::ensure!(!arg.contains(['\r', '\n']), "newline in rustc argument");
        writeln!(writer, "{arg}")?;
    }
    let file = writer.into_inner()?;
    let status = Command::new(compiler.get_program())
        .arg(format!("@{}", file.path().display()))
        .status()?;
    Ok(Some(status))
}

fn command(arguments: &[OsString], active: bool) -> Result<Option<Command>> {
    let Some(compiler) = arguments.first() else {
        return Ok(None);
    };
    if !active || Path::new(compiler).file_stem() != Some(OsStr::new("rustc")) {
        return Ok(None);
    }
    let arguments = &arguments[1..];
    let mut command = Command::new(compiler);
    let mut expanded = Vec::new();
    for argument in arguments {
        if let Some(path) = argument.to_str().and_then(|arg| arg.strip_prefix('@')) {
            expanded.extend(
                std::fs::read_to_string(path)
                    .with_context(|| format!("reading rustc response file {path}"))?
                    .lines()
                    .map(OsString::from),
            );
        } else {
            expanded.push(argument.clone());
        }
    }
    // rustc does not expand nested @files.
    command.args(if cfg!(windows) { &expanded } else { arguments });
    let arguments = &expanded;
    let build_tool = arguments.iter().any(|arg| arg == "proc-macro")
        || arguments
            .windows(2)
            .any(|pair| pair[0] == "--crate-name" && pair[1] == "build_script_build");
    if !build_tool && arguments.iter().any(|arg| arg == "--crate-name") {
        command.args([
            "-C",
            "instrument-coverage",
            // Windows' Rust LLVM tools may be built without zlib. WSL profiles
            // and their binary coverage maps must remain readable on that host.
            "-C",
            "llvm-args=-enable-name-compression=false",
        ]);
        let target = arguments
            .windows(2)
            .find(|pair| pair[0] == "--target")
            .map(|pair| pair[1].to_string_lossy());
        let darwin = target
            .map(|target| target.contains("-apple-darwin"))
            .unwrap_or(cfg!(target_os = "macos"));
        if darwin {
            // Darwin maps the counter sections in place; it does not use the
            // ELF/COFF runtime bias. Match Clang's profiling section alignment.
            for section in ["__llvm_prf_cnts", "__llvm_prf_bits", "__llvm_prf_data"] {
                command
                    .arg("-C")
                    .arg(format!("link-arg=-Wl,-sectalign,__DATA,{section},0x4000"));
            }
        } else {
            command.args(["-C", "llvm-args=-runtime-counter-relocation"]);
        }
    }
    Ok(Some(command))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    keyringd_testkit::scenario! {
        group "run" {
            case "Windows accepts long compiler arguments alongside Cargo response files" {
                verify "rustc receives both the original file and the inline arguments" {
                    let dir = tempfile::tempdir().unwrap();
                    let source = dir.path().join("coverage probe.rs");
                    let output = dir.path().join("probe.rmeta");
                    let args = dir.path().join("cargo args");
                    std::fs::write(&source, "#[cfg(not(probe))] compile_error!(\"missing cfg\");").unwrap();
                    std::fs::write(&args, "--crate-name\nprobe\n--crate-type=lib\n--cfg\nprobe\n").unwrap();
                    let mut arguments = vec![
                        OsString::from("rustc"),
                        format!("@{}", args.display()).into(),
                        source.into_os_string(),
                        "--emit=metadata".into(),
                        "-o".into(),
                        output.clone().into_os_string(),
                    ];
                    arguments.extend((0..2000).map(|i| format!("--cfg=coverage_probe_{i}").into()));
                    assert!(run(&arguments, true).unwrap().unwrap().success());
                    assert!(output.is_file());
                }
            }
        }
    }

    keyringd_testkit::scenario! {
        group "command" {
            case "Darwin continuous profiles use page aligned sections instead of counter relocation" {
                verify "the target platform selects its required profiling mechanism" {
                    for (target, darwin) in [("aarch64-apple-darwin", true), ("x86_64-unknown-linux-musl", false), ("x86_64-pc-windows-msvc", false)] {
                        let args = ["rustc", "--crate-name", "probe", "--target", target].map(OsString::from);
                        let rustc = command(&args, true).unwrap().unwrap();
                        let flags = rustc.get_args().map(|arg| arg.to_string_lossy().into_owned()).collect::<Vec<_>>();
                        assert!(flags.iter().any(|flag| flag == "llvm-args=-enable-name-compression=false"));
                        assert_eq!(flags.iter().any(|flag| flag == "llvm-args=-runtime-counter-relocation"), !darwin);
                        for section in ["__llvm_prf_cnts", "__llvm_prf_bits", "__llvm_prf_data"] {
                            assert_eq!(flags.iter().any(|flag| flag == &format!("link-arg=-Wl,-sectalign,__DATA,{section},0x4000")), darwin);
                        }
                    }
                }
            }
            case "Instruments workspace crates while forwarding compiler probes and build tooling" {
                verify "only Rust source compilations receive profiling flags" {
                    let args = ["/toolchain/rustc", "--crate-name", "keyringd_core", "src/lib.rs"].map(OsString::from);
                    assert!(command(&args, false).unwrap().is_none());
                    let rustc = command(&args, true).unwrap().unwrap();
                    assert!(rustc.get_args().any(|arg| arg == "instrument-coverage"));
                    assert_eq!(rustc.get_program(), args[0]);
                    for level in ["debuginfo=0", "debuginfo=line-tables-only", "debuginfo=2"] {
                        let args = ["rustc", "--crate-name", "keyringd_core", "-C", level].map(OsString::from);
                        let rustc = command(&args, true).unwrap().unwrap();
                        let debug_flags = rustc.get_args().filter(|arg| arg.to_string_lossy().starts_with("debuginfo=")).collect::<Vec<_>>();
                        assert_eq!(debug_flags, [std::ffi::OsStr::new(level)]);
                    }
                    for args in [vec!["rustc", "-vV"], vec!["rustc", "--crate-name", "build_script_build"], vec!["rustc", "--crate-name", "macros", "--crate-type", "proc-macro"]] {
                        let args = args.into_iter().map(OsString::from).collect::<Vec<_>>();
                        let rustc = command(&args, true).unwrap().unwrap();
                        assert_eq!(rustc.get_args().collect::<Vec<_>>(), args[1..].iter().collect::<Vec<_>>());
                    }
                    assert!(command(&["test-with-report".into()], true).unwrap().is_none());
                }
            }
        }
    }
}
