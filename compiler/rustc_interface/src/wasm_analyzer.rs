//! Experimental Wasm-based first-class code analysis host (`-Zwasm-analyzer=<path>`).
//!
//! Runs a sandboxed WebAssembly analyzer module after MIR borrowck/drop elaboration
//! (before MIR inlining/optimization and codegen) and exposes a minimal reflection
//! and native diagnostic host ABI over Wasm linear memory.

use std::path::Path;
use std::{fmt, fs};

use rustc_attr_ir::{AttrArgs, Attribute};
use rustc_data_structures::fx::FxHashMap;
use rustc_hir::def::DefKind;
use rustc_hir::def_id::{DefId, LOCAL_CRATE};
use rustc_middle::mir;
use rustc_middle::ty::print::with_no_trimmed_paths;
use rustc_middle::ty::{self, Ty, TyCtxt};
use rustc_span::{DUMMY_SP, Span};
use serde::{Deserialize, Serialize};
use wasmi::{Caller, Engine, Extern, Linker, Module, Store, StoreLimits, StoreLimitsBuilder};

const HOST_MODULE: &str = "rustc_reflect";

#[derive(Debug)]
struct HostErr(String);

impl fmt::Display for HostErr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl wasmi::errors::HostError for HostErr {}

/// Per-invocation host state held inside the `wasmi::Store`.
///
/// Maps opaque `u64` handles exchanged with the Wasm guest back to real `rustc`
/// `Span`s (preserving full `SourceMap` & `SyntaxContext` fidelity) and `DefId`s.
struct HostState {
    spans: Vec<Span>,
    span_to_handle: FxHashMap<Span, u64>,
    def_ids: Vec<Option<DefId>>,
    def_id_to_handle: FxHashMap<DefId, u64>,
    limits: StoreLimits,
}

impl HostState {
    fn new() -> Self {
        Self {
            // Handle 0 is reserved for `DUMMY_SP` / invalid `DefId`.
            spans: vec![DUMMY_SP],
            span_to_handle: FxHashMap::default(),
            def_ids: vec![None],
            def_id_to_handle: FxHashMap::default(),
            limits: StoreLimitsBuilder::new().memory_size(64 * 1024 * 1024).build(),
        }
    }

    fn intern_span(&mut self, span: Span) -> u64 {
        if span.is_dummy() {
            return 0;
        }
        if let Some(&handle) = self.span_to_handle.get(&span) {
            return handle;
        }
        let handle = self.spans.len() as u64;
        self.spans.push(span);
        self.span_to_handle.insert(span, handle);
        handle
    }

    fn resolve_span(&self, handle: u64) -> Span {
        self.spans.get(handle as usize).copied().unwrap_or(DUMMY_SP)
    }

    fn intern_def_id(&mut self, def_id: DefId) -> u64 {
        if let Some(&handle) = self.def_id_to_handle.get(&def_id) {
            return handle;
        }
        let handle = self.def_ids.len() as u64;
        self.def_ids.push(Some(def_id));
        self.def_id_to_handle.insert(def_id, handle);
        handle
    }

    fn resolve_def_id(&self, handle: u64) -> Option<DefId> {
        self.def_ids.get(handle as usize).copied().flatten()
    }
}

// ---------------------------------------------------------------------------
// Wire protocol types (serialized as UTF-8 JSON across Wasm linear memory)
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct CrateSummary {
    crate_name: String,
    functions: Vec<FnSummary>,
}

#[derive(Serialize)]
struct FnSummary {
    def_id: u64,
    name: String,
    def_path: String,
    span: u64,
    arg_names: Vec<String>,
    arg_types: Vec<String>,
    return_type: String,
    attributes: Vec<AttrInfo>,
}

#[derive(Serialize)]
struct AttrInfo {
    raw: String,
    path: String,
    args: String,
    span: u64,
}

#[derive(Serialize)]
struct FnMir {
    def_id: u64,
    name: String,
    arg_count: usize,
    locals: Vec<MirLocal>,
    basic_blocks: Vec<MirBasicBlock>,
}

#[derive(Serialize)]
struct MirLocal {
    id: usize,
    name: Option<String>,
    ty: String,
    is_arg: bool,
    known_len: Option<u64>,
    span: u64,
}

#[derive(Serialize)]
struct MirBasicBlock {
    id: usize,
    is_cleanup: bool,
    statements: Vec<MirStatement>,
    terminator: MirTerminator,
}

#[derive(Serialize)]
#[serde(tag = "kind")]
enum MirStatement {
    Assign { lhs: MirPlace, rhs: MirRvalue, span: u64 },
    Other { op: String, span: u64 },
}

#[derive(Serialize)]
struct MirPlace {
    local: usize,
    projections: Vec<String>,
}

#[derive(Serialize)]
#[serde(tag = "kind")]
enum MirOperand {
    Copy { place: MirPlace },
    Move { place: MirPlace },
    ConstInt { value: i64, is_unsigned: bool, ty: String },
    ConstSliceLen { len: u64, ty: String },
    ConstFn { def_id: u64, def_path: String },
    ConstOther { repr: String, ty: String },
}

#[derive(Serialize)]
#[serde(tag = "kind")]
enum MirRvalue {
    Use {
        operand: MirOperand,
    },
    Ref {
        place: MirPlace,
        is_mut: bool,
    },
    RawPtr {
        place: MirPlace,
    },
    Cast {
        cast_kind: String,
        operand: MirOperand,
        target_ty: String,
        source_array_len: Option<u64>,
    },
    UnaryOp {
        op: String,
        operand: MirOperand,
    },
    BinaryOp {
        op: String,
        lhs: MirOperand,
        rhs: MirOperand,
    },
    AggregateArray {
        len: usize,
    },
    Discriminant {
        place: MirPlace,
    },
    Other {
        repr: String,
    },
}

#[derive(Serialize)]
#[serde(tag = "kind")]
enum MirTerminator {
    Goto {
        target: usize,
        span: u64,
    },
    SwitchInt {
        discr: MirOperand,
        targets: Vec<(u64, usize)>,
        otherwise: usize,
        span: u64,
    },
    Call {
        callee_def_id: Option<u64>,
        callee_path: Option<String>,
        args: Vec<MirOperand>,
        arg_spans: Vec<u64>,
        destination: MirPlace,
        target: Option<usize>,
        span: u64,
    },
    Assert {
        cond: MirOperand,
        expected: bool,
        target: usize,
        span: u64,
    },
    Return {
        span: u64,
    },
    Drop {
        place: MirPlace,
        target: usize,
        span: u64,
    },
    Unreachable {
        span: u64,
    },
    Other {
        op: String,
        span: u64,
    },
}

#[derive(Deserialize)]
struct DiagnosticPayload {
    level: String,
    #[serde(default)]
    code: Option<String>,
    message: String,
    primary_span: u64,
    #[serde(default)]
    primary_label: Option<String>,
    #[serde(default)]
    secondary_span: Option<u64>,
    #[serde(default)]
    secondary_label: Option<String>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    help: Option<String>,
}

// ---------------------------------------------------------------------------
// Entrypoint
// ---------------------------------------------------------------------------

pub(crate) fn run(tcx: TyCtxt<'_>, wasm_path: &Path) {
    let wasm_bytes = match fs::read(wasm_path) {
        Ok(bytes) => bytes,
        Err(err) => {
            tcx.dcx().err(format!("failed to read Wasm analyzer `{}`: {err}", wasm_path.display()));
            return;
        }
    };

    if let Err(err) = execute_wasm_analyzer(&wasm_bytes) {
        tcx.dcx().err(format!("Wasm analyzer `{}` failed: {err}", wasm_path.display()));
    }
}

fn execute_wasm_analyzer(wasm_bytes: &[u8]) -> Result<(), String> {
    let engine = Engine::default();
    let module =
        Module::new(&engine, wasm_bytes).map_err(|e| format!("invalid Wasm module: {e}"))?;

    let mut store = Store::new(&engine, HostState::new());
    store.limiter(|state| &mut state.limits);

    let mut linker = <Linker<HostState>>::new(&engine);

    linker
        .func_wrap(HOST_MODULE, "host_get_crate_summary", host_get_crate_summary)
        .map_err(|e| format!("failed to bind host_get_crate_summary: {e}"))?;

    linker
        .func_wrap(HOST_MODULE, "host_get_fn_mir", host_get_fn_mir)
        .map_err(|e| format!("failed to bind host_get_fn_mir: {e}"))?;

    linker
        .func_wrap(HOST_MODULE, "host_emit_diagnostic", host_emit_diagnostic)
        .map_err(|e| format!("failed to bind host_emit_diagnostic: {e}"))?;

    let instance = linker
        .instantiate_and_start(&mut store, &module)
        .map_err(|e| format!("failed to instantiate Wasm analyzer: {e}"))?;

    let analyze = instance
        .get_typed_func::<(), ()>(&store, "analyze")
        .map_err(|e| format!("Wasm analyzer must export `fn analyze()`: {e}"))?;

    analyze.call(&mut store, ()).map_err(|e| format!("trap while executing `analyze()`: {e}"))?;

    Ok(())
}

// ---------------------------------------------------------------------------
// Host functions exposed to Wasm guest
// ---------------------------------------------------------------------------

fn write_bytes_to_guest(
    caller: &mut Caller<'_, HostState>,
    bytes: &[u8],
) -> Result<u64, wasmi::Error> {
    let len = i32::try_from(bytes.len())
        .map_err(|_| wasmi::Error::host(HostErr("host response exceeds 2 GiB".into())))?;

    let alloc_extern = caller.get_export("wasm_alloc").ok_or_else(|| {
        wasmi::Error::host(HostErr("Wasm analyzer must export `wasm_alloc(i32) -> i32`".into()))
    })?;
    let Extern::Func(alloc_func) = alloc_extern else {
        return Err(wasmi::Error::host(HostErr("export `wasm_alloc` is not a function".into())));
    };
    let alloc_typed = alloc_func.typed::<i32, i32>(&*caller)?;
    let ptr = alloc_typed.call(&mut *caller, len)?;

    let mem_extern = caller.get_export("memory").ok_or_else(|| {
        wasmi::Error::host(HostErr("Wasm analyzer must export linear `memory`".into()))
    })?;
    let Extern::Memory(memory) = mem_extern else {
        return Err(wasmi::Error::host(HostErr("export `memory` is not a memory".into())));
    };

    memory
        .write(&mut *caller, ptr as u32 as usize, bytes)
        .map_err(|e| wasmi::Error::host(HostErr(format!("failed writing guest memory: {e}"))))?;

    let packed = ((ptr as u32 as u64) << 32) | (bytes.len() as u32 as u64);
    Ok(packed)
}

fn read_bytes_from_guest(
    caller: &Caller<'_, HostState>,
    ptr: i32,
    len: i32,
) -> Result<Vec<u8>, wasmi::Error> {
    let len = usize::try_from(len)
        .map_err(|_| wasmi::Error::host(HostErr("negative buffer length from guest".into())))?;
    let mem_extern = caller.get_export("memory").ok_or_else(|| {
        wasmi::Error::host(HostErr("Wasm analyzer must export linear `memory`".into()))
    })?;
    let Extern::Memory(memory) = mem_extern else {
        return Err(wasmi::Error::host(HostErr("export `memory` is not a memory".into())));
    };

    let mut buf = vec![0u8; len];
    memory
        .read(caller, ptr as u32 as usize, &mut buf)
        .map_err(|e| wasmi::Error::host(HostErr(format!("failed reading guest memory: {e}"))))?;
    Ok(buf)
}

fn host_get_crate_summary(mut caller: Caller<'_, HostState>) -> Result<u64, wasmi::Error> {
    let summary =
        ty::tls::with(|tcx| with_no_trimmed_paths!(build_crate_summary(tcx, caller.data_mut())));
    let json = serde_json::to_vec(&summary)
        .map_err(|e| wasmi::Error::host(HostErr(format!("JSON encode failed: {e}"))))?;
    write_bytes_to_guest(&mut caller, &json)
}

fn host_get_fn_mir(
    mut caller: Caller<'_, HostState>,
    def_id_handle: u64,
) -> Result<u64, wasmi::Error> {
    let maybe_mir = ty::tls::with(|tcx| {
        with_no_trimmed_paths!(build_fn_mir(tcx, caller.data_mut(), def_id_handle))
    });
    let Some(fn_mir) = maybe_mir else {
        return Ok(0);
    };
    let json = serde_json::to_vec(&fn_mir)
        .map_err(|e| wasmi::Error::host(HostErr(format!("JSON encode failed: {e}"))))?;
    write_bytes_to_guest(&mut caller, &json)
}

fn host_emit_diagnostic(
    caller: Caller<'_, HostState>,
    ptr: i32,
    len: i32,
) -> Result<(), wasmi::Error> {
    let bytes = read_bytes_from_guest(&caller, ptr, len)?;
    let payload: DiagnosticPayload = serde_json::from_slice(&bytes).map_err(|e| {
        wasmi::Error::host(HostErr(format!("invalid diagnostic JSON payload: {e}")))
    })?;

    let state = caller.data();
    let primary_span = state.resolve_span(payload.primary_span);
    let secondary_span = payload.secondary_span.map(|h| state.resolve_span(h));

    ty::tls::with(|tcx| {
        let full_message = match &payload.code {
            Some(code) if !code.is_empty() => format!("[{code}] {}", payload.message),
            _ => payload.message.clone(),
        };

        let mut diag = match payload.level.as_str() {
            "warning" => {
                if primary_span.is_dummy() {
                    tcx.dcx().struct_warn(full_message)
                } else {
                    tcx.dcx().struct_span_warn(primary_span, full_message)
                }
            }
            _ => {
                if primary_span.is_dummy() {
                    tcx.dcx().struct_err(full_message)
                } else {
                    tcx.dcx().struct_span_err(primary_span, full_message)
                }
            }
        };

        if let Some(label) = payload.primary_label
            && !primary_span.is_dummy()
        {
            diag.span_label(primary_span, label);
        }

        if let Some(sec_span) = secondary_span
            && !sec_span.is_dummy()
        {
            diag.span_label(sec_span, payload.secondary_label.unwrap_or_default());
        }

        if let Some(note) = payload.note {
            diag.note(note);
        }

        if let Some(help) = payload.help {
            diag.help(help);
        }

        diag.emit();
    });

    Ok(())
}

// ---------------------------------------------------------------------------
// Reflection extraction from TyCtxt / HIR / MIR
// ---------------------------------------------------------------------------

fn build_crate_summary(tcx: TyCtxt<'_>, host: &mut HostState) -> CrateSummary {
    let crate_name = tcx.crate_name(LOCAL_CRATE).as_str().to_string();
    let mut functions = Vec::new();

    for local_def_id in tcx.hir_body_owners() {
        let def_kind = tcx.def_kind(local_def_id);
        if !matches!(def_kind, DefKind::Fn | DefKind::AssocFn) {
            continue;
        }
        if tcx.is_intrinsic_that_must_be_overridden(local_def_id) {
            continue;
        }

        let def_id = local_def_id.to_def_id();
        let handle = host.intern_def_id(def_id);
        let name = tcx.item_name(def_id).as_str().to_string();
        let def_path = tcx.def_path_str(def_id);
        let span = host.intern_span(tcx.def_span(def_id));

        let sig = tcx.fn_sig(def_id).instantiate_identity().skip_binder();
        let arg_idents = tcx.fn_arg_idents(def_id);
        let arg_names = sig
            .inputs()
            .iter()
            .enumerate()
            .map(|(idx, _)| {
                arg_idents
                    .get(idx)
                    .and_then(|opt| *opt)
                    .map(|ident| ident.name.as_str().to_string())
                    .unwrap_or_else(|| format!("_{}", idx + 1))
            })
            .collect();
        let arg_types = sig.inputs().iter().map(|ty| ty.to_string()).collect();
        let return_type = sig.output().to_string();

        let attributes = extract_attributes(tcx, def_id, host);

        functions.push(FnSummary {
            def_id: handle,
            name,
            def_path,
            span,
            arg_names,
            arg_types,
            return_type,
            attributes,
        });
    }

    CrateSummary { crate_name, functions }
}

fn extract_attributes(tcx: TyCtxt<'_>, def_id: DefId, host: &mut HostState) -> Vec<AttrInfo> {
    let mut attrs = Vec::new();
    #[expect(deprecated, reason = "reflecting all tool attributes for external Wasm analyzers")]
    for attr in tcx.get_all_attrs(def_id) {
        match attr {
            Attribute::Tool { item, .. } | Attribute::DeriveHelper(item) => {
                let path = item.path.to_string();
                let args = match &item.args {
                    AttrArgs::Empty => String::new(),
                    AttrArgs::Delimited(delim) => {
                        rustc_ast_pretty::pprust::tts_to_string(&delim.tokens)
                    }
                    AttrArgs::Eq { expr, .. } => expr.symbol.as_str().to_string(),
                };
                let raw = tcx.sess.source_map().span_to_snippet(item.span).unwrap_or_else(|_| {
                    if args.is_empty() {
                        format!("#[{path}]")
                    } else {
                        format!("#[{path}({args})]")
                    }
                });
                let span = host.intern_span(item.span);
                attrs.push(AttrInfo { raw, path, args, span });
            }
            Attribute::Parsed(_) => {}
        }
    }
    attrs
}

fn build_fn_mir(tcx: TyCtxt<'_>, host: &mut HostState, def_id_handle: u64) -> Option<FnMir> {
    let def_id = host.resolve_def_id(def_id_handle)?;
    let local_def_id = def_id.as_local()?;
    if !matches!(tcx.def_kind(local_def_id), DefKind::Fn | DefKind::AssocFn) {
        return None;
    }
    if tcx.is_intrinsic_that_must_be_overridden(local_def_id) {
        return None;
    }

    // Borrow pre-inlining, post-borrowck, drop-elaborated MIR so that callee
    // boundaries (e.g. `argmax`, `slice::is_empty`) and `var_debug_info` remain intact.
    let body_guard = tcx.mir_drops_elaborated_and_const_checked(local_def_id).borrow();
    let body: &mir::Body<'_> = &*body_guard;

    let mut local_names: FxHashMap<mir::Local, String> = FxHashMap::default();
    for var_info in &body.var_debug_info {
        if let mir::VarDebugInfoContents::Place(place) = &var_info.value
            && place.projection.is_empty()
        {
            local_names.entry(place.local).or_insert_with(|| var_info.name.as_str().to_string());
        }
    }

    let arg_idents = tcx.fn_arg_idents(def_id);
    for (idx, opt_ident) in arg_idents.iter().enumerate() {
        if let Some(ident) = opt_ident {
            local_names
                .entry(mir::Local::arg(idx))
                .or_insert_with(|| ident.name.as_str().to_string());
        }
    }

    let locals = body
        .local_decls
        .iter_enumerated()
        .map(|(local, decl)| MirLocal {
            id: local.as_usize(),
            name: local_names.get(&local).cloned(),
            ty: decl.ty.to_string(),
            is_arg: local.as_usize() >= 1 && local.as_usize() <= body.arg_count,
            known_len: extract_known_array_len(tcx, decl.ty),
            span: host.intern_span(decl.source_info.span),
        })
        .collect();

    let basic_blocks = body
        .basic_blocks
        .iter_enumerated()
        .map(|(bb, data)| {
            let statements = data
                .statements
                .iter()
                .map(|stmt| serialize_statement(tcx, body, stmt, host))
                .collect();
            let terminator = serialize_terminator(tcx, body, &data.terminator, host);
            MirBasicBlock { id: bb.as_usize(), is_cleanup: data.is_cleanup, statements, terminator }
        })
        .collect();

    Some(FnMir {
        def_id: def_id_handle,
        name: tcx.item_name(def_id).as_str().to_string(),
        arg_count: body.arg_count,
        locals,
        basic_blocks,
    })
}

fn extract_known_array_len<'tcx>(tcx: TyCtxt<'tcx>, ty: Ty<'tcx>) -> Option<u64> {
    let inner = match ty.kind() {
        ty::Ref(_, inner, _) | ty::RawPtr(inner, _) => inner,
        _ => ty,
    };
    if let ty::Array(_, len) = inner.kind() { len.try_to_target_usize(tcx) } else { None }
}

fn serialize_place(place: &mir::Place<'_>) -> MirPlace {
    let projections = place
        .projection
        .iter()
        .map(|elem| match elem {
            mir::ProjectionElem::Deref => "Deref".to_string(),
            mir::ProjectionElem::Field(idx, _) => format!("Field({})", idx.as_usize()),
            mir::ProjectionElem::Downcast(_, idx) => format!("Downcast({})", idx.as_usize()),
            mir::ProjectionElem::Index(local) => format!("Index(_{})", local.as_usize()),
            other => format!("{other:?}"),
        })
        .collect();
    MirPlace { local: place.local.as_usize(), projections }
}

fn serialize_operand<'tcx>(
    tcx: TyCtxt<'tcx>,
    operand: &mir::Operand<'tcx>,
    host: &mut HostState,
) -> MirOperand {
    match operand {
        mir::Operand::Copy(place) => MirOperand::Copy { place: serialize_place(place) },
        mir::Operand::Move(place) => MirOperand::Move { place: serialize_place(place) },
        mir::Operand::Constant(const_op) => {
            if let Some((def_id, _)) = operand.const_fn_def() {
                let handle = host.intern_def_id(def_id);
                return MirOperand::ConstFn { def_id: handle, def_path: tcx.def_path_str(def_id) };
            }
            let ty = const_op.const_.ty();
            if let Some(len) = extract_known_array_len(tcx, ty) {
                return MirOperand::ConstSliceLen { len, ty: ty.to_string() };
            }
            match const_op.const_ {
                mir::Const::Val(mir::ConstValue::Slice { meta, .. }, _) => {
                    MirOperand::ConstSliceLen { len: meta, ty: ty.to_string() }
                }
                mir::Const::Val(mir::ConstValue::Scalar(scalar), _) => {
                    if let Ok(scalar_int) = scalar.try_to_scalar_int() {
                        if ty.is_bool() {
                            let v = if scalar_int.to_bits(scalar_int.size()) != 0 { 1 } else { 0 };
                            return MirOperand::ConstInt {
                                value: v,
                                is_unsigned: true,
                                ty: ty.to_string(),
                            };
                        } else if matches!(ty.kind(), ty::Int(_)) {
                            let v = scalar_int
                                .to_int(scalar_int.size())
                                .clamp(i64::MIN as i128, i64::MAX as i128)
                                as i64;
                            return MirOperand::ConstInt {
                                value: v,
                                is_unsigned: false,
                                ty: ty.to_string(),
                            };
                        } else if ty.is_integral() {
                            let v =
                                scalar_int.to_uint(scalar_int.size()).min(i64::MAX as u128) as i64;
                            return MirOperand::ConstInt {
                                value: v,
                                is_unsigned: true,
                                ty: ty.to_string(),
                            };
                        }
                    }
                    MirOperand::ConstOther {
                        repr: format!("{}", const_op.const_),
                        ty: ty.to_string(),
                    }
                }
                _ => MirOperand::ConstOther {
                    repr: format!("{}", const_op.const_),
                    ty: ty.to_string(),
                },
            }
        }
        mir::Operand::RuntimeChecks(checks) => {
            MirOperand::ConstOther { repr: format!("{checks:?}"), ty: "bool".to_string() }
        }
    }
}

fn serialize_rvalue<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &mir::Body<'tcx>,
    rvalue: &mir::Rvalue<'tcx>,
    host: &mut HostState,
) -> MirRvalue {
    match rvalue {
        mir::Rvalue::Use(op, _) => MirRvalue::Use { operand: serialize_operand(tcx, op, host) },
        mir::Rvalue::Ref(_, borrow_kind, place) => MirRvalue::Ref {
            place: serialize_place(place),
            is_mut: matches!(borrow_kind, mir::BorrowKind::Mut { .. }),
        },
        mir::Rvalue::RawPtr(_, place) => MirRvalue::RawPtr { place: serialize_place(place) },
        mir::Rvalue::Cast(cast_kind, op, target_ty) => {
            let source_ty = op.ty(body, tcx);
            let source_array_len = extract_known_array_len(tcx, source_ty);
            let cast_kind_str = match cast_kind {
                mir::CastKind::PointerCoercion(coercion, _) => format!("{coercion:?}"),
                other => format!("{other:?}"),
            };
            MirRvalue::Cast {
                cast_kind: cast_kind_str,
                operand: serialize_operand(tcx, op, host),
                target_ty: target_ty.to_string(),
                source_array_len,
            }
        }
        mir::Rvalue::UnaryOp(op, operand) => MirRvalue::UnaryOp {
            op: format!("{op:?}"),
            operand: serialize_operand(tcx, operand, host),
        },
        mir::Rvalue::BinaryOp(op, ops) => {
            let (lhs, rhs) = &**ops;
            MirRvalue::BinaryOp {
                op: format!("{op:?}"),
                lhs: serialize_operand(tcx, lhs, host),
                rhs: serialize_operand(tcx, rhs, host),
            }
        }
        mir::Rvalue::Aggregate(agg_kind, operands)
            if matches!(**agg_kind, mir::AggregateKind::Array(_)) =>
        {
            MirRvalue::AggregateArray { len: operands.len() }
        }
        mir::Rvalue::Discriminant(place) => {
            MirRvalue::Discriminant { place: serialize_place(place) }
        }
        other => MirRvalue::Other { repr: format!("{other:?}") },
    }
}

fn serialize_statement<'tcx>(
    tcx: TyCtxt<'tcx>,
    body: &mir::Body<'tcx>,
    stmt: &mir::Statement<'tcx>,
    host: &mut HostState,
) -> MirStatement {
    let span = host.intern_span(stmt.source_info.span);
    match &stmt.kind {
        mir::StatementKind::Assign(assign) => {
            let (lhs, rhs) = &**assign;
            MirStatement::Assign {
                lhs: serialize_place(lhs),
                rhs: serialize_rvalue(tcx, body, rhs, host),
                span,
            }
        }
        other => MirStatement::Other { op: other.name().to_string(), span },
    }
}

fn serialize_terminator<'tcx>(
    tcx: TyCtxt<'tcx>,
    _body: &mir::Body<'tcx>,
    terminator: &mir::Terminator<'tcx>,
    host: &mut HostState,
) -> MirTerminator {
    let span = host.intern_span(terminator.source_info.span);
    match &terminator.kind {
        mir::TerminatorKind::Goto { target, .. } => {
            MirTerminator::Goto { target: target.as_usize(), span }
        }
        mir::TerminatorKind::SwitchInt { discr, targets } => {
            let mut branch_targets = Vec::new();
            for (val, bb) in targets.iter() {
                if let Ok(v) = u64::try_from(val) {
                    branch_targets.push((v, bb.as_usize()));
                }
            }
            MirTerminator::SwitchInt {
                discr: serialize_operand(tcx, discr, host),
                targets: branch_targets,
                otherwise: targets.otherwise().as_usize(),
                span,
            }
        }
        mir::TerminatorKind::Call { func, args, destination, target, fn_span, .. } => {
            let (callee_def_id, callee_path) = match func.const_fn_def() {
                Some((def_id, _)) => {
                    (Some(host.intern_def_id(def_id)), Some(tcx.def_path_str(def_id)))
                }
                None => (None, None),
            };
            let serialized_args =
                args.iter().map(|a| serialize_operand(tcx, &a.node, host)).collect();
            let arg_spans = args.iter().map(|a| host.intern_span(a.span)).collect();
            let call_span = if !terminator.source_info.span.is_dummy() {
                span
            } else {
                host.intern_span(*fn_span)
            };
            MirTerminator::Call {
                callee_def_id,
                callee_path,
                args: serialized_args,
                arg_spans,
                destination: serialize_place(destination),
                target: target.map(|bb| bb.as_usize()),
                span: call_span,
            }
        }
        mir::TerminatorKind::Assert { cond, expected, target, .. } => MirTerminator::Assert {
            cond: serialize_operand(tcx, cond, host),
            expected: *expected,
            target: target.as_usize(),
            span,
        },
        mir::TerminatorKind::Return => MirTerminator::Return { span },
        mir::TerminatorKind::Drop { place, target, .. } => {
            MirTerminator::Drop { place: serialize_place(place), target: target.as_usize(), span }
        }
        mir::TerminatorKind::Unreachable => MirTerminator::Unreachable { span },
        other => MirTerminator::Other { op: format!("{other:?}"), span },
    }
}
