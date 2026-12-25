struct Node {
    key: u32,
    left: u32,
    right: u32,
}

fn grow(nodes: &mut Vec<Node>, depth: u32) -> u32 {
    if depth == 0 {
        return u32::MAX;
    }
    let left = grow(nodes, depth - 1);
    let right = grow(nodes, depth - 1);
    nodes.push(Node { key: depth, left, right });
    (nodes.len() - 1) as u32
}

fn sum(nodes: &Vec<Node>, at: u32) -> u64 {
    if at == u32::MAX {
        return 0;
    }
    let node = &nodes[at as usize];
    node.key as u64 + sum(nodes, node.left) + sum(nodes, node.right)
}

fn main() {
    let mut nodes = Vec::new();
    let root = grow(&mut nodes, 22);
    println!("{}", sum(&nodes, root));
}
