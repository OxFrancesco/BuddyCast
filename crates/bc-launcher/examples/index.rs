// SPDX-License-Identifier: AGPL-3.0-or-later
//! Prints what the app index finds on this machine and how a query ranks:
//! `cargo run -p bc-launcher --example index -- fire`
fn main() {
    let index = bc_launcher::service::AppIndex::open();
    let snapshot = index.snapshot();
    println!("{} apps", snapshot.entries.len());
    let query = std::env::args().nth(1).unwrap_or_default();
    let results = index.search(&query, &Default::default());
    for item in results.items.iter().take(8) { println!("{:?} {} [{:?}]", item.section, item.entry.name, item.entry.kind); }
}
