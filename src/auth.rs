//! Admin password and login sessions. Without a password the settings are open to
//! whoever reaches the API (127.0.0.1 by default); with one, they need a session.
//! The password hash lives in its own file, so a config PUT can never touch it.

use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const COOKIE: &str = "gate_session";
pub const SESSION_TTL: Duration = Duration::from_secs(7 * 24 * 3600);
pub const MIN_PASSWORD_LEN: usize = 4;
/// A wrong password costs this long, and guesses wait for each other.
const FAILED_LOGIN_DELAY: Duration = Duration::from_secs(1);

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    password_hash: Option<String>,
}

#[derive(Default)]
struct State {
    password_hash: Option<String>,
    sessions: HashMap<String, Instant>,
}

pub struct Auth {
    path: PathBuf,
    state: Mutex<State>,
    login_turn: tokio::sync::Mutex<()>,
}

/// The auth file sits beside the config: `config.json` -> `config.auth.json`.
pub fn path_for(config_path: &Path) -> PathBuf {
    config_path.with_extension("auth.json")
}

impl Auth {
    pub fn load(path: PathBuf) -> Result<Self, String> {
        let stored: Stored = match std::fs::read_to_string(&path) {
            Ok(text) => {
                serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Stored::default(),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        if let Some(hash) = &stored.password_hash {
            PasswordHash::new(hash).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        Ok(Self {
            path,
            state: Mutex::new(State {
                password_hash: stored.password_hash,
                sessions: HashMap::new(),
            }),
            login_turn: tokio::sync::Mutex::new(()),
        })
    }

    pub fn password_set(&self) -> bool {
        self.lock().password_hash.is_some()
    }

    /// True when no password is set, or the token is a live session.
    pub fn allows(&self, token: Option<&str>) -> bool {
        let state = self.lock();
        state.password_hash.is_none() || token.is_some_and(|t| live(&state.sessions, t))
    }

    pub fn has_session(&self, token: Option<&str>) -> bool {
        token.is_some_and(|t| live(&self.lock().sessions, t))
    }

    /// A new session token for the right password. Attempts run one at a time.
    pub async fn login(&self, password: String) -> Option<String> {
        let _turn = self.login_turn.lock().await;
        let hash = self.lock().password_hash.clone()?;
        let ok = tokio::task::spawn_blocking(move || verify(&password, &hash))
            .await
            .unwrap_or(false);
        if !ok {
            tokio::time::sleep(FAILED_LOGIN_DELAY).await;
            return None;
        }
        Some(self.open_session())
    }

    pub fn logout(&self, token: &str) {
        self.lock().sessions.remove(token);
    }

    /// Sets a new password, or removes it with `None`. Every old session ends;
    /// with a password, the caller gets a fresh session so it stays logged in.
    pub async fn set_password(&self, password: Option<String>) -> Result<Option<String>, String> {
        let hash = match password {
            Some(p) if p.chars().count() < MIN_PASSWORD_LEN => {
                return Err(format!(
                    "the password needs at least {MIN_PASSWORD_LEN} characters"
                ));
            }
            Some(p) => Some(
                tokio::task::spawn_blocking(move || hash(&p))
                    .await
                    .map_err(|e| e.to_string())??,
            ),
            None => None,
        };
        save(
            &self.path,
            &Stored {
                password_hash: hash.clone(),
            },
        )?;
        let mut state = self.lock();
        state.sessions.clear();
        state.password_hash = hash;
        drop(state);
        Ok(self.password_set().then(|| self.open_session()))
    }

    fn open_session(&self) -> String {
        let token: String = random_bytes::<32>()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let now = Instant::now();
        let mut state = self.lock();
        state
            .sessions
            .retain(|_, born| now.duration_since(*born) < SESSION_TTL);
        state.sessions.insert(token.clone(), now);
        token
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn live(sessions: &HashMap<String, Instant>, token: &str) -> bool {
    sessions
        .get(token)
        .is_some_and(|born| born.elapsed() < SESSION_TTL)
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).expect("the OS gives random bytes");
    bytes
}

fn hash(password: &str) -> Result<String, String> {
    let salt = SaltString::encode_b64(&random_bytes::<16>()).map_err(|e| e.to_string())?;
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| e.to_string())
}

fn verify(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|h| {
        Argon2::default()
            .verify_password(password.as_bytes(), &h)
            .is_ok()
    })
}

/// Temp file and rename, readable by the owner only on Unix.
fn save(path: &Path, stored: &Stored) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    let text = serde_json::to_string_pretty(stored).expect("auth always serializes");
    let tmp = path.with_extension("tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    std::io::Write::write_all(&mut options.open(&tmp).map_err(fail)?, text.as_bytes())
        .map_err(fail)?;
    std::fs::rename(&tmp, path).map_err(fail)
}

/// The session token from a `Cookie` header value.
pub fn token_from_cookies(header: &str) -> Option<&str> {
    header
        .split(';')
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == COOKIE)
        .map(|(_, value)| value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gps-gate-auth-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("config.auth.json")
    }

    #[tokio::test]
    async fn open_without_password_and_locked_with_one() {
        let path = temp_path("lock");
        let auth = Auth::load(path.clone()).unwrap();
        assert!(auth.allows(None));

        let mine = auth
            .set_password(Some("secret".into()))
            .await
            .unwrap()
            .unwrap();
        assert!(!auth.allows(None));
        assert!(!auth.allows(Some("forged")));
        assert!(auth.allows(Some(&mine)));

        assert!(auth.login("wrong".into()).await.is_none());
        let other = auth.login("secret".into()).await.unwrap();
        assert!(auth.allows(Some(&other)));
        auth.logout(&other);
        assert!(!auth.allows(Some(&other)));

        let reloaded = Auth::load(path.clone()).unwrap();
        assert!(reloaded.password_set());
        assert!(
            !reloaded.allows(Some(&mine)),
            "sessions do not survive a restart"
        );
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[tokio::test]
    async fn changing_or_removing_the_password_ends_old_sessions() {
        let path = temp_path("change");
        let auth = Auth::load(path.clone()).unwrap();
        let first = auth
            .set_password(Some("secret".into()))
            .await
            .unwrap()
            .unwrap();
        let second = auth
            .set_password(Some("better".into()))
            .await
            .unwrap()
            .unwrap();
        assert!(!auth.allows(Some(&first)));
        assert!(auth.allows(Some(&second)));
        assert!(auth.login("secret".into()).await.is_none());

        assert_eq!(auth.set_password(None).await.unwrap(), None);
        assert!(auth.allows(None));
        assert!(!Auth::load(path.clone()).unwrap().password_set());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[tokio::test]
    async fn short_password_is_refused_and_changes_nothing() {
        let path = temp_path("short");
        let auth = Auth::load(path.clone()).unwrap();
        assert!(auth.set_password(Some("abc".into())).await.is_err());
        assert!(!auth.password_set());
        assert!(!path.exists());
    }

    #[test]
    fn token_is_found_among_other_cookies() {
        assert_eq!(
            token_from_cookies("a=1; gate_session=abc; b=2"),
            Some("abc")
        );
        assert_eq!(token_from_cookies("gate_sessionx=abc"), None);
        assert_eq!(
            path_for(Path::new("/x/config.json")),
            Path::new("/x/config.auth.json")
        );
    }
}
