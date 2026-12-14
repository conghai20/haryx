//! Where a switch does not reach: the `.env` Gemini CLI reads in a folder may not be the one HaryX
//! writes (`~/.gemini/.env`).
//!
//! Gemini CLI loads one `.env` file, the first it finds walking up from the current folder
//! (`findEnvFile`, `packages/cli/src/config/settings.ts`): in each folder `.gemini/.env` (only in a
//! trusted folder), then `.env`; at the top, `~/.gemini/.env` (trusted only), then `~/.env`. Folder
//! trust is on unless `security.folderTrust.enabled` is `false`. So a project's `.env` hides the
//! switch, and so does an untrusted folder. HaryX only warns: `~/.env` is the user's own file, read
//! by other tools, and `run` (which sets the key itself) is the way that always works.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// Gemini CLI's settings and `.env` folder name.
const GEMINI_DIR: &str = ".gemini";
const ENV_FILE: &str = ".env";
/// Variables that pick Gemini CLI's key, as a `.env` sets them.
const KEY_VARS: &[&str] = &["GEMINI_API_KEY", "GOOGLE_API_KEY"];

/// The `.env` Gemini CLI reads when started in `cwd`, as `findEnvFile` picks it.
pub fn env_file_read(
    cwd: &Path,
    home: &Path,
    trusted: bool,
    ignore_local_env: bool,
) -> Option<PathBuf> {
    let gemini_env = |dir: &Path| dir.join(GEMINI_DIR).join(ENV_FILE);
    for dir in cwd.ancestors() {
        if trusted && gemini_env(dir).is_file() {
            return Some(gemini_env(dir));
        }
        let env = dir.join(ENV_FILE);
        if env.is_file() && (!ignore_local_env || dir == home) {
            return Some(env);
        }
    }
    if trusted && gemini_env(home).is_file() {
        return Some(gemini_env(home));
    }
    Some(home.join(ENV_FILE)).filter(|p| p.is_file())
}

/// The variables of [`KEY_VARS`] a `.env` text sets.
fn keys_set(text: &str) -> Vec<&'static str> {
    KEY_VARS
        .iter()
        .copied()
        .filter(|var| {
            text.lines().any(|line| {
                let line = line.trim_start();
                let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
                line.strip_prefix(var)
                    .is_some_and(|rest| rest.trim_start().starts_with('='))
            })
        })
        .collect()
}

/// The two user settings that change which `.env` is read: `(folder trust on, ignoreLocalEnv)`.
fn settings(gemini_dir: &Path) -> (bool, bool) {
    let text = std::fs::read_to_string(gemini_dir.join("settings.json")).unwrap_or_default();
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let trust_on = v
        .pointer("/security/folderTrust/enabled")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let ignore_local = v
        .pointer("/advanced/ignoreLocalEnv")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    (trust_on, ignore_local)
}

/// What a switch, which writes `<home>/.gemini/.env`, should tell the user about a plain `gemini`
/// started in `cwd`. `run_cmd` is the command that always uses the named account.
pub fn warnings(home: &Path, cwd: &Path, run_cmd: &str) -> Vec<String> {
    let gemini_dir = home.join(GEMINI_DIR);
    let ours = gemini_dir.join(ENV_FILE);
    let (trust_on, ignore_local) = settings(&gemini_dir);
    let mut out = Vec::new();
    if let Some(found) = env_file_read(cwd, home, true, ignore_local).filter(|f| *f != ours) {
        let text = std::fs::read_to_string(&found).unwrap_or_default();
        let sets = match keys_set(&text).as_slice() {
            [] => String::new(),
            keys => format!(", and its {} wins", keys.join(" and ")),
        };
        out.push(format!(
            "Gemini CLI started in this folder reads {} instead of {}, so the switch does not \
             reach it{sets}; `{run_cmd}` always uses the account you name",
            found.display(),
            ours.display(),
        ));
    }
    if trust_on {
        let home_env = home.join(ENV_FILE);
        let home_key = std::fs::read_to_string(&home_env)
            .ok()
            .is_some_and(|t| !keys_set(&t).is_empty());
        let fallback = if home_key {
            format!(" and uses the key in {} instead", home_env.display())
        } else {
            " and gets no key from it".to_owned()
        };
        out.push(format!(
            "Gemini CLI reads {} only in folders you trust (its folder trust is on): in other \
             folders a plain `gemini` skips it{fallback}; `{run_cmd}` works in any folder",
            ours.display(),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const RUN: &str = "haryx ai --provider gemini run";

    /// A home with HaryX's `~/.gemini/.env` and a project folder in it.
    fn layout() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let project = home.join("code").join("app");
        std::fs::create_dir_all(home.join(GEMINI_DIR)).unwrap();
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(home.join(".gemini/.env"), "GEMINI_API_KEY=haryx\n").unwrap();
        (tmp, home, project)
    }

    #[test]
    fn a_trusted_folder_with_no_env_of_its_own_reads_haryxs() {
        let (_t, home, project) = layout();
        assert_eq!(
            env_file_read(&project, &home, true, false),
            Some(home.join(".gemini/.env"))
        );
    }

    #[test]
    fn a_projects_env_in_an_ancestor_hides_haryxs() {
        let (_t, home, project) = layout();
        let parent_env = home.join("code").join(".env");
        std::fs::write(&parent_env, "export GEMINI_API_KEY = mine\n").unwrap();
        assert_eq!(
            env_file_read(&project, &home, true, false),
            Some(parent_env.clone())
        );
        // With ignoreLocalEnv, a project's `.env` is skipped.
        assert_eq!(
            env_file_read(&project, &home, true, true),
            Some(home.join(".gemini/.env"))
        );
        let w = warnings(&home, &project, RUN);
        assert!(w[0].contains(&parent_env.display().to_string()), "{w:?}");
        assert!(w[0].contains("GEMINI_API_KEY wins"), "{w:?}");
        assert!(w[0].contains(RUN));
    }

    #[test]
    fn a_projects_gemini_env_counts_only_when_trusted() {
        let (_t, home, project) = layout();
        std::fs::create_dir_all(project.join(GEMINI_DIR)).unwrap();
        let theirs = project.join(".gemini/.env");
        std::fs::write(&theirs, "OTHER=1\n").unwrap();
        assert_eq!(env_file_read(&project, &home, true, false), Some(theirs));
        assert_eq!(env_file_read(&project, &home, false, false), None);
    }

    #[test]
    fn an_untrusted_folder_reads_home_env_not_haryxs() {
        let (_t, home, project) = layout();
        assert_eq!(env_file_read(&project, &home, false, false), None);
        std::fs::write(home.join(".env"), "GOOGLE_API_KEY=old\n").unwrap();
        assert_eq!(
            env_file_read(&project, &home, false, false),
            Some(home.join(".env"))
        );
        // Trusted, `~/.gemini/.env` comes first in the home folder.
        assert_eq!(
            env_file_read(&project, &home, true, false),
            Some(home.join(".gemini/.env"))
        );
        let w = warnings(&home, &project, RUN);
        assert_eq!(w.len(), 1, "{w:?}");
        assert!(w[0].contains("only in folders you trust"), "{w:?}");
        assert!(w[0].contains(&home.join(".env").display().to_string()));
    }

    #[test]
    fn no_trust_note_when_folder_trust_is_off() {
        let (_t, home, project) = layout();
        std::fs::write(
            home.join(".gemini/settings.json"),
            r#"{"security":{"folderTrust":{"enabled":false}}}"#,
        )
        .unwrap();
        assert!(warnings(&home, &project, RUN).is_empty());
    }

    #[test]
    fn reads_which_keys_an_env_sets() {
        assert_eq!(keys_set("GEMINI_API_KEY=x"), ["GEMINI_API_KEY"]);
        assert_eq!(keys_set("  export GOOGLE_API_KEY=x"), ["GOOGLE_API_KEY"]);
        assert!(keys_set("# GEMINI_API_KEY=x\nGEMINI_API_KEY_OLD=y").is_empty());
    }
}
