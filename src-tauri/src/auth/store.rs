//! Ablage der Geheimnisse im Schlüsselbund des Systems (Secret Service): je
//! Konto das Refresh-Token von Microsoft oder Google oder das Passwort für IMAP.
//!
//! Das Access-Token bleibt nur im Speicher. In Datenbank und Logs landet nichts davon.

use super::AuthError;

const SERVICE: &str = "io.github.BitShiftDev.daylane";

/// Geheimnisablage je Konto. Die Aufrufe blockieren und laufen deshalb
/// über `spawn_blocking`, siehe [`super::Session`].
pub trait SecretStore: Send + Sync + 'static {
    fn load(&self, account_id: &str) -> Result<Option<String>, AuthError>;
    fn save(&self, account_id: &str, secret: &str) -> Result<(), AuthError>;
    fn delete(&self, account_id: &str) -> Result<(), AuthError>;
}

/// Secret Service über D-Bus (GNOME Keyring, KWallet, KeePassXC).
pub struct KeyringStore;

impl KeyringStore {
    /// Richtet den Secret Service als Standardablage ein. Einmal beim Start aufrufen.
    pub fn init() -> Result<Self, AuthError> {
        #[cfg(all(
            unix,
            not(any(target_os = "macos", target_os = "ios", target_os = "android"))
        ))]
        {
            let store = zbus_secret_service_keyring_store::Store::new().map_err(keyring_error)?;
            keyring_core::set_default_store(store);
            Ok(Self)
        }
        #[cfg(not(all(
            unix,
            not(any(target_os = "macos", target_os = "ios", target_os = "android"))
        )))]
        Err(AuthError::Keyring(
            crate::texts::auth::only_secret_service().into(),
        ))
    }

    fn entry(account_id: &str) -> Result<keyring_core::Entry, AuthError> {
        keyring_core::Entry::new(SERVICE, account_id).map_err(keyring_error)
    }
}

impl SecretStore for KeyringStore {
    fn load(&self, account_id: &str) -> Result<Option<String>, AuthError> {
        match Self::entry(account_id)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(keyring_error(e)),
        }
    }

    fn save(&self, account_id: &str, secret: &str) -> Result<(), AuthError> {
        Self::entry(account_id)?
            .set_password(secret)
            .map_err(keyring_error)
    }

    fn delete(&self, account_id: &str) -> Result<(), AuthError> {
        match Self::entry(account_id)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(keyring_error(e)),
        }
    }
}

fn keyring_error(e: keyring_core::Error) -> AuthError {
    AuthError::Keyring(e.to_string())
}

/// Ablage im Speicher für Tests.
#[cfg(test)]
#[derive(Default)]
pub struct MemoryStore(pub std::sync::Mutex<std::collections::HashMap<String, String>>);

#[cfg(test)]
impl SecretStore for MemoryStore {
    fn load(&self, account_id: &str) -> Result<Option<String>, AuthError> {
        Ok(self.0.lock().unwrap().get(account_id).cloned())
    }
    fn save(&self, account_id: &str, secret: &str) -> Result<(), AuthError> {
        self.0
            .lock()
            .unwrap()
            .insert(account_id.to_owned(), secret.to_owned());
        Ok(())
    }
    fn delete(&self, account_id: &str) -> Result<(), AuthError> {
        self.0.lock().unwrap().remove(account_id);
        Ok(())
    }
}
