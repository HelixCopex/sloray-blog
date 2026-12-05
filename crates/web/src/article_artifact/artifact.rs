//! Typed, `format: 1` render artifact. Mirrors `web/src/lib/artifact-types.ts`.

use serde::Deserialize;
use serde::de::Error as _;
use serde_json::Value;
use uuid::Uuid;

/// One immutable, generated representation of a document body.
#[derive(Debug, Clone, Deserialize)]
pub struct RenderArtifact {
    pub format: i64,
    #[serde(default)]
    pub renderer_version: String,
    pub kind: ArtifactKind,
    #[serde(default)]
    pub blocks: Vec<ArtifactBlock>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArtifactKind {
    Post,
    Page,
    Comment,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ArtifactBlock {
    pub index: i32,
    #[serde(default)]
    pub input_hash: String,
    #[serde(default)]
    pub parts: Vec<ArtifactPart>,
    #[serde(default)]
    pub headings: Vec<TocHeading>,
}

/// A pre-serialized HTML fragment, a typed media slot, or a reading-section
/// break. The untagged JSON shapes are `"…"`, `{"kind":"media",…}` and
/// `{"kind":"section"}`; a hand-written deserializer keeps the variants from
/// stealing each other's objects.
#[derive(Debug, Clone)]
pub enum ArtifactPart {
    Text(String),
    // Boxed: a MediaSlot is much larger than the other variants.
    Slot(Box<MediaSlot>),
    Section,
}

impl<'de> Deserialize<'de> for ArtifactPart {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Value::deserialize(deserializer)? {
            Value::String(text) => Ok(Self::Text(text)),
            Value::Object(map) => {
                let kind = map
                    .get("kind")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .ok_or_else(|| D::Error::custom("unknown artifact part"))?;
                match kind.as_str() {
                    "section" => Ok(Self::Section),
                    "media" => serde_json::from_value(Value::Object(map))
                        .map(|slot| Self::Slot(Box::new(slot)))
                        .map_err(D::Error::custom),
                    _ => Err(D::Error::custom("unknown artifact part")),
                }
            }
            _ => Err(D::Error::custom("artifact part must be a string or object")),
        }
    }
}

/// A media reference that is resolved to live variant URLs at read time. It
/// never carries URLs or rendered dimensions of its own.
#[derive(Debug, Clone, Deserialize)]
pub struct MediaSlot {
    pub id: Uuid,
    pub layout: Layout,
    #[serde(default)]
    pub alt: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub placeholder: Option<String>,
    #[serde(default)]
    pub photo: Option<PhotoAttributes>,
    #[serde(default)]
    pub gallery: Option<GallerySlot>,
    #[serde(default)]
    pub eager: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    Inline,
    Figure,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct GallerySlot {
    #[serde(default)]
    pub count: u32,
    #[serde(default)]
    pub place: Option<String>,
}

/// Author-confirmed capture metadata. Values were trimmed and length-checked
/// when the source Markdown was saved; this read side trusts the manifest.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct PhotoAttributes {
    #[serde(default)]
    pub place: Option<String>,
    #[serde(default)]
    pub camera: Option<String>,
    #[serde(default)]
    pub lens: Option<String>,
    #[serde(default)]
    pub focal_length: Option<String>,
    #[serde(default)]
    pub aperture: Option<String>,
    #[serde(default)]
    pub shutter: Option<String>,
    #[serde(default)]
    pub iso: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, serde::Serialize)]
pub struct TocHeading {
    pub depth: i32,
    pub slug: String,
    pub text: String,
}

#[derive(Debug, thiserror::Error)]
pub enum ArtifactError {
    #[error("unsupported render artifact format {0}")]
    UnsupportedFormat(i64),
    #[error("render artifact is not a post artifact")]
    WrongKind,
    #[error("render artifact has an unexpected block layout")]
    InvalidLayout,
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

impl RenderArtifact {
    /// Parse a manifest returned by `render_public::artifacts` and enforce the
    /// reader format gate. Only format `1` is understood.
    pub fn parse(value: &Value) -> Result<Self, ArtifactError> {
        let artifact: Self = serde_json::from_value(value.clone())?;
        if artifact.format != 1 {
            return Err(ArtifactError::UnsupportedFormat(artifact.format));
        }
        Ok(artifact)
    }

    /// The single body block of a post artifact. A post always compiles to one
    /// block at index 0; any other kind or layout is rejected rather than
    /// guessed at.
    pub(super) fn into_post_block(mut self) -> Result<ArtifactBlock, ArtifactError> {
        if self.kind != ArtifactKind::Post {
            return Err(ArtifactError::WrongKind);
        }
        match self.blocks.as_slice() {
            [block] if block.index == 0 => Ok(self.blocks.remove(0)),
            _ => Err(ArtifactError::InvalidLayout),
        }
    }
}
