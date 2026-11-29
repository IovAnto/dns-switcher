use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DnsProfile {
    pub name: String,
    pub primary: String,
    #[serde(default)]
    pub secondary: String,
    #[serde(default)]
    pub description: Option<String>,
}

impl DnsProfile {
    #[cfg(test)]
    pub fn new(
        name: impl Into<String>,
        primary: impl Into<String>,
        secondary: impl Into<String>,
        description: Option<String>,
    ) -> Self {
        Self {
            name: name.into(),
            primary: primary.into(),
            secondary: secondary.into(),
            description,
        }
    }

    /// Return DNS IPs formatted for backend commands
    pub fn dns_string(&self) -> String {
        let p = self.primary.trim();
        let s = self.secondary.trim();
        if s.is_empty() {
            p.to_string()
        } else {
            format!("{} {}", p, s)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DnsProvider {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub profiles: Vec<DnsProfile>,
    // For single-profile shorthand in TOML
    #[serde(default)]
    pub primary: Option<String>,
    #[serde(default)]
    pub secondary: Option<String>,
    // Transient index for selected profile in UI
    #[serde(skip)]
    pub selected_profile_index: usize,
}

impl DnsProvider {
    /// Normalize provider: auto-generate id if empty, synthesize profile if top-level IPs provided.
    pub fn normalize(&mut self) {
        if self.id.trim().is_empty() {
            self.id = self.name.to_lowercase().replace(' ', "_");
        }

        if self.profiles.is_empty() {
            let primary = self.primary.take().unwrap_or_default();
            let secondary = self.secondary.take().unwrap_or_default();
            if !primary.trim().is_empty() {
                self.profiles.push(DnsProfile {
                    name: "Default".to_string(),
                    primary,
                    secondary,
                    description: self.description.clone(),
                });
            }
        }

        if !self.profiles.is_empty() && self.selected_profile_index >= self.profiles.len() {
            self.selected_profile_index = 0;
        }
    }

    /// Create custom DNS provider with a default profile
    pub fn custom(name: String, primary: String, secondary: String) -> Self {
        let id = format!("custom_{}", name.to_lowercase().replace(' ', "_"));
        let profile = DnsProfile {
            name: "Default".to_string(),
            primary,
            secondary,
            description: None,
        };

        Self {
            id,
            name,
            description: None,
            profiles: vec![profile],
            primary: None,
            secondary: None,
            selected_profile_index: 0,
        }
    }

    /// Return reference to currently active profile
    pub fn active_profile(&self) -> Option<&DnsProfile> {
        if self.profiles.is_empty() {
            None
        } else {
            let idx = self.selected_profile_index.min(self.profiles.len() - 1);
            Some(&self.profiles[idx])
        }
    }

    /// Cycle to next profile
    pub fn next_profile(&mut self) {
        if self.profiles.len() > 1 {
            self.selected_profile_index = (self.selected_profile_index + 1) % self.profiles.len();
        }
    }

    /// Cycle to previous profile
    pub fn previous_profile(&mut self) {
        if self.profiles.len() > 1 {
            if self.selected_profile_index == 0 {
                self.selected_profile_index = self.profiles.len() - 1;
            } else {
                self.selected_profile_index -= 1;
            }
        }
    }

    /// Primary IP of the active profile
    pub fn primary(&self) -> &str {
        self.active_profile()
            .map(|p| p.primary.as_str())
            .unwrap_or("")
    }

    /// Secondary IP of the active profile
    pub fn secondary(&self) -> &str {
        self.active_profile()
            .map(|p| p.secondary.as_str())
            .unwrap_or("")
    }

    /// Return DNS IPs formatted for backend commands
    pub fn dns_string(&self) -> String {
        self.active_profile()
            .map(|p| p.dns_string())
            .unwrap_or_default()
    }
}

pub fn is_valid_ip(ip: &str) -> bool {
    let parts: Vec<&str> = ip.split('.').collect();
    if parts.len() != 4 {
        return false;
    }

    for part in parts {
        match part.parse::<u8>() {
            Ok(_) => continue,
            Err(_) => return false,
        }
    }

    true
}

/// Validate DNS input string (one or two IPs)
pub fn validate_dns_input(input: &str) -> Result<(String, String), &'static str> {
    let trimmed = input.trim();
    let parts: Vec<&str> = trimmed.split_whitespace().collect();

    match parts.len() {
        1 => {
            if is_valid_ip(parts[0]) {
                Ok((parts[0].to_string(), String::new()))
            } else {
                Err("Invalid IP address format")
            }
        }
        2 => {
            if is_valid_ip(parts[0]) && is_valid_ip(parts[1]) {
                Ok((parts[0].to_string(), parts[1].to_string()))
            } else {
                Err("Invalid IP address format")
            }
        }
        _ => Err("Enter one or two IP addresses separated by space"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_profile_dns_string() {
        let p1 = DnsProfile::new("Test", "1.1.1.1", "1.0.0.1", None);
        assert_eq!(p1.dns_string(), "1.1.1.1 1.0.0.1");

        let p2 = DnsProfile::new("Single", "8.8.8.8", "", None);
        assert_eq!(p2.dns_string(), "8.8.8.8");
    }

    #[test]
    fn test_provider_normalize_and_cycle() {
        let mut provider = DnsProvider {
            id: String::new(),
            name: "Cloudflare".to_string(),
            description: None,
            profiles: vec![
                DnsProfile::new("Standard", "1.1.1.1", "1.0.0.1", None),
                DnsProfile::new("Security", "1.1.1.2", "1.0.0.2", None),
            ],
            primary: None,
            secondary: None,
            selected_profile_index: 0,
        };
        provider.normalize();
        assert_eq!(provider.id, "cloudflare");
        assert_eq!(provider.primary(), "1.1.1.1");

        provider.next_profile();
        assert_eq!(provider.primary(), "1.1.1.2");

        provider.next_profile();
        assert_eq!(provider.primary(), "1.1.1.1");

        provider.previous_profile();
        assert_eq!(provider.primary(), "1.1.1.2");
    }
}
