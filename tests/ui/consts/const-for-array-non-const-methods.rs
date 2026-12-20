//@ edition:2021
#![feature(const_trait_impl, const_iter, const_destruct, iter_advance_by)]

const _: () = {
    let mut it = [1, 2, 3].into_iter();
    let _ = it.advance_by(1);
    //~^ ERROR cannot call non-const method
    let _ = it.advance_back_by(1);
    //~^ ERROR cannot call non-const method
    let _ = it.nth(1);
    //~^ ERROR cannot call non-const method
    let _ = it.nth_back(1);
    //~^ ERROR cannot call non-const method
    let _ = it.any(|x| x == 2);
    //~^ ERROR cannot call non-const method
    let _ = it.find(|&x| x == 2);
    //~^ ERROR cannot call non-const method
    let _ = it.position(|x| x == 2);
    //~^ ERROR cannot call non-const method
    it.for_each(|_| {});
    //~^ ERROR cannot call non-const method
};

fn main() {}
