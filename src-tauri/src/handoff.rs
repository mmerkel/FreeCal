//! The hand-off from a second launch to the running FreeCal (ADR 0005), over
//! the D-Bus session bus. The first launch in a session owns the app ID as
//! its bus name. A second launch finds it taken, passes on its arguments,
//! working directory and activation token, and exits. The token is what lets
//! the running FreeCal come to the front on Wayland, where the compositor
//! raises a window only for the launch the user just made.
//!
//! "FreeCal" stands here for this app, FreeCal or FreeCal Dev: each has an
//! app ID, so a launch never reaches the other one.

use std::path::PathBuf;
use tauri_plugin_log::log;
use zbus::blocking::Connection;
use zbus::blocking::connection::Builder;

/// The object that takes later launches and its D-Bus interface, the same in
/// FreeCal and FreeCal Dev: the bus name tells the two apart.
const PATH: &str = "/io/github/mmerkel/Launch";
const INTERFACE: &str = "io.github.mmerkel.Launch";

/// A launch of FreeCal, as a second launch passes it on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub args: Vec<String>,
    /// For relative paths among `args`.
    pub cwd: String,
    /// What the launcher gave this launch to activate a window with:
    /// `XDG_ACTIVATION_TOKEN` on Wayland, `DESKTOP_STARTUP_ID` on X11.
    pub activation_token: Option<String>,
}

impl Launch {
    /// This process's launch.
    pub fn current() -> Self {
        Self {
            args: std::env::args_os()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect(),
            cwd: std::env::current_dir()
                .unwrap_or_else(|error| {
                    log::warn!("Couldn't read the working directory of this launch: {error}");
                    PathBuf::new()
                })
                .to_string_lossy()
                .into_owned(),
            activation_token: ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"]
                .into_iter()
                .find_map(activation_token),
        }
    }
}

/// The activation token in the environment variable `name`; none when it
/// isn't set or empty, as for a launch from a terminal. One that isn't
/// Unicode is logged and left out: the window is then shown without it.
fn activation_token(name: &str) -> Option<String> {
    match std::env::var(name) {
        Ok(token) => Some(token).filter(|token| !token.is_empty()),
        Err(std::env::VarError::NotPresent) => None,
        Err(std::env::VarError::NotUnicode(_)) => {
            log::warn!("Couldn't use the activation token in {name}: it isn't Unicode");
            None
        }
    }
}

pub enum Claim {
    /// This is the running FreeCal; later launches reach it while the
    /// connection is kept.
    Running(Connection),
    /// The FreeCal already running in the session has taken this launch.
    HandedOff,
}

/// Makes this the FreeCal that later launches in the session hand off to,
/// calling `on_launch` for each, or hands `launch` to the one that already
/// is.
pub fn claim(
    name: &str,
    launch: &Launch,
    on_launch: impl Fn(Launch) + Send + Sync + 'static,
) -> zbus::Result<Claim> {
    let receiver = Receiver(Box::new(on_launch));
    match Builder::session()?
        .name(name)?
        .replace_existing_names(false)
        .allow_name_replacements(false)
        .serve_at(PATH, receiver)?
        .build()
    {
        Ok(connection) => Ok(Claim::Running(connection)),
        Err(zbus::Error::NameTaken) => {
            Connection::session()?.call_method(
                Some(name),
                PATH,
                Some(INTERFACE),
                "Launched",
                &(
                    &launch.args,
                    &launch.cwd,
                    // D-Bus has no none; an empty token stands for it.
                    launch.activation_token.as_deref().unwrap_or_default(),
                ),
            )?;
            Ok(Claim::HandedOff)
        }
        Err(error) => Err(error),
    }
}

struct Receiver(Box<dyn Fn(Launch) + Send + Sync>);

#[zbus::interface(name = "io.github.mmerkel.Launch")]
impl Receiver {
    fn launched(&self, args: Vec<String>, cwd: String, activation_token: String) {
        (self.0)(Launch {
            args,
            cwd,
            // An empty token stands for none (`claim`).
            activation_token: Some(activation_token).filter(|token| !token.is_empty()),
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    /// Needs a D-Bus session bus, as FreeCal does.
    #[test]
    fn a_second_launch_hands_its_arguments_and_token_to_the_running_freecal() {
        let name = format!("io.github.mmerkel.Test{}", std::process::id());
        let (sender, received) = mpsc::channel();
        let sender = std::sync::Mutex::new(sender);
        let first = Launch {
            args: vec!["freecal".into()],
            cwd: "/".into(),
            activation_token: None,
        };
        let Claim::Running(_running) = claim(&name, &first, move |launch| {
            sender.lock().unwrap().send(launch).unwrap();
        })
        .expect("claim the bus name") else {
            panic!("the first launch should run");
        };
        let second = Launch {
            args: vec!["freecal".into(), "party.ics".into()],
            cwd: "/home/someone".into(),
            activation_token: Some("kwin-token-1".into()),
        };

        let claimed = claim(&name, &second, |_| {
            panic!("the second launch serves nothing")
        });

        assert!(matches!(claimed, Ok(Claim::HandedOff)));
        let got = received.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(got, second);
    }
}
