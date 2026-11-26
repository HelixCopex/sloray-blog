use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Deserialize, ToSchema)]
pub struct PresignInput {
    pub content_type: String,
    pub size_bytes: i64,
    pub sha256: String,
}
#[derive(Serialize, ToSchema)]
pub struct Presigned {
    pub upload_id: Option<Uuid>,
    pub upload_url: Option<String>,
    pub headers: std::collections::BTreeMap<String, String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub media: Option<Media>,
}
#[derive(Deserialize, ToSchema)]
pub struct RegisterInput {
    pub upload_id: Uuid,
}
#[derive(Serialize, ToSchema)]
pub struct Variant {
    pub width: i32,
    pub url: String,
}
#[derive(Serialize, ToSchema)]
pub struct Media {
    pub id: Uuid,
    pub mime: String,
    pub size_bytes: i64,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub ready: bool,
    pub variants: Vec<Variant>,
    pub detail_variants: Vec<Variant>,
    pub created_at: DateTime<Utc>,
}

/// 建议值仅提供给管理员。正文保存作者实际选用的字段。
#[derive(Clone, Default, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PhotoInfo {
    pub camera: Option<String>,
    pub lens: Option<String>,
    pub focal_length: Option<String>,
    pub aperture: Option<String>,
    pub shutter: Option<String>,
    pub iso: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct LibraryItem {
    #[serde(flatten)]
    pub media: Media,
    pub photo_info: Option<PhotoInfo>,
}

#[derive(Serialize, ToSchema)]
pub struct LibraryPage {
    pub items: Vec<LibraryItem>,
    pub next: Option<Uuid>,
    pub upload_enabled: bool,
}

#[derive(Clone, Copy, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Profile {
    Standard,
    Photography,
}

#[derive(Clone, Deserialize, Serialize, ToSchema)]
pub struct Rendition {
    pub name: String,
    pub width: i32,
    pub height: i32,
    pub size_bytes: i64,
    pub sha256: String,
}

#[derive(Deserialize, Serialize, ToSchema)]
pub struct UploadManifest {
    /// 浏览器为一次上传生成的重试标识。
    pub id: Uuid,
    pub width: i32,
    pub height: i32,
    pub profile: Profile,
    pub renditions: Vec<Rendition>,
    pub photo_info: Option<PhotoInfo>,
}

#[derive(Serialize, ToSchema)]
pub struct SignedRendition {
    pub name: String,
    pub upload_url: String,
    pub headers: std::collections::BTreeMap<String, String>,
}

#[derive(Serialize, ToSchema)]
pub struct UploadPermit {
    pub expires_at: DateTime<Utc>,
    pub parts: Vec<SignedRendition>,
    pub media: Option<LibraryItem>,
}
