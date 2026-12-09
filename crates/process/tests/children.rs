//! What every program started is given (`give_children`): a process of its own, as the setting
//! holds for the whole process.

use std::ffi::OsString;

#[test]
fn every_program_started_is_given_the_variables_once_set() {
    let place = unifyterm_process::Place { program: "anything".into(), path: None };
    assert_eq!(place.command().get_envs().count(), 0, "nothing given: its own environment, as before");
    let given: Vec<unifyterm_process::Given> =
        vec![("UNIFYTERM_CONFIG".into(), Some("/tmp/check/config.toml".into())), ("GONE".into(), None)];
    assert!(unifyterm_process::give_children(given.clone()).is_ok(), "the first time");
    let command = place.command();
    let mut envs: Vec<(OsString, Option<OsString>)> =
        command.get_envs().map(|(name, value)| (name.to_owned(), value.map(ToOwned::to_owned))).collect();
    let mut expected = given;
    envs.sort();
    expected.sort();
    assert_eq!(envs, expected, "set, and taken away");
    assert_eq!(unifyterm_process::give_children(Vec::new()), Err(Vec::new()), "once");
    let with_path = unifyterm_process::Place { program: "anything".into(), path: Some("/bin".into()) };
    assert_eq!(with_path.command().get_envs().count(), 3, "the PATH, and what is given");
}
