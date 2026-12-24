enum Tree {
    Leaf,
    Node(Box<Tree>, Box<Tree>),
}

fn grow(depth: u32) -> Tree {
    if depth == 0 {
        Tree::Leaf
    } else {
        Tree::Node(Box::new(grow(depth - 1)), Box::new(grow(depth - 1)))
    }
}

fn count(tree: &Tree) -> u64 {
    match tree {
        Tree::Leaf => 1,
        Tree::Node(left, right) => 1 + count(left) + count(right),
    }
}

fn main() {
    let kept = grow(18);
    let mut sum = 0;
    for _ in 0..40 {
        let tree = grow(14);
        sum += count(&tree);
    }
    println!("{sum} {}", count(&kept));
}
