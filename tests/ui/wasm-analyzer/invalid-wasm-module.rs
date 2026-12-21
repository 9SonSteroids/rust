//@ compile-flags: -Zwasm-analyzer={{src-base}}/wasm-analyzer/invalid-wasm-module.rs
//@ normalize-stderr: "Wasm analyzer `.*invalid-wasm-module\.rs`" -> "Wasm analyzer `$$FILE`"

//~? ERROR invalid Wasm module

fn main() {}
