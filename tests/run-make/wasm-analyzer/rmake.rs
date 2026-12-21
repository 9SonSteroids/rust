// End-to-end smoke test for `-Zwasm-analyzer=<path>`.

//@ needs-rust-lld
//@ needs-llvm-components: webassembly

use run_make_support::{bin_name, rfs, run, rustc};

// Minimal valid Wasm module with no `analyze` export.
const NO_EXPORTS_WASM: &[u8] = b"\0asm\x01\0\0\0";

// Minimal valid Wasm module: `(module (func (export "analyze") unreachable))`.
const TRAPPING_WASM: &[u8] = &[
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, // magic + version
    0x01, 0x04, 0x01, 0x60, 0x00, 0x00, // type 0: () -> ()
    0x03, 0x02, 0x01, 0x00, // func 0: type 0
    0x07, 0x0b, 0x01, 0x07, b'a', b'n', b'a', b'l', b'y', b'z', b'e', 0x00, 0x00, // export
    0x0a, 0x05, 0x01, 0x03, 0x00, 0x00, 0x0b, // body: unreachable; end
];

fn main() {
    rustc()
        .edition("2024")
        .target("wasm32-unknown-unknown")
        .crate_type("cdylib")
        .opt_level("2")
        .arg("-Coverflow-checks=no")
        .input("analyzer.rs")
        .output("analyzer.wasm")
        .run();

    // 1. Clean pass (0 diagnostics, verifying no `trimmed_def_paths` ICE) + execute binary.
    rustc()
        .edition("2024")
        .arg("-Zwasm-analyzer=analyzer.wasm")
        .input("pass.rs")
        .output(bin_name("pass"))
        .run();
    run("pass");

    // 2. Multi-span error on `buggy_caller` + warning on `warned_fn`, 0 errors on `safe_caller`.
    let fail = rustc()
        .edition("2024")
        .arg("-Zwasm-analyzer=analyzer.wasm")
        .input("fail.rs")
        .output(bin_name("fail"))
        .run_fail();
    let stderr = fail.stderr_utf8();
    assert_eq!(stderr.matches("error: [wasm_verify::precondition]").count(), 1, "{stderr}");
    fail.assert_stderr_contains(
        "error: [wasm_verify::precondition] cannot prove precondition `non_empty` \
         for call to `argmax`",
    )
    .assert_stderr_contains("precondition required here")
    .assert_stderr_contains("`xs` is not proven to be non-empty here")
    .assert_stderr_contains("note: counterexample: `xs = &[]`")
    .assert_stderr_contains("help: guard with `if xs.is_empty() { return ...; }`")
    .assert_stderr_contains("warning: [wasm_verify::notice] flagged by wasm analyzer")
    .assert_stderr_contains("annotated with `#[verify::warn_me]`");

    // 3. Baseline: without `-Zwasm-analyzer`, `fail.rs` compiles and runs unaffected.
    rustc().edition("2024").input("fail.rs").output(bin_name("baseline")).run();
    run("baseline");

    // 4. Host error handling (missing file, corrupt bytes, missing export, Wasm trap).
    rfs::write("corrupt.wasm", b"not a wasm module");
    rfs::write("no_exports.wasm", NO_EXPORTS_WASM);
    rfs::write("trapping.wasm", TRAPPING_WASM);
    for (wasm, expected) in [
        ("missing.wasm", "failed to read Wasm analyzer `missing.wasm`"),
        ("corrupt.wasm", "invalid Wasm module"),
        ("no_exports.wasm", "Wasm analyzer must export `fn analyze()`"),
        ("trapping.wasm", "trap while executing `analyze()`"),
    ] {
        rustc()
            .edition("2024")
            .arg(format!("-Zwasm-analyzer={wasm}"))
            .input("pass.rs")
            .run_fail()
            .assert_stderr_contains(expected);
    }
}
