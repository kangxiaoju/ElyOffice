use std::{collections::HashMap, sync::Mutex};

use crate::{Error, Result};

/// A secret store backend, or a test double.
pub trait Backend: Send + Sync {
    fn get(&self, name: &str) -> std::result::Result<Option<String>, String>;
    fn set(&self, name: &str, secret: &str) -> std::result::Result<(), String>;
    fn delete(&self, name: &str) -> std::result::Result<(), String>;
    fn resolve_binding(&self, _binding: &str) -> std::result::Result<String, String> {
        Err("credential binding resolver is unavailable".into())
    }
    /// Store opaque non-secret binding metadata, never a password.
    fn set_binding(&self, _name: &str, _binding: &str) -> std::result::Result<(), String> {
        Err("credential bindings are not supported by this host".into())
    }
}

/// The system credential store (§18.2).
pub struct Keyring;

const SERVICE: &str = "ElyMail";

impl Backend for Keyring {
    fn get(&self, name: &str) -> std::result::Result<Option<String>, String> {
        match entry(name)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(err.to_string()),
        }
    }

    fn set(&self, name: &str, secret: &str) -> std::result::Result<(), String> {
        entry(name)?
            .set_password(secret)
            .map_err(|err| err.to_string())
    }

    fn delete(&self, name: &str) -> std::result::Result<(), String> {
        match entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(err.to_string()),
        }
    }
}

fn entry(name: &str) -> std::result::Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, name).map_err(|err| err.to_string())
}

/// Where a kept secret lives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kept {
    System,
    /// The system store refused; gone when the app quits.
    Session(String),
}

/// Passwords and refresh tokens: system store, else memory.
pub struct Vault {
    backend: Box<dyn Backend>,
    session: Mutex<HashMap<String, String>>,
}

impl Vault {
    pub fn system() -> Self {
        Self::new(Box::new(Keyring))
    }

    pub fn new(backend: Box<dyn Backend>) -> Self {
        Self {
            backend,
            session: Mutex::new(HashMap::new()),
        }
    }

    /// Persist a host credential reference without falling back to a plaintext session copy.
    pub fn put_binding(&self, name: &str, binding: &str) -> Result<Kept> {
        self.backend.set_binding(name, binding).map_err(Error::Vault)?;
        self.session().remove(name);
        Ok(Kept::System)
    }
    pub fn resolve_binding(&self, binding: &str) -> Result<String> {
        self.backend.resolve_binding(binding).map_err(Error::Vault)
    }

    /// Stores a secret; never on disk outside the system store.
    pub fn put(&self, name: &str, secret: &str) -> Kept {
        self.session().remove(name);
        match self.backend.set(name, secret) {
            Ok(()) => {
                log::info!("vault: {name} kept in the system store");
                Kept::System
            }
            Err(reason) => {
                log::warn!("vault: system store refused {name}, this session only: {reason}");
                self.session().insert(name.to_owned(), secret.to_owned());
                Kept::Session(reason)
            }
        }
    }

    /// The secret, None when never stored.
    pub fn get(&self, name: &str) -> Result<Option<String>> {
        if let Some(secret) = self.session().get(name) {
            return Ok(Some(secret.clone()));
        }
        self.backend
            .get(name)
            .map_err(|reason| Error::Vault(format!("reading {name}: {reason}")))
    }

    /// A refused delete keeps the session copy too.
    pub fn remove(&self, name: &str) -> Result<()> {
        self.backend
            .delete(name)
            .map_err(|reason| Error::Vault(format!("deleting {name}: {reason}")))?;
        self.session().remove(name);
        Ok(())
    }

    fn session(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        self.session.lock().expect("vault lock")
    }
}

#[cfg(test)]
mod binding_tests {
    use super::{Backend, Kept, Vault};
    use std::sync::Mutex;

    #[derive(Default)]
    struct Host(Mutex<Option<String>>);

    impl Backend for Host {
        fn get(&self, _: &str) -> Result<Option<String>, String> {
            self.0.lock().unwrap().as_deref().map(|id| self.resolve_binding(id)).transpose()
        }
        fn set(&self, _: &str, value: &str) -> Result<(), String> {
            assert_eq!(value, "old-session");
            Err("session only".into())
        }
        fn delete(&self, _: &str) -> Result<(), String> {
            self.0.lock().unwrap().take();
            Ok(())
        }
        fn set_binding(&self, _: &str, id: &str) -> Result<(), String> {
            if id != "fixture-id" { return Err("not available".into()); }
            *self.0.lock().unwrap() = Some(id.into());
            Ok(())
        }
        fn resolve_binding(&self, id: &str) -> Result<String, String> {
            if id == "fixture-id" { Ok("host-value".into()) } else { Err("missing".into()) }
        }
    }

    #[test]
    fn binding_failure_does_not_fall_back_to_plaintext() {
        let vault = Vault::new(Box::<Host>::default());
        assert!(vault.put_binding("account", "unavailable").is_err());
        assert!(vault.get("account").unwrap().is_none());
        assert!(vault.resolve_binding("unavailable").is_err());
    }

    #[test]
    fn binding_success_replaces_old_session_after_failure() {
        let vault = Vault::new(Box::<Host>::default());
        assert!(matches!(vault.put("account", "old-session"), Kept::Session(_)));
        assert!(vault.put_binding("account", "missing").is_err());
        assert_eq!(vault.get("account").unwrap().as_deref(), Some("old-session"));
        assert!(matches!(vault.put_binding("account", "fixture-id"), Ok(Kept::System)));
        assert_eq!(vault.get("account").unwrap().as_deref(), Some("host-value"));
    }
}
