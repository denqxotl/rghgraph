use anyhow::{Context, Result, bail};
use chrono::Local;
use ratatui::style::Color;
use reqwest::Client;
use serde::Deserialize;
use serde_json::json;

use crate::app::{App, Cell};

const GRAPHQL_URL: &str = "https://api.github.com/graphql";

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

pub async fn fetch_app(client: &Client, token: &str) -> Result<App> {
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
    let index = usize::min(
        1 + (count > 3) as usize + (count > 7) as usize + (count > 12) as usize,
        last,
    );
    parse_hex_color(&palette[index])
}
