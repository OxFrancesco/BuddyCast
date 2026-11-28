// SPDX-License-Identifier: AGPL-3.0-or-later
//! Resolves themed icons the way palette rows do: `cargo run -p buddycast --example icons -- firefox kitty`
fn main() {
    let cache = rune::ImageCache::new(std::sync::Arc::new(|| {}));
    for name in std::env::args().skip(1) {
        let image = cache.themed_icon(&[name.as_str()], None, 26.0, 2.0);
        let _ = image.wait();
        println!("{name}: size {:?} not_found {} error {:?}", image.size(), image.is_not_found(), image.error());
    }
}
