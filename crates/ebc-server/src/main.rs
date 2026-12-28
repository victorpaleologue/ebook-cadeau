//! `ebc-server`: serves the eBook Cadeau web service, configured from the environment
//! (`docs/api.md` §6), and the operator's few commands.

use std::process::ExitCode;
use std::sync::Arc;

use ebc_server::audit;
use ebc_server::operator::{self, Command};
use ebc_server::store::{read_event_log, read_snapshot};
use ebc_server::{AppState, Config, FileStore, ServerError, Store, StoreError, serve};

const USAGE: &str = "\
ebc-server                  serve (configuration: docs/api.md §6)
ebc-server genkey           print a new secret, for EBC_CODE_SECRET or a partner
ebc-server genkey ed25519   print a new Ed25519 key pair for a partner's requests
ebc-server init             make EBC_DATA_DIR the data directory of a new, empty service
ebc-server check            open the data without serving, say what is in them and what would
                            prevent the start (for a restored copy, or before an update)
ebc-server accept-gap       declare a stop of more than a day normal (see README, Backup and restore)
ebc-server verify-log       check the chain of the event log
ebc-server verify-log <seq> <hash>   … and that it still leads to a head noted earlier
ebc-server log-for <partner>         print the log as this partner may see it

While the service runs, as its own account (README, Operator commands):
ebc-server notices                   print the notices received, as JSON lines
ebc-server remove-notice <n_…>       delete a notice
ebc-server suspend <g_…>             suspend one gift; its partner cannot lift it
ebc-server resume <g_…>              lift that
ebc-server withdraw-cover <isbn|g_…> delete and refuse a cover: of an ISBN, or of one gift
ebc-server restore-cover <isbn>      accept covers of the ISBN again
ebc-server extract <partner> <isbn>  print a store's gifts of one publisher (first digits of
                                     its ISBNs) as CSV, without the store's order references
";

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt().with_writer(std::io::stderr).init();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let outcome = match words.as_slice() {
        [] | ["serve"] => run().await,
        ["genkey"] => ebc_server::config::generate_secret().map(|secret| print(secret.expose())),
        ["genkey", "ed25519"] => ebc_server::config::generate_signing_key().map(|key| {
            print(&format!(
                "private (stays with the partner): {}\npublic  (public_key in EBC_PARTNERS): {}",
                key.expose(),
                key.public_key().to_text()
            ));
        }),
        ["init"] => init(),
        ["check"] => check(),
        ["accept-gap"] => open().and_then(|state| state.accept_gap()),
        ["notices"] => notices(),
        ["remove-notice", notice] => order(Command::RemoveNotice { notice: (*notice).to_owned() }),
        ["suspend", gift] => order(Command::Suspend { gift: (*gift).to_owned() }),
        ["resume", gift] => order(Command::Resume { gift: (*gift).to_owned() }),
        ["withdraw-cover", what] => order(Command::WithdrawCover { what: (*what).to_owned() }),
        ["extract", partner, isbn] => {
            order(Command::Extract { partner: (*partner).to_owned(), isbn: (*isbn).to_owned() })
        }
        ["restore-cover", isbn] => order(Command::RestoreCover { isbn: (*isbn).to_owned() }),
        ["verify-log"] => verify_log(None),
        ["verify-log", seq, hash] => match seq.parse() {
            Ok(seq) => verify_log(Some((seq, hash))),
            Err(_) => Err(ServerError::Config("the line number is a number".to_owned())),
        },
        ["log-for", partner] => {
            log_lines().map(|lines| print(&audit::extract_for(partner, &lines)))
        }
        _ => {
            print(USAGE);
            return ExitCode::FAILURE;
        }
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "ebc-server stopped");
            ExitCode::FAILURE
        }
    }
}

/// Command output (the log goes to the standard error).
#[allow(clippy::print_stdout)]
fn print(text: &str) {
    println!("{}", text.trim_end());
}

fn storage(error: StoreError) -> ServerError {
    ServerError::Storage(error.to_string())
}

/// Opens the configured service without serving it.
fn open() -> Result<AppState, ServerError> {
    let config = Config::from_env()?;
    for warning in config.warnings() {
        tracing::warn!("{warning}");
    }
    let store = if config.dev_mode {
        FileStore::open(&config.data_dir)
    } else {
        FileStore::open_existing(&config.data_dir)
    };
    AppState::new(config, Arc::new(store.map_err(storage)?))
}

/// Opens the data as a start would — a restored `db.json` is brought up to date with the
/// event log next to it — and describes them, without a request to anybody.
fn check() -> Result<(), ServerError> {
    let state = open()?;
    let now = state.now();
    let (counts, notices, head) = state.db.view(|db| {
        let mut counts = std::collections::BTreeMap::<String, u32>::new();
        for gift in db.gifts.values() {
            *counts.entry(gift.status_at(now).to_string()).or_default() += 1;
        }
        (counts, db.notices.len(), db.audit_head.clone())
    });
    let counts: Vec<String> = counts.iter().map(|(status, n)| format!("{n} {status}")).collect();
    print(&format!(
        "gifts: {}\nnotices: {notices}\nevent log: line {}, {}",
        if counts.is_empty() { "none".to_owned() } else { counts.join(", ") },
        head.seq,
        head.hash
    ));
    state.check_before_serving()?;
    print("the service would start");
    Ok(())
}

/// `EBC_DATA_DIR` alone, for commands that need no secret.
fn data_dir() -> std::path::PathBuf {
    std::env::var_os("EBC_DATA_DIR").map_or_else(|| "./var".into(), Into::into)
}

fn init() -> Result<(), ServerError> {
    let dir = data_dir();
    let store = FileStore::open(&dir).map_err(storage)?;
    let existing = store.load().map_err(storage)?;
    store.save(&existing).map_err(storage)?;
    print(&format!("{} is ready", dir.display()));
    Ok(())
}

fn notices() -> Result<(), ServerError> {
    let db = read_snapshot(&data_dir()).map_err(storage)?;
    for notice in db.notices.values() {
        print(&serde_json::to_string(notice).unwrap_or_default());
    }
    Ok(())
}

/// Gives an order to the running service.
fn order(command: Command) -> Result<(), ServerError> {
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let name = format!("{at:020}-{}", std::process::id());
    operator::give(&data_dir(), &name, &command).map(|message| print(&message))
}

fn log_lines() -> Result<Vec<audit::AuditLine>, ServerError> {
    let text = read_event_log(&data_dir()).map_err(storage)?;
    audit::verify(&text).map_err(|e| ServerError::Storage(e.to_string()))
}

fn verify_log(noted: Option<(u64, &str)>) -> Result<(), ServerError> {
    let lines = log_lines()?;
    let head = lines.last().map_or(audit::GENESIS, |line| line.hash.as_str());
    print(&format!("{} lines, chain intact; head {head}", lines.len()));
    for (first, last) in audit::gaps(&lines) {
        print(&format!(
            "lines {first} to {last} are not here: deleted at the end of their retention, or \
             taken away"
        ));
    }
    let Some((seq, hash)) = noted else { return Ok(()) };
    match lines.iter().find(|line| line.seq == seq) {
        Some(line) if line.hash == hash => {
            print(&format!("line {seq} is the one noted"));
            Ok(())
        }
        Some(_) => Err(ServerError::Storage(format!("line {seq} is NOT the one noted"))),
        None => Err(ServerError::Storage(format!("line {seq} is not in the log"))),
    }
}

async fn run() -> Result<(), ServerError> {
    let state = open()?;
    if !state.config.dev_mode {
        state.check_before_serving()?;
    }
    state.resume_webhooks();

    let bind = state.config.bind.clone();
    let listener = tokio::net::TcpListener::bind(&bind).await?;
    tracing::info!(%bind, public_url = %state.config.public_url, "ebc-server is listening");
    // Header, request and body time-outs, the connection cap and the maintenance come with
    // `ebc_server::serve`.
    serve(listener, state, stop_signal()).await?;
    Ok(())
}

/// Resolves on Ctrl-C, or on the `SIGTERM` that service managers and containers send.
async fn stop_signal() {
    let interrupt = async {
        // Without a signal handler the server simply runs until it is killed.
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = interrupt => {}
        () = terminate => {}
    }
}
