//! The system credential store the engine writes account secrets to.

use std::sync::Arc;

use mailx_core::secrets::{SecretStore, SecretStoreError, SecretValue};

/// Windows keeps one Credential Manager item per secret; macOS uses the login
/// keychain and Linux the Secret Service, both through `keyring`.
const SERVICE: &str = "MailNative";

pub fn system_store() -> Arc<dyn SecretStore> {
    Arc::new(SystemStore)
}

struct SystemStore;

fn entry(key: &str) -> Result<keyring::Entry, SecretStoreError> {
    keyring::Entry::new(SERVICE, key).map_err(|_| SecretStoreError::Unavailable)
}

impl SecretStore for SystemStore {
    fn get(&self, key: &str) -> Result<Option<SecretValue>, SecretStoreError> {
        match entry(key)?.get_password() {
            Ok(value) => Ok(Some(SecretValue::new(value))),
            // A confirmed absence, never a temporary failure.
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(SecretStoreError::Unavailable),
        }
    }

    fn set(&self, key: &str, value: &SecretValue) -> Result<(), SecretStoreError> {
        entry(key)?
            .set_password(value.expose_secret())
            .map_err(|_| SecretStoreError::Failed)
    }

    fn delete(&self, key: &str) -> Result<(), SecretStoreError> {
        match entry(key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(SecretStoreError::Failed),
        }
    }
}
