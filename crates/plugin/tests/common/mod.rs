//! What the tests against the pretend plugin share.

use std::path::PathBuf;

use unifyterm_plugin::host::Host;
use unifyterm_plugin::types::{HostInfo, InitializeParams};

/// The pretend plugin (`examples/fake_plugin.rs`) and `args`.
pub(crate) fn fake(args: &[&str]) -> Vec<String> {
    example("fake_plugin", args)
}

/// The pretend program `name` (`examples/NAME.rs`) and `args`: it is beside this test's own
/// program (`target/<profile>/examples`), built with the tests.
pub(crate) fn example(name: &str, args: &[&str]) -> Vec<String> {
    let deps = std::env::current_exe().expect("the test's program");
    let examples = deps.parent().and_then(std::path::Path::parent).expect("target/<profile>").join("examples");
    let program = examples.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    assert!(program.is_file(), "{} is built with the tests", program.display());
    std::iter::once(program.display().to_string()).chain(args.iter().map(|&arg| arg.to_owned())).collect()
}

/// What UnifyTerm greets a plugin with, its folder `data_dir`.
pub(crate) fn hello(data_dir: PathBuf) -> InitializeParams {
    InitializeParams {
        protocol: unifyterm_plugin::PROTOCOL,
        host: HostInfo { name: "UnifyTerm".into(), version: "test".into(), os: std::env::consts::OS.into() },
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
