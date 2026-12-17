//! Проверка и установка обновлений Switcheroo: GitHub Releases, SHA-256, распаковка и
//! перезапуск. Перенесено из `anvil-update` (MIT, AgitAngst/Anvil, ревизия db9946e) без
//! зависимости от `reqwest`/`rustls`: сеть идёт через системный WinHTTP (`crate::winhttp`).

pub mod errors;
pub mod install;
mod releases;
mod version;

pub use install::{Layout, cleanup};
#[allow(unused_imports)] // в bin-модуле приватны и частично не нужны; в lib — публичный API
pub use releases::{Asset, Update, asset_name, expected_sum, platform};
pub use version::Version;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const HTTP_TIMEOUT: Duration = Duration::from_secs(60);
const API_MAX_BYTES: usize = 8 * 1024 * 1024;
const TEXT_MAX_BYTES: usize = 2 * 1024 * 1024;

/// Настройки апдейтера: приложение, текущая версия, репозиторий и базовые адреса.
#[derive(Debug, Clone)]
pub struct Config {
    pub app: String,
    pub version: String,
    pub repo: String,
    pub api: String,
    pub web: String,
}

impl Config {
    pub fn new(app: &str, version: &str, repo: &str) -> Self {
        Self {
            app: app.into(),
            version: version.into(),
            repo: repo.into(),
            api: "https://api.github.com".into(),
            web: "https://github.com".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Idle,
    Checking,
    UpToDate,
    Available(Update),
    Downloading {
        update: Update,
        done: u64,
        total: u64,
    },
    Ready {
        update: Update,
        exe: std::path::PathBuf,
    },
    Failed {
        update: Option<Update>,
        error: String,
    },
}

struct Inner {
    state: State,
    dismissed: bool,
    restarting: bool,
}

/// Обновлятор: состояние под мьютексом, сеть и установка — в фоновых потоках.
#[derive(Clone)]
pub struct Updater {
    config: Arc<Config>,
    inner: Arc<Mutex<Inner>>,
    repaint: Arc<dyn Fn() + Send + Sync>,
}

impl Updater {
    pub fn with_repaint(config: Config, repaint: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            config: Arc::new(config),
            inner: Arc::new(Mutex::new(Inner {
                state: State::Idle,
                dismissed: false,
                restarting: false,
            })),
            repaint: Arc::new(repaint),
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn state(&self) -> State {
        self.lock().state.clone()
    }

    pub fn dismissed(&self) -> bool {
        self.lock().dismissed
    }

    pub fn restarting(&self) -> bool {
        self.lock().restarting
    }

    pub fn dismiss(&self) {
        self.lock().dismissed = true;
        (self.repaint)();
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set(&self, state: State) {
        {
            let mut inner = self.lock();
            inner.state = state;
            inner.dismissed = false;
        }
        (self.repaint)();
    }

    fn busy(&self) -> bool {
        matches!(
            self.lock().state,
            State::Checking | State::Downloading { .. } | State::Ready { .. }
        )
    }

    /// Проверить GitHub. `skip` — пропущенная версия (не показывать снова); `manual` —
    /// ручная проверка, которая показывает даже пропущенную.
    pub fn check(&self, prerelease: bool, skip: Option<&str>, manual: bool) {
        if self.busy() {
            return;
        }
        self.set(State::Checking);
        let this = self.clone();
        let skip = skip.map(str::to_owned);
        std::thread::spawn(move || {
            let state = match this.fetch(prerelease) {
                Ok(Some(update))
                    if !manual && skip.as_deref() == Some(update.version.to_string().as_str()) =>
                {
                    State::UpToDate
                }
                Ok(Some(update)) => State::Available(update),
                Ok(None) => State::UpToDate,
                Err(error) => State::Failed {
                    update: None,
                    error,
                },
            };
            this.set(state);
        });
    }

    fn fetch(&self, prerelease: bool) -> Result<Option<Update>, String> {
        let current = Version::parse(&self.config.version).ok_or("bad current version")?;
        let url = format!(
            "{}/repos/{}/releases?per_page=20",
            self.config.api, self.config.repo
        );
        let response = crate::winhttp::get(
            &url,
            &[("Accept", "application/vnd.github+json")],
            HTTP_TIMEOUT,
            5,
            API_MAX_BYTES,
        )?;
        let code = response.head.status;
        if code == 403 || code == 429 {
            // Лимит GitHub API: пробуем страницу релизов без API (она отдаёт редирект на тег).
            let minutes = limit_minutes(&response.head, unix_now());
            return self.fetch_without_api(&current).map_err(|_| match minutes {
                Some(m) => errors::rate_limit(code, m),
                None => errors::http_status(code),
            });
        }
        if !(200..300).contains(&code) {
            return Err(errors::http_status(code));
        }
        let list = serde_json::from_slice(&response.body).map_err(|e| e.to_string())?;
        Ok(releases::choose(
            list,
            &self.config.app,
            &current,
            prerelease,
        ))
    }

    /// Запасной путь без API: `/<owner>/<repo>/releases/latest` отвечает редиректом на тег.
    fn fetch_without_api(&self, current: &Version) -> Result<Option<Update>, String> {
        let url = format!("{}/{}/releases/latest", self.config.web, self.config.repo);
        let response = crate::winhttp::get(&url, &[], HTTP_TIMEOUT, 0, TEXT_MAX_BYTES)?;
        let code = response.head.status;
        if !(300..400).contains(&code) {
            return Err(errors::http_status(code));
        }
        let location = response
            .head
            .header("location")
            .ok_or("no Location in the redirect")?;
        let tag = latest_tag(location).ok_or("no release tag in the redirect")?;
        let version = Version::parse(tag).ok_or("bad release tag")?;
        if version <= *current {
            return Ok(None);
        }
        Ok(Some(releases::from_tag(
            &self.config.app,
            &self.config.web,
            &self.config.repo,
            tag,
            version,
        )))
    }

    /// Скачать и установить доступное обновление (фоновый поток, с прогрессом).
    pub fn install(&self) {
        let update = match self.state() {
            State::Available(update)
            | State::Failed {
                update: Some(update),
                ..
            } => update,
            _ => return,
        };
        let (Some(asset), Some(sums)) = (update.asset.clone(), update.sums.clone()) else {
            self.set(State::Failed {
                update: Some(update),
                error: "no archive or SHA256SUMS in the release".into(),
            });
            return;
        };
        self.set(State::Downloading {
            update: update.clone(),
            done: 0,
            total: asset.size,
        });
        let this = self.clone();
        std::thread::spawn(move || {
            let result = (|| {
                let sums_text = install::fetch_text(install::Source::public(&sums.url))?;
                let expected = releases::expected_sum(&sums_text, &asset.name)
                    .ok_or_else(|| format!("{} is not listed in SHA256SUMS", asset.name))?;
                let layout = Layout::detect()?;
                let mut last = Instant::now();
                let progress = |done: u64, total: u64| {
                    if last.elapsed() >= Duration::from_millis(100) || done == total {
                        last = Instant::now();
                        this.lock().state = State::Downloading {
                            update: update.clone(),
                            done,
                            total: total.max(asset.size),
                        };
                        (this.repaint)();
                    }
                };
                let version = update.version.to_string();
                install::install(
                    &layout,
                    &asset.url,
                    &asset.name,
                    &expected,
                    &version,
                    progress,
                )
            })();
            this.set(match result {
                Ok(exe) => State::Ready { update, exe },
                Err(error) => State::Failed {
                    update: Some(update),
                    error,
                },
            });
        });
    }

    /// Перезапуститься в установленную готовую версию.
    pub fn restart(&self) -> Result<(), String> {
        let result = match self.state() {
            State::Ready { exe, .. } => install::restart(&exe),
            _ => Err("nothing to restart into".into()),
        };
        if result.is_ok() {
            self.lock().restarting = true;
        }
        result
    }
}

/// Тег из `Location` редиректа `…/releases/tag/<тег>`.
fn latest_tag(location: &str) -> Option<&str> {
    let tag = location.rsplit_once("/releases/tag/")?.1;
    let tag = tag.split(['?', '#']).next()?.trim_end_matches('/');
    (!tag.is_empty()).then_some(tag)
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Сколько минут ждать после лимита GitHub (`retry-after` / `x-ratelimit-*`).
fn limit_minutes(headers: &crate::winhttp::Head, now: u64) -> Option<u64> {
    let number = |name: &str| headers.header(name)?.trim().parse::<u64>().ok();
    let seconds = if let Some(retry) = number("retry-after") {
        retry
    } else if number("x-ratelimit-remaining") == Some(0) {
        number("x-ratelimit-reset")?.saturating_sub(now)
    } else {
        return None;
    };
    Some(seconds.div_ceil(60).max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_from_redirect() {
        assert_eq!(
            latest_tag("https://github.com/o/r/releases/tag/v1.3.5"),
            Some("v1.3.5")
        );
        assert_eq!(latest_tag("/o/r/releases/tag/v1.3.5/"), Some("v1.3.5"));
        assert_eq!(
            latest_tag("https://github.com/o/r/releases/tag/v2.0.0?x=1"),
            Some("v2.0.0")
        );
        assert_eq!(latest_tag("https://github.com/o/r/releases"), None);
        assert_eq!(latest_tag("https://github.com/o/r/releases/tag/"), None);
    }

    #[test]
    fn limit_minutes_from_headers() {
        let mut h = crate::winhttp::Head {
            status: 403,
            content_length: None,
            headers: Vec::new(),
        };
        assert_eq!(limit_minutes(&h, 1000), None);
        h.headers.push(("x-ratelimit-remaining".into(), "0".into()));
        h.headers.push(("x-ratelimit-reset".into(), "1000".into()));
        assert_eq!(limit_minutes(&h, 1000), Some(1));
        h.headers.retain(|(k, _)| k != "x-ratelimit-reset");
        h.headers.push(("x-ratelimit-reset".into(), "2400".into()));
        assert_eq!(limit_minutes(&h, 1000), Some(24));
        h.headers.retain(|(k, _)| k != "x-ratelimit-remaining");
        h.headers.push(("x-ratelimit-remaining".into(), "5".into()));
        assert_eq!(limit_minutes(&h, 1000), None);
        h.headers.push(("retry-after".into(), "90".into()));
        assert_eq!(limit_minutes(&h, 1000), Some(2));
    }

    /// Простой HTTP-сервер на loopback для проверки редиректов и лимитов.
    #[cfg(windows)]
    fn serve(route: impl Fn(&str, &str) -> String + Send + 'static) -> String {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let host = base.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let request = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = request.split_whitespace().nth(1).unwrap_or("").to_owned();
                let _ = stream.write_all(route(&path, &host).as_bytes());
            }
        });
        base
    }

    #[cfg(windows)]
    fn updater(base: &str, version: &str) -> Updater {
        let mut config = Config::new("kamerton", version, "o/r");
        config.api = base.to_owned();
        config.web = base.to_owned();
        Updater::with_repaint(config, || {})
    }

    #[test]
    #[cfg(windows)]
    fn rate_limited_api_falls_back_to_the_site() {
        let base = serve(|path, host| {
            if path.starts_with("/repos/") {
                "HTTP/1.1 403 Forbidden\r\nx-ratelimit-remaining: 0\r\nx-ratelimit-reset: 99999999999\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".into()
            } else if path == "/o/r/releases/latest" {
                format!(
                    "HTTP/1.1 302 Found\r\nlocation: {host}/o/r/releases/tag/v1.4.0\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
                )
            } else {
                "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".into()
            }
        });
        let update = updater(&base, "1.3.0")
            .fetch(false)
            .unwrap()
            .expect("a newer release");
        assert_eq!(update.tag, "v1.4.0");
        assert_eq!(update.version.to_string(), "1.4.0");
        let asset = update.asset.unwrap();
        assert_eq!(asset.name, asset_name("kamerton", &update.version));
        assert_eq!(
            asset.url,
            format!("{base}/o/r/releases/download/v1.4.0/{}", asset.name)
        );
        assert_eq!(
            update.sums.unwrap().url,
            format!("{base}/o/r/releases/download/v1.4.0/SHA256SUMS")
        );
        assert!(updater(&base, "1.4.0").fetch(false).unwrap().is_none());
    }

    #[test]
    #[cfg(windows)]
    fn rate_limit_without_a_fallback_gives_a_clear_error() {
        let base = serve(|path, _| {
            if path.starts_with("/repos/") {
                "HTTP/1.1 403 Forbidden\r\nx-ratelimit-remaining: 0\r\nx-ratelimit-reset: 99999999999\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".into()
            } else {
                "HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".into()
            }
        });
        let error = updater(&base, "1.3.0").fetch(false).unwrap_err();
        assert!(
            error.starts_with("GitHub: HTTP 403 (rate limit), retry in "),
            "{error}"
        );
        let base = serve(|_, _| {
            "HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\nconnection: close\r\n\r\n".into()
        });
        assert_eq!(
            updater(&base, "1.3.0").fetch(false).unwrap_err(),
            "GitHub: HTTP 403"
        );
    }

    /// Живая проверка запасного пути (нужна сеть): `cargo test --lib -- --ignored`.
    #[test]
    #[ignore = "needs the network"]
    #[cfg(windows)]
    fn fallback_on_the_real_site() {
        let updater = Updater::with_repaint(
            Config::new("switcheroo", "1.0.0", "AgitAngst/Switcheroo"),
            || {},
        );
        let update = updater
            .fetch_without_api(&Version::parse("1.0.0").unwrap())
            .expect("newer release")
            .expect("release exists");
        assert!(update.version > Version::parse("1.0.0").unwrap());
    }

    #[test]
    fn busy_states_block_new_checks() {
        let updater = Updater::with_repaint(Config::new("a", "0.1.0", "o/r"), || {});
        assert!(!updater.busy());
        updater.set(State::Checking);
        assert!(updater.busy());
        updater.set(State::UpToDate);
        assert!(!updater.busy());
    }

    #[test]
    fn dismiss_resets_on_new_state() {
        let updater = Updater::with_repaint(Config::new("a", "0.1.0", "o/r"), || {});
        updater.dismiss();
        assert!(updater.dismissed());
        updater.set(State::UpToDate);
        assert!(!updater.dismissed());
    }
}
