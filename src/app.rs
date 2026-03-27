use ratatui::style::Color;

pub const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

#[derive(Clone, Copy, Debug)]
pub struct Cell {
    pub count: u32,
    pub color: Color,
}

#[derive(Clone, Debug)]
pub struct App {
    pub username: String,
    pub rows: Vec<Vec<Cell>>,
}

#[derive(Debug)]
pub struct UiState {
    pub app: App,
    pub error: Option<String>,
}

impl App {
    pub fn empty() -> Self {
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

        Self {
            username: String::new(),
            rows,
        }
    }
}
