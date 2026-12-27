//! `ebc-shelf`: reads the configuration from the environment (see the crate's README),
//! opens the data directory, serves the shelf and runs the periodic work.
//!
//! `ebc-shelf genkey` prints fresh keys and does nothing else.

use std::io::Write as _;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ebc_partner::{Secret, SecretPolicy, SigningKey};
use ebc_shelf::{
    AppState, Clock as _, Config, Entropy as _, FileStore, Mode, OsEntropy, ShelfError,
    SystemClock, mail, serve,
};

/// Between two rounds of retention and retries.
const UPKEEP: Duration = Duration::from_secs(300);
/// A system clock that moves this much more than real time is not believed.
const CLOCK_TOLERANCE_SECS: i64 = 3_600;

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt().with_writer(std::io::stderr).init();
    let result = match std::env::args().nth(1).as_deref() {
        None => run().await,
        Some("genkey") => genkey(),
        Some(other) => Err(ShelfError::Config(format!(
            "unknown command {other:?}; without one, the shelf starts; `genkey` prints keys"
        ))),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "ebc-shelf stopped");
            ExitCode::FAILURE
        }
    }
}

fn random() -> Result<[u8; 32], ShelfError> {
    let mut bytes = [0u8; 32];
    OsEntropy.fill(&mut bytes).map_err(|e| ShelfError::Config(e.to_string()))?;
    Ok(bytes)
}

fn genkey() -> Result<(), ShelfError> {
    let (own, shared) = (Secret::generate(&random()?), Secret::generate(&random()?));
    let signing =
        SigningKey::generate(&random()?).map_err(|e| ShelfError::Config(e.to_string()))?;
    let mut out = std::io::stdout().lock();
    writeln!(out, "# Keep these out of any repository. Each line is a different key.")?;
    writeln!(out, "EBC_SHELF_SECRET={}", own.expose())?;
    writeln!(out, "# shared with the core: `secret` of the shelf's entry in EBC_PARTNERS")?;
    writeln!(out, "EBC_SHELF_PARTNER_SECRET={}", shared.expose())?;
    writeln!(out, "# optional; at the core, `public_key` of the same entry is")?;
    writeln!(out, "# {}", signing.public_key().to_text())?;
    writeln!(out, "EBC_SHELF_PARTNER_SIGNING_KEY={}", signing.expose())?;
    Ok(())
}

/// The secret of a development shelf: generated once in the data directory.
fn development_secret(store: &FileStore) -> Result<String, ShelfError> {
    let path = store.dir().join("shelf-secret");
    if let Ok(existing) = std::fs::read_to_string(&path)
        && Secret::parse(existing.trim(), SecretPolicy::Development).is_ok()
    {
        return Ok(existing.trim().to_owned());
    }
    let secret = Secret::generate(&random()?);
    store.write_secret(&path, secret.expose()).map_err(|e| ShelfError::Storage(e.to_string()))?;
    tracing::warn!("EBC_SHELF_SECRET unset: generated one in the data directory (development)");
    Ok(secret.expose().to_owned())
}

/// What an operator should hear at every start.
fn warnings(config: &Config) {
    if config.dev_mode {
        tracing::warn!("EBC_SHELF_DEV_MODE=1: plain http and weak secrets are accepted");
    }
    match &config.smtp_url {
        None => tracing::warn!("EBC_SMTP_URL unset: nobody can sign in or be told a decision"),
        Some(url) if mail::is_clear_text(url) => tracing::warn!(
            "EBC_SMTP_URL is not encrypted: sign-in and decision links cross the network in clear"
        ),
        Some(_) => {}
    }
    if config.contact_email.is_none() {
        tracing::warn!("EBC_SHELF_CONTACT_EMAIL unset: the DSA point of contact is missing");
    }
    if config.is_https() && !config.trust_proxy {
        tracing::warn!(
            "the public URL is https, so a proxy is in front, but EBC_SHELF_TRUST_PROXY is not 1: \
             clients cannot be told apart"
        );
    }
    if config.mode == Mode::Multi {
        tracing::warn!(
            "multi mode: you host other people's files; uploads and notices need a person every day"
        );
    }
}

/// Runs the periodic work while the shelf lives. If the system clock jumps, retention
/// would erase data for good: it waits until the clock agrees again, or a restart.
async fn upkeep(state: AppState) {
    let (started, wall) = (Instant::now(), SystemClock.now_unix());
    loop {
        let elapsed = i64::try_from(started.elapsed().as_secs()).unwrap_or(i64::MAX);
        let drift = SystemClock.now_unix().saturating_sub(wall).saturating_sub(elapsed);
        if drift.abs() > CLOCK_TOLERANCE_SECS {
            tracing::error!(
                drift,
                "the system clock jumped: retention and retries are paused; check the clock, \
                 then restart"
            );
        } else {
            state.maintain().await;
        }
        tokio::time::sleep(UPKEEP).await;
    }
}

/// Ctrl-C, or the `SIGTERM` that `systemd` and containers send.
async fn stop_signal() {
    let interrupt = async {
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
    tracing::info!("stopping");
}

async fn run() -> Result<(), ShelfError> {
    let mut config = Config::from_env().map_err(|e| ShelfError::Config(e.to_string()))?;
    let store =
        FileStore::open(&config.data_dir).map_err(|e| ShelfError::Storage(e.to_string()))?;
    let init = std::env::var("EBC_SHELF_INIT").is_ok_and(|v| v.trim() == "1");
    if store.is_new() && !config.dev_mode && !init {
        return Err(ShelfError::Storage(format!(
            "{} holds no shelf. If this is the first start, set EBC_SHELF_INIT=1 once; \
             otherwise the path is wrong or a disk is not mounted, and starting empty would \
             refuse every card",
            store.dir().display()
        )));
    }
    if config.secret.is_empty() {
        config.secret = development_secret(&store)?;
    }
    warnings(&config);
    let bind = config.bind.clone();
    let public_url = config.public_url.clone();
    let mode = config.mode;
    let state = AppState::builder(config).store(Arc::new(store)).build()?;
    tokio::spawn(upkeep(state.clone()));

    let listener = tokio::net::TcpListener::bind(&bind).await?;
    tracing::info!(%bind, %public_url, mode = mode.as_str(), "ebc-shelf is listening");
    serve(listener, state, stop_signal()).await?;
    Ok(())
}
