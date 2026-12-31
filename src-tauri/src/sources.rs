use crate::{
    login::{self, LoginAttempt},
    oauth_file::{self, OAuthFile},
    prefs::Preferences,
    vault,
};
use sc_core::{
    official::{
        public_page, Account, Library, LikesPage, List, ResolvedStream, Search, StreamQuality,
        IMPORTED_UNAUTHORIZED,
    },
    source::{CatalogSource, SourceStatus},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{File, OpenOptions},
    path::PathBuf,
    sync::{Arc, Mutex},
};

const OFFLINE: &str = vault::MISSING;
const CONNECTING: &str = "SoundCloud — вход уже выполняется. Завершите его в браузере.";
#[derive(Clone)]
pub struct Sources {
    state: Arc<Mutex<State>>,
    lock_path: Arc<PathBuf>,
}

struct Connected {
    api: Account,
    profile: String,
    _lease: Arc<File>,
}

#[derive(Default)]
struct State {
    active: Option<Arc<Connected>>,
    prepared: Option<Arc<Connected>>,
    connecting: bool,
    browser_login: Option<Arc<LoginAttempt>>,
    startup_oauth_file: Option<PathBuf>,
}

enum SignIn {
    Browser {
        registration: Option<(String, String)>,
        attempt: Arc<LoginAttempt>,
    },
    Restore,
    Access(String),
}

impl SignIn {
    fn browser(registration: Option<(String, String)>) -> Self {
        Self::Browser {
            registration,
            attempt: Arc::new(LoginAttempt::default()),
        }
    }
}

impl From<OAuthFile> for SignIn {
    fn from(file: OAuthFile) -> Self {
        match file {
            OAuthFile::Access(token) => Self::Access(token),
            OAuthFile::Registration { id, secret } => Self::browser(Some((id, secret))),
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum SourceAction {
    Read {},
    Select {
        source: CatalogSource,
    },
    Login {},
    CancelLogin {},
    Resume {},
    ImportOauth {
        contents: String,
    },
    UseOauth {
        token: String,
    },
    ReadRegistration {},
    SaveRegistration {
        client_id: String,
        client_secret: String,
    },
    Disconnect {},
    OpenPermalink {
        url: String,
    },
    Search {
        query: String,
    },
    Collection {
        id: String,
    },
    MoreLikes {},
    Stream {
        id: String,
    },
    Like {
        id: String,
        liked: bool,
    },
    Reorder {
        id: String,
        before: Vec<String>,
        after: Vec<String>,
    },
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum Reply {
    Flag(bool),
    Status(SourceStatus),
    Library(Box<Library>),
    Search(Search),
    Collection(List),
    LikesPage(LikesPage),
    Stream(ResolvedStream),
    Done,
}

impl State {
    fn status(&self) -> SourceStatus {
        SourceStatus {
            active: if self.active.is_some() {
                CatalogSource::Official
            } else {
                CatalogSource::Demo
            },
            official_available: self.active.is_some() || self.prepared.is_some(),
        }
    }

    fn select(&mut self, source: CatalogSource) -> Result<SourceStatus, &'static str> {
        if self.connecting {
            return Err(CONNECTING);
        }
        match source {
            CatalogSource::Official => {
                if let Some(ready) = self.prepared.take() {
                    self.active = Some(ready);
                } else if self.active.is_none() {
                    return Err(OFFLINE);
                }
            }
            CatalogSource::Demo => {
                self.active = None;
                self.prepared = None;
            }
        }
        Ok(self.status())
    }
}

impl Sources {
    pub fn new(lock_path: PathBuf, startup_oauth_file: Option<PathBuf>) -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                startup_oauth_file,
                ..State::default()
            })),
            lock_path: Arc::new(lock_path),
        }
    }

    fn lease(&self) -> Result<Arc<File>, &'static str> {
        let mut options = OpenOptions::new();
        options.create(true).truncate(false).write(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0);
        }
        options
            .open(self.lock_path.as_path())
            .map(Arc::new)
            .map_err(|error| {
                if error.raw_os_error() == Some(32) {
                    "SoundCloud — аккаунт уже используется в другом окне SC Client."
                } else {
                    "SoundCloud — не удалось открыть локальную сессию."
                }
            })
    }

    fn connect(&self, sign_in: SignIn) -> Result<Reply, &'static str> {
        let (current, lease) = {
            let mut state = self.state.lock().map_err(|_| OFFLINE)?;
            if state.connecting {
                return Err(CONNECTING);
            }
            let current = state.active.clone();
            if current.is_some()
                && matches!(
                    sign_in,
                    SignIn::Browser {
                        registration: Some(_),
                        ..
                    }
                )
            {
                return Err("SoundCloud — отключите текущий аккаунт перед сменой ключей.");
            }
            let prepared = state.prepared.take();
            let lease = match current.as_ref().or(prepared.as_ref()) {
                Some(account) => Arc::clone(&account._lease),
                None => self.lease()?,
            };
            state.connecting = true;
            if let SignIn::Browser { attempt, .. } = &sign_in {
                state.browser_login = Some(Arc::clone(attempt));
            }
            (current, lease)
        };
        let result = match (sign_in, current) {
            (SignIn::Restore, Some(account)) => account
                .api
                .library()
                .map(|library| Some((account, library))),
            (request, _) => open_account(request, lease),
        };
        let mut state = self.state.lock().map_err(|_| OFFLINE)?;
        state.connecting = false;
        state.browser_login = None;
        if let Some((account, library)) = result? {
            state.prepared = Some(account);
            Ok(Reply::Library(Box::new(library)))
        } else {
            Ok(Reply::Done)
        }
    }

    fn run(&self, action: SourceAction, quality: StreamQuality) -> Result<Reply, &'static str> {
        let state = || self.state.lock().map_err(|_| OFFLINE);
        match action {
            SourceAction::Read {} => Ok(Reply::Status(state()?.status())),
            SourceAction::Select { source } => state()?.select(source).map(Reply::Status),
            SourceAction::ReadRegistration {} => vault::configured().map(Reply::Flag),
            SourceAction::SaveRegistration {
                client_id,
                client_secret,
            } => {
                let mut state = state()?;
                if state.connecting || state.active.is_some() {
                    return Err("SoundCloud — завершите текущую сессию перед сменой ключей.");
                }
                state.prepared = None;
                let _lease = self.lease()?;
                vault::save_registration(&client_id, &client_secret).map(|()| Reply::Done)
            }
            SourceAction::Disconnect {} => {
                let account = {
                    let mut guard = state()?;
                    if guard.connecting {
                        return Err(CONNECTING);
                    }
                    let account = guard.active.clone().ok_or(OFFLINE)?;
                    guard.connecting = true;
                    account
                };
                let result = account.api.disconnect();
                let mut guard = state()?;
                guard.connecting = false;
                result?;
                let _ = vault::clear_grant();
                let _ = vault::clear_imported();
                guard.select(CatalogSource::Demo).map(Reply::Status)
            }
            SourceAction::OpenPermalink { url } => {
                let page = public_page(&url).ok_or("SoundCloud — адрес страницы недоступен.")?;
                login::open_browser(&page).map(|_| Reply::Done)
            }
            SourceAction::Login {} => self.connect(SignIn::browser(None)),
            SourceAction::CancelLogin {} => Ok(Reply::Flag(
                state()?
                    .browser_login
                    .as_ref()
                    .is_some_and(|attempt| attempt.finish_waiting()),
            )),
            SourceAction::Resume {} => {
                let path = state()?.startup_oauth_file.take();
                match path {
                    Some(path) => self.connect(oauth_file::read(&path)?.into()),
                    None => self.connect(SignIn::Restore),
                }
            }
            SourceAction::ImportOauth { contents } => {
                let file = oauth_file::parse(&contents)?;
                drop(contents);
                self.connect(file.into())
            }
            SourceAction::UseOauth { token } => {
                let access = oauth_file::access_token(&token)?;
                drop(token);
                self.connect(SignIn::Access(access))
            }
            other => {
                let current = {
                    let guard = state()?;
                    guard.active.clone().ok_or(OFFLINE)?
                };
                let api = &current.api;
                match other {
                    SourceAction::Search { query } => api.search(&query).map(Reply::Search),
                    SourceAction::Collection { id } => api.collection(&id).map(Reply::Collection),
                    SourceAction::MoreLikes {} => api.more_likes().map(Reply::LikesPage),
                    SourceAction::Stream { id } => api.stream(&id, quality).map(Reply::Stream),
                    SourceAction::Like { id, liked } => {
                        api.like(&current.profile, &id, liked).map(|_| Reply::Done)
                    }
                    SourceAction::Reorder { id, before, after } => api
                        .reorder(&current.profile, &id, &before, &after)
                        .map(|_| Reply::Done),
                    _ => unreachable!(),
                }
            }
        }
    }
}

fn open_account(
    request: SignIn,
    lease: Arc<File>,
) -> Result<Option<(Arc<Connected>, Library)>, &'static str> {
    let (api, library) = match request {
        SignIn::Browser {
            registration,
            attempt,
        } => {
            let (client, secret) = match registration {
                Some((id, secret)) => {
                    vault::save_registration(&id, &secret)?;
                    (id, secret)
                }
                None => vault::registration()?,
            };
            browser_sign_in(client, secret, &attempt)?
        }
        SignIn::Access(access) => {
            let api = Account::from_access_token(access.clone(), false)?;
            let mut library = api.library()?;
            let saved = vault::remember_access(&access);
            if !saved {
                let _ = vault::clear_imported();
            }
            api.set_remembered(saved);
            library.remembered = saved;
            (api, library)
        }
        SignIn::Restore => {
            let Some(account) = restore_account()? else {
                return Ok(None);
            };
            account
        }
    };
    let profile = library.me.id.clone();
    Ok(Some((
        Arc::new(Connected {
            api,
            profile,
            _lease: lease,
        }),
        library,
    )))
}

fn browser_sign_in(
    client: String,
    secret: String,
    attempt: &LoginAttempt,
) -> Result<(Account, Library), &'static str> {
    let (code, verifier) = login::login(&client, attempt)?;
    let api = Account::authorize(
        client,
        secret,
        &code,
        &verifier,
        login::REDIRECT,
        vault::remember_grant,
    )?;
    let library = api.library()?;
    let _ = vault::clear_imported();
    Ok((api, library))
}

fn restore_account() -> Result<Option<(Account, Library)>, &'static str> {
    if let Some(access) = vault::imported_token()? {
        let api = Account::from_access_token(access, true)?;
        return match api.library() {
            Ok(library) => Ok(Some((api, library))),
            Err(error) => {
                if error == IMPORTED_UNAUTHORIZED {
                    let _ = vault::clear_imported();
                }
                Err(error)
            }
        };
    }

    let (client, secret) = match vault::registration() {
        Ok(registration) => registration,
        Err(OFFLINE) => return Ok(None),
        Err(error) => return Err(error),
    };
    let Some(refresh) = vault::saved_grant(&client)? else {
        return Ok(None);
    };
    let Some(api) = Account::resume(client, secret, &refresh, vault::remember_grant)? else {
        vault::clear_grant()?;
        return Ok(None);
    };
    let library = api.library()?;
    Ok(Some((api, library)))
}

#[tauri::command]
pub async fn preview_source(
    action: SourceAction,
    sources: tauri::State<'_, Sources>,
    preferences: tauri::State<'_, Preferences>,
) -> Result<Reply, &'static str> {
    let sources = sources.inner().clone();
    let quality = if matches!(&action, SourceAction::Stream { .. }) {
        preferences
            .layout()
            .map_err(|_| "SoundCloud — не удалось прочитать настройку качества.")?
            .stream_quality
    } else {
        StreamQuality::Standard
    };
    tauri::async_runtime::spawn_blocking(move || sources.run(action, quality))
        .await
        .map_err(|_| OFFLINE)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_selection_remains_blocked_and_demo_is_unchanged() {
        let mut state = State::default();
        assert_eq!(state.select(CatalogSource::Official), Err(OFFLINE));
        let status = state.status();
        assert_eq!(status.active, CatalogSource::Demo);
        assert!(!status.official_available);
    }
}
