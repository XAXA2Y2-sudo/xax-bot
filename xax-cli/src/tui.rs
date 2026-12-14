//! Terminal UI for X2Y2 Bot
//!
//! Provides a TUI interface for monitoring trades, positions, and strategy execution.

use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Table, TableRow, Paragraph},
    Terminal,
};
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, ExitAlternateScreen, ResetFont, Clear, ClearType},
};
use std::time::Duration;
use std::io;

use crate::Mode;
use crate::{Trade, TradeType};

/// App mode
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    /// Main dashboard
    Dashboard,
    /// Trades list
    Trades,
    /// Orders view
    Orders,
    /// Settings
    Settings,
}

/// UI state
pub struct App {
    /// Current mode
    pub mode: Mode,
    /// Should quit
    pub should_quit: bool,
    /// Selected index
    pub selected: usize,
}

impl App {
    pub fn new() -> Self {
        Self {
            mode: Mode::Dashboard,
            should_quit: false,
            selected: 0,
        }
    }

    pub fn run(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>, app: &mut Self) -> crate::Result<()> {
        enable_raw_mode()?;
        let stdout = io::stdout();
        let mut stdout = stdout.lock();
        execute!(stdout, EnterAlternateScreen, Clear(ClearType::All))?;

        let res = self.run_app(terminal);

        disable_raw_mode()?;
        let stdout = io::stdout();
        execute!(
            stdout,
            ExitAlternateScreen,
            ResetFont,
        )?;

        res
    }

    fn run_app(&mut self, terminal: &mut Terminal<CrosstermBackend<io::Stdout>>) -> crate::Result<()> {
        loop {
            terminal.draw(|f| ui(f, self))?;

            let timeout = Duration::from_millis(250);
            if event::poll(timeout)? {
                if let Event::Key(key) = event::read()? {
                    if key.kind == KeyEventKind::Press {
                        self.handle_key(key.code.clone())?;
                    }
                }
            }

            if self.should_quit {
                break;
            }
        }

        Ok(())
    }

    fn handle_key(&mut self, key: KeyCode) -> crate::Result<()> {
        match key {
            KeyCode::Char('q') | KeyCode::Esc => self.should_quit = true,
            KeyCode::Char('t') | KeyCode::Tab => {
                self.mode = Mode::Trades;
                self.selected = 0;
            }
            KeyCode::Char('o') => {
                self.mode = Mode::Orders;
            }
            KeyCode::Char('s') => {
                self.mode = Mode::Settings;
            }
            KeyCode::Char('d') => {
                self.mode = Mode::Dashboard;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if self.selected > 0 {
                    self.selected = self.selected.saturating_sub(1);
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = self.selected.saturating_add(1);
            }
            _ => {}
        }
        Ok(())
    }
}

fn ui<B: ratatui::backend::Backend>(frame: &mut ratatui::Frame<B>, app: &mut App) {
    let size = frame.size();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .split(size);

    // Header
    frame.render_widget(render_header(app), chunks[0]);

    // Main content based on mode
    match app.mode {
        Mode::Dashboard => frame.render_widget(render_dashboard(), chunks[1]),
        Mode::Trades => frame.render_widget(render_trades(app), chunks[1]),
        Mode::Orders => frame.render_widget(render_orders(app), chunks[1]),
        Mode::Settings => frame.render_widget(render_settings(app), chunks[1]),
    }

    // Footer
    frame.render_widget(render_footer(app), chunks[2]);
}

fn render_header(app: &App) -> impl ratatui::widgets::Widget {
    let mode_str = match app.mode {
        Mode::Dashboard => "Dashboard",
        Mode::Trades => "Trades",
        Mode::Orders => "Orders",
        Mode::Settings => "Settings",
    };

    Paragraph::new(Line::from(vec![
        Span::styled("X2Y2 Bot ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
        Span::styled(format!("[{}]", mode_str), Style::default().fg(Color::Yellow)),
        Span::styled("  |  q: Quit  |  t: Trades  |  d: Dashboard  |  Up/Down: Navigate", Style::default().fg(Color::DarkGray)),
    ])).style(
        Style::default().bg(Color::DarkGray).fg(Color::White)
    )
}

fn render_dashboard() -> impl ratatui::widgets::Widget + Clone {
    let stats = vec![
        ("Total Trades", "24", Color::Green),
        ("Total Profit", "0.023 SOL", Color::Cyan),
        ("Positions", "3", Color::Yellow),
        ("P&L", "+5.2%", Color::Green),
    ];

    let rows: Vec<TableRow> = stats.into_iter().map(|(label, value, color)| {
        TableRow::new(vec![
            Cell::new(label).style(Style::default().fg(Color::White)),
            Cell::new(value).style(Style::default().fg(color).add_modifier(Modifier::BOLD)),
        ])
    }).collect();

    Table::new(rows)
        .block(Block::default().title(" Stats ").borders(Borders::ALL))
        .widths([Constraint::Length(15), Constraint::Length(15)])
}

fn render_trades(app: &App) -> impl ratatui::widgets::Widget + Clone {
    let sample_trades = vec![
        ("ABC123...", "Buy", "Pending"),
        ("DEF456...", "Buy", "Confirmed"),
        ("GHI789...", "Buy", "Confirmed"),
    ];

    let rows: Vec<TableRow> = sample_trades.iter().enumerate().map(|(i, (addr, trade_type, status))| {
        let color = if app.selected == i { Color::Blue } else { Color::White };
        TableRow::new(vec![
            Cell::new(*addr).style(Style::default().fg(color)),
            Cell::new(*trade_type).style(Style::default().fg(Color::Cyan)),
            Cell::new(*status).style(Style::default().fg(Color::Yellow)),
        ])
    }).collect();

    Table::new(rows)
        .block(Block::default().title(" Active Trades ").borders(Borders::ALL))
        .widths([Constraint::Length(12), Constraint::Length(10), Constraint::Length(10)])
}

fn render_orders(app: &App) -> impl ratatui::widgets::Widget + Clone {
    Paragraph::new(vec![
        Line::from(vec![
            Span::styled("Orders View", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(vec![
            Span::raw("No active orders"),
        ]),
    ])
    .block(Block::default().title(" Orders ").borders(Borders::ALL))
}

fn render_settings(app: &App) -> impl ratatui::widgets::Widget + Clone {
    let settings = vec![
        ("Strategy: Auto-Launch", ""),
        ("Buy Threshold: 10^10", ""),
        ("Sell Threshold: 10^1000", ""),
        ("Position Size: 10%", ""),
        ("Max Concurrent: 5", ""),
        ("Stop Loss: 10%", ""),
    ];

    let rows: Vec<TableRow> = settings.iter().enumerate().map(|(i, (key, val))| {
        let color = if app.selected == i { Color::Blue } else { Color::White };
        TableRow::new(vec![
            Cell::new(*key).style(Style::default().fg(color)),
            Cell::new(*val).style(Style::default().fg(Color::DarkGray)),
        ])
    }).collect();

    Table::new(rows)
        .block(Block::default().title(" Settings ").borders(Borders::ALL))
        .widths([Constraint::Length(25), Constraint::Length(20)])
}

fn render_footer(app: &App) -> impl ratatui::widgets::Widget {
    let help = match app.mode {
        Mode::Dashboard => " q: Quit | t: Trades | s: Settings",
        Mode::Trades => " q: Quit | d: Dashboard | Enter: Details",
        Mode::Orders => " q: Quit | d: Dashboard | o: Orders",
        Mode::Settings => " q: Quit | d: Dashboard | s: Settings",
    };

    Paragraph::new(Line::from(vec![
        Span::styled(help, Style::default().fg(Color::DarkGray)),
    ])).style(
        Style::default().bg(Color::Black).fg(Color::Gray)
    )
}