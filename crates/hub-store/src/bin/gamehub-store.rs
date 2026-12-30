//! gamehub-store: the store without a window, for the Decky plugin. See
//! `hub_store::service`.

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("gamehub-store {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if let Err(error) = hub_store::service::serve() {
        println!(
            "{}",
            serde_json::json!({ "event": "stopped", "error": error })
        );
        std::process::exit(1);
    }
}
