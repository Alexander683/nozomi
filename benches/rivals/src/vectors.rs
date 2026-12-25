use crate::{Race, Random};

pub fn races() -> Vec<Race> {
    vec![
        ("vector_push", "Rust", vector_push),
        ("list", "std::list", || list()),
        ("sort_numbers", "Rust", || sort_numbers(|numbers| numbers.sort())),
        ("sort_numbers", "Rust-unstable", || sort_numbers(|numbers| numbers.sort_unstable())),
        // SAFETY: the pointer and the length are of the same Vec.
        ("sort_numbers", "vqsort", || {
            sort_numbers(|numbers| unsafe { vqsort_numbers(numbers.as_mut_ptr(), numbers.len()) })
        }),
    ]
}

unsafe extern "C" {
    safe fn list();
    fn vqsort_numbers(items: *mut u64, len: usize);
}

fn vector_push() {
    let mut sum = 0;
    for round in 0..100u64 {
        let mut items = Vec::new();
        for i in 0..1_000_000 {
            items.push(i ^ round);
        }
        sum += items[items.len() - 1];
    }
    println!("{sum}");
}

fn sort_numbers(sort: impl Fn(&mut Vec<u64>)) {
    let mut random = Random(42);
    let mut sum = 0u64;
    for _ in 0..10 {
        let mut numbers = Vec::new();
        for _ in 0..1_000_000 {
            numbers.push(random.next());
        }
        sort(&mut numbers);
        sum = sum.wrapping_add(numbers[500_000]);
    }
    println!("{sum}");
}
