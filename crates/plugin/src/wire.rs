//! The lines on the wire: JSON-RPC 2.0, one message a line (as MCP's stdio transport). UnifyTerm
//! asks with [`request`], the plugin answers with [`response`] or [`error_response`]; each side
//! reads a line with [`decode`]. A call's method, what it takes and what it gives are one type
//! ([`Call`]), so a method is never sent with another's parameters.

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::manifest::Manifest;
use crate::types::{
    ActionDone, ActionRunParams, Badge, ChartPoints, EventsList, EventsListParams, FileGetParams, FileGot,
    InitializeParams, ItemsList, ItemsListParams, Log, LogCloseParams, LogEnded, LogLines, LogOpenParams, LogOpened,
    Notify, PeopleSuggestParams, PeopleSuggested, RowDetails, RowGetParams, RowsList, SeriesList, SeriesListParams,
    SourceAddParams, SourceAdded, SourceDeclineParams, SourceDone, SourceProposeParams, SourceProposed,
    SourceRemoveParams, SourceUpdateParams, SourcesList, SourcesListParams, SpansList, SpansListParams, StatsGetParams,
    StatsList, Status, Thread, ThreadGetParams, ToolCallParams, ToolDone, ViewChanged,
};

/// The longest line read: a plugin that sends more is not believed (and memory not spent on it).
pub const LINE_MOST: usize = 8 * 1024 * 1024;

/// JSON-RPC's codes for a request the other side cannot take.
pub const PARSE_ERROR: i64 = -32700;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;

/// A method UnifyTerm calls on a plugin: its name, what it takes, what it gives.
pub trait Call {
    const METHOD: &'static str;
    type Params: Serialize + DeserializeOwned;
    type Answer: Serialize + DeserializeOwned;
}

/// The handshake: UnifyTerm says who it is, the plugin what it offers.
#[derive(Debug)]
pub struct Initialize;
impl Call for Initialize {
    const METHOD: &'static str = "initialize";
    type Params = InitializeParams;
    type Answer = Manifest;
}

#[derive(Debug)]
pub struct ListItems;
impl Call for ListItems {
    const METHOD: &'static str = "items/list";
    type Params = ItemsListParams;
    type Answer = ItemsList;
}

#[derive(Debug)]
pub struct GetThread;
impl Call for GetThread {
    const METHOD: &'static str = "thread/get";
    type Params = ThreadGetParams;
    type Answer = Thread;
}

#[derive(Debug)]
pub struct GetFile;
impl Call for GetFile {
    const METHOD: &'static str = "file/get";
    type Params = FileGetParams;
    type Answer = FileGot;
}

#[derive(Debug)]
pub struct RunAction;
impl Call for RunAction {
    const METHOD: &'static str = "action/run";
    type Params = ActionRunParams;
    type Answer = ActionDone;
}

/// An agenda view's events between two times.
#[derive(Debug)]
pub struct ListEvents;
impl Call for ListEvents {
    const METHOD: &'static str = "events/list";
    type Params = EventsListParams;
    type Answer = EventsList;
}

/// The people whose name or address has what is typed in a `people` field.
#[derive(Debug)]
pub struct SuggestPeople;
impl Call for SuggestPeople {
    const METHOD: &'static str = "people/suggest";
    type Params = PeopleSuggestParams;
    type Answer = PeopleSuggested;
}

/// A page of a table's rows (as `items/list` takes it).
#[derive(Debug)]
pub struct ListRows;
impl Call for ListRows {
    const METHOD: &'static str = "rows/list";
    type Params = ItemsListParams;
    type Answer = RowsList;
}

/// One row of a table, shown beside it.
#[derive(Debug)]
pub struct GetRow;
impl Call for GetRow {
    const METHOD: &'static str = "row/get";
    type Params = RowGetParams;
    type Answer = RowDetails;
}

/// A sources view's entries (0.21).
#[derive(Debug)]
pub struct ListSources;
impl Call for ListSources {
    const METHOD: &'static str = "sources/list";
    type Params = SourcesListParams;
    type Answer = SourcesList;
}

/// An entry the person added; refused with the reason the form shows.
#[derive(Debug)]
pub struct AddSource;
impl Call for AddSource {
    const METHOD: &'static str = "sources/add";
    type Params = SourceAddParams;
    type Answer = SourceAdded;
}

/// An entry the person changed.
#[derive(Debug)]
pub struct UpdateSource;
impl Call for UpdateSource {
    const METHOD: &'static str = "sources/update";
    type Params = SourceUpdateParams;
    type Answer = SourceDone;
}

/// An entry an agent proposes (0.22).
#[derive(Debug)]
pub struct ProposeSource;
impl Call for ProposeSource {
    const METHOD: &'static str = "sources/propose";
    type Params = SourceProposeParams;
    type Answer = SourceProposed;
}

/// A proposal the person did not take.
#[derive(Debug)]
pub struct DeclineSource;
impl Call for DeclineSource {
    const METHOD: &'static str = "sources/decline";
    type Params = SourceDeclineParams;
    type Answer = SourceDone;
}

/// An entry the person removed.
#[derive(Debug)]
pub struct RemoveSource;
impl Call for RemoveSource {
    const METHOD: &'static str = "sources/remove";
    type Params = SourceRemoveParams;
    type Answer = SourceDone;
}
/// A log view's stream begins; its lines come as `log/lines`.
#[derive(Debug)]
pub struct OpenLog;
impl Call for OpenLog {
    const METHOD: &'static str = "log/open";
    type Params = LogOpenParams;
    type Answer = LogOpened;
}

/// A chart's series.
#[derive(Debug)]
pub struct ListSeries;
impl Call for ListSeries {
    const METHOD: &'static str = "series/list";
    type Params = SeriesListParams;
    type Answer = SeriesList;
}

/// The line of numbers over a view (0.25).
#[derive(Debug)]
pub struct GetStats;
impl Call for GetStats {
    const METHOD: &'static str = "stats/get";
    type Params = StatsGetParams;
    type Answer = StatsList;
}

/// A timeline's rows (0.26).
#[derive(Debug)]
pub struct ListSpans;
impl Call for ListSpans {
    const METHOD: &'static str = "spans/list";
    type Params = SpansListParams;
    type Answer = SpansList;
}

/// The stream is no longer shown: the plugin stops reading it.
#[derive(Debug)]
pub struct CloseLog;
impl Call for CloseLog {
    const METHOD: &'static str = "log/close";
    type Params = LogCloseParams;
    type Answer = serde_json::Value;
}

/// An agent calls one of the plugin's tools (one that reads or drafts), through `ut mcp`.
#[derive(Debug)]
pub struct CallTool;
impl Call for CallTool {
    const METHOD: &'static str = "tool/call";
    type Params = ToolCallParams;
    type Answer = ToolDone;
}

/// The window is closing: the plugin ends after answering.
#[derive(Debug)]
pub struct Shutdown;
impl Call for Shutdown {
    const METHOD: &'static str = "shutdown";
    type Params = ();
    type Answer = ();
}

/// An error a side answers with.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, schemars::JsonSchema)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

/// A line read, as what it is.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    /// The other side asks; `id` goes back in the answer as it came.
    Request { id: Value, method: String, params: Value },
    /// The other side says something and wants no answer.
    Notification { method: String, params: Value },
    /// An answer to a request of ours (whose ids are numbers).
    Response { id: u64, outcome: std::result::Result<Value, RpcError> },
}

/// What a plugin says without being asked.
#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    Badge(Badge),
    Notify(Notify),
    ViewChanged(ViewChanged),
    Status(Status),
    Log(Log),
    /// Lines of an open log stream.
    LogLines(LogLines),
    /// A log stream ended.
    LogEnded(LogEnded),
    /// New points of a chart's series.
    ChartPoints(ChartPoints),
    /// What it offers changed while it runs (a calendar added, and its filter): the whole of it,
    /// as `initialize` answered. As read, then as checked once the client took it in.
    ManifestChanged(Box<Manifest>),
    /// A notification this version does not know: passed over.
    Unknown(String),
}

impl Notice {
    /// The notice a notification is.
    pub fn parse(method: &str, params: Value) -> Result<Self> {
        let read = |what: &str| format!("the plugin's {what}");
        Ok(match method {
            "badge" => Self::Badge(serde_json::from_value(params).with_context(|| read("badge"))?),
            "notify" => Self::Notify(serde_json::from_value(params).with_context(|| read("notify"))?),
            "view/changed" => Self::ViewChanged(serde_json::from_value(params).with_context(|| read("view/changed"))?),
            "status" => Self::Status(serde_json::from_value(params).with_context(|| read("status"))?),
            "host/log" => Self::Log(serde_json::from_value(params).with_context(|| read("host/log"))?),
            "log/lines" => Self::LogLines(serde_json::from_value(params).with_context(|| read("log/lines"))?),
            "log/ended" => Self::LogEnded(serde_json::from_value(params).with_context(|| read("log/ended"))?),
            "chart/points" => Self::ChartPoints(serde_json::from_value(params).with_context(|| read("chart/points"))?),
            "manifest/changed" => Self::ManifestChanged(Box::new(
                serde_json::from_value(params).with_context(|| read("manifest/changed"))?,
            )),
            other => Self::Unknown(other.to_owned()),
        })
    }

    /// The method and parameters of this notice, as a plugin sends it.
    pub fn line(&self) -> Result<String> {
        match self {
            Self::Badge(badge) => notification("badge", badge),
            Self::Notify(notify) => notification("notify", notify),
            Self::ViewChanged(changed) => notification("view/changed", changed),
            Self::Status(status) => notification("status", status),
            Self::Log(log) => notification("host/log", log),
            Self::LogLines(lines) => notification("log/lines", lines),
            Self::LogEnded(ended) => notification("log/ended", ended),
            Self::ChartPoints(points) => notification("chart/points", points),
            Self::ManifestChanged(manifest) => notification("manifest/changed", manifest),
            Self::Unknown(method) => bail!("no notification of the method {method:?} to send"),
        }
    }
}

/// A line read by [`lines`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// Its text, its line break taken off; bytes that are not UTF-8 read as U+FFFD.
    Text(String),
    /// More than [`LINE_MOST`] bytes: not kept, the rest of it passed over.
    TooLong,
}

/// The lines of `reader`, one message each, until it ends or cannot be read. A line that is not
/// UTF-8, or too long, is one line: what comes after it is still read.
pub fn lines(mut reader: impl std::io::BufRead) -> impl Iterator<Item = Line> {
    use std::io::{BufRead as _, Read as _};
    let limit = u64::try_from(LINE_MOST).unwrap_or(u64::MAX) + 1;
    std::iter::from_fn(move || {
        let mut line = Vec::new();
        match (&mut reader).take(limit).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return None,
            Ok(_) => {}
        }
        if line.len() > LINE_MOST && line.last() != Some(&b'\n') {
            let _ = reader.skip_until(b'\n');
            return Some(Line::TooLong);
        }
        let text = String::from_utf8_lossy(&line);
        Some(Line::Text(text.trim_end_matches(['\r', '\n']).to_owned()))
    })
}

/// The line asking `C` with `params`, numbered `id`.
pub fn request<C: Call>(id: u64, params: &C::Params) -> Result<String> {
    line(&serde_json::json!({"jsonrpc": "2.0", "id": id, "method": C::METHOD, "params": params}))
}

/// The line of a notification.
pub fn notification(method: &str, params: &impl Serialize) -> Result<String> {
    line(&serde_json::json!({"jsonrpc": "2.0", "method": method, "params": params}))
}

/// The line answering the request `id` with `result`.
pub fn response(id: &Value, result: &impl Serialize) -> Result<String> {
    line(&serde_json::json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

/// The line answering the request `id` with an error.
pub fn error_response(id: &Value, code: i64, message: &str) -> Result<String> {
    line(&serde_json::json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}))
}

/// What a call's answer says, read as `C` gives it.
pub fn answer<C: Call>(result: Value) -> Result<C::Answer> {
    serde_json::from_value(result).with_context(|| format!("the plugin's answer to {}", C::METHOD))
}

/// One message, compact: JSON writes a line break inside a string as `\n`, so it is one line.
fn line(message: &Value) -> Result<String> {
    serde_json::to_string(message).context("a message to the plugin")
}

/// The message on a line (its line break taken off).
pub fn decode(line: &str) -> Result<Incoming> {
    if line.len() > LINE_MOST {
        bail!("a line of {} bytes: more than the {LINE_MOST} read", line.len());
    }
    let mut message: serde_json::Map<String, Value> = serde_json::from_str(line.trim_end_matches(['\r', '\n']))
        .with_context(|| format!("not a JSON message: {}", excerpt(line)))?;
    if message.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        bail!("not JSON-RPC 2.0: {}", excerpt(line));
    }
    let id = message.remove("id");
    let method = message.remove("method");
    let params = message.remove("params").unwrap_or(Value::Null);
    match (id, method) {
        (Some(id), Some(Value::String(method))) => Ok(Incoming::Request { id, method, params }),
        (None, Some(Value::String(method))) => Ok(Incoming::Notification { method, params }),
        (Some(id), None) => {
            let id = id.as_u64().with_context(|| format!("an answer to no request of ours: {}", excerpt(line)))?;
            let outcome = match (message.remove("result"), message.remove("error")) {
                (Some(result), None) => Ok(result),
                (None, Some(error)) => Err(serde_json::from_value(error).context("the answer's error")?),
                _ => bail!("an answer with both a result and an error, or neither: {}", excerpt(line)),
            };
            Ok(Incoming::Response { id, outcome })
        }
        _ => bail!("neither a request, a notification nor an answer: {}", excerpt(line)),
    }
}

/// The start of a line, for a message that says what was wrong with it.
fn excerpt(line: &str) -> String {
    const SHOWN: usize = 120;
    let start: String = line.chars().take(SHOWN).collect();
    if start.len() < line.len() { format!("{start}…") } else { start }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Tone;

    #[test]
    fn a_request_is_one_line_and_its_answer_reads_back_as_the_call_gives_it() {
        let params = ThreadGetParams { view: "chats".into(), id: "two\nlines".into() };
        let asked = request::<GetThread>(7, &params).expect("written");
        assert!(!asked.contains('\n'), "one line, a line break in a string notwithstanding");
        let Incoming::Request { id, method, params: read } = decode(&asked).expect("read") else { panic!("a request") };
        assert_eq!((id.as_u64(), method.as_str()), (Some(7), "thread/get"));
        assert_eq!(serde_json::from_value::<ThreadGetParams>(read).expect("its params"), params);

        let thread = Thread { id: "c1".into(), title: "Lin".into(), ..Thread::default() };
        let answered = response(&id, &thread).expect("written");
        let Incoming::Response { id: 7, outcome: Ok(result) } = decode(&answered).expect("read") else {
            panic!("an answer to 7: {answered}")
        };
        assert_eq!(answer::<GetThread>(result).expect("a thread"), thread);
        let ended = decode(&response(&Value::from(8), &()).expect("written")).expect("read");
        assert_eq!(ended, Incoming::Response { id: 8, outcome: Ok(Value::Null) }, "shutdown's answer is null");
    }

    #[test]
    fn an_error_answer_and_the_notices_read_as_what_they_are() {
        let refused = error_response(&Value::from(3), METHOD_NOT_FOUND, "no such method").expect("written");
        let Incoming::Response { id: 3, outcome: Err(error) } = decode(&refused).expect("read") else {
            panic!("an error answer")
        };
        assert_eq!(error.code, METHOD_NOT_FOUND);
        let notices = [
            Notice::Badge(Badge { view: "chats".into(), count: 3 }),
            Notice::Notify(Notify {
                view: "chats".into(),
                item: Some("c1".into()),
                title: "Lin".into(),
                body: "hi".into(),
            }),
            Notice::ViewChanged(ViewChanged { view: "chats".into(), items: Some(vec!["c1".into()]) }),
            Notice::Status(Status { text: "synced".into(), tone: Tone::Waiting }),
            Notice::Log(Log { text: "started".into() }),
            Notice::LogLines(crate::types::LogLines {
                stream: "s1".into(),
                lines: vec![crate::types::LogLine {
                    time: 5,
                    text: "GET / 200".into(),
                    level: Some(crate::types::Level::Info),
                    source: Some("api-1".into()),
                }],
            }),
            Notice::LogEnded(crate::types::LogEnded { stream: "s1".into(), why: "exit 137".into() }),
            Notice::ChartPoints(crate::types::ChartPoints {
                view: "cpu".into(),
                series: vec![crate::types::SeriesPoints { id: "a".into(), points: vec![[1., 0.5]] }],
            }),
            Notice::ManifestChanged(Box::new(Manifest {
                protocol: 1,
                name: "ics".into(),
                title: "Calendars".into(),
                version: "0.1.0".into(),
                ..Manifest::default()
            })),
        ];
        for notice in notices {
            let Incoming::Notification { method, params } = decode(&notice.line().expect("written")).expect("read")
            else {
                panic!("a notification")
            };
            assert_eq!(Notice::parse(&method, params).expect("parsed"), notice);
        }
        assert_eq!(
            Notice::parse("later/thing", Value::Null).expect("passed over"),
            Notice::Unknown("later/thing".into())
        );
        assert!(Notice::parse("badge", serde_json::json!({"view": "chats"})).is_err(), "a badge without its count");
    }

    #[test]
    fn a_line_that_is_not_a_message_is_an_error_and_says_so() {
        for (line, says) in [
            ("{not json", "not a JSON message"),
            (r#"{"id":1,"result":null}"#, "not JSON-RPC 2.0"),
            (r#"{"jsonrpc":"1.0","id":1,"result":null}"#, "not JSON-RPC 2.0"),
            (r#"{"jsonrpc":"2.0","id":1}"#, "neither"),
            (r#"{"jsonrpc":"2.0","id":1,"result":1,"error":{"code":1,"message":"x"}}"#, "both"),
            (r#"{"jsonrpc":"2.0","id":"x","result":1}"#, "no request of ours"),
            (r#"{"jsonrpc":"2.0"}"#, "neither"),
            ("[1,2]", "not a JSON message"),
        ] {
            let error = format!("{:#}", decode(line).expect_err(line));
            assert!(error.contains(says), "{line}: {error}");
        }
        let long =
            format!(r#"{{"jsonrpc":"2.0","method":"host/log","params":{{"text":"{}"}}}}"#, "x".repeat(LINE_MOST));
        assert!(format!("{:#}", decode(&long).expect_err("too long")).contains("more than"));
        let crlf = format!("{}\r\n", notification("host/log", &Log { text: "x".into() }).expect("written"));
        assert!(decode(&crlf).is_ok(), "a line ended by CR LF (a Windows program) reads");
    }
    #[test]
    fn a_line_that_is_not_utf_8_or_too_long_is_one_line_and_the_rest_is_read() {
        let mut bytes = b"one\r\n\xff\xfe\n\n".to_vec();
        bytes.extend(std::iter::repeat_n(b'x', LINE_MOST + 5));
        bytes.extend(b"\nlast");
        let read: Vec<Line> = lines(bytes.as_slice()).collect();
        let text = |words: &str| Line::Text(words.to_owned());
        assert_eq!(read, [text("one"), text("\u{fffd}\u{fffd}"), text(""), Line::TooLong, text("last")]);
        let exact: Vec<u8> = std::iter::repeat_n(b'y', LINE_MOST).chain(*b"\n").collect();
        assert_eq!(lines(exact.as_slice()).count(), 1, "a line of the most bytes is read");
        assert!(matches!(lines(exact.as_slice()).next(), Some(Line::Text(text)) if text.len() == LINE_MOST));
    }
}
