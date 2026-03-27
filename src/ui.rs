use std::cmp;

use chrono::{Datelike, Duration, Local, NaiveDate, Weekday};
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Margin, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::app::{Cell, DAYS, UiState};

const HEADER_HEIGHT: u16 = 2;
const HEADER_GAP: u16 = 1;
const MONTHS_HEIGHT: u16 = 1;
const MONTHS_GAP: u16 = 1;
const MIN_GRAPH_HEIGHT: u16 = 13;
const TOTAL_HEIGHT: u16 =
    HEADER_HEIGHT + HEADER_GAP + MONTHS_HEIGHT + MONTHS_GAP + MIN_GRAPH_HEIGHT;
const MIN_GRAPH_WIDTH: u16 = 10;
const APP_MARGIN: u16 = 1;
const LABELS_WIDTH_WIDE: u16 = 3;
const LABELS_WIDTH_NARROW: u16 = 2;
const LABEL_GAP: u16 = 1;
const CELL_GAP: usize = 1;
const PREFERRED_CELL_WIDTH: usize = 2;
const CELL_WIDTH_SHRINK_NUMERATOR: usize = 3;
const CELL_WIDTH_SHRINK_DENOMINATOR: usize = 4;
const EMPTY_CELL_COLOR: Color = Color::Rgb(22, 27, 34);
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub fn draw(frame: &mut Frame, state: &UiState) {
    let outer_area = frame.area();
    let inner_area = outer_area.inner(Margin {
        horizontal: APP_MARGIN,
        vertical: APP_MARGIN,
    });
    draw_graph_only(frame, outer_area, inner_area, state);
}

fn draw_graph_only(frame: &mut Frame, outer_area: Rect, area: Rect, state: &UiState) {
    let required_total_height = TOTAL_HEIGHT + APP_MARGIN.saturating_mul(2);
    let labels_width = label_width(area.width);
    let required_total_width =
        labels_width + LABEL_GAP + MIN_GRAPH_WIDTH + APP_MARGIN.saturating_mul(2);

    if area.height < TOTAL_HEIGHT || area.width < labels_width + LABEL_GAP + MIN_GRAPH_WIDTH {
        draw_size_hint(
            frame,
            outer_area,
            required_total_width,
            required_total_height,
        );
        return;
    }

    let vertical_pad = (area.height.saturating_sub(TOTAL_HEIGHT)) / 2;
    let band = Rect {
        x: area.x,
        y: area.y + vertical_pad,
        width: area.width,
        height: TOTAL_HEIGHT,
    };

    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(HEADER_HEIGHT),
            Constraint::Length(HEADER_GAP),
            Constraint::Length(MONTHS_HEIGHT),
            Constraint::Length(MONTHS_GAP),
            Constraint::Length(MIN_GRAPH_HEIGHT),
        ])
        .split(band);

    frame.render_widget(
        Paragraph::new(build_header_lines(&state.app.username)).alignment(Alignment::Center),
        vertical[0],
    );

    let months_layout = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(labels_width),
            Constraint::Length(LABEL_GAP),
            Constraint::Min(MIN_GRAPH_WIDTH),
        ])
        .split(vertical[2]);

    let graph_layout = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(labels_width),
            Constraint::Length(LABEL_GAP),
            Constraint::Min(MIN_GRAPH_WIDTH),
        ])
        .split(vertical[4]);

    let months_area = months_layout[2];
    let labels_area = graph_layout[0];
    let graph_area = graph_layout[2];
    let metrics = graph_metrics(graph_area.width as usize, &state.app.rows);

    let actual_graph_area = Rect {
        x: graph_area.x + metrics.left_pad as u16,
        y: graph_area.y,
        width: metrics.total_render_width as u16,
        height: graph_area.height,
    };

    let actual_months_area = Rect {
        x: actual_graph_area.x,
        y: months_area.y,
        width: actual_graph_area.width,
        height: months_area.height,
    };

    let actual_labels_area = Rect {
        x: labels_area.x + metrics.left_pad as u16,
        y: labels_area.y,
        width: labels_area.width,
        height: labels_area.height,
    };

    frame.render_widget(
        Paragraph::new(build_month_labels(
            actual_graph_area.width as usize,
            &state.app.rows,
        ))
        .alignment(Alignment::Left),
        actual_months_area,
    );

    frame.render_widget(
        Paragraph::new(build_day_labels(
            actual_labels_area.width,
            actual_labels_area.height,
        ))
        .alignment(Alignment::Right),
        actual_labels_area,
    );

    frame.render_widget(
        Paragraph::new(build_graph_lines(
            actual_graph_area.width as usize,
            actual_graph_area.height,
            &state.app.rows,
        ))
        .alignment(Alignment::Left),
        actual_graph_area,
    );
}

fn draw_size_hint(frame: &mut Frame, area: Rect, required_width: u16, required_height: u16) {
    let missing_width = required_width.saturating_sub(area.width);
    let missing_height = required_height.saturating_sub(area.height);

    let lines = vec![
        Line::from("Terminal too small for the graph"),
        Line::from(format!(
            "Add +{} width and +{} height",
            missing_width, missing_height
        )),
    ];

    frame.render_widget(Paragraph::new(lines).alignment(Alignment::Center), area);
}

fn build_header_lines(username: &str) -> Vec<Line<'static>> {
    let name = if username.is_empty() {
        "@username".to_string()
    } else {
        format!("@{username}")
    };

    vec![
        Line::from(vec![
            Span::styled(name, Style::default().add_modifier(Modifier::BOLD)),
            Span::raw(" "),
            Span::styled("Github", Style::default().add_modifier(Modifier::BOLD)),
        ]),
        Line::from("Contribution graph"),
    ]
}

fn build_day_labels(width: u16, height: u16) -> Vec<Line<'static>> {
    let labels = if width >= LABELS_WIDTH_WIDE {
        DAYS.map(|day| day.to_string())
    } else {
        [
            "Mo".to_string(),
            "Tu".to_string(),
            "We".to_string(),
            "Th".to_string(),
            "Fr".to_string(),
            "Sa".to_string(),
            "Su".to_string(),
        ]
    };

    let mut lines = Vec::with_capacity(height as usize);

    for output_row in 0..height {
        if output_row % 2 == 0 {
            let day_index = (output_row / 2) as usize;
            if let Some(label) = labels.get(day_index) {
                lines.push(Line::from(Span::raw(label.clone())));
            } else {
                lines.push(Line::from(""));
            }
        } else {
            lines.push(Line::from(""));
        }
    }

    lines
}

fn build_month_labels(width: usize, rows: &[Vec<Cell>]) -> Vec<Line<'static>> {
    let cols = rows.iter().map(|row| row.len()).max().unwrap_or(0);

    if width == 0 || cols == 0 {
        return vec![Line::from("")];
    }

    let metrics = graph_metrics(width, rows);
    let mut buffer = vec![' '; metrics.total_render_width];

    let week_starts = visible_week_starts(cols);
    let mut last_labeled_month = None;

    for (week_index, week_start) in week_starts.iter().enumerate() {
        let month = week_start.month0() as usize;

        let should_label = if week_index == 0 {
            false
        } else {
            let prev_month = week_starts[week_index - 1].month0() as usize;
            month != prev_month
        };

        if !should_label || last_labeled_month == Some(month) {
            continue;
        }

        let target_bucket = metrics
            .col_ranges
            .iter()
            .position(|(start, end)| week_index >= *start && week_index < *end);

        if let Some(bucket_index) = target_bucket {
            let x = bucket_index * (metrics.col_width + CELL_GAP);
            let label = MONTHS[month];
            for (offset, ch) in label.chars().enumerate() {
                if x + offset < buffer.len() {
                    buffer[x + offset] = ch;
                }
            }
            last_labeled_month = Some(month);
        }
    }

    vec![Line::from(buffer.into_iter().collect::<String>())]
}

fn build_graph_lines(width: usize, height: u16, rows: &[Vec<Cell>]) -> Vec<Line<'static>> {
    let cols = rows.iter().map(|row| row.len()).max().unwrap_or(0);

    if width == 0 || height == 0 || cols == 0 {
        return vec![Line::from(""); height as usize];
    }

    let metrics = graph_metrics(width, rows);

    let mut lines = Vec::with_capacity(height as usize);

    for output_row in 0..height {
        if output_row % 2 == 1 {
            lines.push(Line::from(""));
            continue;
        }

        let day_index = (output_row / 2) as usize;
        let row = match rows.get(day_index) {
            Some(row) => row,
            None => {
                lines.push(Line::from(""));
                continue;
            }
        };

        let mut spans = Vec::with_capacity(metrics.render_cols.saturating_mul(2));

        for (index, (col_start, col_end)) in metrics.col_ranges.iter().enumerate() {
            let mut best = Cell {
                count: 0,
                color: EMPTY_CELL_COLOR,
            };

            for col in *col_start..*col_end {
                if let Some(cell) = row.get(col).copied()
                    && cell.count >= best.count
                {
                    best = cell;
                }
            }

            let color = if best.count == 0 {
                EMPTY_CELL_COLOR
            } else {
                best.color
            };

            let cell = " ".repeat(metrics.col_width);
            spans.push(Span::styled(cell, Style::default().fg(color).bg(color)));

            if index + 1 < metrics.render_cols {
                spans.push(Span::raw(" ".repeat(CELL_GAP)));
            }
        }

        lines.push(Line::from(spans));
    }

    lines
}

struct GraphMetrics {
    render_cols: usize,
    col_width: usize,
    total_render_width: usize,
    left_pad: usize,
    col_ranges: Vec<(usize, usize)>,
}

fn graph_metrics(width: usize, rows: &[Vec<Cell>]) -> GraphMetrics {
    let cols = rows.iter().map(|row| row.len()).max().unwrap_or(0);
    let max_render_cols = cmp::max(1, (width + CELL_GAP) / (PREFERRED_CELL_WIDTH + CELL_GAP));
    let render_cols = cmp::max(1, cmp::min(cols, max_render_cols));
    let total_gap_width = CELL_GAP.saturating_mul(render_cols.saturating_sub(1));
    let usable_width = width.saturating_sub(total_gap_width);
    let base_col_width = cmp::max(1, usable_width / render_cols);
    let col_width = if base_col_width >= 4 {
        cmp::max(
            2,
            (base_col_width * CELL_WIDTH_SHRINK_NUMERATOR) / CELL_WIDTH_SHRINK_DENOMINATOR,
        )
    } else {
        base_col_width
    };
    let col_ranges = bucket_ranges(cols, render_cols);
    let total_render_width = render_cols * col_width + total_gap_width;
    let left_pad = width.saturating_sub(total_render_width) / 2;

    GraphMetrics {
        render_cols,
        col_width,
        total_render_width,
        left_pad,
        col_ranges,
    }
}

fn bucket_ranges(total: usize, buckets: usize) -> Vec<(usize, usize)> {
    if total == 0 || buckets == 0 {
        return Vec::new();
    }

    let buckets = cmp::min(total, buckets);

    (0..buckets)
        .map(|index| {
            let start = index * total / buckets;
            let mut end = (index + 1) * total / buckets;
            if end <= start {
                end = start + 1;
            }
            (start, cmp::min(total, end))
        })
        .collect()
}

fn label_width(total_width: u16) -> u16 {
    if total_width >= 10 {
        LABELS_WIDTH_WIDE
    } else {
        LABELS_WIDTH_NARROW
    }
}

fn visible_week_starts(cols: usize) -> Vec<NaiveDate> {
    let today = Local::now().date_naive();
    let current_week_start = start_of_week(today);
    let first_week_start = current_week_start - Duration::weeks(cols.saturating_sub(1) as i64);

    (0..cols)
        .map(|index| first_week_start + Duration::weeks(index as i64))
        .collect()
}

fn start_of_week(date: NaiveDate) -> NaiveDate {
    let days_from_sunday = match date.weekday() {
        Weekday::Sun => 0,
        Weekday::Mon => 1,
        Weekday::Tue => 2,
        Weekday::Wed => 3,
        Weekday::Thu => 4,
        Weekday::Fri => 5,
        Weekday::Sat => 6,
    };

    date - Duration::days(days_from_sunday)
}
