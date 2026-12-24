//! The SIMD types: several numbers in one value, such as `f32x8`. A question
//! about each of them gives as many answers, such as a `boolx8`.

const NUMBERS: &[(&str, usize)] = &[
    ("i8", 1),
    ("i16", 2),
    ("i32", 4),
    ("i64", 8),
    ("u8", 1),
    ("u16", 2),
    ("u32", 4),
    ("u64", 8),
    ("f32", 4),
    ("f64", 8),
];
const MOST_BYTES: usize = 64;

/// The type of one lane, and how many there are: `f32` and 8 for `f32x8`.
pub fn lanes(name: &str) -> Option<(&'static str, usize)> {
    let (of, count) = name.rsplit_once('x')?;
    let count = [2, 4, 8, 16, 32, 64].into_iter().find(|n| n.to_string() == count)?;
    if of == "bool" {
        return Some(("bool", count));
    }
    let (of, size) = NUMBERS.iter().find(|n| n.0 == of)?;
    (size * count <= MOST_BYTES).then_some((of, count))
}

/// The type of `f32x8.all`, and of the others that have no `self`.
pub fn function(ty: &str, name: &str) -> Option<String> {
    let (of, _) = lanes(ty)?;
    Some(match name {
        "all" if of != "bool" => format!("{of} -> {ty}"),
        "load" if of != "bool" => format!("Vector<{of}> -> usize -> {ty}"),
        _ => return None,
    })
}

/// The type of a method, where the first parameter is `self`.
pub fn method(ty: &str, name: &str) -> Option<String> {
    let (of, count) = lanes(ty)?;
    Some(match (name, of == "bool") {
        ("equal", false) => format!("{ty} -> {ty} -> boolx{count}"),
        ("any", true) => format!("{ty} -> bool"),
        ("places", true) => format!("{ty} -> Vector<usize>"),
        _ => return None,
    })
}
