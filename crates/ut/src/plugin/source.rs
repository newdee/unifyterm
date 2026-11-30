//! Plugin sources (`docs/plan-plugins.md`, phase 3): a source is a list of plugins one may install,
//! `plugins.json` at the top of a GitHub repository (`newdee/ut-plugins` unless the person says
//! otherwise), or at an address of its own. Each plugin it names has a program for each system it
//! is built for, with its sha256: installing downloads the one for this system, checks it, and
//! keeps it in the data directory's `plugin-programs/NAME/VERSION/`; `ut plugin add` then greets
//! it and asks, as for any other plugin.
//!
//! A program from a source runs with the person's rights, as any plugin: adding a source other
//! than the default is asked first, saying so. `file://` addresses work too (tests, and a plugin
//! being written).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::Digest as _;

/// The source there is unless the person says otherwise.
pub(crate) const DEFAULT: &str = "https://github.com/newdee/ut-plugins";
/// The sources, in the data directory: one address a line... as JSON.
const SOURCES_FILE: &str = "plugin-sources.json";
/// Where installed programs are kept, in the data directory.
pub(crate) const PROGRAMS: &str = "plugin-programs";
/// What an install leaves beside the program: where it came from, which version.
const INSTALLED_FILE: &str = "installed.json";
/// The version of `plugins.json` this UnifyTerm reads.
pub(crate) const FORMAT: u32 = 1;
/// The most a list or a program may be, in bytes.
const LIST_MOST: u64 = 4 * 1024 * 1024;
const PROGRAM_MOST: u64 = 512 * 1024 * 1024;
/// How long one request may take.
const TIMEOUT: Duration = Duration::from_mins(5);

/// A source's `plugins.json`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Catalog {
    pub(crate) format: u32,
    #[serde(default)]
    pub(crate) plugins: Vec<Offered>,
}

/// A plugin a source offers.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Offered {
    pub(crate) name: String,
    pub(crate) title: String,
    #[serde(default)]
    pub(crate) description: String,
    pub(crate) version: String,
    #[serde(default)]
    pub(crate) homepage: String,
    /// Programs it needs on the PATH (`lark-cli`): said before it is installed.
    #[serde(default)]
    pub(crate) needs: Vec<String>,
    /// Its program for each system: `windows-x86_64`, `macos-aarch64`, `macos-x86_64`, `linux-x86_64`.
    #[serde(default)]
    pub(crate) builds: BTreeMap<String, Build>,
}

/// One system's program: where it is, and its sha256.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Build {
    pub(crate) url: String,
    pub(crate) sha256: String,
}

/// What was installed from a source, beside the program.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Installed {
    pub(crate) source: String,
    pub(crate) version: String,
    pub(crate) program: PathBuf,
}

/// This system, as the builds name it.
pub(crate) fn platform() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// A source as it is written down: a GitHub repository as `https://github.com/OWNER/REPO` (also
/// given as `OWNER/REPO`), else the address as it is.
pub(crate) fn normal(source: &str) -> String {
    let source = source.trim().trim_end_matches('/');
    let repository = |text: &str| {
        let parts: Vec<&str> = text.split('/').collect();
        parts.len() == 2
            && parts
                .iter()
                .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)))
    };
    match source.strip_prefix("https://github.com/") {
        Some(rest) if repository(rest) => format!("https://github.com/{rest}"),
        None if !source.contains("://") && repository(source) => format!("https://github.com/{source}"),
        _ => source.to_owned(),
    }
}

/// Where a source's list is: a repository's `plugins.json` on its default branch.
pub(crate) fn list_address(source: &str) -> String {
    match source.strip_prefix("https://github.com/") {
        Some(repository) if repository.split('/').count() == 2 => {
            format!("https://raw.githubusercontent.com/{repository}/HEAD/plugins.json")
        }
        _ => source.to_owned(),
    }
}

/// What is at `address`: a `file://` path read, an `https://` one fetched; at most `most` bytes. No
/// `http://`: a list changed on the way could name another program with its own sha256.
fn fetch(address: &str, most: u64) -> Result<Vec<u8>> {
    if let Some(path) = address.strip_prefix("file://") {
        // file:///C:/x on Windows: the path after the third slash.
        let path = if cfg!(windows) { path.trim_start_matches('/') } else { path };
        let bytes = std::fs::read(path).with_context(|| format!("read {path}"))?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > most {
            bail!("{address}: more than {most} bytes");
        }
        return Ok(bytes);
    }
    if !address.starts_with("https://") {
        bail!("{address}: not an https:// or file:// address");
    }
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(TIMEOUT)).build().into();
    let mut answer = agent.get(address).call().with_context(|| format!("fetch {address}"))?;
    let bytes = answer
        .body_mut()
        .with_config()
        .limit(most)
        .read_to_vec()
        .with_context(|| format!("read {address} (at most {most} bytes)"))?;
    Ok(bytes)
}

/// The list of `source`.
pub(crate) fn catalog(source: &str) -> Result<Catalog> {
    let address = list_address(source);
    let bytes = fetch(&address, LIST_MOST)?;
    let catalog: Catalog =
        serde_json::from_slice(&bytes).with_context(|| format!("{address} is not a list of plugins"))?;
    if catalog.format != FORMAT {
        bail!("{address} is of format {}, and this UnifyTerm reads {FORMAT}: update UnifyTerm", catalog.format);
    }
    Ok(catalog)
}

/// The sources the person has (the default when none were written down). A file that cannot be
/// read is said, not taken for the default: writing the default over it would lose what it named.
pub(crate) fn sources(data: &Path) -> Result<Vec<String>> {
    let path = data.join(SOURCES_FILE);
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .with_context(|| format!("{} is not a list of sources: mend or delete it", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(vec![DEFAULT.to_owned()]),
        Err(error) => Err(error).with_context(|| path.display().to_string()),
    }
}

/// Writes the sources down.
pub(crate) fn keep_sources(data: &Path, sources: &[String]) -> Result<()> {
    std::fs::create_dir_all(data).with_context(|| data.display().to_string())?;
    let path = data.join(SOURCES_FILE);
    std::fs::write(&path, serde_json::to_vec_pretty(sources)?).with_context(|| path.display().to_string())
}

/// Whether version `a` is later than `b`, as semver orders them: number by number (`0.10.0` after
/// `0.9.7`), a part that is no number as text, build metadata (`+...`) left out, and a pre-release
/// (`0.2.0-beta`) before its release.
pub(crate) fn later(a: &str, b: &str) -> bool {
    use std::cmp::Ordering;
    fn parts(text: &str) -> Vec<&str> {
        text.split('.').collect()
    }
    fn compare(a: &[&str], b: &[&str]) -> Ordering {
        for (x, y) in a.iter().zip(b) {
            let order = match (x.parse::<u64>(), y.parse::<u64>()) {
                (Ok(x), Ok(y)) => x.cmp(&y),
                _ => x.cmp(y),
            };
            if order != Ordering::Equal {
                return order;
            }
        }
        a.len().cmp(&b.len())
    }
    let cut = |version: &str| -> (String, Option<String>) {
        let version = version.trim().trim_start_matches('v');
        let version = version.split('+').next().unwrap_or_default();
        match version.split_once('-') {
            Some((core, pre)) => (core.to_owned(), Some(pre.to_owned())),
            None => (version.to_owned(), None),
        }
    };
    let ((a_core, a_pre), (b_core, b_pre)) = (cut(a), cut(b));
    let order = compare(&parts(&a_core), &parts(&b_core)).then_with(|| match (&a_pre, &b_pre) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(x), Some(y)) => compare(&parts(x), &parts(y)),
    });
    order == Ordering::Greater
}

/// The plugin `name` in the sources, the first that has it, with its source.
pub(crate) fn find(data: &Path, name: &str) -> Result<(String, Offered)> {
    let mut said = Vec::new();
    for source in sources(data)? {
        match catalog(&source) {
            Ok(catalog) => {
                if let Some(found) = catalog.plugins.into_iter().find(|plugin| plugin.name == name) {
                    return Ok((source, found));
                }
            }
            Err(error) => said.push(format!("{source}: {error:#}")),
        }
    }
    let why = if said.is_empty() { String::new() } else { format!(" ({})", said.join("; ")) };
    bail!("no source offers a plugin {name}{why}: 'ut plugin search' lists what they offer")
}

/// The file name a program is kept under: the address's last part, made safe.
fn file_name(url: &str, name: &str) -> String {
    let last = url.rsplit('/').next().unwrap_or_default().split(['?', '#']).next().unwrap_or_default();
    let safe: String = last.chars().filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c)).collect();
    let safe = safe.trim_start_matches('.');
    if safe.is_empty() { format!("unifyterm-{name}{}", std::env::consts::EXE_SUFFIX) } else { safe.to_owned() }
}

/// Downloads `offered`'s program for this system into `plugin-programs/NAME/VERSION/` and checks its
/// sha256. Gives the program; `record` writes down where it came from once the person took it.
pub(crate) fn download(data: &Path, offered: &Offered) -> Result<PathBuf> {
    let here = platform();
    let Some(build) = offered.builds.get(&here) else {
        let built: Vec<&str> = offered.builds.keys().map(String::as_str).collect();
        bail!(
            "{} {} has no build for this system ({here}); it is built for: {}",
            offered.name,
            offered.version,
            if built.is_empty() { "none".to_owned() } else { built.join(", ") }
        );
    };
    if !unifyterm_plugin::manifest::is_name(&offered.name) {
        bail!("the source names a plugin {:?}: {}", offered.name, unifyterm_config::PLUGIN_NAME_RULE);
    }
    let version: String =
        offered.version.chars().filter(|c| c.is_ascii_alphanumeric() || "-_.+".contains(*c)).collect();
    if version.is_empty() || version.starts_with('.') {
        bail!("the source gives {} the version {:?}", offered.name, offered.version);
    }
    let bytes = fetch(&build.url, PROGRAM_MOST)?;
    let got = hex(&sha2::Sha256::digest(&bytes));
    if !got.eq_ignore_ascii_case(build.sha256.trim()) {
        bail!(
            "{} is not what the source says (its sha256 is {got}, the source says {}): not kept",
            build.url,
            build.sha256.trim()
        );
    }
    let folder = data.join(PROGRAMS).join(&offered.name).join(&version);
    std::fs::create_dir_all(&folder).with_context(|| folder.display().to_string())?;
    let program = folder.join(file_name(&build.url, &offered.name));
    // Written whole under another name, then renamed: never a program cut short.
    let part = folder.join(format!(".part-{}", std::process::id()));
    std::fs::write(&part, &bytes).with_context(|| part.display().to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o755))
            .with_context(|| part.display().to_string())?;
    }
    std::fs::rename(&part, &program).with_context(|| program.display().to_string())?;
    Ok(program)
}

/// Writes down what is installed of `name`: once the person took it into the settings.
pub(crate) fn record(data: &Path, name: &str, installed: &Installed) -> Result<()> {
    let record = data.join(PROGRAMS).join(name).join(INSTALLED_FILE);
    std::fs::write(&record, serde_json::to_vec_pretty(installed)?).with_context(|| record.display().to_string())
}

/// What was installed of `name` from a source, if it was.
pub(crate) fn installed(data: &Path, name: &str) -> Option<Installed> {
    let bytes = std::fs::read(data.join(PROGRAMS).join(name).join(INSTALLED_FILE)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Takes away the versions of `name` other than the one `keep` is in.
pub(crate) fn forget_other_versions(data: &Path, name: &str, keep: &Path) {
    let Ok(entries) = std::fs::read_dir(data.join(PROGRAMS).join(name)) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && !keep.starts_with(&path) {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A `file://` address of `path`.
    pub(crate) fn address(path: &Path) -> String {
        let text = path.display().to_string().replace('\\', "/");
        if text.starts_with('/') { format!("file://{text}") } else { format!("file:///{text}") }
    }

    /// A source in `folder` offering `name` at `version`, its program for this system the bytes given.
    pub(crate) fn source_with(folder: &Path, name: &str, version: &str, program: &[u8]) -> String {
        let file = folder.join(format!("{name}-{version}.bin"));
        std::fs::write(&file, program).expect("the program");
        let catalog = serde_json::json!({"format": 1, "plugins": [{
            "name": name, "title": "Pretend", "description": "a pretend plugin", "version": version,
            "needs": ["lark-cli"],
            "builds": {platform(): {"url": address(&file), "sha256": hex(&sha2::Sha256::digest(program))},
                       "other-os": {"url": "https://example.com/x", "sha256": "00"}}
        }]});
        let list = folder.join("plugins.json");
        std::fs::write(&list, serde_json::to_vec(&catalog).expect("written")).expect("the list");
        address(&list)
    }

    #[test]
    fn a_source_is_written_one_way_and_its_list_found_where_it_is() {
        assert_eq!(normal("newdee/ut-plugins"), DEFAULT);
        assert_eq!(normal("https://github.com/newdee/ut-plugins/"), DEFAULT);
        assert_eq!(normal(" https://example.com/plugins.json "), "https://example.com/plugins.json");
        assert_eq!(normal("file:///tmp/plugins.json"), "file:///tmp/plugins.json");
        assert_eq!(list_address(DEFAULT), "https://raw.githubusercontent.com/newdee/ut-plugins/HEAD/plugins.json");
        assert_eq!(list_address("https://example.com/p.json"), "https://example.com/p.json");
        assert!(fetch("ftp://example.com/x", 10).is_err(), "only https and file");
        assert!(format!("{:#}", fetch("http://example.com/x", 10).expect_err("no http")).contains("not an https://"));
        assert_eq!(
            list_address("https://github.com/o/r/tree/main"),
            "https://github.com/o/r/tree/main",
            "no repository"
        );
    }

    #[test]
    fn versions_compare_number_by_number() {
        assert!(later("0.10.0", "0.9.7"));
        assert!(later("1.0", "0.99.99"));
        assert!(later("v0.2.1", "0.2.0"));
        assert!(!later("0.2.0", "0.2.0"));
        assert!(!later("0.1.9", "0.2.0"));
        assert!(later("0.2.0.1", "0.2.0"), "more parts: later");
        assert!(later("0.2.0", "0.2.0-beta"), "the release after its pre-release");
        assert!(!later("0.2.0-beta", "0.2.0"));
        assert!(later("0.2.0-beta.2", "0.2.0-beta.1"));
        assert!(!later("0.2.0+build.9", "0.2.0"), "build metadata is no version");
    }

    #[test]
    fn a_program_is_downloaded_checked_and_kept_by_version() {
        let folder = tempfile::tempdir().expect("a folder");
        let data = folder.path().join("data");
        let source = source_with(folder.path(), "pretend", "0.1.0", b"program one");
        let catalog = catalog(&source).expect("the list");
        let offered = &catalog.plugins[0];
        assert_eq!((offered.needs.as_slice(), offered.builds.len()), (&["lark-cli".to_owned()][..], 2));
        let program = download(&data, offered).expect("downloaded");
        assert_eq!(std::fs::read(&program).expect("kept"), b"program one");
        assert!(program.starts_with(data.join(PROGRAMS).join("pretend").join("0.1.0")), "{}", program.display());
        assert_eq!(installed(&data, "pretend"), None, "written down only once it is taken");
        record(&data, "pretend", &Installed { source, version: "0.1.0".into(), program: program.clone() })
            .expect("written");
        assert_eq!(
            installed(&data, "pretend").map(|kept| (kept.version, kept.program)),
            Some(("0.1.0".into(), program))
        );
        let tampered = Offered {
            builds: offered
                .builds
                .iter()
                .map(|(os, build)| (os.clone(), Build { sha256: "ab".repeat(32), ..build.clone() }))
                .collect(),
            version: "0.1.1".into(),
            ..offered.clone()
        };
        let refused = format!("{:#}", download(&data, &tampered).expect_err("not what it says"));
        assert!(refused.contains("is not what the source says"), "{refused}");
        assert!(
            !data
                .join(PROGRAMS)
                .join("pretend")
                .join("0.1.1")
                .read_dir()
                .is_ok_and(|mut entries| entries.next().is_some()),
            "nothing kept"
        );
        let elsewhere = Offered { builds: BTreeMap::new(), ..offered.clone() };
        assert!(format!("{:#}", download(&data, &elsewhere).expect_err("none")).contains("no build for this system"));
        let badly = Offered { name: "../x".into(), ..offered.clone() };
        assert!(download(&data, &badly).is_err(), "a name that is no plugin's");
    }

    #[test]
    fn sources_are_the_default_until_written_and_a_list_of_another_format_is_refused() {
        let folder = tempfile::tempdir().expect("a folder");
        assert_eq!(sources(folder.path()).expect("none written"), [DEFAULT]);
        keep_sources(folder.path(), &["https://example.com/p.json".to_owned()]).expect("kept");
        assert_eq!(sources(folder.path()).expect("written"), ["https://example.com/p.json"]);
        std::fs::write(folder.path().join(SOURCES_FILE), "{broken").expect("written");
        assert!(
            format!("{:#}", sources(folder.path()).expect_err("said")).contains("mend or delete it"),
            "not the default"
        );
        let list = folder.path().join("plugins.json");
        std::fs::write(&list, r#"{"format": 2, "plugins": []}"#).expect("written");
        assert!(format!("{:#}", catalog(&address(&list)).expect_err("format 2")).contains("update UnifyTerm"));
        std::fs::write(&list, "not json").expect("written");
        assert!(catalog(&address(&list)).is_err());
    }

    #[test]
    fn other_versions_go_and_the_one_kept_stays() {
        let folder = tempfile::tempdir().expect("a folder");
        let data = folder.path();
        for version in ["0.1.0", "0.2.0"] {
            std::fs::create_dir_all(data.join(PROGRAMS).join("p").join(version)).expect("a folder");
        }
        let keep = data.join(PROGRAMS).join("p").join("0.2.0").join("prog");
        forget_other_versions(data, "p", &keep);
        assert!(!data.join(PROGRAMS).join("p").join("0.1.0").exists());
        assert!(data.join(PROGRAMS).join("p").join("0.2.0").exists());
        assert_eq!(file_name("https://x/y/unifyterm-feishu-0.2.0.exe?raw=1", "feishu"), "unifyterm-feishu-0.2.0.exe");
        assert!(file_name("https://x/", "feishu").starts_with("unifyterm-feishu"));
    }
}
