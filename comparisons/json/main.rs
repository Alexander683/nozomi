//! Adds up what each customer has paid, from a JSON file.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::error::Error;
use std::{env, fs};

#[derive(Deserialize)]
struct Order {
    customer: String,
    cents: u32,
    paid: bool,
}

#[derive(Serialize)]
struct Total {
    customer: String,
    cents: u32,
}

fn main() -> Result<(), Box<dyn Error>> {
    let path = env::args().nth(1).ok_or("usage: json <file>")?;
    let orders: Vec<Order> = serde_json::from_str(&fs::read_to_string(path)?)?;
    let mut totals: BTreeMap<String, u32> = BTreeMap::new();
    for order in orders.into_iter().filter(|o| o.paid) {
        *totals.entry(order.customer).or_default() += order.cents;
    }
    let shown: Vec<_> = totals.into_iter().map(|(customer, cents)| Total { customer, cents }).collect();
    println!("{}", serde_json::to_string_pretty(&shown)?);
    Ok(())
}
