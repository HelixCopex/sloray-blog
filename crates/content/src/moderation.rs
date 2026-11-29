//! Site-wide policy for the initial visibility of newly submitted comments.
use crate::{Actor, Error, Result, query, themes::administrator};
use sea_orm::{ConnectionTrait, DatabaseConnection, DatabaseTransaction, FromQueryResult};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Deserialize, Serialize, ToSchema, FromQueryResult)]
pub struct ModerationPolicy {
    pub version: i32,
    pub enabled: bool,
    pub allow_readers: bool,
    pub allow_guests: bool,
    pub max_chars: i32,
    pub max_urls: i32,
    pub max_quotes: i32,
    pub hold_terms: Vec<String>,
}

const FIELDS: &str =
    "version,enabled,allow_readers,allow_guests,max_chars,max_urls,max_quotes,hold_terms";

async fn load(db: &impl ConnectionTrait) -> Result<ModerationPolicy> {
    query::one(
        db,
        &format!("SELECT {FIELDS} FROM comment_moderation_policy WHERE id=1"),
        vec![],
    )
    .await?
    .ok_or(Error::NotFound)
}

pub async fn get(db: &DatabaseConnection, actor: Actor) -> Result<ModerationPolicy> {
    administrator(actor)?;
    load(db).await
}

pub async fn save(
    db: &DatabaseConnection,
    actor: Actor,
    input: ModerationPolicy,
) -> Result<ModerationPolicy> {
    administrator(actor)?;
    if input.enabled && !input.allow_guests && !input.allow_readers {
        return Err(Error::Validation(
            "请选择至少一种可自动放行的发言身份".into(),
        ));
    }
    if !(1..=4000).contains(&input.max_chars)
        || !(0..=100).contains(&input.max_urls)
        || !(0..=50).contains(&input.max_quotes)
    {
        return Err(Error::Validation(
            "正文上限为 1–4000 字，网址上限为 0–100 个，引用上限为 0–50 条".into(),
        ));
    }
    if input.hold_terms.len() > 100 {
        return Err(Error::Validation("留审词最多 100 个".into()));
    }
    let mut terms = Vec::new();
    for term in input.hold_terms {
        let term = term.trim();
        if term.chars().count() > 64 || term.chars().any(char::is_control) {
            return Err(Error::Validation("每个留审词限 64 字且须为单行".into()));
        }
        if !term.is_empty() && !terms.iter().any(|saved| saved == term) {
            terms.push(term.to_owned());
        }
    }
    let sql = format!(
        "UPDATE comment_moderation_policy SET version=version+1, enabled=$1,
         allow_readers=$2,allow_guests=$3,max_chars=$4,max_urls=$5,max_quotes=$6,hold_terms=$7
         WHERE id=1 AND version=$8 RETURNING {FIELDS}"
    );
    query::one(
        db,
        &sql,
        vec![
            input.enabled.into(),
            input.allow_readers.into(),
            input.allow_guests.into(),
            input.max_chars.into(),
            input.max_urls.into(),
            input.max_quotes.into(),
            terms.into(),
            input.version.into(),
        ],
    )
    .await?
    .ok_or(Error::Conflict)
}

pub struct Decision {
    pub publish: bool,
    pub reason: &'static str,
    pub version: Option<i32>,
}

impl ModerationPolicy {
    fn evaluate(
        &self,
        reader: bool,
        name: &str,
        body: &str,
        quotes: usize,
        has_website: bool,
    ) -> Decision {
        let reason = if !self.enabled {
            "manual"
        } else if (reader && !self.allow_readers) || (!reader && !self.allow_guests) {
            "identity"
        } else {
            let body_lower = body.to_lowercase();
            let name_lower = name.to_lowercase();
            if self.hold_terms.iter().any(|term| {
                let term = term.to_lowercase();
                name_lower.contains(&term) || body_lower.contains(&term)
            }) {
                "term"
            } else if body.chars().count() > self.max_chars as usize {
                "length"
            } else if body_lower.matches("https://").count()
                + body_lower.matches("http://").count()
                + usize::from(has_website)
                > self.max_urls as usize
            {
                "urls"
            } else if quotes > self.max_quotes as usize {
                "quotes"
            } else {
                "auto_approved"
            }
        };
        Decision {
            publish: reason == "auto_approved",
            reason,
            version: Some(self.version),
        }
    }
}

pub async fn decide(
    txn: &DatabaseTransaction,
    author: &crate::comments::Byline,
    body: &str,
    quotes: usize,
    has_website: bool,
) -> Result<Decision> {
    if author.site_role.is_some() {
        return Ok(Decision {
            publish: true,
            reason: "site_account",
            version: None,
        });
    }
    Ok(load(txn).await?.evaluate(
        author.github_id.is_some() && author.verified_at.is_some(),
        &author.name,
        body,
        quotes,
        has_website,
    ))
}
