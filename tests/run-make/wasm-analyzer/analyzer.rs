//! Minimal `#![no_core]` Wasm analyzer smoke test for `tests/run-make/wasm-analyzer`.
//!
//! Exercises all three `rustc_reflect` host functions (`host_get_crate_summary`,
//! `host_get_fn_mir`, and `host_emit_diagnostic`) without needing a `wasm32`
//! `core`/`std` sysroot or external crates.

#![expect(internal_features)]
#![feature(no_core, lang_items, auto_traits, rustc_attrs, decl_macro, asm_experimental_arch)]
#![no_core]
#![allow(static_mut_refs, dead_code)]

#[lang = "pointee_sized"]
pub trait PointeeSized {}
#[lang = "meta_sized"]
pub trait MetaSized: PointeeSized {}
#[lang = "sized"]
pub trait Sized: MetaSized {}
#[lang = "copy"]
pub trait Copy {}
#[lang = "freeze"]
pub unsafe auto trait Freeze {}
#[lang = "unpin"]
pub auto trait Unpin {}
#[lang = "unsafe_unpin"]
pub unsafe auto trait UnsafeUnpin {}
#[lang = "drop_glue"]
fn drop_glue<T>(_: &mut T) {}
#[lang = "legacy_receiver"]
pub trait LegacyReceiver {}
impl<T: PointeeSized> LegacyReceiver for &T {}
impl<T: PointeeSized> LegacyReceiver for &mut T {}
#[rustc_builtin_macro]
macro asm("assembly template", $(operands,)* $(options($(option),*))?) {}
#[lang = "panic_location"]
pub struct Location<'a> {
    _f: *const str,
    _l: u32,
    _c: u32,
    _m: &'a (),
}
#[lang = "panic_bounds_check"]
#[track_caller]
fn panic_bounds_check(_: usize, _: usize) -> ! {
    unsafe { asm!("unreachable", options(noreturn)) }
}
#[lang = "panic_const_div_by_zero"]
#[track_caller]
fn panic_div0() -> ! {
    unsafe { asm!("unreachable", options(noreturn)) }
}
#[lang = "panic_const_rem_by_zero"]
#[track_caller]
fn panic_rem0() -> ! {
    unsafe { asm!("unreachable", options(noreturn)) }
}
#[lang = "add"]
pub trait Add<R = Self> {
    type Output;
    fn add(self, r: R) -> Self::Output;
}
#[lang = "sub"]
pub trait Sub<R = Self> {
    type Output;
    fn sub(self, r: R) -> Self::Output;
}
#[lang = "mul"]
pub trait Mul<R = Self> {
    type Output;
    fn mul(self, r: R) -> Self::Output;
}
#[lang = "div"]
pub trait Div<R = Self> {
    type Output;
    fn div(self, r: R) -> Self::Output;
}
#[lang = "rem"]
pub trait Rem<R = Self> {
    type Output;
    fn rem(self, r: R) -> Self::Output;
}
#[lang = "bitand"]
pub trait BitAnd<R = Self> {
    type Output;
    fn bitand(self, r: R) -> Self::Output;
}
#[lang = "shr"]
pub trait Shr<R = Self> {
    type Output;
    fn shr(self, r: R) -> Self::Output;
}
#[lang = "not"]
pub trait Not {
    type Output;
    fn not(self) -> Self::Output;
}
#[lang = "add_assign"]
pub trait AddAssign<R = Self> {
    fn add_assign(&mut self, r: R);
}
#[lang = "sub_assign"]
pub trait SubAssign<R = Self> {
    fn sub_assign(&mut self, r: R);
}
#[lang = "div_assign"]
pub trait DivAssign<R = Self> {
    fn div_assign(&mut self, r: R);
}
#[lang = "partial_eq"]
pub trait PartialEq<R: PointeeSized = Self> {
    fn eq(&self, r: &R) -> bool;
    fn ne(&self, r: &R) -> bool {
        !self.eq(r)
    }
}
#[lang = "partial_ord"]
pub trait PartialOrd<R: PointeeSized = Self>: PartialEq<R> {
    fn lt(&self, r: &R) -> bool;
    fn le(&self, r: &R) -> bool;
    fn gt(&self, r: &R) -> bool;
    fn ge(&self, r: &R) -> bool;
}
#[lang = "index"]
pub trait Index<I: PointeeSized> {
    type Output: PointeeSized;
    fn index(&self, i: I) -> &Self::Output;
}
#[lang = "index_mut"]
pub trait IndexMut<I: PointeeSized>: Index<I> {
    fn index_mut(&mut self, i: I) -> &mut Self::Output;
}
impl<T, const N: usize> Index<usize> for [T; N] {
    type Output = T;
    fn index(&self, i: usize) -> &T {
        &self[i]
    }
}
impl<T, const N: usize> IndexMut<usize> for [T; N] {
    fn index_mut(&mut self, i: usize) -> &mut T {
        &mut self[i]
    }
}
macro_rules! int_ops { ($($t:ty),*) => { $(
    impl Copy for $t {}
    impl Add for $t { type Output = $t; fn add(self, r: $t) -> $t { self + r } }
    impl Sub for $t { type Output = $t; fn sub(self, r: $t) -> $t { self - r } }
    impl Mul for $t { type Output = $t; fn mul(self, r: $t) -> $t { self * r } }
    impl Div for $t { type Output = $t; fn div(self, r: $t) -> $t { self / r } }
    impl Rem for $t { type Output = $t; fn rem(self, r: $t) -> $t { self % r } }
    impl BitAnd for $t { type Output = $t; fn bitand(self, r: $t) -> $t { self & r } }
    impl Shr<i32> for $t { type Output = $t; fn shr(self, r: i32) -> $t { self >> r } }
    impl AddAssign for $t { fn add_assign(&mut self, r: $t) { *self += r; } }
    impl SubAssign for $t { fn sub_assign(&mut self, r: $t) { *self -= r; } }
    impl DivAssign for $t { fn div_assign(&mut self, r: $t) { *self /= r; } }
    impl PartialEq for $t { fn eq(&self, r: &$t) -> bool { *self == *r } }
    impl PartialOrd for $t {
        fn lt(&self, r: &$t) -> bool { *self < *r }
        fn le(&self, r: &$t) -> bool { *self <= *r }
        fn gt(&self, r: &$t) -> bool { *self > *r }
        fn ge(&self, r: &$t) -> bool { *self >= *r }
    }
)* } }
int_ops!(u8, u32, u64, i32, usize);
impl Copy for bool {}
impl Not for bool {
    type Output = bool;
    fn not(self) -> bool {
        !self
    }
}
impl<T: Copy, const N: usize> Copy for [T; N] {}

#[link(wasm_import_module = "rustc_reflect")]
unsafe extern "C" {
    fn host_get_crate_summary() -> u64;
    fn host_get_fn_mir(def_id: u64) -> u64;
    fn host_emit_diagnostic(ptr: i32, len: i32);
}

const HEAP_CAP: usize = 262_144;
static mut HEAP: [u8; HEAP_CAP] = [0; HEAP_CAP];
static mut HEAP_POS: usize = 0;
static mut OUT: [u8; 2048] = [0; 2048];
static mut OUT_LEN: usize = 0;

#[unsafe(no_mangle)]
pub extern "C" fn wasm_alloc(size: i32) -> i32 {
    let n = if size < 0 { 0 } else { size as usize };
    unsafe {
        let start = HEAP_POS;
        if start + n > HEAP_CAP {
            return 0;
        }
        HEAP_POS = start + n;
        (&raw mut HEAP[start]) as usize as i32
    }
}

fn unpack(packed: u64) -> (usize, usize) {
    let ptr = (packed >> 32) as u32 as usize;
    let len = (packed & 0xFFFF_FFFF) as u32 as usize;
    let base = unsafe { (&raw const HEAP[0]) as usize };
    if packed == 0 || ptr < base || (ptr - base) + len > HEAP_CAP {
        (0, 0)
    } else {
        (ptr - base, ptr - base + len)
    }
}

fn find<const N: usize>(start: usize, end: usize, pat: &[u8; N]) -> usize {
    if end < start + N {
        return end;
    }
    let mut i = start;
    while i + N <= end {
        let mut j = 0;
        while j < N && unsafe { HEAP[i + j] } == pat[j] {
            j += 1;
        }
        if j == N {
            return i;
        }
        i += 1;
    }
    end
}

fn u64_at(mut pos: usize, end: usize) -> u64 {
    let mut val = 0u64;
    while pos < end {
        let b = unsafe { HEAP[pos] };
        if b < b'0' || b > b'9' {
            break;
        }
        val = val * 10 + (b - b'0') as u64;
        pos += 1;
    }
    val
}

fn find_u64_before<const N: usize>(start: usize, pos: usize, key: &[u8; N]) -> u64 {
    let mut i = pos;
    while i >= start + N {
        i -= 1;
        let mut j = 0;
        while j < N && unsafe { HEAP[i + j] } == key[j] {
            j += 1;
        }
        if j == N {
            return u64_at(i + N, pos);
        }
    }
    0
}

fn out_lit<const N: usize>(lit: &[u8; N]) {
    let mut i = 0;
    while i < N {
        unsafe {
            if OUT_LEN < 2048 {
                OUT[OUT_LEN] = lit[i];
                OUT_LEN += 1;
            }
        }
        i += 1;
    }
}

fn out_u64(mut v: u64) {
    if v == 0 {
        out_lit(b"0");
        return;
    }
    let (mut buf, mut n) = ([0u8; 20], 0usize);
    while v > 0 {
        buf[n] = b'0' + (v % 10) as u8;
        v /= 10;
        n += 1;
    }
    while n > 0 {
        n -= 1;
        unsafe {
            if OUT_LEN < 2048 {
                OUT[OUT_LEN] = buf[n];
                OUT_LEN += 1;
            }
        }
    }
}

fn flush_diag() {
    unsafe {
        host_emit_diagnostic((&raw const OUT[0]) as usize as i32, OUT_LEN as i32);
        OUT_LEN = 0;
    }
}

fn find_u64_after<const N: usize>(start: usize, end: usize, pat: &[u8; N]) -> u64 {
    let pos = find(start, end, pat);
    if pos < end { u64_at(pos + N, end) } else { 0 }
}

#[unsafe(no_mangle)]
pub extern "C" fn analyze() {
    let (s0, s1) = unpack(unsafe { host_get_crate_summary() });

    // Locate `#[verify::requires(non_empty)]` attribute span on `argmax`.
    let req_span =
        find_u64_after(s0, s1, b"\"path\":\"verify::requires\",\"args\":\"non_empty\",\"span\":");
    if req_span == 0 {
        return;
    }

    // Inspect `safe_caller` MIR: verify `is_empty` + `SwitchInt` guard are reflected cleanly.
    let safe_pos = find(s0, s1, b"\"name\":\"safe_caller\"");
    if safe_pos < s1 {
        let safe_id = find_u64_before(s0, safe_pos, b"\"def_id\":");
        let (m0, m1) = unpack(unsafe { host_get_fn_mir(safe_id) });
        if find(m0, m1, b"::is_empty\"") == m1 || find(m0, m1, b"\"kind\":\"SwitchInt\"") == m1 {
            unsafe { asm!("unreachable", options(noreturn)) }
        }
    }

    // Inspect `buggy_caller` MIR: unguarded call to `argmax` -> emit multi-span native error.
    let buggy_pos = find(s0, s1, b"\"name\":\"buggy_caller\"");
    if buggy_pos < s1 {
        let buggy_id = find_u64_before(s0, buggy_pos, b"\"def_id\":");
        let (m0, m1) = unpack(unsafe { host_get_fn_mir(buggy_id) });
        let has_guard = find(m0, m1, b"\"kind\":\"SwitchInt\"") < m1;
        let call_pos = find(m0, m1, b"\"callee_path\":\"argmax\"");
        if !has_guard && call_pos < m1 {
            let call_span = find_u64_after(call_pos, m1, b"\"span\":");
            out_lit(b"{\"level\":\"error\",\"code\":\"wasm_verify::precondition\",");
            out_lit(b"\"message\":\"cannot prove precondition `non_empty` for call to `argmax`\",");
            out_lit(b"\"primary_span\":");
            out_u64(call_span);
            out_lit(b",\"primary_label\":\"`xs` is not proven to be non-empty here\",");
            out_lit(b"\"secondary_span\":");
            out_u64(req_span);
            out_lit(b",\"secondary_label\":\"precondition required here\",");
            out_lit(b"\"note\":\"counterexample: `xs = &[]`\",");
            out_lit(b"\"help\":\"guard with `if xs.is_empty() { return ...; }`\"}");
            flush_diag();
        }
    }

    // Exercise warning emission via `#[verify::warn_me]`.
    let warn_span = find_u64_after(s0, s1, b"\"path\":\"verify::warn_me\",\"args\":\"\",\"span\":");
    if warn_span != 0 {
        out_lit(b"{\"level\":\"warning\",\"code\":\"wasm_verify::notice\",");
        out_lit(b"\"message\":\"flagged by wasm analyzer\",");
        out_lit(b"\"primary_span\":");
        out_u64(warn_span);
        out_lit(b",\"primary_label\":\"annotated with `#[verify::warn_me]`\"}");
        flush_diag();
    }
}
