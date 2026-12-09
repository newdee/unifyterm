//! What the tests against the pretend plugin share.

use std::path::PathBuf;

use unifyterm_plugin::host::Host;
use unifyterm_plugin::types::{HostInfo, InitializeParams};

/// The pretend plugin (`examples/fake_plugin.rs`) and `args`.
pub(crate) fn fake(args: &[&str]) -> Vec<String> {
    example("fake_plugin", args)
}

/// The pretend program `name` (`examples/NAME.rs`) and `args`: built with the tests, in
/// `target/<profile>/examples`. That folder is above this test's own program, how many folders
/// above is Cargo's to choose (`deps/` before Cargo 1.100, `build/<package>/<hash>/out/` since).
pub(crate) fn example(name: &str, args: &[&str]) -> Vec<String> {
    let test = std::env::current_exe().expect("the test's program");
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let program = test
        .ancestors()
        .map(|folder| folder.join("examples").join(&file))
        .find(|program| program.is_file())
        .unwrap_or_else(|| panic!("{file} is built with the tests, in an examples folder above {}", test.display()));
    std::iter::once(program.display().to_string()).chain(args.iter().map(|&arg| arg.to_owned())).collect()
}

/// What UnifyTerm greets a plugin with, its folder `data_dir`.
pub(crate) fn hello(data_dir: PathBuf) -> InitializeParams {
    InitializeParams {
        protocol: unifyterm_plugin::PROTOCOL,
        host: HostInfo {
            name: "UnifyTerm".into(),
            version: "test".into(),
            os: std::env::consts::OS.into(),
            nerd_font: None,
            settings: serde_json::Map::new(),
        },
        data_dir,
        settings: serde_json::json!({}),
        proxy: None,
        locale: "en".into(),
        started_for: unifyterm_plugin::types::StartedFor::Window,
    }
}

/// What answers the pretend plugin's asks: its secrets in `folder`, sealed with a test's key.
pub(crate) fn host(folder: &std::path::Path) -> Host {
    let key = unifyterm_secrets::Key::from_text("a long enough key text").expect("a key");
    Host::new("fake", Some(unifyterm_secrets::Keeper::given(folder.join(unifyterm_secrets::FILE), key)))
}
