//! The app ID, which tells FreeCal and FreeCal Dev apart (ADRs 0005 and
//! 0006), and what is named after it outside the data directory and the Log,
//! which Tauri itself puts under the app ID.

use tauri::Config;

/// The app ID of this build: the installed FreeCal's, or FreeCal Dev's in a
/// build from the repository.
#[derive(Debug)]
pub struct AppId(String);

impl AppId {
    /// From Tauri's configuration, which the build puts into the program.
    pub fn of(config: &Config) -> Self {
        Self(config.identifier.clone())
    }

    /// The app ID itself: the name on the D-Bus session bus that later
    /// launches hand off to, the name of the autostart entry, and the tray
    /// icon's ID.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The schema that marks an item in the system keyring as this app's.
    pub fn keyring_schema(&self) -> String {
        format!("{}.Account", self.0)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// The configuration of a build from the repository.
    fn development() -> serde_json::Value {
        serde_json::from_str(include_str!("../tauri.conf.json")).unwrap()
    }

    /// The configuration of the packaged build, merged as Tauri merges
    /// `--config`.
    fn packaged() -> serde_json::Value {
        let mut config = development();
        let packaged = serde_json::from_str(include_str!("../tauri.packaged.conf.json")).unwrap();
        json_patch::merge(&mut config, &packaged);
        config
    }

    fn read(config: serde_json::Value) -> Config {
        serde_json::from_value(config).unwrap()
    }

    #[test]
    fn a_build_from_the_repository_is_freecal_dev() {
        let config = read(development());

        let app_id = AppId::of(&config);

        assert_eq!(config.product_name.as_deref(), Some("FreeCal Dev"));
        assert_eq!(app_id.as_str(), "io.github.mmerkel.FreeCal.Dev");
        assert_eq!(
            app_id.keyring_schema(),
            "io.github.mmerkel.FreeCal.Dev.Account"
        );
    }

    #[test]
    fn a_build_with_the_packaged_configuration_is_freecal() {
        let config = read(packaged());

        let app_id = AppId::of(&config);

        assert_eq!(config.product_name.as_deref(), Some("FreeCal"));
        // Put together, as the test below refuses it as text in one piece.
        let installed = ["io.github.mmerkel", "FreeCal"].join(".");
        assert_eq!(app_id.as_str(), installed);
        assert_eq!(app_id.keyring_schema(), format!("{installed}.Account"));
    }

    #[test]
    fn the_two_apps_share_no_icon() {
        let (development, packaged) = (read(development()), read(packaged()));

        assert!(!development.bundle.icon.is_empty());
        for icon in &development.bundle.icon {
            assert!(!packaged.bundle.icon.contains(icon), "{icon}");
        }
        assert_eq!(development.bundle.icon.len(), packaged.bundle.icon.len());
    }

    #[cfg(unix)]
    #[test]
    fn only_the_packaged_configuration_may_be_bundled() {
        // Tauri runs this command before bundling and stops when it fails.
        let command = &development()["build"]["beforeBundleCommand"];
        let refusal = std::process::Command::new("sh")
            .args(["-c", command.as_str().unwrap()])
            .output()
            .unwrap();
        assert!(!refusal.status.success());
        let message = String::from_utf8(refusal.stderr).unwrap();
        assert!(
            message.contains("src-tauri/tauri.packaged.conf.json"),
            "{message}"
        );
        let packaged = read(packaged());
        assert!(packaged.build.before_bundle_command.is_none());
        assert!(packaged.bundle.active);
    }

    /// A name written as text would be shared by both apps.
    #[test]
    fn the_source_takes_the_app_id_from_the_configuration_only() {
        let installed = read(packaged()).identifier;
        let as_path = installed.replace('.', "/");
        let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = 0;
        for entry in std::fs::read_dir(sources).unwrap() {
            let path = entry.unwrap().path();
            assert!(path.is_file(), "read the folder {} too", path.display());
            files += 1;
            let mut text = std::fs::read_to_string(&path).unwrap();
            if path.ends_with("app_id.rs") {
                // The tests above name FreeCal Dev's ID, which begins with
                // the installed app's.
                text = text.replace(&format!("{installed}.Dev"), "");
            }
            assert!(
                !text.contains(&installed) && !text.contains(&as_path),
                "{} names an app ID",
                path.display()
            );
            if !path.ends_with("app_id.rs") {
                assert!(
                    !text.contains(".identifier"),
                    "{} reads the app ID past `AppId`",
                    path.display()
                );
            }
        }
        assert!(files > 1);
    }
}
