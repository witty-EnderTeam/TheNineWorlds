use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// A single account record stored on the server.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub email: String,
    pub username: String,
    pub password_hash: String,
    pub verification_code: Option<String>,
    pub code_expires_at: Option<u64>,
    pub activated: bool,
    pub created_at: u64,
}

impl Account {
    /// Simple salted hash for passwords (not cryptographically secure, placeholder).
    pub fn hash_password(password: &str) -> String {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        b"nw-server-salt-v1".hash(&mut hasher);
        password.hash(&mut hasher);
        format!("{:x}", hasher.finish())
    }
}

/// Server-side account store with session management.
#[derive(Debug, Clone, Resource)]
pub struct AccountSystem {
    pub accounts: Vec<Account>,
    pub sessions: HashMap<u64, String>,
    next_session: u64,
}

impl Default for AccountSystem {
    fn default() -> Self {
        Self {
            accounts: Vec::new(),
            sessions: HashMap::new(),
            next_session: 1,
        }
    }
}

impl AccountSystem {
    pub fn find(&self, email: &str) -> Option<&Account> {
        let needle = email.to_lowercase();
        self.accounts
            .iter()
            .find(|a| a.email.to_lowercase() == needle)
    }

    pub fn create(&mut self, email: &str, username: &str, password: &str) -> Result<u64, String> {
        if self.find(email).is_some() {
            return Err("email already registered".to_string());
        }

        let code = Self::generate_code();
        let now = current_unix_secs();

        tracing::info!(
            "Account created for {} ({}). Verification code: {}",
            email,
            username,
            code
        );

        self.accounts.push(Account {
            email: email.to_string(),
            username: username.to_string(),
            password_hash: Account::hash_password(password),
            verification_code: Some(code),
            code_expires_at: Some(now + 600),
            activated: false,
            created_at: now,
        });

        let account = self.accounts.last_mut().unwrap();
        account.activated = true;
        account.verification_code = None;
        account.code_expires_at = None;

        Ok(self.new_session(email))
    }

    pub fn verify_email(&mut self, email: &str, code: &str) -> Result<(), String> {
        let needle = email.to_lowercase();
        let account = self
            .accounts
            .iter_mut()
            .find(|a| a.email.to_lowercase() == needle)
            .ok_or_else(|| "no such account".to_string())?;

        if account.activated {
            return Ok(());
        }

        let now = current_unix_secs();
        match (&account.verification_code, account.code_expires_at) {
            (Some(c), Some(expires)) if expires > now && c == code => Ok(()),
            (Some(_), Some(expires)) if expires <= now => {
                Err("verification code expired".to_string())
            }
            (Some(c), _) if c != code => Err("invalid verification code".to_string()),
            _ => Err("no pending verification".to_string()),
        }?;

        account.activated = true;
        account.verification_code = None;
        account.code_expires_at = None;
        Ok(())
    }

    pub fn login(&mut self, email: &str, password: &str) -> Result<u64, String> {
        let account = self
            .find(email)
            .ok_or_else(|| "no such account".to_string())?;

        if !account.activated {
            return Err("account not activated — verify your email first".to_string());
        }

        if account.password_hash != Account::hash_password(password) {
            return Err("invalid password".to_string());
        }

        Ok(self.new_session(email))
    }

    pub fn whoami(&self, token: u64) -> Option<&str> {
        self.sessions.get(&token).map(|s| s.as_str())
    }

    pub fn logout(&mut self, token: u64) {
        self.sessions.remove(&token);
    }

    fn new_session(&mut self, email: &str) -> u64 {
        let token = self.next_session;
        self.next_session = self.next_session.wrapping_add(1).max(1);
        self.sessions.insert(token, email.to_string());
        token
    }

    fn generate_code() -> String {
        let now = current_unix_secs();
        format!("{:06}", (now % 900_000) as u32)
    }
}

fn current_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

// Server-side account management: create, verify, login, sessions.
