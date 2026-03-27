use std::{env, sync::mpsc, time::Duration};

use anyhow::{Context, Result, anyhow, bail};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use reqwest::Client;
use tokio::time;

use crate::{
    app::{App, UiState},
    github::fetch_app,
    terminal::TerminalGuard,
    ui::draw,
};

const REFRESH_INTERVAL: Duration = Duration::from_secs(30 * 60);
const DRAW_INTERVAL: Duration = Duration::from_millis(250);

enum RefreshMessage {
    App(App),
    Error(String),
}

pub async fn run() -> Result<()> {
    let token = read_github_token()?;

    let client = Client::builder()
        .user_agent("rghgraph")
        .build()
        .context("failed to build HTTP client")?;

    fetch_app(&client, &token)
        .await
        .map_err(|error| initial_fetch_error(&error.to_string()))?;

    let (tx, rx) = mpsc::channel::<RefreshMessage>();

    {
        let tx = tx.clone();
        let client = client.clone();
        let token = token.clone();
        tokio::spawn(async move {
            refresh_loop(client, token, tx).await;
        });
    }

    let mut state = UiState {
        app: App::empty(),
        error: None,
    };

    let mut terminal = TerminalGuard::new()?;
    let mut ticker = time::interval(DRAW_INTERVAL);
    ticker.set_missed_tick_behavior(time::MissedTickBehavior::Skip);

    loop {
        while let Ok(message) = rx.try_recv() {
            match message {
                RefreshMessage::App(app) => {
                    state.app = app;
                    state.error = None;
                }
                RefreshMessage::Error(error) => {
                    state.error = Some(error);
                }
            }
        }

        terminal
            .terminal_mut()
            .draw(|frame| draw(frame, &state))
            .context("failed to draw UI")?;

        ticker.tick().await;

        if event::poll(Duration::from_millis(1)).context("failed to poll terminal events")?
            && let Event::Key(key) = event::read().context("failed to read terminal event")?
            && key.kind == KeyEventKind::Press
            && key.code == KeyCode::Char('c')
            && key.modifiers.contains(KeyModifiers::CONTROL)
        {
            break;
        }
    }

    Ok(())
}

async fn refresh_loop(client: Client, token: String, tx: mpsc::Sender<RefreshMessage>) {
    loop {
        let message = match fetch_app(&client, &token).await {
            Ok(app) => RefreshMessage::App(app),
            Err(error) => RefreshMessage::Error(format!("{error:#}")),
        };

        if tx.send(message).is_err() {
            break;
        }

        time::sleep(REFRESH_INTERVAL).await;
    }
}

fn read_github_token() -> Result<String> {
    let token = env::var("GITHUB_TOKEN")
        .context("GITHUB_TOKEN is not set. Set it to a valid GitHub personal access token.")?;

    if token.trim().is_empty() {
        bail!("GITHUB_TOKEN is empty. Provide a non-empty GitHub personal access token.");
    }

    Ok(token)
}

fn initial_fetch_error(error: &str) -> anyhow::Error {
    let lower = error.to_ascii_lowercase();

    if lower.contains("401")
        || lower.contains("403")
        || lower.contains("bad credentials")
        || lower.contains("requires authentication")
    {
        anyhow!(
            "Failed to authenticate with GitHub.\n\
             The provided GITHUB_TOKEN may be invalid, expired, or missing required access.\n\
             Original error: {error}"
        )
    } else if lower.contains("graphql error") {
        anyhow!(
            "GitHub rejected the initial GraphQL request.\n\
             Check whether GITHUB_TOKEN is valid and has the required permissions.\n\
             Original error: {error}"
        )
    } else {
        anyhow!(
            "Failed to fetch contribution data before starting the TUI.\n\
             This may be caused by an invalid token, missing token permissions, network issues, or a GitHub API problem.\n\
             Original error: {error}"
        )
    }
}
