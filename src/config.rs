use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::dns::DnsProvider;

pub const DEFAULT_CONFIG_TOML: &str = r#"# dns-switcher configuration
# Customize DNS providers or add profiles (e.g. Standard, Security, Family).
# Press 'e' in dns-switcher to open this file in your editor ($EDITOR).
# Press 'R' in dns-switcher to reset this configuration to default.

[[providers]]
name = "Cloudflare"
description = "Cloudflare 1.1.1.1 public DNS resolver"

  [[providers.profiles]]
  name = "Standard"
  primary = "1.1.1.1"
  secondary = "1.0.0.1"
  description = "No filtering, maximum speed and privacy"

  [[providers.profiles]]
  name = "Security"
  primary = "1.1.1.2"
  secondary = "1.0.0.2"
  description = "Blocks malware and phishing domains"

  [[providers.profiles]]
  name = "Family"
  primary = "1.1.1.3"
  secondary = "1.0.0.3"
  description = "Blocks malware and adult content"

[[providers]]
name = "AdGuard"
description = "AdGuard DNS with ad, tracker, and malware blocking"

  [[providers.profiles]]
  name = "Default"
  primary = "94.140.14.14"
  secondary = "94.140.15.15"
  description = "Blocks ads, trackers, and malicious domains"

  [[providers.profiles]]
  name = "Non-filtering"
  primary = "94.140.14.140"
  secondary = "94.140.15.141"
  description = "Standard DNS without ad blocking"

  [[providers.profiles]]
  name = "Family"
  primary = "94.140.14.15"
  secondary = "94.140.15.16"
  description = "Blocks ads, trackers, malware, and adult content"

[[providers]]
name = "Quad9"
description = "Quad9 secure and private DNS"

  [[providers.profiles]]
  name = "Default"
  primary = "9.9.9.9"
  secondary = "149.112.112.112"
  description = "Malware blocking with threat intelligence and DNSSEC"

  [[providers.profiles]]
  name = "Unsecured"
  primary = "9.9.9.10"
  secondary = "149.112.112.10"
  description = "No malware blocking or DNSSEC validation"

[[providers]]
name = "Google"
primary = "8.8.8.8"
secondary = "8.8.4.4"
description = "Google Public DNS"

[[providers]]
name = "OpenDNS"
description = "Cisco OpenDNS"

  [[providers.profiles]]
  name = "Home"
  primary = "208.67.222.222"
  secondary = "208.67.220.220"
  description = "Reliable DNS with customizable filtering"

  [[providers.profiles]]
  name = "FamilyShield"
  primary = "208.67.222.123"
  secondary = "208.67.220.123"
  description = "Pre-configured adult content blocking"
"#;

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Config {
    #[serde(default)]
    pub providers: Vec<DnsProvider>,
}

#[derive(Debug, Deserialize)]
struct LegacyConfig {
    #[serde(default)]
    custom_providers: Vec<LegacyCustomProvider>,
}

#[derive(Debug, Deserialize)]
struct LegacyCustomProvider {
    name: String,
    primary: String,
    secondary: String,
}

impl Default for Config {
    fn default() -> Self {
        Self::default_config()
    }
}

impl Config {
    pub fn default_config() -> Self {
        let mut cfg: Config = toml::from_str(DEFAULT_CONFIG_TOML)
            .expect("Embedded default configuration must be valid TOML");
        for p in &mut cfg.providers {
            p.normalize();
        }
        cfg
    }

    pub fn config_dir() -> Result<PathBuf> {
        let config_dir = dirs::config_dir()
            .context("Could not find configuration directory")?
            .join("dns-switcher");

        if !config_dir.exists() {
            fs::create_dir_all(&config_dir).context("Failed to create config directory")?;
        }

        Ok(config_dir)
    }

    pub fn config_path() -> Result<PathBuf> {
        Ok(Self::config_dir()?.join("config.toml"))
    }

    pub fn legacy_config_path() -> Result<PathBuf> {
        Ok(Self::config_dir()?.join("config.json"))
    }

    pub fn load() -> Result<Self> {
        let toml_path = Self::config_path()?;

        if toml_path.exists() {
            let content = fs::read_to_string(&toml_path).context("Failed to read config.toml")?;
            let mut cfg: Config =
                toml::from_str(&content).context("Failed to parse config.toml syntax")?;
            for p in &mut cfg.providers {
                p.normalize();
            }
            return Ok(cfg);
        }

        // Check if legacy config.json exists to migrate custom providers
        let legacy_path = Self::legacy_config_path()?;
        if legacy_path.exists() {
            if let Ok(content) = fs::read_to_string(&legacy_path) {
                if let Ok(legacy) = serde_json::from_str::<LegacyConfig>(&content) {
                    let mut cfg = Self::default_config();
                    for custom in legacy.custom_providers {
                        cfg.providers.push(DnsProvider::custom(
                            custom.name,
                            custom.primary,
                            custom.secondary,
                        ));
                    }
                    let _ = cfg.save();
                    let _ = fs::rename(&legacy_path, legacy_path.with_extension("json.bak"));
                    return Ok(cfg);
                }
            }
        }

        // Neither exists: create default config.toml
        let _ = fs::write(&toml_path, DEFAULT_CONFIG_TOML);
        Ok(Self::default_config())
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::config_path()?;
        let content = toml::to_string_pretty(self).context("Failed to serialize config to TOML")?;
        fs::write(&path, content).context("Failed to write config file")?;
        Ok(())
    }

    pub fn reset_to_defaults(&mut self) -> Result<()> {
        let path = Self::config_path()?;
        fs::write(&path, DEFAULT_CONFIG_TOML).context("Failed to write default config.toml")?;
        *self = Self::default_config();
        Ok(())
    }

    pub fn add_custom_provider(
        &mut self,
        name: String,
        primary: String,
        secondary: String,
    ) -> Result<DnsProvider> {
        let provider = DnsProvider::custom(name, primary, secondary);
        self.providers.push(provider.clone());
        self.save()?;
        Ok(provider)
    }

    pub fn remove_provider_at(&mut self, index: usize) -> Result<Option<DnsProvider>> {
        if index < self.providers.len() {
            let removed = self.providers.remove(index);
            self.save()?;
            Ok(Some(removed))
        } else {
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config_parsing() {
        let cfg = Config::default_config();
        assert!(!cfg.providers.is_empty());

        let cloudflare = cfg.providers.iter().find(|p| p.name == "Cloudflare");
        assert!(cloudflare.is_some());
        let cf = cloudflare.unwrap();
        assert_eq!(cf.profiles.len(), 3);
        assert_eq!(cf.profiles[0].name, "Standard");
        assert_eq!(cf.profiles[1].name, "Security");
        assert_eq!(cf.profiles[2].name, "Family");

        let google = cfg.providers.iter().find(|p| p.name == "Google");
        assert!(google.is_some());
        let g = google.unwrap();
        assert_eq!(g.primary(), "8.8.8.8");
    }
}
