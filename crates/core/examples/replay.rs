use modian_core::Engine;
fn main() {
    let input = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "wqvb khlg ".into());
    let mut e = Engine::default();
    let mut text = String::new();
    for c in input.chars() {
        if let Some(s) = e.feed(c.into()) {
            text.push_str(&s)
        } else {
            text.push(c)
        }
        if e.composing() {
            let page = e
                .page_items()
                .iter()
                .enumerate()
                .map(|(i, item)| format!("{} {}", i + 1, item.text))
                .collect::<Vec<_>>();
            println!("{:<8} {}", e.code(), page.join("  "));
        }
    }
    println!("{text}");
}
