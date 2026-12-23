//! The window: accounts and the dialogs that change them.

use std::{
    collections::{HashMap, HashSet},
    future::Future,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use ely_gpui_component::primitives::Severity;
use ely_mail_engine::{
    Account, AccountId, Auth, DraftId, Filter, MessageId, Queued, Shelved, Store, TlsConnector,
    Vault, oauth,
};
use ely_platform::AppId;
use ely_ui::Root;
use gpui::{App, AppContext as _, Context, Entity, FocusHandle, SharedString, WeakEntity, Window};
use tokio::runtime::Runtime;

use crate::{
    adding::Adding,
    boxes::{Listing, Open, Unread},
    drafts::Waiting,
    identity::Editing,
    organize::Erasing,
    outbox::Runner,
    reading::Reading,
    removing::Removing,
    seeking::Seeking,
    side::Side,
    syncing::Syncs,
};

/// Opens a file in its app.
pub type Opener = Arc<dyn Fn(&Path) -> std::io::Result<()> + Send + Sync>;

/// A new-mail notice emitted to a host embedding Mail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailNotice {
    pub tag: SharedString,
    pub title: SharedString,
    pub body: SharedString,
}
/// The OAuth server for a way of signing in.
pub type Providers =
    Arc<dyn Fn(Auth) -> Option<ely_mail_engine::Result<oauth::Provider>> + Send + Sync>;

/// What the engine runs on and keeps to.
pub struct Parts {
    pub store: Result<Store, String>,
    pub vault: Vault,
    pub tls: Result<TlsConnector, String>,
    pub providers: Providers,
    /// Working copies of opened files go here.
    pub copies: PathBuf,
    /// The app's settings file.
    pub settings: PathBuf,
    pub open: Opener,
}

impl Parts {
    pub fn system(dir: &Path) -> Self {
        Self {
            store: Store::open(dir).map_err(|err| err.to_string()),
            vault: Vault::system(),
            tls: ely_mail_engine::system_tls().map_err(|err| err.to_string()),
            providers: Arc::new(Auth::provider),
            copies: dir.join("opened"),
            settings: dir.join("settings.json"),
            open: Arc::new(ely_platform::apps::open_file),
        }
    }
}

fn recover_parts(mut parts: Parts) -> Parts {
    parts.store = parts.store.and_then(|store| {
        if store.read_only().is_none() {
            store
                .recover_outbox()
                .map_err(|error| format!("the Outbox was not checked: {error}"))?;
        }
        Ok(store)
    });
    parts
}

/// Optional host account controls and non-secret binding metadata.
pub type CredentialControls = std::rc::Rc<dyn Fn(&Entity<ely_gpui_component::forms::TextInput>, &Entity<ely_gpui_component::forms::TextInput>, &mut App) -> gpui::AnyElement>;
pub type CredentialBinding = std::rc::Rc<dyn Fn(&Entity<ely_gpui_component::forms::TextInput>, &App) -> Option<String>>;
/// Host-window operation feedback; words may contain private message metadata.
pub type Feedback = std::rc::Rc<dyn Fn(SharedString, Severity, &mut App)>;

pub struct Mail {
    pub store: Result<Arc<Mutex<Store>>, String>,
    pub(crate) initializing: bool,
    pub(crate) pending_files: Vec<PathBuf>,
    pub read_only: Option<String>,
    /// The read-only dialog shows.
    pub read_only_shown: bool,
    pub vault: Arc<Vault>,
    pub tls: Result<TlsConnector, String>,
    pub providers: Providers,
    pub(crate) runtime: Arc<Runtime>,
    /// None until read.
    pub accounts: Option<Result<Vec<(AccountId, Account)>, String>>,
    /// Accounts the side folds away.
    pub folded: HashSet<AccountId>,
    /// Remove acts on its account.
    pub open: Open,
    pub filter: Filter,
    /// Opened under the filter; listed until it changes.
    pub held: Vec<MessageId>,
    pub seeking: Seeking,
    pub listing: Listing,
    pub reading: Reading,
    pub unread: Unread,
    pub adding: Option<Adding>,
    pub credential_controls: Option<CredentialControls>,
    pub credential_binding: Option<CredentialBinding>,
    pub credential_closed: Option<std::rc::Rc<dyn Fn()>>,
    pub removing: Option<Removing>,
    /// The open account's sender name and signature.
    pub identity: Option<Editing>,
    /// The open account's rules.
    pub ruling: Option<crate::rules::Ruling>,
    /// The contacts page's list.
    pub people: Option<crate::contacts::People>,
    /// An imported folder whose removal waits for an answer.
    pub unimporting: Option<crate::migrate::Unimporting>,
    /// Mail's storage rows in settings.
    pub cache: crate::storage::Cache,
    pub cap: crate::capacity::Cap,
    pub remote: crate::remote::Remote,
    pub login: crate::login::Login,
    pub settings: PathBuf,
    pub syncs: Syncs,
    /// Numbers every sync, even across forgotten accounts.
    pub runs: u64,
    /// Until resumed, no account syncs.
    pub paused: bool,
    /// Numbers every request across dialogs.
    pub asked: u64,
    /// Server copies under way, and the next asked.
    pub pushing: HashMap<DraftId, Option<Waiting>>,
    /// Drafts read to reopen; their windows follow.
    pub reopening: HashSet<DraftId>,
    /// Deleted while reopening: no window follows.
    pub unwanted: HashSet<DraftId>,
    /// The drafts listed, when Drafts is open.
    pub shelved: Vec<Shelved>,
    /// A draft asked to be deleted.
    pub deleting: Option<DraftId>,
    /// The open account's drafts go to its server.
    pub drafts_up: Option<(AccountId, bool)>,
    /// The open account's Sent copy choice; None follows the provider.
    pub sent_copy: Option<(AccountId, Option<bool>)>,
    pub runner: Runner,
    /// The messages listed, when Outbox is open.
    pub queued: Vec<Queued>,
    /// Outbox work a quit would leave undone.
    pub pending: usize,
    /// Messages asked to go for good.
    pub erasing: Option<Erasing>,
    /// Messages coming down whole for their files.
    pub downloading: HashSet<MessageId>,
    /// The body menu asked for last.
    pub body_asked: Option<ely_ui::menu::Offer<crate::body_menu::Asked>>,
    pub copies: PathBuf,
    pub open_copy: Opener,
    /// The quit question is showing.
    pub quitting: bool,
    /// Asked once, the quit goes on.
    pub quit_anyway: bool,
    pub focus: FocusHandle,
    /// Hosted inside another app's tab: the view draws without window chrome.
    pub embedded: bool,
    /// Embedding hosts receive notices here instead of ElyMail posting them directly.
    pub host_notices: bool,
    /// Routes operation toasts to the embedding window, independently of new-mail notices.
    pub feedback: Option<Feedback>,
    pub root: WeakEntity<Root>,
    pub side: Entity<Side>,
}

pub fn text(cx: &App, key: &str, args: &[(&str, &str)]) -> SharedString {
    ely_ui::i18n::text(cx, key, args)
}

pub fn open(app: AppId, window: &mut Window, cx: &mut App) -> Entity<Root> {
    let mail = start(system_parts(app), Some(window), cx);
    let root = attach(app, &mail, false, window, cx);
    taken(app, &mail, cx);
    root
}

/// A login start: mail syncs and alerts from the tray.
pub fn open_in_tray(app: AppId, cx: &mut App) {
    in_tray(app, system_parts(app), cx);
}

pub(crate) fn in_tray(app: AppId, parts: Parts, cx: &mut App) -> Entity<Mail> {
    let mail = start(parts, None, cx);
    taken(app, &mail, cx);
    mail
}

fn system_parts(app: AppId) -> Parts {
    match ely_platform::data_dir(app) {
        Ok(dir) => Parts::system(&dir),
        Err(error) => ely_platform::startup::fail(app, &format!("{error:#}")),
    }
}

fn start(parts: Parts, window: Option<&mut Window>, cx: &mut App) -> Entity<Mail> {
    let mail = cx.new(|cx| Mail::new(parts, window, cx));
    crate::storage::install(mail.downgrade(), cx);
    crate::remote::install(mail.downgrade(), cx);
    // Quitting asks first, with or without a window.
    crate::writing::guard_quit(mail.downgrade(), cx);
    mail
}

/// Takes launch files and keeps the tray.
fn taken(app: AppId, mail: &Entity<Mail>, cx: &mut App) {
    // Message files open to read; others go into a draft.
    let files = ely_ui::launch_files(cx);
    mail.update(cx, |mail, cx| mail.take_files(files, cx));
    let handed = mail.downgrade();
    ely_ui::on_open(cx, move |path, _, cx| {
        handed
            .update(cx, |mail, cx| mail.take_files(vec![path], cx))
            .map_err(|error| format!("the mail window is gone: {error}"))
    });
    // Closing the window leaves sync and the Outbox running.
    let kept = mail.clone();
    let tray = ely_ui::tray::keep(
        app,
        TRAY_PNG,
        "envelope",
        move |window, cx| attach(app, &kept, true, window, cx),
        cx,
    );
    if let Err(error) = tray {
        log::warn!("mail: no tray, so closing the window quits: {error:#}");
    }
}

/// Builds the mail view for a host app's tab. The host owns the window and its
/// chrome; this draws only mail's content and side panel. `dir` holds the
/// account store, vault and working copies, as [`Parts::system`] lays out.
///
/// Unlike [`open`], no tray, quit guard or launch-file handoff is installed:
/// the host decides the window's lifecycle.
pub fn embed(dir: &Path, window: &mut Window, cx: &mut App) -> Entity<Mail> {
    // A host that is not ElyMail's own `run` has none of ely_ui's globals; the
    // message catalogs must be in place before the view reads any text.
    // `embed_init` installs them once and is a no-op on later calls.
    ely_ui::embed_init(AppId::Mail, cx);
    cx.new(|cx| {
        let mut mail = Mail::system(dir, window, cx);
        mail.embedded = true;
        mail
    })
}

/// Creates one host-owned Mail runtime. The host may render this same entity in
/// a tab, but closing the tab must not drop the entity.
pub fn host(dir: &Path, window: &mut Window, cx: &mut App) -> Entity<Mail> {
    host_with_vault(dir, Vault::system(), window, cx)
}

/// Create an embedded host using its credential backend from the first sync.
pub fn host_with_vault(dir: &Path, vault: Vault, window: &mut Window, cx: &mut App) -> Entity<Mail> {
    ely_ui::embed_init(AppId::Mail, cx);
    let dir = dir.to_path_buf();
    cx.new(|cx| {
        let work = cx.background_spawn(async move {
            let mut parts = Parts::system(&dir);
            parts.vault = vault;
            recover_parts(parts)
        });
        let mut mail = Mail::starting(work, Some(window), cx);
        mail.embedded = true;
        mail.host_notices = true;
        mail
    })
}

const TRAY_PNG: &[u8] = include_bytes!("../../../assets/icons/ely-mail.png");

/// The window's root around `mail`; `again` from the tray.
pub(crate) fn attach(
    app: AppId,
    mail: &Entity<Mail>,
    again: bool,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Root> {
    let root = ely_ui::tool_root(app, mail.clone().into(), crate::menu::menus(cx), window, cx);
    mail.update(cx, |mail, cx| {
        if again {
            mail.rehome(window, cx);
        }
        mail.root = root.downgrade();
        window.focus(&mail.focus, cx);
    });
    crate::writing::guard_leaving(mail.downgrade(), window, cx);
    root
}

impl Mail {
    pub fn new(parts: Parts, window: Option<&mut Window>, cx: &mut Context<Self>) -> Self {
        let work = cx.background_spawn(async move { recover_parts(parts) });
        Self::answer_notices(cx);
        Self::starting(work, window, cx)
    }

    pub(super) fn system(dir: &Path, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let dir = dir.to_path_buf();
        let work = cx.background_spawn(async move { recover_parts(Parts::system(&dir)) });
        Self::answer_notices(cx);
        Self::starting(work, Some(window), cx)
    }

    fn starting(work: gpui::Task<Parts>, window: Option<&mut Window>, cx: &mut Context<Self>) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("mail")
            .enable_all()
            .build()
            .unwrap_or_else(|error| {
                ely_platform::startup::fail(AppId::Mail, &format!("no mail runtime: {error}"))
            });
        // The actual store and TLS roots are prepared on the background executor.
        let parts = Parts {
            store: Err(String::new()),
            providers: Arc::new(Auth::provider),
            vault: Vault::system(),
            tls: Err(String::new()),
            copies: PathBuf::new(),
            settings: PathBuf::new(),
            open: Arc::new(ely_platform::apps::open_file),
        };
        let store = parts.store;
        let read_only = None;
        let this = cx.weak_entity();
        let mail = Mail {
            store: store.map(|store| Arc::new(Mutex::new(store))),
            initializing: true,
            pending_files: Vec::new(),
            read_only_shown: read_only.is_some(),
            read_only,
            vault: Arc::new(parts.vault),
            tls: parts.tls,
            providers: parts.providers,
            runtime: Arc::new(runtime),
            accounts: None,
            folded: HashSet::new(),
            open: Open::Inboxes,
            filter: Filter::default(),
            held: Vec::new(),
            seeking: Seeking::new(window, cx),
            listing: Listing::default(),
            reading: Reading::default(),
            unread: Unread::new(),
            adding: None,
            credential_controls: None,
            credential_binding: None,
            credential_closed: None,
            removing: None,
            identity: None,
            ruling: None,
            people: None,
            unimporting: None,
            cache: Default::default(),
            cap: Default::default(),
            remote: Default::default(),
            login: Default::default(),
            settings: parts.settings,
            syncs: Syncs::new(),
            runs: 0,
            paused: false,
            asked: 0,
            pushing: HashMap::new(),
            reopening: HashSet::new(),
            unwanted: HashSet::new(),
            shelved: Vec::new(),
            deleting: None,
            drafts_up: None,
            sent_copy: None,
            runner: Runner::default(),
            queued: Vec::new(),
            pending: 0,
            erasing: None,
            downloading: HashSet::new(),
            body_asked: None,
            copies: parts.copies,
            open_copy: parts.open,
            quitting: false,
            quit_anyway: false,
            focus: cx.focus_handle(),
            embedded: false,
            host_notices: false,
            feedback: None,
            root: WeakEntity::new_invalid(),
            side: cx.new(|_| Side::new(this)),
        };
        cx.spawn(async move |this, cx| {
            let parts = work.await;
            this.update(cx, |mail, cx| {
                mail.read_only = parts
                    .store
                    .as_ref()
                    .ok()
                    .and_then(|store| store.read_only().map(str::to_owned));
                mail.store = parts.store.map(|store| Arc::new(Mutex::new(store)));
                mail.vault = Arc::new(parts.vault);
                mail.tls = parts.tls;
                mail.providers = parts.providers;
                mail.read_only_shown = mail.read_only.is_some();
                mail.copies = parts.copies;
                mail.settings = parts.settings;
                mail.open_copy = parts.open;
                mail.initializing = false;
                mail.read_accounts(cx);
                mail.read_cap(cx);
                mail.read_remote(cx);
                mail.read_login(cx);
                let files = std::mem::take(&mut mail.pending_files);
                if !files.is_empty() {
                    mail.take_files(files, cx);
                }
                mail.notify(cx);
            })
            .ok();
        })
        .detach();
        Self::sync_on_a_timer(cx);
        Self::look_on_a_timer(cx);
        mail
    }

    pub fn read_accounts(&mut self, cx: &mut Context<Self>) {
        self.with_store(
            cx,
            |store| Ok((store.accounts()?, store.folded()?)),
            |mail, read, cx| {
                let first = mail.accounts.is_none();
                let read = read.map(|(accounts, folded)| {
                    mail.folded = folded.into_iter().collect();
                    accounts
                });
                if let Ok(accounts) = &read {
                    let still = |id| accounts.iter().any(|(each, _)| *each == id);
                    if mail.open.account().is_some_and(|id| !still(id)) {
                        mail.open = Open::Inboxes;
                    }
                }
                mail.accounts = Some(read);
                if first {
                    mail.sync_all(cx);
                }
                mail.read_mail(cx);
            },
        );
    }

    pub fn accounts(&self) -> &[(AccountId, Account)] {
        match &self.accounts {
            Some(Ok(accounts)) => accounts,
            _ => &[],
        }
    }

    /// Opens the unified inbox and clears search/filter state.
    pub fn open_inboxes(&mut self, cx: &mut Context<Self>) {
        self.stop_seeking(cx);
        self.filter = Filter::default();
        self.open_box(Open::Inboxes, cx);
    }

    /// Stops hosted background work before the host drops this runtime.
    pub fn shutdown(&mut self, cx: &mut Context<Self>) {
        self.set_paused(true, cx);
    }

    /// Redraws the window and its account list.
    pub fn notify(&self, cx: &mut Context<Self>) {
        self.side.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    /// Store work off the window's thread.
    pub fn with_store<R: Send + 'static>(
        &self,
        cx: &mut Context<Self>,
        work: impl FnOnce(&mut Store) -> ely_mail_engine::Result<R> + Send + 'static,
        then: impl FnOnce(&mut Mail, Result<R, String>, &mut Context<Mail>) + 'static,
    ) {
        if self.initializing {
            return;
        }
        let store = match &self.store {
            Ok(store) => store.clone(),
            Err(error) => {
                self.failed("mail.error.store", error, cx);
                return;
            }
        };
        let read = cx.background_spawn(async move {
            let mut store = store
                .lock()
                .map_err(|_| "a store task panicked".to_owned())?;
            work(&mut store).map_err(|err| err.to_string())
        });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |mail, cx| {
                then(mail, read, cx);
                mail.notify(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Network work on the mail runtime; abort stops it.
    pub fn on_runtime<R: Send + 'static>(
        &self,
        cx: &mut Context<Self>,
        work: impl Future<Output = R> + Send + 'static,
        then: impl FnOnce(&mut Mail, Result<R, String>, &mut Context<Mail>) + 'static,
    ) -> tokio::task::AbortHandle {
        let task = self.runtime.spawn(work);
        let abort = task.abort_handle();
        cx.spawn(async move |this, cx| {
            let done = task.await;
            if done.as_ref().is_err_and(|err| err.is_cancelled()) {
                return;
            }
            let done = done.map_err(|err| format!("a mail task failed: {err}"));
            this.update(cx, |mail, cx| {
                then(mail, done, cx);
                mail.notify(cx);
            })
            .ok();
        })
        .detach();
        abort
    }

    /// Not logged: the words may name an address.
    pub fn toast(&self, text: SharedString, severity: Severity, cx: &mut App) {
        if let Some(feedback) = &self.feedback {
            feedback(text, severity, cx);
            return;
        }
        match self.root.upgrade() {
            Some(root) => root.update(cx, |root, cx| root.toast(text, severity, cx)),
            None => log::info!("mail: the window is closed, so a note is not shown"),
        }
    }

    /// A reopened window: inputs of the closed one go.
    pub(crate) fn rehome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        log::info!("mail: the window opened again");
        self.adding = None;
        if let Some(closed) = &self.credential_closed { closed(); }
        self.seeking.rehome(window, cx);
    }

    pub fn failed(&self, key: &str, error: &str, cx: &mut App) {
        log::warn!("mail: {key}");
        let words = text(cx, key, &[("error", error)]);
        self.toast(words, Severity::Danger, cx);
    }
}

impl gpui::EventEmitter<MailNotice> for Mail {}
