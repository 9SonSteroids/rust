//@ run-pass
//@ edition:2021
#![feature(
    const_trait_impl,
    const_iter,
    const_destruct,
    const_closures,
    const_cmp,
    iter_next_chunk
)]

use std::mem;
use std::ops::ControlFlow;

struct DropFlag<'a>(&'a mut bool);

const impl Drop for DropFlag<'_> {
    fn drop(&mut self) {
        *self.0 = true;
    }
}

const _: () = {
    // Basic owned array `for` loop
    let mut sum = 0;
    for x in [1, 2, 3, 4] {
        sum += x;
    }
    assert!(sum == 10);

    // Empty array
    let mut empty_hits = 0;
    for _ in [0i32; 0] {
        empty_hits += 1;
    }
    assert!(empty_hits == 0);

    // ZST array
    let mut zst_count = 0;
    for _ in [(); 5] {
        zst_count += 1;
    }
    assert!(zst_count == 5);

    // Early break: yielded items are NOT dropped by IntoIter::drop, unyielded items ARE dropped.
    let (mut d0, mut d1, mut d2, mut d3) = (false, false, false, false);
    {
        for (i, flag) in [
            (0, DropFlag(&mut d0)),
            (1, DropFlag(&mut d1)),
            (2, DropFlag(&mut d2)),
            (3, DropFlag(&mut d3)),
        ] {
            mem::forget(flag);
            if i == 1 {
                break;
            }
        }
    }
    assert!(!d0 && !d1 && d2 && d3);

    // count() drops remaining elements
    let (mut c0, mut c1, mut c2) = (false, false, false);
    {
        let mut it = [DropFlag(&mut c0), DropFlag(&mut c1), DropFlag(&mut c2)].into_iter();
        if let Some(first) = it.next() {
            mem::forget(first);
        }
        assert!(it.count() == 2);
    }
    assert!(!c0 && c1 && c2);

    // last() returns the last element and drops earlier elements
    let (mut l0, mut l1, mut l2) = (false, false, false);
    {
        let last = [DropFlag(&mut l0), DropFlag(&mut l1), DropFlag(&mut l2)].into_iter().last();
        if let Some(elem) = last {
            mem::forget(elem);
        } else {
            unreachable!();
        }
    }
    assert!(l0 && l1 && !l2);

    // DoubleEndedIterator
    let mut it = [10, 20, 30, 40].into_iter();
    assert!(it.size_hint() == (4, Some(4)));
    assert!(matches!(it.next_back(), Some(40)));
    assert!(matches!(it.next(), Some(10)));
    assert!(matches!(it.next_back(), Some(30)));
    assert!(matches!(it.next(), Some(20)));
    assert!(it.next().is_none());
    assert!(it.next_back().is_none());

    // Const Iterator methods: fold, rfold, try_fold, try_rfold, all, min, max, is_sorted(_by)
    let folded = [1, 2, 3, 4].into_iter().fold(0, const |acc, x| acc + x);
    assert!(folded == 10);
    let rfolded = [1, 2, 3, 4].into_iter().rfold(0, const |acc, x| acc * 10 + x);
    assert!(rfolded == 4321);

    let mut try_it = [1, 2, 3, 4, 5].into_iter();
    let try_folded = try_it.try_fold(0, const |acc, x| {
        if x == 4 { ControlFlow::Break(acc) } else { ControlFlow::Continue(acc + x) }
    });
    assert!(matches!(try_folded, ControlFlow::Break(6)));
    assert!(matches!(try_it.next(), Some(5)));
    assert!(try_it.next().is_none());

    let mut try_rit = [1, 2, 3, 4, 5].into_iter();
    let try_rfolded = try_rit.try_rfold(0, const |acc, x| {
        if x == 2 { ControlFlow::Break(acc) } else { ControlFlow::Continue(acc * 10 + x) }
    });
    assert!(matches!(try_rfolded, ControlFlow::Break(543)));
    assert!(matches!(try_rit.next_back(), Some(1)));
    assert!(try_rit.next_back().is_none());

    assert!([2, 4, 6].into_iter().all(const |x| x % 2 == 0));
    assert!(![2, 3, 6].into_iter().all(const |x| x % 2 == 0));

    assert!(matches!([3, 1, 4, 2].into_iter().min(), Some(1)));
    assert!(matches!([3, 1, 4, 2].into_iter().max(), Some(4)));
    assert!([1, 2, 2, 5].into_iter().is_sorted());
    assert!(![1, 3, 2].into_iter().is_sorted());
    assert!([5, 3, 1].into_iter().is_sorted_by(const |a, b| *a >= *b));

    // next_chunk (full chunk and remainder IntoIter)
    let mut chunk_it = [10, 20, 30].into_iter();
    match chunk_it.next_chunk::<2>() {
        Ok([a, b]) => assert!(a == 10 && b == 20),
        Err(_) => unreachable!(),
    }
    match chunk_it.next_chunk::<2>() {
        Ok(_) => unreachable!(),
        Err(mut rem) => {
            assert!(matches!(rem.next(), Some(30)));
            assert!(rem.next().is_none());
        }
    }
};

fn main() {}
