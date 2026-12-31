//! The system keyring the core keeps server Accounts' secrets in.

use std::sync::Arc;

use freecal_core::Keyring;
#[cfg(not(target_os = "linux"))]
use freecal_core::KeyringError;

use crate::app_id::AppId;

/// The keyring of this system, for the app `app_id`, which the user sees as
/// `app_name`. The schema made from the app ID, by which every request
/// searches, keeps FreeCal and FreeCal Dev from each other's secrets.
pub fn system(app_id: &AppId, app_name: &str) -> Arc<dyn Keyring> {
    #[cfg(target_os = "linux")]
    return Arc::new(secret_service::SecretService::new(app_id, app_name));
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (app_id, app_name);
        return Arc::new(NoKeyring);
    }
}

/// Stands in where FreeCal has no keyring yet: every request fails.
#[cfg(not(target_os = "linux"))]
struct NoKeyring;

#[cfg(not(target_os = "linux"))]
impl Keyring for NoKeyring {
    fn store(&self, _key: &str, _label: &str, _secret: &str) -> Result<(), KeyringError> {
        Err(no_keyring())
    }

    fn secret(&self, _key: &str) -> Result<Option<String>, KeyringError> {
        Err(no_keyring())
    }

    fn delete(&self, _key: &str) -> Result<(), KeyringError> {
        Err(no_keyring())
    }
}

#[cfg(not(target_os = "linux"))]
fn no_keyring() -> KeyringError {
    KeyringError("no keyring on this system".to_owned())
}

#[cfg(target_os = "linux")]
mod secret_service {
    use std::collections::HashMap;
    use std::future::Future;

    use freecal_core::{Keyring, KeyringError};

    use crate::app_id::AppId;

    /// The Secret Service over D-Bus, such as GNOME Keyring or KWallet, or
    /// inside a Flatpak the Secret portal: oo7 chooses.
    pub struct SecretService {
        /// Marks an item as this app's.
        schema: String,
        /// Begins an item's label, for the user.
        app_name: String,
    }

    impl SecretService {
        pub fn new(app_id: &AppId, app_name: &str) -> Self {
            Self {
                schema: app_id.keyring_schema(),
                app_name: app_name.to_owned(),
            }
        }

        fn attributes<'a>(&'a self, key: &'a str) -> HashMap<&'a str, &'a str> {
            HashMap::from([("xdg:schema", self.schema.as_str()), ("account", key)])
        }
    }

    impl Keyring for SecretService {
        fn store(&self, key: &str, label: &str, secret: &str) -> Result<(), KeyringError> {
            let label = format!("{}: {label}", self.app_name);
            run(async {
                unlocked()
                    .await?
                    .create_item(&label, &self.attributes(key), secret, true)
                    .await
                    .map_err(failed)
            })
        }

        fn secret(&self, key: &str) -> Result<Option<String>, KeyringError> {
            run(async {
                let keyring = unlocked().await?;
                let found = keyring.search_items(&self.attributes(key)).await;
                let Some(item) = found.map_err(failed)?.pop() else {
                    return Ok(None);
                };
                item.unlock().await.map_err(failed)?;
                let secret = item.secret().await.map_err(failed)?;
                // FreeCal stores the password as UTF-8; another one is no
                // password FreeCal can send as it was stored.
                String::from_utf8(secret.to_vec())
                    .map(Some)
                    .map_err(|error| KeyringError(error.to_string()))
            })
        }

        fn delete(&self, key: &str) -> Result<(), KeyringError> {
            run(async {
                unlocked()
                    .await?
                    .delete(&self.attributes(key))
                    .await
                    .map_err(failed)
            })
        }
    }

    /// The keyring, unlocked; the desktop may ask the user to unlock it.
    async fn unlocked() -> Result<oo7::Keyring, KeyringError> {
        let keyring = oo7::Keyring::new().await.map_err(failed)?;
        keyring.unlock().await.map_err(failed)?;
        Ok(keyring)
    }

    fn failed(error: oo7::Error) -> KeyringError {
        KeyringError(error.to_string())
    }

    /// Runs `request` to its end on a thread of its own, so that it can be
    /// called from anywhere, also from within an async command.
    fn run<T: Send>(
        request: impl Future<Output = Result<T, KeyringError>> + Send,
    ) -> Result<T, KeyringError> {
        std::thread::scope(|scope| {
            scope
                .spawn(|| tauri::async_runtime::block_on(request))
                .join()
                .expect("the keyring request panicked")
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Uses the real keyring of the session; run it by hand with
        /// `cargo test -p freecal -- --ignored`.
        #[test]
        #[ignore = "until ticket 28: needs a desktop session's keyring"]
        fn stores_reads_and_deletes_a_secret() {
            let of = |identifier: &str| {
                let config =
                    serde_json::from_value(serde_json::json!({ "identifier": identifier }));
                SecretService::new(&AppId::of(&config.unwrap()), "FreeCal test")
            };
            let keyring = of("org.example.Calendar");
            let other_app = of("org.example.Calendar.Dev");
            let key = "freecal-test-key";

            keyring.store(key, "someone on a server", "s3cret").unwrap();
            assert_eq!(other_app.secret(key).unwrap(), None);
            other_app.delete(key).unwrap();
            assert_eq!(keyring.secret(key).unwrap().as_deref(), Some("s3cret"));
            keyring.delete(key).unwrap();
            assert_eq!(keyring.secret(key).unwrap(), None);
        }
    }
}
