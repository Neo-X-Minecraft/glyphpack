//! Exercise the shipped executable from a directory unrelated to its build.
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};
fn binary() -> Command {
    Command::new(
        std::env::var_os("GLYPHPACK_TEST_BIN")
            .unwrap_or_else(|| env!("CARGO_BIN_EXE_glyphpack").into()),
    )
}
#[test]
fn version_and_encoding_are_relocatable() {
    let version = binary().arg("--version").output().unwrap();
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8(version.stdout).unwrap(),
        format!("GlyphPack {}\n", env!("CARGO_PKG_VERSION"))
    );
    let input: Vec<u8> = (0..4097).map(|i| (i * 73) as u8).collect();
    for mode in ["none", "fast", "secure"] {
        let mut child = binary()
            .current_dir(std::env::temp_dir())
            .env("GLYPHPACK_ROOT", "/this-is-not-a-checkout")
            .args(["encode", "-", "--checksum", mode, "--mask", "0"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(&input).unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        let expected = glyphpack::encoder::dense16(
            &input,
            &glyphpack::encoder::EncodeOptions {
                integrity: glyphpack::encoder::Integrity::parse(mode).unwrap(),
                mask: Some(0),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(output.stdout, expected);
    }
}
#[test]
fn build_reports_invalid_checkout_without_spawning_tools() {
    let output = binary()
        .env("GLYPHPACK_ROOT", "/this-is-not-a-checkout")
        .args(["build", "--full"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("GLYPHPACK_ROOT"));
}

#[test]
fn rejects_ambiguous_inputs_and_ignored_build_options() {
    for args in [
        &["encode", "first", "second"][..],
        &["encode", "-", "second"],
        &["encode", "first", "-"],
        &["encode", "-", "-"],
    ] {
        let output = binary().args(args).output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("one input"));
        assert!(output.stdout.is_empty());
    }
    for option in [
        &["--full"][..],
        &["--packing", "ans"],
        &["--format", "off"],
        &["--data", "none"],
        &["--memory-heavy", "on"],
        &["--readable"],
        &["-o", "unused.mjs"],
        &["--esbuild", "unused"],
        &["--types", "unused.d.mts"],
        &["--compact-hash"],
    ] {
        let output = binary()
            .env("GLYPHPACK_ROOT", "/no-checkout")
            .args(["build", "--all"])
            .args(option)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("--all"));
    }
}

#[test]
fn inject_handles_file_signatures_and_requires_a_payload_marker() {
    use glyphpack::encoder::{encode_bytes, EncodeOptions, Packing};
    let folder = std::env::temp_dir().join(format!("glyphpack-bom-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    let template = "<!doctype html><meta charset=__CHARSET__>__PAYLOAD__";
    for (packing, signature, encoding) in [
        (Packing::Pair, &[0xff, 0xfe][..], "utf16le"),
        (Packing::Ans, &[0xff, 0xfe][..], "utf16le"),
        (Packing::Utf8, &[0xef, 0xbb, 0xbf][..], "utf8"),
        (Packing::Utf8Compact, &[0xef, 0xbb, 0xbf][..], "utf8"),
        (Packing::Windows, &[][..], "windows1252"),
    ] {
        let packet = encode_bytes(
            b"sample",
            &EncodeOptions {
                packing,
                ..Default::default()
            },
        )
        .unwrap();
        let run = |charset: &str| {
            binary()
                .current_dir(&folder)
                .args(["inject", "template", "packet", "out", "--encoding", charset])
                .output()
                .unwrap()
        };
        fs::write(folder.join("template"), template).unwrap();
        fs::write(folder.join("packet"), &packet).unwrap();
        assert!(run(encoding).status.success());
        let expected = fs::read(folder.join("out")).unwrap();
        fs::write(folder.join("template"), format!("\u{feff}{template}")).unwrap();
        fs::write(folder.join("packet"), [signature, &packet].concat()).unwrap();
        for charset in [
            encoding,
            if packing == Packing::Windows {
                encoding
            } else {
                "auto"
            },
        ] {
            assert!(run(charset).status.success(), "{packing:?} {charset}");
            assert_eq!(fs::read(folder.join("out")).unwrap(), expected);
        }
        fs::write(folder.join("template"), "<!doctype html>").unwrap();
        let error = run(encoding);
        assert!(!error.status.success());
        assert!(String::from_utf8_lossy(&error.stderr).contains("__PAYLOAD__"));
        assert_eq!(fs::read(folder.join("out")).unwrap(), expected);
    }
    fs::remove_dir_all(folder).unwrap();
}
#[test]
fn injection_is_relocatable() {
    let folder = std::env::temp_dir().join(format!("glyphpack-cli-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("template.html"),
        "<!doctype html><title>Test</title>__PAYLOAD__",
    )
    .unwrap();
    fs::write(folder.join("payload.utf16"), [32, 0, 33, 0]).unwrap();
    let output = binary()
        .current_dir(&folder)
        .env("GLYPHPACK_ROOT", "/this-is-not-a-checkout")
        .args(["inject", "template.html", "payload.utf16", "out.html"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(fs::read(folder.join("out.html"))
        .unwrap()
        .starts_with(&[255, 254]));
    fs::remove_dir_all(folder).unwrap();
}
