fn main() {
    let size = 10usize;
    let mut order: Vec<usize> = (0..size).collect();
    let mut count = vec![0usize; size];
    let mut most = 0;
    let mut sum = 0i64;
    let mut round = 0usize;
    let mut left = size;
    let mut going = true;
    while going {
        while left != 1 {
            count[left - 1] = left;
            left -= 1;
        }
        let mut cards = order.clone();
        let mut flips = 0usize;
        while cards[0] != 0 {
            let (mut low, mut high) = (0, cards[0]);
            while low < high {
                cards.swap(low, high);
                low += 1;
                high -= 1;
            }
            flips += 1;
        }
        most = most.max(flips);
        if round % 2 == 0 {
            sum += flips as i64;
        } else {
            sum -= flips as i64;
        }
        loop {
            if left == size {
                going = false;
                break;
            }
            let first = order[0];
            for i in 0..left {
                order[i] = order[i + 1];
            }
            order[left] = first;
            count[left] -= 1;
            if count[left] > 0 {
                break;
            }
            left += 1;
        }
        round += 1;
    }
    println!("{sum} {most}");
}
