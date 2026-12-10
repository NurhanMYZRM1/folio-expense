use crate::error::{AppError, Result};
use zeroize::Zeroizing;
pub trait SecretStore: Send + Sync {
    fn get(&self) -> Result<Option<Zeroizing<String>>>;
    fn set(&self, value: &str) -> Result<()>;
    fn delete(&self) -> Result<()>;
}

/// Creates a credential entry, installing the platform store on first use. keyring-core
/// has no default store until one is set, so every entry goes through here.
pub fn entry(service: &str, account: &str) -> keyring_core::Result<keyring_core::Entry> {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        // A store installed beforehand (a test double) is left alone.
        if keyring_core::get_default_store().is_some() {
            return;
        }
        #[cfg(target_os = "macos")]
        let store = apple_native_keyring_store::keychain::Store::new();
        #[cfg(target_os = "ios")]
        let store = apple_native_keyring_store::protected::Store::new();
        #[cfg(target_os = "windows")]
        let store = windows_native_keyring_store::Store::new();
        // Linux and Android have no store here (keyring 3 fell back to its in-memory mock too).
        #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
        let store = keyring_core::mock::Store::new();
        if let Ok(store) = store {
            keyring_core::set_default_store(store);
        }
    });
    keyring_core::Entry::new(service, account)
}

pub struct OsSecretStore;
impl OsSecretStore {
    #[cfg(not(target_os = "android"))]
    fn entry() -> Result<keyring_core::Entry> {
        entry("com.folio.expenses", "vision-api-key").map_err(|_| {
            AppError::new(
                "CredentialError",
                "The operating system credential store is unavailable.",
            )
        })
    }
}
impl SecretStore for OsSecretStore {
    fn get(&self) -> Result<Option<Zeroizing<String>>> {
        #[cfg(target_os = "android")]
        return crate::mobile_jni::get_secret();
        #[cfg(not(target_os = "android"))]
        Self::entry()?.get()
    }
    fn set(&self, value: &str) -> Result<()> {
        #[cfg(target_os = "android")]
        return crate::mobile_jni::set_secret(value);
        #[cfg(not(target_os = "android"))]
        Self::entry()?.set(value)
    }
    fn delete(&self) -> Result<()> {
        #[cfg(target_os = "android")]
        return crate::mobile_jni::delete_secret();
        #[cfg(not(target_os = "android"))]
        Self::entry()?.delete()
    }
}
// Shared implementation lets explicit platform checks exercise the exact production
// credential operations with a disposable entry, without replacing the user's key.
impl SecretStore for keyring_core::Entry {
    fn get(&self) -> Result<Option<Zeroizing<String>>> {
        match self.get_password() {
            Ok(v) => Ok(Some(Zeroizing::new(v))),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(_) => Err(AppError::new(
                "CredentialError",
                "Unable to read the OS credential store. Offline extraction remains available.",
            )),
        }
    }
    fn set(&self, value: &str) -> Result<()> {
        self.set_password(value).map_err(|_| {
            AppError::new(
                "CredentialError",
                "Unable to save the credential in the OS credential store.",
            )
        })
    }
    fn delete(&self) -> Result<()> {
        match self.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(_) => Err(AppError::new(
                "CredentialError",
                "Unable to delete the OS credential.",
            )),
        }
    }
}

#[cfg(feature = "test-support")]
pub fn verification_store(id: &str) -> Result<impl SecretStore> {
    uuid::Uuid::parse_str(id).map_err(|_| AppError::invalid("Invalid verification ID."))?;
    entry("com.folio.expenses.verification", id).map_err(|_| {
        AppError::new(
            "CredentialError",
            "Cannot open the verification vault entry.",
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_maps_missing_to_none_and_delete_is_idempotent() {
        // The mock goes in first so this never touches a real credential store.
        keyring_core::set_default_store(keyring_core::mock::Store::new().unwrap());
        let vault = entry("depcheck-unit", "probe").unwrap();
        assert!(vault.get().unwrap().is_none());
        vault.set("one").unwrap();
        vault.set("two").unwrap();
        assert_eq!(
            vault.get().unwrap().as_deref().map(String::as_str),
            Some("two")
        );
        vault.delete().unwrap();
        assert!(vault.get().unwrap().is_none());
        vault.delete().unwrap();
    }
}
