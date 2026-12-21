#![feature(register_tool)]
#![register_tool(verify)]

#[verify::requires(non_empty)]
pub fn argmax(slice: &[i32]) -> usize {
    slice[0] as usize
}

pub fn safe_caller(xs: &[i32]) -> Option<usize> {
    if xs.is_empty() {
        return None;
    }
    Some(argmax(xs))
}

pub fn buggy_caller(xs: &[i32]) -> usize {
    argmax(xs)
}

#[verify::warn_me]
pub fn warned_fn() {}

fn main() {
    assert_eq!(safe_caller(&[7]), Some(7));
    assert_eq!(buggy_caller(&[7]), 7);
    warned_fn();
}
