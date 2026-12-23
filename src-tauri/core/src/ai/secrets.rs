//! API keys in the operating system's credential store: Credential Manager on
//! Windows, Keychain on macOS, Secret Service on Linux. There is deliberately no
//! plain-text fallback.

use std::fmt;

use keyring::{Entry, Error};

use super::AiError;

const SERVICE: &str = "LeadFlow AI";

/// A key that cannot be printed by accident.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(hidden)")
    }
}

pub trait SecretStore: Send + Sync {
    fn get(&self, id: &str) -> Result<Option<Secret>, AiError>;
    fn set(&self, id: &str, secret: &Secret) -> Result<(), AiError>;
    fn delete(&self, id: &str) -> Result<(), AiError>;
}

pub struct OsSecretStore;

/// Only the kind of failure is kept: some of these errors carry the stored bytes.
fn storage(error: Error) -> AiError {
    AiError::KeyStorage(
        match error {
            Error::NoStorageAccess(_) => "access was denied or it is locked",
            Error::TooLong(..) => "the key is too long",
            Error::NoDefaultStore | Error::NotSupportedByStore(_) => "this system has no credential store",
            _ => "the operation failed",
        }
        .into(),
    )
}

impl SecretStore for OsSecretStore {
    fn get(&self, id: &str) -> Result<Option<Secret>, AiError> {
        match Entry::new(SERVICE, id).and_then(|e| e.get_password()) {
            Ok(value) => Ok(Some(Secret(value))),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(storage(error)),
        }
    }

    fn set(&self, id: &str, secret: &Secret) -> Result<(), AiError> {
        Entry::new(SERVICE, id).and_then(|e| e.set_password(secret.expose())).map_err(storage)
    }

    fn delete(&self, id: &str) -> Result<(), AiError> {
        match Entry::new(SERVICE, id).and_then(|e| e.delete_credential()) {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(error) => Err(storage(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_not_printable() {
        assert_eq!(format!("{:?}", Secret::new("sk-123")), "Secret(hidden)");
    }

    /// Uses the real credential store of the machine running the tests.
    #[test]
    #[cfg_attr(target_os = "linux", ignore = "needs a desktop session with a secret service")]
    fn os_store_round_trip() {
        let id = format!("test-{}", crate::db::new_id());
        assert!(OsSecretStore.get(&id).unwrap().is_none());
        OsSecretStore.set(&id, &Secret::new("sk-test")).unwrap();
        assert_eq!(OsSecretStore.get(&id).unwrap().unwrap().expose(), "sk-test");
        OsSecretStore.delete(&id).unwrap();
        OsSecretStore.delete(&id).unwrap();
        assert!(OsSecretStore.get(&id).unwrap().is_none());
    }
}
