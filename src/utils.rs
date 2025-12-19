pub enum Order {
    Ascending,
    Descending,
}

// Using a vector numbers, outputs another vector with its ordinal rank.
pub fn ordinal_ranks(input: Vec<f64>, order: Order) -> Vec<i64> {
    if input.is_empty() {
        return Vec::new();
    }
    let mut indexed_values: Vec<(usize, f64)> = input.iter().copied().enumerate().collect();
    indexed_values.sort_by(|a, b| match order {
        Order::Ascending => a.1.total_cmp(&b.1),
        Order::Descending => b.1.total_cmp(&a.1),
    });
    let mut ranks = vec![0; input.len()];
    let mut current_rank = 1;
    for i in 0..indexed_values.len() {
        if i > 0 && indexed_values[i].1 != indexed_values[i - 1].1 {
            current_rank += 1;
        }
        ranks[indexed_values[i].0] = current_rank;
    }
    ranks
}
