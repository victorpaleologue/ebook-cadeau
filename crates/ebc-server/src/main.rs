//! `ebc-server`: serves the eBook Cadeau web service, configured from the environment
//! (`docs/api.md` §6), and the operator's few commands.

use std::process::ExitCode;
use std::sync::Arc;

use ebc_server::audit;
use ebc_server::store::read_snapshot;
use ebc_server::{AppState, Config, FileStore, ServerError, Store, StoreError, serve};

const USAGE: &str = "\
ebc-server                  serve (configuration: docs/api.md §6)
ebc-server genkey           print a new secret, for EBC_CODE_SECRET or a partner
ebc-server genkey ed25519   print a new Ed25519 key pair for a partner's requests
ebc-server init             make EBC_DATA_DIR the data directory of a new, empty service
ebc-server accept-gap       declare a stop of more than a day normal (see README, Backup and restore)
ebc-server notices          print the notices received, as JSON lines
ebc-server verify-log       check the chain of the event log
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
        ["accept-gap"] => open().and_then(|state| state.accept_gap()),
        ["notices"] => notices(),
        ["verify-log"] => verify_log(),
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

fn verify_log() -> Result<(), ServerError> {
    let path = data_dir().join("audit.log");
    let text = std::fs::read_to_string(&path)?;
    let lines = audit::verify(&text).map_err(|e| ServerError::Storage(e.to_string()))?;
    let head = lines.last().map_or(audit::GENESIS, |line| line.hash.as_str());
    print(&format!("{} lines, intact; head {head}", lines.len()));
    Ok(())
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
