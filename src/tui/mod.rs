//! La interfaz de terminal (ratatui).

mod app;
mod clipboard;
mod finder;
mod help;
mod links;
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

use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyEventKind, MouseEventKind};
use ratatui::crossterm::execute;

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

/// El idioma guardado, o el que toca si no hay ninguno.
pub fn saved_lang() -> crate::i18n::Lang {
    state::language(&state::load())
}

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
    // El gancho de `init` no suelta el ratón.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = execute!(io::stdout(), DisableMouseCapture);
        hook(info);
    }));
    let _ = execute!(io::stdout(), EnableMouseCapture);
    catch_signals();
    let result = (|| -> io::Result<()> {
        loop {
            terminal.draw(|f| ui::draw(f, &mut app))?;
            // Después de dibujar, que también guarda el desplazamiento.
            save(&app);
            if app.quit || STOP.load(Ordering::Relaxed) {
                return Ok(());
            }
            if event::poll(Duration::from_millis(150))? {
                loop {
                    match event::read()? {
                        Event::Key(key) if key.kind == KeyEventKind::Press => app.key(key),
                        // Mover el ratón no hace nada: ni se redibuja.
                        Event::Mouse(m) if matches!(m.kind, MouseEventKind::Moved | MouseEventKind::Drag(_) | MouseEventKind::Up(_)) => {
                            if event::poll(Duration::ZERO)? {
                                continue;
                            }
                        }
                        Event::Mouse(m) => app.mouse(m),
                        _ => {}
                    }
                    break;
                }
            }
            app.tick();
        }
    })();
    save(&app);
    let _ = execute!(io::stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}
