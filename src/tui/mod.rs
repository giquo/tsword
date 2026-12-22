//! La interfaz de terminal (ratatui).

mod app;
mod clipboard;
mod finder;
mod help;
mod highlight;
mod packages;
mod picker;
mod split;
mod state;
mod text;
mod theme;
mod ui;

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use ratatui::crossterm::event::{self, Event, KeyEventKind};

/// Se pone en `true` con SIGTERM, para salir restaurando la terminal.
static STOP: AtomicBool = AtomicBool::new(false);

/// El estado se escribe en cuanto cambia, así que en disco siempre está al
/// día. Con SIGHUP (se cerró la ventana de la terminal) se sale enseguida:
/// ya no hay terminal que restaurar, y leer de ella se quedaría girando.
#[cfg(unix)]
fn catch_signals() {
    extern "C" fn on_hup(_: libc::c_int) {
        // SAFETY: `_exit` se puede llamar desde un manejador de señales.
        unsafe { libc::_exit(0) }
    }
    extern "C" fn on_term(_: libc::c_int) {
        STOP.store(true, Ordering::Relaxed);
    }
    // SAFETY: los manejadores solo salen o escriben en un atómico.
    unsafe {
        libc::signal(libc::SIGHUP, on_hup as extern "C" fn(libc::c_int) as libc::sighandler_t);
        libc::signal(libc::SIGTERM, on_term as extern "C" fn(libc::c_int) as libc::sighandler_t);
    }
}

#[cfg(not(unix))]
fn catch_signals() {}

pub fn run() -> io::Result<()> {
    let mut app = app::App::new();
    app.start_update_check();
    let mut saved = state::encode(&app.snapshot());
    let mut save = |app: &app::App| {
        let now = state::encode(&app.snapshot());
        if now != saved {
            state::write(&now);
            saved = now;
        }
    };
    let mut terminal = ratatui::init();
    catch_signals();
    let result = (|| -> io::Result<()> {
        loop {
            terminal.draw(|f| ui::draw(f, &mut app))?;
            // Después de dibujar, que también guarda el desplazamiento.
            save(&app);
            if app.quit || STOP.load(Ordering::Relaxed) {
                return Ok(());
            }
            if event::poll(Duration::from_millis(150))?
                && let Event::Key(key) = event::read()?
                && key.kind == KeyEventKind::Press
            {
                app.key(key);
            }
            app.tick();
        }
    })();
    save(&app);
    ratatui::restore();
    result
}
