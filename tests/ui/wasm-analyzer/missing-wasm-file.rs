//@ compile-flags: -Zwasm-analyzer=nonexistent-wasm-analyzer.wasm
//@ normalize-stderr: "failed to read Wasm analyzer `nonexistent-wasm-analyzer\.wasm`: .*" -> "failed to read Wasm analyzer `nonexistent-wasm-analyzer.wasm`: $$OS_ERR"

//~? ERROR failed to read Wasm analyzer

fn main() {}
