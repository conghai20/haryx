//! The adapters and process check sync uses: the system's, or in tests ones that never reach
//! this machine's keychain, tools or processes.

#[cfg(test)]
pub(in crate::sync) use fakes::RUNNING;
#[cfg(test)]
pub(super) use fakes::{apps, tool};
#[cfg(not(test))]
pub(super) use system::{apps, tool};

#[cfg(not(test))]
mod system {
    use crate::paths::PathEnv;
    use crate::provider::Provider;
    use crate::provider::swap::app::{AppControl, SystemApps};
    use crate::provider::swap::{Tool, tool_for};

    pub fn tool(env: &PathEnv, provider: Provider) -> crate::Result<Box<dyn Tool>> {
        tool_for(provider, env).unwrap_or_else(|| {
            Err(crate::Error::Validation(format!(
                "{} is not a swap provider",
                provider.name()
            )))
        })
    }

    pub fn apps() -> &'static dyn AppControl {
        &SystemApps
    }
}

#[cfg(test)]
pub(in crate::sync) mod fakes {
    use std::cell::Cell;

    use crate::paths::PathEnv;
    use crate::provider::Provider;
    use crate::provider::swap::AppInfo;
    use crate::provider::swap::Tool;
    use crate::provider::swap::app::AppControl;
    use crate::provider::swap::fake::FakeTool;
    use crate::provider::swap::grok::{Endpoints, GrokTool};

    thread_local! {
        /// Whether the tools run, for the live-install guard.
        pub static RUNNING: Cell<bool> = const { Cell::new(false) };
    }

    /// Grok's real adapter on `<home>/.grok/auth.json`; Copilot and Zed a fake.
    pub fn tool(env: &PathEnv, provider: Provider) -> crate::Result<Box<dyn Tool>> {
        Ok(match provider {
            Provider::Grok => Box::new(GrokTool::at(
                &env.home.join(".grok").join("auth.json"),
                Endpoints {
                    proxy: "http://127.0.0.1:9/v1".into(),
                    token: "http://127.0.0.1:9/oauth2/token".into(),
                },
            )),
            _ => Box::new(FakeTool::new(None)),
        })
    }

    struct Apps;

    impl AppControl for Apps {
        fn pids(&self, _names: &[&str]) -> Vec<u32> {
            if RUNNING.with(Cell::get) {
                vec![9]
            } else {
                Vec::new()
            }
        }

        fn quit(&self, _app: &AppInfo, _pids: &[u32]) -> crate::Result<()> {
            Ok(())
        }

        fn open(&self, _app: &AppInfo) -> crate::Result<()> {
            Ok(())
        }
    }

    pub fn apps() -> &'static dyn AppControl {
        &Apps
    }
}
