//! La interfaz de terminal (ratatui).

mod app;
mod clipboard;
mod finder;
mod highlight;
mod packages;
mod split;
mod state;
mod text;
mod theme;
mod ui;

use std::io;
use std::time::Duration;

use ratatui::crossterm::event::{self, Event, KeyEventKind};

pub fn run() -> io::Result<()> {
    let mut app = app::App::new();
    let mut terminal = ratatui::init();
    let result = (|| -> io::Result<()> {
        loop {
            terminal.draw(|f| ui::draw(f, &mut app))?;
            if app.quit {
                return Ok(());
            }
            if event::poll(Duration::from_millis(150))?
                && let Event::Key(key) = event::read()?
                    && key.kind == KeyEventKind::Press {
                        app.key(key);
                    }
            app.tick();
        }
    })();
    ratatui::restore();
    app.save();
    result
}
