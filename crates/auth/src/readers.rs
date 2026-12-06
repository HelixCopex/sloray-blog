//! GitHub proof is confined to a short-lived comment session.
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

pub const READER_COOKIE: &str = "sloray_reader";
pub const FLOW_COOKIE: &str = "sloray_comment_flow";
pub const GITHUB_CALLBACK_PATH: &str = "/api/v1/comment-auth/github/callback";
/// Upper bound for a post-verification return target. Anything longer is not a
/// page this site serves.
const MAX_RETURN_TO: usize = 2048;
pub struct Github {
    client_id: String,
    secret: String,
    callback: String,
}

#[derive(Deserialize, Serialize, Clone, utoipa::ToSchema)]
pub struct Email {
    pub email: String,
    pub primary: bool,
}
#[derive(Deserialize)]
struct ProviderEmail {
    email: String,
    primary: bool,
    verified: bool,
}
#[derive(Deserialize)]
struct Profile {
    id: i64,
    login: String,
}
#[derive(Deserialize)]
struct Grant {
    access_token: String,
}

pub struct Reader {
    pub github_id: i64,
    pub login: String,
    pub emails: Vec<Email>,
    pub verified_at: DateTime<Utc>,
}
pub struct Authorization {
    pub url: String,
    pub binding: String,
}

fn stmt(sql: &str, values: Vec<sea_orm::Value>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Postgres, sql, values)
}

/// Browser pages that may be restored after the GitHub round trip.
///
/// The guestbook lives at `/`, article discussions live under `/posts/<slug>`,
/// and standalone pages are served from the root. Reserved prefixes and asset
/// paths are rejected so a crafted link cannot bounce the reader into the admin
/// UI or a JSON API response right after they authorize the OAuth app.
fn is_site_page(path: &str) -> bool {
    if path == "/" {
        return true;
    }
    // Astro serves the same page with or without a trailing slash, so accept
    // `/about/` just like `/about`.
    let path = path.strip_suffix('/').unwrap_or(path);
    let Some(rest) = path.strip_prefix('/') else {
        return false;
    };
    let segments: Vec<&str> = rest.split('/').collect();
    let Some(first) = segments.first() else {
        return false;
    };
    !first.is_empty()
        && !first.starts_with('_')
        && !first.contains('.')
        && segments.iter().all(|segment| !segment.is_empty())
        && !matches!(
            *first,
            "api" | "admin" | "login" | "logout" | "setup" | "healthz" | "readyz"
        )
}

/// Identifiers needed to resolve an avatar without persisting the full address on a comment.
pub struct Mailbox {
    pub digest: Vec<u8>,
    pub cravatar_hash: Vec<u8>,
    pub qq_number: Option<String>,
}

impl Mailbox {
    pub fn from_address(address: &str) -> Self {
        let normalized = address.trim().to_lowercase();
        let qq_number = normalized
            .strip_suffix("@qq.com")
            .filter(|s| !s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit()))
            .map(str::to_owned);
        Self {
            digest: crate::token_hash(&normalized),
            cravatar_hash: md5::Md5::digest(normalized.as_bytes()).to_vec(),
            qq_number,
        }
    }

    pub fn guest(value: &str) -> Option<Self> {
        let value = value.trim();
        if value.len() > 254 || value.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return None;
        }
        let (local, domain) = value.rsplit_once('@')?;
        if local.is_empty()
            || local.len() > 64
            || !local
                .chars()
                .all(|c| c.is_alphanumeric() || "!#$%&'*+-/=?^_`{|}~.".contains(c))
            || local.contains("..")
            || local.starts_with('.')
            || local.ends_with('.')
            || !domain.contains('.')
            || !domain.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
        {
            return None;
        }
        Some(Self::from_address(value))
    }
}

impl Reader {
    pub fn verified_mailbox(&self, selected: &str) -> Option<Mailbox> {
        self.emails
            .iter()
            .find(|email| email.email == selected)
            .map(|email| Mailbox::from_address(&email.email))
    }
}

impl Github {
    pub fn callback_url(site: Option<&str>) -> Option<String> {
        Some(
            Url::parse(site?)
                .ok()?
                .join(GITHUB_CALLBACK_PATH)
                .ok()?
                .to_string(),
        )
    }

    pub fn new(site: Option<&str>, client_id: String, secret: String) -> Option<Self> {
        let callback = Self::callback_url(site)?;
        Some(Self {
            client_id,
            secret,
            callback,
        })
    }

    pub async fn begin(&self, db: &DatabaseConnection, return_to: &str) -> Result<Authorization> {
        let callback = Url::parse(&self.callback)?;
        let return_url = Self::return_target(&callback, return_to)?;
        let state = crate::generate_token();
        let verifier = crate::generate_token();
        db.execute_raw(stmt(
            "INSERT INTO comment_oauth_flows(state_hash,return_to,expires_at)
             VALUES($1,$2,now()+interval '10 minutes')",
            vec![
                crate::token_hash(&state).into(),
                return_url.to_string().into(),
            ],
        ))
        .await?;
        let mut url = Url::parse("https://github.com/login/oauth/authorize")?;
        url.query_pairs_mut().extend_pairs([
            ("client_id", self.client_id.as_str()),
            ("redirect_uri", &self.callback),
            ("scope", "user:email"),
            ("state", &state),
            (
                "code_challenge",
                &URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())),
            ),
            ("code_challenge_method", "S256"),
        ]);
        Ok(Authorization {
            url: url.into(),
            binding: format!("{state}.{verifier}"),
        })
    }

    /// Resolve the browser-supplied `return_to` into an absolute URL on this site.
    ///
    /// The value comes from the page the reader was on, so it is always a
    /// same-origin browser path: `/` for the home guestbook, `/posts/<slug>` for
    /// an article discussion. Anything else — another origin, an API or admin
    /// endpoint, a fragment — is rejected instead of silently redirecting the
    /// reader somewhere unexpected after the GitHub round trip.
    fn return_target(callback: &Url, return_to: &str) -> Result<Url> {
        ensure!(
            !return_to.is_empty() && return_to.len() <= MAX_RETURN_TO,
            "invalid return path"
        );
        ensure!(
            return_to.starts_with('/') && !return_to.starts_with("//"),
            "invalid return path"
        );
        let target = callback.join(return_to)?;
        ensure!(
            target.origin() == callback.origin()
                && target.fragment().is_none()
                && is_site_page(target.path()),
            "invalid return path"
        );
        Ok(target)
    }

    pub async fn complete(
        &self,
        db: &DatabaseConnection,
        binding: &str,
        state: &str,
        code: Option<&str>,
    ) -> Result<(String, Option<String>)> {
        let (expected, verifier) = binding.split_once('.').context("missing proof")?;
        ensure!(
            crate::constant_time_eq(expected.as_bytes(), state.as_bytes()),
            "invalid state"
        );
        let row = db
            .query_one_raw(stmt(
                "DELETE FROM comment_oauth_flows WHERE state_hash=$1
             AND expires_at>now() RETURNING return_to",
                vec![crate::token_hash(state).into()],
            ))
            .await?
            .context("expired flow")?;
        let return_to: String = row.try_get("", "return_to")?;
        let Some(code) = code else {
            return Ok((return_to, None));
        };
        let Ok((profile, mut emails)) = self
            .identity(
                code,
                verifier,
                "https://github.com/login/oauth/access_token",
                "https://api.github.com",
            )
            .await
        else {
            return Ok((return_to, None));
        };
        if emails.is_empty() {
            return Ok((return_to, None));
        }
        emails.sort_by_key(|e| !e.primary);
        let token = crate::generate_token();
        db.execute_raw(stmt(
            "INSERT INTO comment_readers(session_hash,github_id,login,emails,expires_at)
             VALUES($1,$2,$3,$4,now()+interval '15 minutes')",
            vec![
                crate::token_hash(&token).into(),
                profile.id.into(),
                profile.login.into(),
                serde_json::to_value(emails)?.into(),
            ],
        ))
        .await?;
        Ok((return_to, Some(token)))
    }
    async fn identity(
        &self,
        code: &str,
        verifier: &str,
        token_endpoint: &str,
        api_base: &str,
    ) -> Result<(Profile, Vec<Email>)> {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(8))
            .user_agent("sloray-comment-auth")
            .build()?;
        let payload = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs([
                ("client_id", self.client_id.as_str()),
                ("client_secret", self.secret.as_str()),
                ("redirect_uri", self.callback.as_str()),
                ("code", code),
                ("code_verifier", verifier),
            ])
            .finish();
        let grant: Grant = client
            .post(token_endpoint)
            .header("Accept", "application/json")
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(payload)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let api = |endpoint: &str| {
            client
                .get(format!("{api_base}/{endpoint}"))
                .bearer_auth(&grant.access_token)
                .header("Accept", "application/vnd.github+json")
        };
        let profile: Profile = api("user").send().await?.error_for_status()?.json().await?;
        let mut emails = Vec::new();
        for page in 1..=10 {
            let rows: Vec<ProviderEmail> = api(&format!("user/emails?per_page=100&page={page}"))
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let last = rows.len() < 100;
            emails.extend(rows.into_iter().filter(|e| e.verified).map(|e| Email {
                email: e.email,
                primary: e.primary,
            }));
            if last {
                break;
            }
        }
        Ok((profile, emails))
    }
}

pub async fn current<C: ConnectionTrait>(
    db: &C,
    token: &str,
) -> Result<Option<Reader>, sea_orm::DbErr> {
    let record = db
        .query_one_raw(stmt(
            "SELECT github_id,login,emails,verified_at FROM comment_readers
         WHERE session_hash=$1 AND expires_at>now()",
            vec![crate::token_hash(token).into()],
        ))
        .await?;
    record
        .map(|record| {
            let emails = serde_json::from_value(record.try_get("", "emails")?)
                .map_err(|_| sea_orm::DbErr::Custom("invalid stored emails".into()))?;
            Ok(Reader {
                github_id: record.try_get("", "github_id")?,
                login: record.try_get("", "login")?,
                verified_at: record.try_get("", "verified_at")?,
                emails,
            })
        })
        .transpose()
}
pub async fn logout(db: &DatabaseConnection, token: &str) -> Result<(), sea_orm::DbErr> {
    db.execute_raw(stmt(
        "DELETE FROM comment_readers WHERE session_hash=$1",
        vec![crate::token_hash(token).into()],
    ))
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests;
