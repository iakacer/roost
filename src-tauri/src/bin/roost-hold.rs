//! What Roost runs in a Rex terminal for a conversation (see src/hold.rs).

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let id = args.get(1).map(String::as_str).unwrap_or_default();
    roost_lib::hold(id, args.get(2).map(String::as_str).unwrap_or("run"))
}
