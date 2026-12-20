//@ run-pass
#![feature(const_trait_impl, const_iter, const_closures, const_cmp, const_convert, iter_next_chunk)]

use std::ops::ControlFlow;

const _: () = {
    // Array reference: &[T; N]
    let mut sum = 0;
    for &x in &[1, 2, 3, 4] {
        sum += x;
    }
    assert!(sum == 10);

    // Slice reference: &[T]
    let slice: &[i32] = &[10, 20, 30];
    let mut slice_sum = 0;
    for &x in slice {
        slice_sum += x;
    }
    assert!(slice_sum == 60);

    // Mutable array reference: &mut [T; N]
    let mut arr = [1, 2, 3];
    for x in &mut arr {
        *x *= 2;
    }
    assert!(arr[0] == 2 && arr[1] == 4 && arr[2] == 6);

    // Mutable slice reference: &mut [T]
    let mut arr2 = [5, 10, 15];
    let slice_mut: &mut [i32] = &mut arr2;
    for x in slice_mut {
        *x += 1;
    }
    assert!(arr2[0] == 6 && arr2[1] == 11 && arr2[2] == 16);

    // Empty slices and arrays
    let mut empty_hits = 0;
    for _ in &[0i32; 0] {
        empty_hits += 1;
    }
    for _ in (&[] as &[i32]) {
        empty_hits += 1;
    }
    for _ in &mut [0i32; 0] {
        empty_hits += 1;
    }
    for _ in (&mut [] as &mut [i32]) {
        empty_hits += 1;
    }
    assert!(empty_hits == 0);

    // ZST slices and arrays (forward and backward)
    let mut zst_count = 0;
    for _ in &[(); 5] {
        zst_count += 1;
    }
    assert!(zst_count == 5);

    let zst_slice: &[()] = &[(); 4];
    let mut zst_slice_count = 0;
    for _ in zst_slice {
        zst_slice_count += 1;
    }
    assert!(zst_slice_count == 4);

    let mut zst_mut = [(); 3];
    let mut zst_mut_count = 0;
    for _ in &mut zst_mut {
        zst_mut_count += 1;
    }
    assert!(zst_mut_count == 3);

    let mut zst_it = (&[(); 3]).into_iter();
    assert!(zst_it.size_hint() == (3, Some(3)));
    assert!(zst_it.next_back().is_some());
    assert!(zst_it.next().is_some());
    assert!(zst_it.next_back().is_some());
    assert!(zst_it.next().is_none());
    assert!(zst_it.next_back().is_none());

    let mut zst_mut_arr = [(); 2];
    let mut zst_mut_it = (&mut zst_mut_arr).into_iter();
    assert!(zst_mut_it.next_back().is_some());
    assert!(zst_mut_it.next_back().is_some());
    assert!(zst_mut_it.next_back().is_none());

    // DoubleEndedIterator on non-ZST slices (immutable and mutable)
    let mut it = (&[10, 20, 30, 40]).into_iter();
    assert!(it.size_hint() == (4, Some(4)));
    assert!(matches!(it.next_back(), Some(&40)));
    assert!(matches!(it.next(), Some(&10)));
    assert!(matches!(it.next_back(), Some(&30)));
    assert!(matches!(it.next(), Some(&20)));
    assert!(it.next().is_none());
    assert!(it.next_back().is_none());

    let mut mut_arr = [1, 2, 3];
    let mut mut_it = (&mut mut_arr).into_iter();
    if let Some(last) = mut_it.next_back() {
        *last = 30;
    }
    if let Some(first) = mut_it.next() {
        *first = 10;
    }
    assert!(matches!(mut_it.next_back(), Some(&mut 2)));
    assert!(mut_it.next().is_none());
    assert!(mut_arr[0] == 10 && mut_arr[1] == 2 && mut_arr[2] == 30);

    // Const Iterator methods: count, last, fold, rfold, try_fold, all, min, max, is_sorted(_by)
    assert!((&[1, 2, 3, 4]).into_iter().count() == 4);
    assert!((&[(); 7]).into_iter().count() == 7);
    assert!(matches!((&[1, 2, 3]).into_iter().last(), Some(&3)));
    assert!(matches!((&[] as &[i32]).into_iter().last(), None));

    let folded = (&[1, 2, 3, 4]).into_iter().fold(0, const |acc, &x| acc + x);
    assert!(folded == 10);
    let zst_folded = (&[(); 4]).into_iter().fold(0, const |acc, ()| acc + 1);
    assert!(zst_folded == 4);
    let rfolded = (&[1, 2, 3, 4]).into_iter().rfold(0, const |acc, &x| acc * 10 + x);
    assert!(rfolded == 4321);
    let try_folded = (&[1, 2, 3, 4, 5]).into_iter().try_fold(0, const |acc, &x| {
        if x == 4 { ControlFlow::Break(acc) } else { ControlFlow::Continue(acc + x) }
    });
    assert!(matches!(try_folded, ControlFlow::Break(6)));

    assert!((&[2, 4, 6]).into_iter().all(const |&x| x % 2 == 0));
    assert!(!(&[2, 3, 6]).into_iter().all(const |&x| x % 2 == 0));

    assert!(matches!((&[3, 1, 4, 2]).into_iter().min(), Some(&1)));
    assert!(matches!((&[3, 1, 4, 2]).into_iter().max(), Some(&4)));
    assert!((&[1, 2, 2, 5]).into_iter().is_sorted());
    assert!(!(&[1, 3, 2]).into_iter().is_sorted());
    assert!((&[5, 3, 1]).into_iter().is_sorted_by(const |a, b| **a >= **b));
    assert!(!(&[5, 3, 4]).into_iter().is_sorted_by(const |a, b| **a >= **b));
    assert!((&[42]).into_iter().is_sorted_by(const |_, _| false));
    assert!((&[] as &[i32]).into_iter().is_sorted_by(const |_, _| false));

    // next_chunk fast path (full chunk) and fallback path (partial chunk).
    // Wrapped in ManuallyDrop because array::IntoIter's Drop impl is not const yet.
    let mut chunk_it = (&[10, 20, 30]).into_iter();
    let chunk1 = std::mem::ManuallyDrop::new(chunk_it.next_chunk::<2>());
    match &*chunk1 {
        Ok([a, b]) => assert!(**a == 10 && **b == 20),
        Err(_) => unreachable!(),
    }
    let chunk2 = std::mem::ManuallyDrop::new(chunk_it.next_chunk::<2>());
    assert!(chunk2.is_err());
    assert!(chunk_it.next().is_none());

    // Static / promoted slice iteration
    static STATIC_SLICE: &[i32] = &[7, 8, 9];
    let mut static_sum = 0;
    for &x in STATIC_SLICE {
        static_sum += x;
    }
    assert!(static_sum == 24);
};

fn main() {}
