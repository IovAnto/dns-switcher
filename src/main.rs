use std::io;
use std::time::Duration;

use anyhow::Result;
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
    ExecutableCommand,
};
use ratatui::prelude::*;

mod app;
mod config;
mod dns;
mod ui;

use app::{App, AppMode};

enum UserAction {
    None,
    EditConfig,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print_cli_help();
        return Ok(());
    }

    if args.iter().any(|arg| arg == "--config" || arg == "-c") {
        let path = config::Config::config_path()?;
        println!("{}", path.display());
        return Ok(());
    }

    if args.iter().any(|arg| arg == "--edit" || arg == "-e") {
        let _ = config::Config::load(); // Ensure config.toml is initialized
        let path = config::Config::config_path()?;
        let editor = std::env::var("EDITOR")
            .or_else(|_| std::env::var("VISUAL"))
            .unwrap_or_else(|_| "nano".to_string());
        let status = std::process::Command::new(editor).arg(path).status()?;
        std::process::exit(status.code().unwrap_or(0));
    }

    if args.iter().any(|arg| arg == "--reset-config") {
        let mut cfg = config::Config::default();
        cfg.reset_to_defaults()?;
        println!("Configuration reset to default template successfully.");
        return Ok(());
    }

    // Exit early if required DNS backend tooling is not available.
    if !dns::DnsManager::is_available() {
        eprintln!("Error: Required DNS backend tools are not available.");
        eprintln!("{}", dns::DnsManager::availability_hint());
        std::process::exit(1);
    }

    let show_help_footer = !args.iter().any(|arg| arg == "--no-help");

    // Set up the terminal UI.
    enable_raw_mode()?;
    io::stdout().execute(EnterAlternateScreen)?;

    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let result = run_app(&mut terminal, show_help_footer).await;

    // Restore terminal state on exit.
    disable_raw_mode()?;
    io::stdout().execute(LeaveAlternateScreen)?;

    result
}

fn print_cli_help() {
    println!("dns-switcher - TUI app for switching DNS providers on Linux\n");
    println!("USAGE:");
    println!("    dns-switcher [OPTIONS]\n");
    println!("OPTIONS:");
    println!("    -c, --config         Print configuration file path");
    println!("    -e, --edit           Open configuration file in $EDITOR");
    println!("        --reset-config   Reset configuration to default template");
    println!("        --no-help        Hide keybindings footer in TUI");
    println!("    -h, --help           Print help information");
}

async fn run_app(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    show_help_footer: bool,
) -> Result<()> {
    let mut app = App::new(show_help_footer)?;
    let mut last_refresh = std::time::Instant::now();
    let refresh_interval = Duration::from_secs(10);
    let mut should_redraw = true;

    while app.running {
        if should_redraw {
            terminal.draw(|frame| {
                ui::render(frame, &mut app);
            })?;
            should_redraw = false;
        }

        tokio::select! {
            // Handle periodic status refresh
            _ = tokio::time::sleep(refresh_interval.saturating_sub(last_refresh.elapsed())) => {
                app.refresh_active_dns();
                last_refresh = std::time::Instant::now();
                should_redraw = true;
            }

            // Handle keyboard input (spawned in blocking task to not freeze)
            event_res = tokio::task::spawn_blocking(|| {
                if event::poll(Duration::from_millis(100)).unwrap_or(false) {
                    return Some(event::read().unwrap());
                }
                None
            }) => {
                if let Ok(Some(Event::Key(key))) = event_res {
                    should_redraw = true;
                    if key.kind != KeyEventKind::Press {
                        continue;
                    }

                    // Dismiss any visible message before processing new input.
                    if app.status_message.is_some() {
                        match key.code {
                            KeyCode::Esc | KeyCode::Enter | KeyCode::Char(' ') => {
                                app.dismiss_message();
                                continue;
                            }
                            _ => {}
                        }
                    }

                    match app.mode {
                        AppMode::Normal => {
                            let action = handle_normal_input(&mut app, key.code, key.modifiers);
                            if let UserAction::EditConfig = action {
                                if let Err(e) = open_config_editor(terminal, &mut app) {
                                    app.show_message(format!("Editor error: {}", e), true);
                                }
                                should_redraw = true;
                            }
                        }
                        AppMode::AddingCustomName | AppMode::AddingCustomIp => {
                            handle_input_mode(&mut app, key.code);
                        }
                    }
                }
            }
        }

        if app.status_message.is_some() {
            app.check_message_timeout();
            if app.status_message.is_none() {
                should_redraw = true;
            }
        }
    }

    Ok(())
}

fn open_config_editor(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
) -> Result<()> {
    disable_raw_mode()?;
    io::stdout().execute(LeaveAlternateScreen)?;

    let path = config::Config::config_path()?;
    let editor = std::env::var("EDITOR")
        .or_else(|_| std::env::var("VISUAL"))
        .unwrap_or_else(|_| "nano".to_string());

    let status = std::process::Command::new(&editor).arg(&path).status();

    enable_raw_mode()?;
    io::stdout().execute(EnterAlternateScreen)?;
    terminal.clear()?;

    match status {
        Ok(s) if s.success() => {
            let _ = app.reload_config();
        }
        Ok(_) => {
            app.show_message("Editor closed with non-zero exit code".to_string(), true);
        }
        Err(e) => {
            // Try vi fallback if editor failed to execute
            if editor == "nano" {
                let fallback = std::process::Command::new("vi").arg(&path).status();
                if let Ok(s) = fallback {
                    if s.success() {
                        let _ = app.reload_config();
                        return Ok(());
                    }
                }
            }
            app.show_message(format!("Failed to run editor '{}': {}", editor, e), true);
        }
    }

    Ok(())
}

fn handle_normal_input(app: &mut App, code: KeyCode, modifiers: KeyModifiers) -> UserAction {
    if app.help_visible {
        match code {
            KeyCode::Char('h') | KeyCode::Esc | KeyCode::Char('q') => {
                app.close_help();
                app.help_scroll = 0;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                app.help_scroll = app.help_scroll.saturating_add(1);
            }
            KeyCode::Up | KeyCode::Char('k') => {
                app.help_scroll = app.help_scroll.saturating_sub(1);
            }
            _ => {}
        }
        return UserAction::None;
    }

    match code {
        KeyCode::Up | KeyCode::Char('k') => app.previous(),
        KeyCode::Down | KeyCode::Char('j') => app.next(),
        KeyCode::Left | KeyCode::BackTab => app.previous_profile(),
        KeyCode::Right | KeyCode::Tab | KeyCode::Char('l') => app.next_profile(),
        KeyCode::Home | KeyCode::Char('g') => app.selected_index = 0,
        KeyCode::End | KeyCode::Char('G') => {
            if !app.providers.is_empty() {
                app.selected_index = app.providers.len() - 1;
            }
        }
        KeyCode::Enter => app.apply_selected_dns(),
        KeyCode::Char('t') => app.test_all_latencies(),
        KeyCode::Char('e') => return UserAction::EditConfig,
        KeyCode::Char('a') => app.start_add_custom(),
        KeyCode::Char('d') | KeyCode::Delete => app.delete_selected(),
        KeyCode::Char('r') => app.reset_dns(),
        KeyCode::Char('R') => app.reset_config_to_defaults(),
        KeyCode::Char('h') => app.toggle_help(),
        KeyCode::Char('q') => app.quit(),
        KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => app.quit(),
        KeyCode::Esc => app.quit(),
        _ => {}
    }

    UserAction::None
}

fn handle_input_mode(app: &mut App, code: KeyCode) {
    match code {
        KeyCode::Char(c) => app.handle_input_char(c),
        KeyCode::Backspace => app.handle_input_backspace(),
        KeyCode::Enter => app.confirm_input(),
        KeyCode::Esc => app.cancel_input(),
        _ => {}
    }
}
