use anyhow::Result;
use std::collections::HashMap;
use std::time::Instant;

use crate::config::Config;
use crate::dns::{test_dns_latency, validate_dns_input, DnsManager, DnsProvider};

#[derive(Debug, Clone, PartialEq)]
pub enum AppMode {
    Normal,
    AddingCustomName,
    AddingCustomIp,
}

pub struct App {
    pub running: bool,
    pub mode: AppMode,
    pub providers: Vec<DnsProvider>,
    pub selected_index: usize,
    // Current active DNS primary IP (if detected).
    pub active_dns: Option<String>,
    // Measured latency per IP address.
    pub latencies: HashMap<String, u64>,
    // Shared input buffer used by modal input modes.
    pub input_buffer: String,
    // Temporary storage between name and IP input steps.
    pub temp_custom_name: String,
    pub status_message: Option<String>,
    pub is_error: bool,
    pub message_time: Option<Instant>,
    pub is_loading: bool,
    pub help_visible: bool,
    pub help_scroll: u16,
    pub show_help_footer: bool,
    config: Config,
    dns_manager: DnsManager,
}

impl App {
    pub fn new(show_help_footer: bool) -> Result<Self> {
        let config = Config::load().unwrap_or_default();
        let mut providers = config.providers.clone();

        let dns_manager = DnsManager::new();
        let active_dns = dns_manager.get_current_dns().ok().flatten();

        let mut selected_index = 0;
        if let Some(ref current_ip) = active_dns {
            for (p_idx, provider) in providers.iter_mut().enumerate() {
                if let Some(prof_idx) = provider
                    .profiles
                    .iter()
                    .position(|p| &p.primary == current_ip || &p.secondary == current_ip)
                {
                    provider.selected_profile_index = prof_idx;
                    selected_index = p_idx;
                    break;
                }
            }
        }

        Ok(Self {
            running: true,
            mode: AppMode::Normal,
            providers,
            selected_index,
            active_dns,
            latencies: HashMap::new(),
            input_buffer: String::new(),
            temp_custom_name: String::new(),
            status_message: None,
            is_error: false,
            message_time: None,
            is_loading: false,
            help_visible: false,
            help_scroll: 0,
            show_help_footer,
            config,
            dns_manager,
        })
    }

    pub fn next(&mut self) {
        if self.providers.is_empty() {
            return;
        }

        if self.selected_index >= self.providers.len() - 1 {
            self.selected_index = 0;
        } else {
            self.selected_index += 1;
        }
    }

    pub fn previous(&mut self) {
        if self.providers.is_empty() {
            return;
        }

        if self.selected_index == 0 {
            self.selected_index = self.providers.len() - 1;
        } else {
            self.selected_index -= 1;
        }
    }

    pub fn next_profile(&mut self) {
        if let Some(provider) = self.providers.get_mut(self.selected_index) {
            provider.next_profile();
        }
    }

    pub fn previous_profile(&mut self) {
        if let Some(provider) = self.providers.get_mut(self.selected_index) {
            provider.previous_profile();
        }
    }

    pub fn quit(&mut self) {
        self.running = false;
    }

    pub fn toggle_help(&mut self) {
        self.help_visible = !self.help_visible;
    }

    pub fn close_help(&mut self) {
        self.help_visible = false;
    }

    pub fn selected_provider(&self) -> Option<&DnsProvider> {
        self.providers.get(self.selected_index)
    }

    pub fn apply_selected_dns(&mut self) {
        let Some(provider) = self.selected_provider().cloned() else {
            return;
        };

        self.is_loading = true;
        self.status_message = None;

        let dns_string = provider.dns_string();
        let primary_ip = provider.primary().to_string();
        let profile_name = provider
            .active_profile()
            .map(|p| p.name.clone())
            .unwrap_or_default();

        match self.dns_manager.set_dns(&dns_string) {
            Ok(()) => {
                self.active_dns = Some(primary_ip);
                let label = if provider.profiles.len() > 1 && profile_name != "Default" {
                    format!("{} ({})", provider.name, profile_name)
                } else {
                    provider.name
                };
                self.show_message(format!("DNS changed to {}", label), false);
            }
            Err(e) => {
                self.show_message(format!("Failed to change DNS: {}", e), true);
            }
        }

        self.is_loading = false;
    }

    pub fn reset_dns(&mut self) {
        self.is_loading = true;

        match self.dns_manager.reset_dns() {
            Ok(()) => {
                self.active_dns = None;
                self.show_message("DNS reset to ISP default".to_string(), false);

                // Re-read actual state from system after reset.
                if let Ok(Some(ip)) = self.dns_manager.get_current_dns() {
                    self.active_dns = Some(ip);
                }
            }
            Err(e) => {
                self.show_message(format!("Failed to reset DNS: {}", e), true);
            }
        }

        self.is_loading = false;
    }

    pub fn refresh_active_dns(&mut self) {
        if let Ok(dns) = self.dns_manager.get_current_dns() {
            self.active_dns = dns;
        }
    }

    pub fn reload_config(&mut self) -> Result<()> {
        let config = Config::load()?;
        self.config = config;
        self.providers = self.config.providers.clone();
        if self.selected_index >= self.providers.len() && !self.providers.is_empty() {
            self.selected_index = self.providers.len() - 1;
        }
        self.show_message("Configuration reloaded".to_string(), false);
        Ok(())
    }

    pub fn reset_config_to_defaults(&mut self) {
        match self.config.reset_to_defaults() {
            Ok(()) => {
                self.providers = self.config.providers.clone();
                self.selected_index = 0;
                self.show_message("Configuration reset to default template".to_string(), false);
            }
            Err(e) => {
                self.show_message(format!("Failed to reset configuration: {}", e), true);
            }
        }
    }

    pub fn test_all_latencies(&mut self) {
        self.is_loading = true;
        self.latencies.clear();

        for provider in &self.providers {
            for profile in &provider.profiles {
                if !profile.primary.is_empty() && !self.latencies.contains_key(&profile.primary) {
                    if let Ok(ms) = test_dns_latency(&profile.primary) {
                        self.latencies.insert(profile.primary.clone(), ms);
                    }
                }
            }
        }

        self.is_loading = false;
        self.show_message("Speed test completed".to_string(), false);
    }

    pub fn start_add_custom(&mut self) {
        self.mode = AppMode::AddingCustomName;
        self.input_buffer.clear();
        self.temp_custom_name.clear();
    }

    pub fn handle_input_char(&mut self, c: char) {
        self.input_buffer.push(c);
    }

    pub fn handle_input_backspace(&mut self) {
        self.input_buffer.pop();
    }

    pub fn confirm_input(&mut self) {
        match self.mode {
            AppMode::AddingCustomName => {
                if self.input_buffer.trim().is_empty() {
                    self.show_message("Name cannot be empty".to_string(), true);
                    return;
                }

                self.temp_custom_name = self.input_buffer.trim().to_string();
                self.input_buffer.clear();
                self.mode = AppMode::AddingCustomIp;
            }
            AppMode::AddingCustomIp => match validate_dns_input(&self.input_buffer) {
                Ok((primary, secondary)) => {
                    match self.config.add_custom_provider(
                        self.temp_custom_name.clone(),
                        primary,
                        secondary,
                    ) {
                        Ok(provider) => {
                            self.providers.push(provider);
                            self.show_message(
                                format!("Added DNS provider: {}", self.temp_custom_name),
                                false,
                            );
                        }
                        Err(e) => {
                            self.show_message(format!("Failed to save: {}", e), true);
                        }
                    }

                    self.cancel_input();
                }
                Err(msg) => {
                    self.show_message(msg.to_string(), true);
                }
            },
            AppMode::Normal => {}
        }
    }

    pub fn cancel_input(&mut self) {
        self.mode = AppMode::Normal;
        self.input_buffer.clear();
        self.temp_custom_name.clear();
    }

    pub fn delete_selected(&mut self) {
        if self.providers.is_empty() {
            return;
        }

        let name = self.providers[self.selected_index].name.clone();

        match self.config.remove_provider_at(self.selected_index) {
            Ok(Some(_)) => {
                self.providers.remove(self.selected_index);

                if self.selected_index >= self.providers.len() && self.selected_index > 0 {
                    self.selected_index -= 1;
                }

                self.show_message(format!("Deleted: {}", name), false);
            }
            Ok(None) => {}
            Err(e) => {
                self.show_message(format!("Failed to delete: {}", e), true);
            }
        }
    }

    pub fn show_message(&mut self, msg: String, is_error: bool) {
        self.status_message = Some(msg);
        self.is_error = is_error;
        self.message_time = Some(Instant::now());
    }

    pub fn dismiss_message(&mut self) {
        self.status_message = None;
        self.is_error = false;
        self.message_time = None;
    }

    pub fn check_message_timeout(&mut self) {
        if let Some(time) = self.message_time {
            if time.elapsed().as_secs() >= 3 {
                self.dismiss_message();
            }
        }
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new(true).expect("Failed to initialize app")
    }
}
