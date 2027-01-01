//! The door alone, to try a device against it. Words on stdin: a code to type,
//! `right <name> <on|off>`, `pause`, `resume`, `remove`, `give <folder>`.
use std::io::BufRead;
fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    if hub_remote::guard(&words) {
        return;
    }
    let app = hub_remote::start(
        words[0].clone().into(),
        "test".into(),
        hub_remote::Hooks { games: Box::new(Vec::new), launch: Box::new(|_| None), saving: Box::new(|| false), changed: Box::new(|| {}) },
    );
    app.open();
    println!("ready {:?}", app.door());
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let words: Vec<&str> = line.splitn(3, ' ').collect();
        let said = match words.as_slice() {
            ["open"] => { app.pairing().open = true; String::new() }
            ["shut"] => { app.pairing().open = false; String::new() }
            ["who"] => format!("{:?}", app.pairing().waiting()),
            ["type", code] => format!("{:?}", app.typed(code)),
            ["right", name, on] => { app.change(|d| for one in &mut d.devices { one.rights.insert(name.to_string(), *on == "on"); }); String::new() }
            ["pause"] => { app.pause(true); String::new() }
            ["resume"] => { app.pause(false); String::new() }
            ["remove"] => { app.change(|d| d.devices.clear()); String::new() }
            ["give", ..] => { let done = app.give(line[5..].into()); app.change(|d| for one in &mut d.folders { one.write = true; }); format!("{done:?}") }
            ["notes"] => serde_json::json!(hub_remote::desk::notes(&app.folder)).to_string(),
            ["screens"] => serde_json::json!(hub_remote::os::screens()).to_string(),
            _ => "?".into(),
        };
        println!("{said}");
    }
}
