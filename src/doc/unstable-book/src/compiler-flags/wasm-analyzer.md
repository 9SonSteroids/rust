# `wasm-analyzer`

This flag accepts a path to a compiled WebAssembly (`.wasm`) module and runs it
in a sandboxed Wasm interpreter after MIR borrow-checking and drop elaboration
(before MIR optimization and codegen).

The analyzer module must export `memory`, `wasm_alloc(i32) -> i32`, and
`analyze()`, and may import reflection and diagnostic host functions from the
`"rustc_reflect"` module:

- `host_get_crate_summary() -> u64`: returns a packed `(ptr << 32) | len` JSON
  summary of local functions, signatures, spans, and tool attributes.
- `host_get_fn_mir(def_id: u64) -> u64`: returns a packed `(ptr << 32) | len`
  JSON representation of a local function's pre-inlining MIR.
- `host_emit_diagnostic(ptr: i32, len: i32)`: emits a native multi-span `rustc`
  error or warning from a JSON diagnostic payload.

When the analyzer emits any error diagnostic, compilation aborts before codegen
with a non-zero exit status.
