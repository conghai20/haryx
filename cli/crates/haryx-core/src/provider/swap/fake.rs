//! A fake tool, app control and sign-in for the swap flow's tests. Its sign-in text is
//! `<identity>:<token>`; anything without a `:` is a sign-in it cannot read.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::add::{SignInEnd, SignInRunner};
use super::app::AppControl;
use super::live::{LiveStore, MemoryLive};
use super::store::SwapStore;
use super::tool::{AppInfo, Credential, Identity, Secret, SignIn, Tool};
use crate::credentials::test_support::Sandbox;
use crate::error::{Error, Result};
use crate::provider::Provider;

pub(crate) const FAKE_APP: AppInfo = AppInfo {
    name: "Fake",
    processes: &["fake"],
    mac_bundle: Some("dev.fake"),
    launch: &["fake"],
};

pub(crate) struct FakeTool {
    pub live: MemoryLive,
    pub has_app: bool,
    /// The next write lands as unreadable text, as a store that silently kept another value.
    pub garble_next_write: AtomicBool,
    /// Runs once, after the next write lands (a store or registry failing mid-switch).
    pub after_next_write: Mutex<Option<AfterWrite>>,
    /// How many times [`Tool::identity`] ran (a network call for some tools).
    pub identity_calls: std::sync::atomic::AtomicUsize,
}

pub(crate) type AfterWrite = Box<dyn FnOnce(&MemoryLive) + Send>;

impl FakeTool {
    pub fn new(live: Option<&str>) -> Self {
        let tool = FakeTool {
            live: MemoryLive::default(),
            has_app: false,
            garble_next_write: AtomicBool::new(false),
            after_next_write: Mutex::new(None),
            identity_calls: std::sync::atomic::AtomicUsize::new(0),
        };
        if let Some(v) = live {
            tool.live.write(v).unwrap();
            tool.live.forget_previous().unwrap();
        }
        tool
    }

    pub fn with_app(mut self) -> Self {
        self.has_app = true;
        self
    }

    pub fn after_next_write(&self, hook: impl FnOnce(&MemoryLive) + Send + 'static) {
        *self.after_next_write.lock().unwrap() = Some(Box::new(hook));
    }

    pub fn live_text(&self) -> Option<String> {
        self.live.get()
    }
}

impl Tool for FakeTool {
    fn provider(&self) -> Provider {
        Provider::Grok
    }

    fn read_live(&self) -> Result<Option<Secret>> {
        Ok(self.live.read()?.map(Secret::new))
    }

    fn write_live(&self, secret: &Secret) -> Result<()> {
        let text = if self.garble_next_write.swap(false, Ordering::SeqCst) {
            "garbled"
        } else {
            secret.expose()
        };
        self.live.write(text)?;
        if let Some(hook) = self.after_next_write.lock().unwrap().take() {
            hook(&self.live);
        }
        Ok(())
    }

    fn clear_live(&self) -> Result<()> {
        self.live.clear()
    }

    fn forget_previous(&self) -> Result<()> {
        self.live.forget_previous()
    }

    fn identity(&self, secret: &Secret) -> Result<Identity> {
        self.identity_calls.fetch_add(1, Ordering::SeqCst);
        let (who, _) = secret
            .expose()
            .split_once(':')
            .ok_or_else(|| Error::Validation("not a fake sign-in".into()))?;
        Ok(Identity {
            key: format!("id-{who}"),
            email: Some(format!("{who}@x.com")),
            plan: None,
            credential: Credential::Oauth,
            key_hint: None,
        })
    }

    fn app(&self) -> Option<AppInfo> {
        self.has_app.then_some(FAKE_APP)
    }

    fn cli_processes(&self) -> &'static [&'static str] {
        &["fake-cli"]
    }

    fn follows(&self) -> &'static [&'static str] {
        &["cli"]
    }

    fn sign_in(&self) -> SignIn {
        SignIn::Command(vec!["fake".into(), "login".into()])
    }
}

/// Apps: which names run, and what was quit and opened.
#[derive(Default)]
pub(crate) struct FakeApps {
    pub running: Mutex<Vec<(u32, String)>>,
    pub quits: Mutex<Vec<Vec<u32>>>,
    pub opens: Mutex<usize>,
}

impl FakeApps {
    pub fn running(names: &[(u32, &str)]) -> Self {
        let apps = FakeApps::default();
        *apps.running.lock().unwrap() = names.iter().map(|(p, n)| (*p, n.to_string())).collect();
        apps
    }
}

impl AppControl for FakeApps {
    fn pids(&self, names: &[&str]) -> Vec<u32> {
        super::app::pids_in(&self.running.lock().unwrap(), names)
    }

    fn quit(&self, _app: &AppInfo, pids: &[u32]) -> Result<()> {
        self.quits.lock().unwrap().push(pids.to_vec());
        self.running
            .lock()
            .unwrap()
            .retain(|(p, _)| !pids.contains(p));
        Ok(())
    }

    fn open(&self, _app: &AppInfo) -> Result<()> {
        *self.opens.lock().unwrap() += 1;
        Ok(())
    }
}

/// A sign-in that, when run, sees the live store cleared and then writes `writes` into it (or
/// does nothing and ends as `end`).
pub(crate) struct FakeSignIn<'a> {
    pub tool: &'a FakeTool,
    pub writes: Option<&'a str>,
    pub end: SignInEnd,
    pub saw_cleared: AtomicBool,
}

impl<'a> FakeSignIn<'a> {
    pub fn signs_in(tool: &'a FakeTool, text: &'a str) -> Self {
        FakeSignIn {
            tool,
            writes: Some(text),
            end: SignInEnd::Cancelled,
            saw_cleared: AtomicBool::new(false),
        }
    }

    pub fn ends(tool: &'a FakeTool, end: SignInEnd) -> Self {
        FakeSignIn {
            tool,
            writes: None,
            end,
            saw_cleared: AtomicBool::new(false),
        }
    }
}

impl SignInRunner for FakeSignIn<'_> {
    fn run(
        &self,
        _how: &SignIn,
        _timeout: Duration,
        poll: &dyn Fn() -> Result<Option<Secret>>,
    ) -> Result<SignInEnd> {
        self.saw_cleared
            .store(self.tool.live_text().is_none(), Ordering::SeqCst);
        if let Some(text) = self.writes {
            self.tool.live.write(text)?;
            if let Some(secret) = poll()? {
                return Ok(SignInEnd::SignedIn(secret));
            }
        }
        Ok(self.end.clone())
    }
}

/// A swap store in a sandbox, for the fake tool.
pub(crate) fn store() -> (Sandbox, SwapStore) {
    let sb = Sandbox::macos();
    let store = SwapStore::at(
        &sb.store_root(),
        &sb.env,
        Provider::Grok,
        sb.keychain.clone(),
        sb.tunables,
    );
    (sb, store)
}

/// Save `text` (a fake sign-in) as a slot.
pub(crate) fn seed(store: &SwapStore, tool: &FakeTool, text: &str) -> i64 {
    let secret = Secret::new(text);
    let identity = tool.identity(&secret).unwrap();
    store.save(&secret, &identity, None, None, 1).unwrap().0.num
}
