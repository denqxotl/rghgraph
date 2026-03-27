use std::{
    cmp, env,
    io::{self, Stdout},
    sync::mpsc,
    time::Duration,
};

use anyhow::{Context, Result, bail};
use chrono::Local;
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Terminal,
    backend::CrosstermBackend,
    layout::{Alignment, Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use reqwest::Client;
use serde::Deserialize;
use serde_json::json;
use tokio::time;

const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const GRAPHQL_URL: &str = "https://api.github.com/graphql";
const REFRESH_INTERVAL: Duration = Duration::from_secs(30 * 60);
const DRAW_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Debug, Deserialize)]
struct GraphQlResponse {
    data: Option<GraphQlData>,
    errors: Option<Vec<GraphQlError>>,
}

#[derive(Debug, Deserialize)]
struct GraphQlError {
    message: String,
}

#[derive(Debug, Deserialize)]
struct GraphQlData {
    viewer: Viewer,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Viewer {
    login: String,
    contributions_collection: ContributionsCollection,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ContributionsCollection {
    contribution_calendar: ContributionCalendar,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ContributionCalendar {
    colors: Vec<String>,
    weeks: Vec<Week>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Week {
    contribution_days: Vec<ContributionDay>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ContributionDay {
    contribution_count: u32,
    weekday: u8,
    color: String,
}

#[derive(Clone, Copy, Debug)]
struct Cell {
    count: u32,
    color: Color,
}

#[derive(Clone, Debug)]
struct App {
    username: String,
    rows: Vec<Vec<Cell>>,
}

#[derive(Debug)]
struct UiState {
    app: App,
    error: Option<String>,
}

struct TerminalGuard {
    terminal: Terminal<CrosstermBackend<Stdout>>,
}

impl TerminalGuard {
    fn new() -> Result<Self> {
        enable_raw_mode().context("failed to enable raw mode")?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen).context("failed to enter alternate screen")?;
        let backend = CrosstermBackend::new(stdout);
        let terminal = Terminal::new(backend).context("failed to create terminal")?;
        Ok(Self { terminal })
    }

    fn terminal_mut(&mut self) -> &mut Terminal<CrosstermBackend<Stdout>> {
        &mut self.terminal
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(self.terminal.backend_mut(), LeaveAlternateScreen);
        let _ = self.terminal.show_cursor();
    }
}

enum RefreshMessage {
    App(App),
    Error(String),
}

#[tokio::main]
async fn main() -> Result<()> {
    run().await
}

async fn run() -> Result<()> {
    let token =
        env::var("GITHUB_TOKEN").context("GITHUB_TOKEN is not set; set it to a GitHub token")?;

    let client = Client::builder()
        .user_agent("rghgraph")
        .build()
        .context("failed to build HTTP client")?;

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
        app: empty_app(),
        error: None,
    };

    let mut guard = TerminalGuard::new()?;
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

        guard
            .terminal_mut()
            .draw(|frame| draw(frame, &state))
            .context("failed to draw UI")?;

        ticker.tick().await;

        if event::poll(Duration::from_millis(1)).context("failed to poll terminal events")? {
            if let Event::Key(key) = event::read().context("failed to read terminal event")? {
                if key.kind == KeyEventKind::Press
                    && key.code == KeyCode::Char('c')
                    && key.modifiers.contains(KeyModifiers::CONTROL)
                {
                    break;
                }
            }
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

async fn fetch_app(client: &Client, token: &str) -> Result<App> {
    let now = Local::now();
    let from = (now - chrono::Duration::days(365))
        .format("%Y-%m-%dT%H:%M:%SZ")
        .to_string();
    let to = now.format("%Y-%m-%dT%H:%M:%SZ").to_string();

    let query = r#"
        query($from: DateTime!, $to: DateTime!) {
          viewer {
            login
            contributionsCollection(from: $from, to: $to) {
              contributionCalendar {
                colors
                weeks {
                  contributionDays {
                    contributionCount
                    weekday
                    color
                  }
                }
              }
            }
          }
        }
    "#;

    let response = client
        .post(GRAPHQL_URL)
        .bearer_auth(token)
        .json(&json!({
            "query": query,
            "variables": {
                "from": from,
                "to": to,
            }
        }))
        .send()
        .await
        .context("failed to call GitHub GraphQL API")?
        .error_for_status()
        .context("GitHub API returned an error status")?;

    let payload: GraphQlResponse = response
        .json()
        .await
        .context("failed to parse GitHub GraphQL response")?;

    if let Some(errors) = payload.errors {
        let message = errors
            .into_iter()
            .map(|error| error.message)
            .collect::<Vec<_>>()
            .join(", ");
        bail!("GitHub GraphQL error: {message}");
    }

    let data = payload.data.context("missing data in GitHub response")?;
    let calendar = data.viewer.contributions_collection.contribution_calendar;

    let fallback_palette = if calendar.colors.is_empty() {
        vec![
            String::from("#161b22"),
            String::from("#0e4429"),
            String::from("#006d32"),
            String::from("#26a641"),
            String::from("#39d353"),
        ]
    } else {
        calendar.colors.clone()
    };

    let empty_color = parse_hex_color(&fallback_palette[0]).unwrap_or(Color::DarkGray);
    let mut rows = vec![Vec::new(); 7];

    for week in calendar.weeks {
        let mut week_cells = [Cell {
            count: 0,
            color: empty_color,
        }; 7];

        for day in week.contribution_days {
            let row = weekday_to_row(day.weekday);
            let color = parse_hex_color(&day.color)
                .or_else(|| color_from_palette(day.contribution_count, &fallback_palette))
                .unwrap_or(Color::Green);

            week_cells[row] = Cell {
                count: day.contribution_count,
                color,
            };
        }

        for (row, cell) in week_cells.into_iter().enumerate() {
            rows[row].push(cell);
        }
    }

    Ok(App {
        username: data.viewer.login,
        rows,
    })
}

fn empty_app() -> App {
    let rows = (0..7)
        .map(|_| {
            vec![
                Cell {
                    count: 0,
                    color: Color::DarkGray,
                };
                53
            ]
        })
        .collect();

    App {
        username: String::new(),
        rows,
    }
}

fn draw(frame: &mut ratatui::Frame, state: &UiState) {
    let area = frame.size();
    draw_app(frame, area, &state.app);
}

fn draw_app(frame: &mut ratatui::Frame, area: ratatui::layout::Rect, app: &App) {
    let cols = app.rows.iter().map(|row| row.len()).max().unwrap_or(0);

    let cell_width = if area.width as usize >= cols.saturating_mul(3) + 4 {
        3
    } else if area.width as usize >= cols.saturating_mul(2) + 4 {
        2
    } else {
        1
    };

    let graph_width = cmp::max(1, area.width.saturating_sub(4)) as usize;
    let render_cols = if cols == 0 {
        0
    } else {
        cmp::max(1, cmp::min(cols, graph_width / cell_width.max(1)))
    };

    let content_width = (4 + render_cols.saturating_mul(cell_width)) as u16;
    let content_height = 10u16;

    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min((area.height.saturating_sub(content_height)) / 2),
            Constraint::Length(content_height.min(area.height)),
            Constraint::Min(0),
        ])
        .split(area);

    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(2),
            Constraint::Length(7),
        ])
        .split(vertical[1]);

    let title = if app.username.is_empty() {
        Paragraph::new(Line::from("GitHub Contribution Graph")).alignment(Alignment::Center)
    } else {
        Paragraph::new(Line::from(vec![
            Span::styled(
                format!("@{}", app.username),
                Style::default().add_modifier(Modifier::BOLD),
            ),
            Span::raw(" GitHub Contribution Graph"),
        ]))
        .alignment(Alignment::Center)
    };
    frame.render_widget(title, rows[0]);

    let horizontal = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Min((area.width.saturating_sub(content_width)) / 2),
            Constraint::Length(content_width.min(area.width)),
            Constraint::Min(0),
        ])
        .split(rows[2]);

    let sections = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(4), Constraint::Min(1)])
        .split(horizontal[1]);

    let day_lines = DAYS
        .iter()
        .map(|day| Line::from(Span::raw(*day)))
        .collect::<Vec<_>>();

    let days = Paragraph::new(day_lines).alignment(Alignment::Left);
    frame.render_widget(days, sections[0]);

    let graph_lines = build_graph_lines(sections[1].width as usize, &app.rows);
    let graph = Paragraph::new(graph_lines).alignment(Alignment::Left);
    frame.render_widget(graph, sections[1]);
}

fn build_graph_lines(width: usize, rows: &[Vec<Cell>]) -> Vec<Line<'static>> {
    let cols = rows.iter().map(|row| row.len()).max().unwrap_or(0);
    if cols == 0 || width == 0 {
        return DAYS
            .iter()
            .map(|_| Line::from(Span::raw("")))
            .collect::<Vec<_>>();
    }

    let cell_width = if width >= cols.saturating_mul(3) {
        3
    } else if width >= cols.saturating_mul(2) {
        2
    } else {
        1
    };

    let render_cols = cmp::max(1, cmp::min(cols, width / cell_width.max(1)));
    let bucket_size = ((cols as f32) / (render_cols as f32)).ceil() as usize;

    rows.iter()
        .map(|row| {
            let mut spans = Vec::with_capacity(render_cols);
            for bucket in 0..render_cols {
                let start = bucket * bucket_size;
                let end = cmp::min(start + bucket_size, row.len());

                if start >= end {
                    spans.push(Span::raw(" "));
                    continue;
                }

                let cell = row[start..end]
                    .iter()
                    .copied()
                    .max_by_key(|cell| cell.count)
                    .unwrap_or(Cell {
                        count: 0,
                        color: Color::DarkGray,
                    });

                let (symbol, style) = if cell.count == 0 {
                    (
                        match cell_width {
                            3 => "□  ",
                            2 => "□ ",
                            _ => "□",
                        },
                        Style::default().fg(Color::DarkGray),
                    )
                } else {
                    (
                        match cell_width {
                            3 => "◼  ",
                            2 => "◼ ",
                            _ => "◼",
                        },
                        Style::default().fg(cell.color),
                    )
                };

                spans.push(Span::styled(symbol, style));
            }

            Line::from(spans)
        })
        .collect()
}

fn weekday_to_row(weekday: u8) -> usize {
    match weekday {
        1 => 0,
        2 => 1,
        3 => 2,
        4 => 3,
        5 => 4,
        6 => 5,
        0 => 6,
        _ => 6,
    }
}

fn parse_hex_color(input: &str) -> Option<Color> {
    let hex = input.strip_prefix('#').unwrap_or(input);
    if hex.len() != 6 {
        return None;
    }

    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Color::Rgb(r, g, b))
}

fn color_from_palette(count: u32, palette: &[String]) -> Option<Color> {
    if palette.is_empty() {
        return None;
    }

    if count == 0 {
        return parse_hex_color(&palette[0]);
    }

    let last = palette.len().saturating_sub(1);
    let index = cmp::min(
        1 + (count > 3) as usize + (count > 7) as usize + (count > 12) as usize,
        last,
    );
    parse_hex_color(&palette[index])
}
