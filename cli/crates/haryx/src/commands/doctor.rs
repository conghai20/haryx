//! `haryx ai doctor`: the command side of [`haryx_core::claude_setup`].

use haryx_core::claude_setup::{self, Readiness};
use haryx_core::provider::Provider;
use haryx_core::switcher::Switcher;
use serde_json::{Value, json};

use super::CommandError;
use super::accounts::fail;
use super::profile_view::print_json;

/// Reports and exits 0 either way: the result is the answer, not a failure of the command. With
/// `fix`, a missing Claude Code is installed first (Anthropic's installer); that exits non-zero
/// when Claude Code is still missing afterwards.
pub fn run(json: bool, fix: bool, debug: bool) -> Result<(), CommandError> {
    let switcher = Switcher::from_process(debug).map_err(fail)?;
    let fix_error = (fix && claude_setup::claude_bin().is_err())
        .then(|| claude_setup::install_claude(json).err())
        .flatten();
    let readiness = Readiness {
        claude: claude_setup::claude_bin().ok(),
        signed_in_email: switcher.get_current_account().map(|(email, _)| email),
    };
    let report = Report {
        readiness: &readiness,
        config_path: switcher.claude_config_path().display().to_string(),
        desktop: desktop_app(),
        warnings: super::swap::tool_warnings(),
    };
    if json {
        print_json(&report_json(&report));
    } else {
        print_text(&report);
    }
    match fix_error {
        Some(e) => Err(fail(e)),
        None if fix && readiness.claude.is_none() => Err(fail(haryx_core::Error::General(
            "Claude Code is still not found after the installer ran.".into(),
        ))),
        None => Ok(()),
    }
}

/// Claude Desktop, found as `haryx ai desktop open` finds it.
#[cfg(any(target_os = "macos", windows))]
fn desktop_app() -> Option<String> {
    super::desktop_open::installed_app().map(|p| p.display().to_string())
}

/// No Claude Desktop exists for this system.
#[cfg(not(any(target_os = "macos", windows)))]
fn desktop_app() -> Option<String> {
    None
}

/// What `doctor` found: the two readiness checks, plus Claude Desktop, which only Claude Desktop
/// per account needs and so is never a problem on its own.
struct Report<'a> {
    readiness: &'a Readiness,
    config_path: String,
    desktop: Option<String>,
    /// Why a switched account may not take effect (Copilot: a token in the environment).
    warnings: Vec<(Provider, String)>,
}

fn report_json(report: &Report) -> Value {
    let r = report.readiness;
    json!({
        "ready": r.is_ready(),
        "claude": r.claude.as_ref().map(|p| p.display().to_string()),
        "signedIn": r.signed_in_email.is_some(),
        "email": r.signed_in_email,
        "configPath": report.config_path,
        "installCommand": claude_setup::INSTALL_COMMAND,
        "desktop": report.desktop,
        "desktopDownload": claude_setup::DESKTOP_DOWNLOAD_URL,
        "problems": r.problems().iter().map(|p| json!({
            "code": p.code(),
            "message": p.message(),
            "fix": p.fix(),
        })).collect::<Vec<_>>(),
        "warnings": report.warnings.iter().map(|(p, w)| json!({
            "provider": p.name(),
            "message": w,
        })).collect::<Vec<_>>(),
    })
}

fn print_text(report: &Report) {
    let r = report.readiness;
    let claude = r
        .claude
        .as_ref()
        .map_or("not found".into(), |p| p.display().to_string());
    let signed_in = r.signed_in_email.as_deref().unwrap_or("no");
    println!("Claude Code     {claude}");
    println!("Signed in       {signed_in}  ({})", report.config_path);
    // Linux has no Claude Desktop, so there is nothing to look for or download.
    if cfg!(any(target_os = "macos", windows)) {
        let desktop = report.desktop.clone().unwrap_or_else(|| {
            format!(
                "not found (download: {})",
                claude_setup::DESKTOP_DOWNLOAD_URL
            )
        });
        println!("Claude Desktop  {desktop}");
    }
    for (p, w) in &report.warnings {
        println!("\n{}: {w}", p.label());
    }
    let problems = r.problems();
    if problems.is_empty() {
        println!("\nReady.");
        return;
    }
    for p in problems {
        println!("\n{}\n  {}", p.message(), p.fix());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report<'a>(r: &'a Readiness, desktop: Option<&str>) -> Report<'a> {
        Report {
            readiness: r,
            config_path: "/h/.claude.json".into(),
            desktop: desktop.map(str::to_owned),
            warnings: vec![(Provider::Copilot, "GH_TOKEN is set".into())],
        }
    }

    #[test]
    fn json_lists_each_problem_with_its_fix() {
        let r = Readiness {
            claude: None,
            signed_in_email: None,
        };
        let v = report_json(&report(&r, None));
        assert_eq!(v["ready"], false);
        assert_eq!(v["desktop"], Value::Null);
        assert_eq!(v["desktopDownload"], claude_setup::DESKTOP_DOWNLOAD_URL);
        assert_eq!(v["signedIn"], false);
        assert_eq!(v["problems"][0]["code"], "claude_missing");
        assert_eq!(v["problems"][1]["code"], "not_signed_in");
        assert!(
            v["problems"][0]["fix"]
                .as_str()
                .unwrap()
                .contains(claude_setup::INSTALL_COMMAND)
        );
    }

    #[test]
    fn json_when_ready() {
        let r = Readiness {
            claude: Some("/x/claude".into()),
            signed_in_email: Some("a@x.com".into()),
        };
        let v = report_json(&report(&r, Some("/Applications/Claude.app")));
        assert_eq!(v["ready"], true);
        assert_eq!(v["desktop"], "/Applications/Claude.app");
        assert_eq!(v["email"], "a@x.com");
        assert_eq!(v["problems"].as_array().unwrap().len(), 0);
        assert_eq!(v["warnings"][0]["provider"], "copilot");
        assert_eq!(v["warnings"][0]["message"], "GH_TOKEN is set");
    }
}
