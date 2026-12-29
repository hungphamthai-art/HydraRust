//! Game Hub runs beside the installed Hydra. An upstream merge that brings
//! back one of Hydra's own names would make both apps open one database.

use std::path::Path;

/// Names only the installed Hydra uses, and the files allowed to say them.
const HYDRAS: &[&str] = &[
    "\"hydralauncher-native\"",
    "\"hydra-neo\"",
    "/hydra-neo/",
    "\"hydra_overlay.json\"",
    "\"HYDRA_OVERLAY\"",
    "\"gg.hydralauncher.hydra\"",
    "electron_cleanup::start()",
    "{api}/neo/releases\"",
];

#[test]
fn no_shared_names() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut found = Vec::new();
    for entry in walkdir::WalkDir::new(crates).into_iter().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "rs")
            || path.starts_with(crates.join("hub-discovery"))
        {
            continue;
        }
        let text = std::fs::read_to_string(path).unwrap();
        for (number, line) in text.lines().enumerate() {
            // the one place that reads Hydra's folder, for the first run
            if line.starts_with("const INSTALLED_HYDRA_FOLDER") {
                continue;
            }
            if !line.trim_start().starts_with("//") && HYDRAS.iter().any(|name| line.contains(name))
            {
                found.push(format!(
                    "{}:{}: {}",
                    path.display(),
                    number + 1,
                    line.trim()
                ));
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}
