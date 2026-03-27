use std::cmp;

use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use crate::app::{App, Cell, DAYS, UiState};

pub fn draw(frame: &mut Frame, state: &UiState) {
    let area = frame.size();
    draw_app(frame, area, &state.app);
}

fn draw_app(frame: &mut Frame, area: Rect, app: &App) {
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

    let graph_layout = graph_layout_metrics(rows[2].width as usize, &app.rows);

    let centered_graph = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Min(rows[2].width.saturating_sub(graph_layout.used_width as u16) / 2),
            Constraint::Length((graph_layout.used_width as u16).min(rows[2].width)),
            Constraint::Min(0),
        ])
        .split(rows[2]);

    let graph_area = centered_graph[1];
    let label_gap = if rows[2].width <= 80 { 2 } else { 1 };
    let labels_x = graph_area.x.saturating_sub(4 + label_gap);
    let labels_width = graph_area
        .x
        .saturating_sub(label_gap)
        .saturating_sub(labels_x);
    let labels_area = Rect {
        x: labels_x,
        y: rows[2].y,
        width: labels_width,
        height: rows[2].height,
    };

    let day_lines = DAYS
        .iter()
        .map(|day| Line::from(Span::raw(*day)))
        .collect::<Vec<_>>();

    let days = Paragraph::new(day_lines).alignment(Alignment::Right);
    frame.render_widget(days, labels_area);

    let graph_lines = build_graph_lines(graph_layout.used_width, &app.rows);
    let graph = Paragraph::new(graph_lines).alignment(Alignment::Left);
    frame.render_widget(graph, graph_area);
}

fn build_graph_lines(width: usize, rows: &[Vec<Cell>]) -> Vec<Line<'static>> {
    let graph_layout = graph_layout_metrics(width, rows);
    if graph_layout.render_cols == 0 {
        return DAYS
            .iter()
            .map(|_| Line::from(Span::raw("")))
            .collect::<Vec<_>>();
    }

    rows.iter()
        .map(|row| {
            let mut spans = Vec::with_capacity(graph_layout.render_cols);

            for bucket in 0..graph_layout.render_cols {
                let start = bucket * graph_layout.bucket_size;
                let end = cmp::min(start + graph_layout.bucket_size, row.len());

                if start >= end {
                    spans.push(Span::raw(" ".repeat(graph_layout.col_width)));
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

                let symbol = if cell.count == 0 { "□" } else { "◼" };
                let padding = graph_layout.col_width.saturating_sub(1);
                let content = format!("{symbol}{}", " ".repeat(padding));

                let style = if cell.count == 0 {
                    Style::default().fg(Color::DarkGray)
                } else {
                    Style::default().fg(cell.color)
                };

                spans.push(Span::styled(content, style));
            }

            Line::from(spans)
        })
        .collect()
}

struct GraphLayout {
    render_cols: usize,
    bucket_size: usize,
    col_width: usize,
    used_width: usize,
}

fn graph_layout_metrics(width: usize, rows: &[Vec<Cell>]) -> GraphLayout {
    let cols = rows.iter().map(|row| row.len()).max().unwrap_or(0);

    if cols == 0 || width == 0 {
        return GraphLayout {
            render_cols: 0,
            bucket_size: 0,
            col_width: 0,
            used_width: 0,
        };
    }

    let min_cell_width = if width >= cols.saturating_mul(3) {
        3
    } else if width >= 2 {
        2
    } else {
        1
    };

    let render_cols = cmp::max(1, cmp::min(cols, width / min_cell_width.max(1)));
    let bucket_size = ((cols as f32) / (render_cols as f32)).ceil() as usize;
    let col_width = cmp::max(1, width / render_cols);
    let used_width = col_width * render_cols;

    GraphLayout {
        render_cols,
        bucket_size,
        col_width,
        used_width,
    }
}
