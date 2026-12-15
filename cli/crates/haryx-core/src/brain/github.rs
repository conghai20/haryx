//! What a GitHub sign-in can see, for choosing on a new machine: the account a token belongs to
//! (`GET /user`) and the private repositories it can reach (`GET /user/repos`). A fine-grained
//! token sees only the repositories it was given.

use std::time::Duration;

use serde_json::Value;

use crate::oauth::http::{self, FetchError};

const API: &str = "https://api.github.com";
const HTTP_TIMEOUT: Duration = Duration::from_secs(15);
const PER_PAGE: usize = 100;
/// At most this many pages (1,000 repositories), most recently updated first.
const MAX_PAGES: usize = 10;

/// One private repository the sign-in can reach.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Repo {
    /// `owner/name`, what `haryx brain init --repo` takes.
    pub name: String,
    /// The https clone URL.
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GithubError {
    /// GitHub turned the token down (expired, revoked, or missing the needed access).
    #[error("GitHub refused this sign-in")]
    Refused,
    #[error("cannot reach GitHub: {0}")]
    Fetch(String),
}

fn get(path: &str, token: &str) -> Result<Value, GithubError> {
    let auth = format!("Bearer {token}");
    let headers = [
        ("authorization", auth.as_str()),
        ("accept", "application/vnd.github+json"),
        ("x-github-api-version", "2022-11-28"),
        ("user-agent", crate::PROG),
    ];
    // Never followed: a redirect would carry the token to another host.
    match http::get_no_redirect(&format!("{API}{path}"), &headers, HTTP_TIMEOUT) {
        Ok(resp) => resp.json().map_err(|e| GithubError::Fetch(e.to_string())),
        Err(FetchError::Http {
            status: 401 | 403, ..
        }) => Err(GithubError::Refused),
        Err(e) => Err(GithubError::Fetch(e.to_string())),
    }
}

/// The GitHub user name the token signs in as.
pub fn login(token: &str) -> Result<String, GithubError> {
    parse_login(&get("/user", token)?).ok_or_else(|| GithubError::Fetch("no user name".into()))
}

/// The private repositories the token can reach, most recently updated first.
pub fn private_repos(token: &str) -> Result<Vec<Repo>, GithubError> {
    let mut all = Vec::new();
    for page in 1..=MAX_PAGES {
        let path =
            format!("/user/repos?visibility=private&sort=updated&per_page={PER_PAGE}&page={page}");
        let body = get(&path, token)?;
        let count = body.as_array().map_or(0, Vec::len);
        all.extend(parse_repos(&body));
        if count < PER_PAGE {
            break;
        }
    }
    Ok(all)
}

pub fn parse_login(body: &Value) -> Option<String> {
    body.get("login")
        .and_then(Value::as_str)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
}

/// The private entries of one `/user/repos` page; anything public or malformed is left out.
pub fn parse_repos(body: &Value) -> Vec<Repo> {
    body.as_array()
        .into_iter()
        .flatten()
        .filter(|r| r.get("private").and_then(Value::as_bool) == Some(true))
        .filter_map(|r| {
            Some(Repo {
                name: r.get("full_name")?.as_str()?.to_owned(),
                url: r.get("clone_url")?.as_str()?.to_owned(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_login_is_read_from_the_user() {
        assert_eq!(
            parse_login(&json!({"login": "octocat", "id": 1})).as_deref(),
            Some("octocat")
        );
        assert_eq!(parse_login(&json!({"login": ""})), None);
        assert_eq!(parse_login(&json!({})), None);
    }

    #[test]
    fn only_private_repositories_are_listed() {
        let page = json!([
            {"full_name": "me/second-brain", "clone_url": "https://github.com/me/second-brain.git", "private": true},
            {"full_name": "me/site", "clone_url": "https://github.com/me/site.git", "private": false},
            {"full_name": "me/broken", "private": true},
            "not a repo"
        ]);
        assert_eq!(
            parse_repos(&page),
            vec![Repo {
                name: "me/second-brain".into(),
                url: "https://github.com/me/second-brain.git".into(),
            }]
        );
        assert!(parse_repos(&json!({"message": "Bad credentials"})).is_empty());
    }
}
