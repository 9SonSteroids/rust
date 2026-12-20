//@ edition:2021
#![feature(const_trait_impl, const_iter)]

const _: () = {
    for _ in [1, 2] {}
    //~^ ERROR destructor of `std::array::IntoIter<i32, 2>` cannot be evaluated at compile-time
};

fn main() {}
