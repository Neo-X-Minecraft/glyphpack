//! Build the static Pages demo. The optional browser encoder shares the native
//! encoder source and stays separate from every decoder distribution.
use crate::{
    builder::esbuild_path,
    encoder::{encode_text, EncodeOptions, Integrity},
    transport::{base64, gzip},
};
use serde_json::json;
use std::{
    env, fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};
fn io<T>(v: std::io::Result<T>) -> Result<T, String> {
    v.map_err(|e| e.to_string())
}
fn run(command: &mut Command) -> Result<(), String> {
    let out = io(command.output())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).into())
    }
}

fn encoder_wasm(root: &Path) -> Result<Vec<u8>, String> {
    // Standard SIMD128 is within the Chrome 109 target. Keep an explicit scalar
    // build for paired measurements and environments choosing smaller modules.
    let simd = match env::var("GLYPHPACK_ENCODER_SIMD").as_deref() {
        Ok("0") => false,
        Ok("1") | Err(env::VarError::NotPresent) => true,
        _ => return Err("GLYPHPACK_ENCODER_SIMD must be 0 or 1".into()),
    };
    let flags = if simd {
        "+mutable-globals,+simd128"
    } else {
        "+mutable-globals"
    };
    let target = root.join(if simd {
        "generated/site-build"
    } else {
        "generated/site-build-scalar"
    });
    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    run(Command::new(cargo)
        .args([
            "build", "--locked", "--profile", "wasm-release", "--target",
            "wasm32-unknown-unknown", "-p", "glyphpack-encoder-wasm", "--target-dir",
        ])
        .arg(&target)
        .env("CARGO_ENCODED_RUSTFLAGS", format!("-C\x1flink-arg=-zstack-size=65536\x1f-C\x1ftarget-cpu=mvp\x1f-C\x1ftarget-feature={flags}"))
        .current_dir(root))?;
    let optimizer = env::var_os("WASM_OPT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| root.join("node_modules/.bin/wasm-opt"));
    let raw = target.join("wasm32-unknown-unknown/wasm-release/glyphpack_encoder_wasm.wasm");
    // A Pages build and a package build can lower the same Rust artifact concurrently.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let lowered = target.join(format!(
        ".encoder-{}-{}.wasm",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    // The shared encoder uses std. Lower instructions in Rust's prebuilt std,
    // then validate baseline Wasm independently, just like the decoder build.
    run(Command::new(&optimizer)
        .arg(&raw)
        .args([
            "--all-features",
            "--disable-memory64",
            "--disable-multimemory",
            "-O3",
            "--converge",
            "--llvm-memory-copy-fill-lowering",
            "--signext-lowering",
            "--llvm-nontrapping-fptoint-lowering",
            "--strip-dwarf",
            "--strip-producers",
            "-o",
        ])
        .arg(&lowered))?;
    let mut validate = Command::new(&optimizer);
    // Validate the exact bytes we ship. Rewriting an already optimized module
    // through Binaryen's reader and writer can expand its stack instructions.
    validate
        .arg(&lowered)
        .args(["--mvp-features", "--enable-mutable-globals", "--quiet"]);
    if simd {
        validate.arg("--enable-simd");
    }
    run(&mut validate)?;
    let bytes = io(fs::read(&lowered))?;
    io(fs::rename(lowered, target.join("encoder.wasm")))?;
    Ok(bytes)
}

fn write_encoder_module(
    root: &Path,
    file: &Path,
    source: &str,
    bundle: bool,
) -> Result<(), String> {
    let mut command = Command::new(esbuild_path(None));
    command.current_dir(root);
    if bundle {
        command.arg("--bundle");
    }
    let mut child = io(command
        .args([
            "--loader=js",
            "--format=esm",
            "--target=chrome109",
            "--minify",
            "--legal-comments=none",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn())?;
    io(child.stdin.take().unwrap().write_all(source.as_bytes()))?;
    let result = io(child.wait_with_output())?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr).into());
    }
    io(fs::write(file, result.stdout))
}

fn write_public_encoder(root: &Path, out: &Path, payload: &str) -> Result<(), String> {
    let source = format!(
        r#"
        import {{ loadWasm }} from "./src/decoder/loader.js";
        import {{ encodeBytes }} from "./src/encoder/browser.mjs";
        const api = await loadWasm({payload:?});
        export function encode(bytes, options) {{ return encodeBytes(api, bytes, options); }}
    "#
    );
    io(fs::create_dir_all(out))?;
    write_encoder_module(root, &out.join("encoder.mjs"), &source, true)?;
    io(fs::copy(
        root.join("src/encoder/browser.d.mts"),
        out.join("encoder.d.mts"),
    ))?;
    Ok(())
}

pub(super) fn build_public_encoder(root: &Path, out: &Path) -> Result<(), String> {
    write_public_encoder(root, out, &base64(&gzip(&encoder_wasm(root)?)?))
}

pub fn build(root: &Path, out: &Path) -> Result<(), String> {
    io(fs::create_dir_all(out))?;
    // esbuild runs from the checkout; output paths retain the caller's meaning.
    let out = io(fs::canonicalize(out))?;
    let wasm = encoder_wasm(root)?;
    let compressed = gzip(&wasm)?;
    let payload = base64(&compressed);
    let source = format!(
        "{}\nexport const api=await loadWasm({payload:?});\n",
        include_str!("../decoder/loader.js"),
    );
    write_encoder_module(root, &out.join("encoder.mjs"), &source, false)?;
    write_public_encoder(root, &out.join("lib"), &payload)?;
    let mut html = io(fs::read_to_string(root.join("site/index.html")))?;
    for (profile, marker) in [
        ("default", "__DEFAULT_BYTES__"),
        ("full", "__FULL_BYTES__"),
        ("core", "__CORE_BYTES__"),
    ] {
        let bytes = io(fs::metadata(
            root.join("dist").join(format!("{profile}.min.mjs")),
        ))?
        .len();
        html = html.replace(marker, &bytes.to_string());
    }
    io(fs::write(out.join("index.html"), html))?;
    // Keep readable sources in git; ship small independent browser modules.
    run(Command::new(esbuild_path(None))
        .current_dir(root)
        .args([
            "site/app.mjs",
            "site/codec-worker.mjs",
            "site/encoder-host.mjs",
            "site/styles.css",
            "--format=esm",
            "--target=chrome109",
            "--minify",
            "--legal-comments=none",
            "--out-extension:.js=.mjs",
        ])
        .arg(format!("--outdir={}", out.display())))?;
    io(fs::write(out.join(".nojekyll"), ""))?;
    io(fs::create_dir_all(out.join("lib")))?;
    for file in ["default.min.mjs", "full.min.mjs", "core.min.mjs"] {
        io(fs::copy(
            root.join("dist").join(file),
            out.join("lib").join(file),
        ))?;
    }
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="480" height="180" viewBox="0 0 480 180"><rect width="480" height="180" fill="#171a1d"/><path d="M32 136H448M32 36V136" stroke="#687078"/><path d="M32 118L96 102L160 110L224 64L288 82L352 42L448 28" fill="none" stroke="#dfebdd" stroke-width="4"/><g fill="#dfebdd"><circle cx="224" cy="64" r="5"/><circle cx="352" cy="42" r="5"/></g><text x="40" y="164" fill="#a6afb6" font-family="monospace" font-size="12">A vector asset, restored from packed bytes.</text></svg>"##;
    let config=br#"{"project":"GlyphPack","theme":"dark","features":["local files","Wasm","offline HTML"],"retries":3}"#.to_vec();
    let unicode="Hello, 世界. Καλημέρα. Привет. مرحبًا. 🌍\nOriginal text is UTF-8 bytes. The payload uses BMP glyphs.\n".as_bytes().to_vec();
    let log = (0..100)
        .map(|i| format!("{{\"event\":\"sensor\",\"sequence\":{i},\"ok\":true}}\n"))
        .collect::<String>();
    let inputs = vec![
        (
            "json",
            "JSON settings",
            "An embedded config, ready for JSON.parse.",
            "settings.json",
            "application/json",
            config,
        ),
        (
            "unicode",
            "Unicode text",
            "UTF-8 text, emoji, and multiple writing systems.",
            "hello.txt",
            "text/plain",
            unicode,
        ),
        (
            "svg",
            "Vector image",
            "Restore an SVG asset without losing its vectors.",
            "chart.svg",
            "image/svg+xml",
            svg.as_bytes().to_vec(),
        ),
        (
            "bytes",
            "Every byte",
            "All 256 byte values, including zero and FF.",
            "all-bytes.bin",
            "application/octet-stream",
            (0..=255).collect(),
        ),
        (
            "gzip",
            "Gzip log",
            "A compressed asset: decode first, then inflate.",
            "events.jsonl.gz",
            "application/gzip",
            gzip(log.as_bytes())?,
        ),
        (
            "empty",
            "Empty file",
            "Zero input bytes with a real integrity trailer.",
            "empty.bin",
            "application/octet-stream",
            Vec::new(),
        ),
    ];
    let mut samples = Vec::new();
    for (id, title, description, name, mime, data) in inputs {
        let mut packets = serde_json::Map::new();
        for integrity in [Integrity::None, Integrity::Fast, Integrity::Secure] {
            packets.insert(
                integrity.name().into(),
                json!(encode_text(
                    &data,
                    &EncodeOptions {
                        integrity,
                        ..EncodeOptions::default()
                    }
                )?),
            );
        }
        samples.push(json!({"id":id,"title":title,"description":description,"name":name,"mime":mime,"bytes":data.len(),"packets":packets}));
    }
    io(fs::write(
        out.join("samples.json"),
        serde_json::to_vec(&samples).unwrap(),
    ))?;
    println!(
        "{}",
        json!({"site":out,"samples":samples.len(),"encoderWasmBytes":wasm.len(),"encoderGzipBytes":compressed.len()})
    );
    Ok(())
}
