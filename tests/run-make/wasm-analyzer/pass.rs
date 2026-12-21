#![feature(register_tool)]
#![register_tool(verify)]

#[verify::requires(non_empty)]
pub fn argmax(slice: &[i32]) -> usize {
    let mut best = 0;
    for i in 1..slice.len() {
        if slice[i] > slice[best] {
            best = i;
        }
    }
    best
}

pub fn safe_caller(xs: &[i32]) -> Option<usize> {
    if xs.is_empty() {
        return None;
    }
    Some(argmax(xs))
}

fn main() {
    assert_eq!(safe_caller(&[3, 9, 2]), Some(1));
    assert_eq!(safe_caller(&[]), None);
}
