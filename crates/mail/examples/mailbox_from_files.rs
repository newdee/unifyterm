//! A pretend mailbox on this machine filled from mail files, for the promotional films:
//!
//! ```text
//! cargo run -p unifyterm-mail --example mailbox_from_files -- DIR LOGIN PASSWORD [SLOW_MS]
//! ```
//!
//! Each `DIR/*.eml` is put in at the start, in the order of their names: `sent-*` into the sent
//! folder, `seen-*` read, the others unread. A file put into `DIR/incoming/` later comes as a new
//! mail (and is taken away). The ports go to `DIR/ports.txt` as `IMAP SMTP`. It runs until stopped.
//!
//! With `SLOW_MS` the ports are of a relay that holds back the first answers of each connection by that
//! long, as a server across the internet would: a test of the mailbox then shows its steps one by one.

use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use unifyterm_mail::fake::{Fake, Read};

/// How often `DIR/incoming/` is looked at.
const LOOK_EVERY: Duration = Duration::from_millis(500);
/// How many answers of each connection the relay holds back: a mailbox test's steps.
const SLOW_ANSWERS: usize = 4;
/// The size of a relayed piece.
const PIECE: usize = 16 * 1024;

/// A relay on a port of this machine to `to`, its first answers late by `slow`. Returns its port.
fn relay(to: u16, slow: Duration) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a relay port");
    let port = listener.local_addr().expect("the relay's address").port();
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let Ok(server) = TcpStream::connect(("127.0.0.1", to)) else { continue };
            let (Ok(client_in), Ok(server_in)) = (client.try_clone(), server.try_clone()) else { continue };
            std::thread::spawn(move || copy(client_in, server, Duration::ZERO));
            std::thread::spawn(move || copy(server_in, client, slow));
        }
    });
    port
}

/// Copies `from` into `to` until either closes, the first answers late by `slow`.
fn copy(mut from: TcpStream, mut to: TcpStream, slow: Duration) {
    let mut piece = vec![0u8; PIECE];
    let mut answers = 0;
    while let Ok(read) = from.read(&mut piece) {
        if read == 0 {
            break;
        }
        if answers < SLOW_ANSWERS {
            std::thread::sleep(slow);
            answers += 1;
        }
        if to.write_all(&piece[..read]).is_err() {
            break;
        }
    }
    let _ = to.shutdown(std::net::Shutdown::Both);
}

/// The mail files of a folder, in the order of their names.
fn mails_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "eml"))
        .collect();
    found.sort();
    found
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (dir, login, password, slow) = match args.as_slice() {
        [dir, login, password] => (dir, login, password, None),
        [dir, login, password, slow] => (dir, login, password, slow.parse().ok().map(Duration::from_millis)),
        _ => {
            eprintln!("usage: mailbox_from_files DIR LOGIN PASSWORD [SLOW_MS]");
            std::process::exit(2);
        }
    };
    let dir = PathBuf::from(dir);
    let fake = Fake::start(login, password).expect("the pretend servers");
    for path in mails_in(&dir) {
        let name = path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let raw = std::fs::read(&path).expect("a mail file");
        if name.starts_with("sent-") {
            fake.deliver("Sent Messages", &raw, Read::Seen);
        } else {
            fake.deliver("INBOX", &raw, if name.starts_with("seen-") { Read::Seen } else { Read::Unseen });
        }
    }
    let (imap, smtp) = match slow {
        Some(slow) => (relay(fake.imap_port, slow), relay(fake.smtp_port, slow)),
        None => (fake.imap_port, fake.smtp_port),
    };
    std::fs::write(dir.join("ports.txt"), format!("{imap} {smtp}")).expect("the ports written");
    println!("imap 127.0.0.1:{imap} smtp 127.0.0.1:{smtp} ({login})");
    let incoming = dir.join("incoming");
    loop {
        for path in mails_in(&incoming) {
            if let Ok(raw) = std::fs::read(&path) {
                fake.deliver("INBOX", &raw, Read::Unseen);
                let _ = std::fs::remove_file(&path);
                println!("came: {}", path.display());
            }
        }
        std::thread::sleep(LOOK_EVERY);
    }
}
