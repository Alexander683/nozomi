pub struct Hidden {
    pub count: usize,
}
impl Hidden {
    pub fn make(count: usize) -> Hidden {
        Hidden { count }
    }
}
pub fn twice(n: i32) -> i32 {
    n * 2
}
