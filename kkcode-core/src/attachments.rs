use crate::sessions::ConversationSessionStore;
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const MAX_ATTACHMENT_BYTES: u64 = 20 * 1024 * 1024;
const MAX_TEXT_PREVIEW_BYTES: u64 = 2 * 1024 * 1024;
const MAX_TEXT_PREVIEW_CHARS: usize = 4_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AttachmentRef {
    pub id: String,
    pub kind: String,
    pub source: String,
    pub display_name: String,
    pub mime: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace_path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stored_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AttachmentPreview {
    pub attachment: AttachmentRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_preview: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct AttachmentIndex {
    #[serde(default)]
    attachments: Vec<AttachmentRef>,
}

pub struct AttachmentStore {
    workspace: PathBuf,
    root: PathBuf,
}

impl AttachmentStore {
    pub fn new(workspace: impl Into<PathBuf>, session_id: impl Into<String>) -> Result<Self> {
        let workspace = workspace.into();
        let session_id = session_id.into();
        let store = ConversationSessionStore::new(workspace.clone())?;
        let root = store.attachments_dir(&session_id);
        fs::create_dir_all(&root)?;
        Ok(Self { workspace, root })
    }

    pub fn add_path(&self, source_path: impl AsRef<Path>) -> Result<AttachmentRef> {
        let source_path = source_path.as_ref();
        let absolute = if source_path.is_absolute() {
            source_path.to_path_buf()
        } else {
            self.workspace.join(source_path)
        };
        let absolute = fs::canonicalize(&absolute).unwrap_or(absolute);
        let workspace =
            fs::canonicalize(&self.workspace).unwrap_or_else(|_| self.workspace.clone());
        if !absolute.is_file() {
            return Err(anyhow!("attachment is not a file: {}", absolute.display()));
        }
        let metadata = fs::metadata(&absolute)?;
        if metadata.len() > MAX_ATTACHMENT_BYTES {
            return Err(anyhow!(
                "attachment exceeds {} bytes: {}",
                MAX_ATTACHMENT_BYTES,
                absolute.display()
            ));
        }

        let id = Uuid::new_v4().to_string();
        let display_name = absolute
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("attachment")
            .to_string();
        let mime = mime_for_path(&absolute);
        let kind = kind_for_mime(&mime).to_string();

        let mut attachment = if is_inside_workspace(&workspace, &absolute) {
            AttachmentRef {
                id,
                kind,
                source: "workspace".to_string(),
                display_name,
                mime,
                size: metadata.len(),
                workspace_path: Some(relative_to_workspace(&workspace, &absolute)?),
                stored_path: None,
            }
        } else {
            let target_dir = self.root.join(&id);
            fs::create_dir_all(&target_dir)?;
            let target = target_dir.join(sanitize_file_name(&display_name));
            fs::copy(&absolute, &target)?;
            AttachmentRef {
                id,
                kind,
                source: "external".to_string(),
                display_name,
                mime,
                size: metadata.len(),
                workspace_path: None,
                stored_path: Some(target),
            }
        };

        attachment.stored_path = attachment.stored_path.map(normalize_path);
        let mut index = self.read_index()?;
        index.attachments.retain(|item| item.id != attachment.id);
        index.attachments.push(attachment.clone());
        self.write_index(&index)?;
        Ok(attachment)
    }

    pub fn remove(&self, attachment_id: &str) -> Result<()> {
        let mut index = self.read_index()?;
        let removed = index
            .attachments
            .iter()
            .find(|item| item.id == attachment_id)
            .cloned();
        index.attachments.retain(|item| item.id != attachment_id);
        self.write_index(&index)?;

        if let Some(attachment) = removed {
            if attachment.source == "external" {
                let dir = self.root.join(attachment.id);
                if dir.exists() {
                    fs::remove_dir_all(dir)?;
                }
            }
        }
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<AttachmentRef>> {
        Ok(self.read_index()?.attachments)
    }

    pub fn previews(&self, ids: &[String]) -> Result<Vec<AttachmentPreview>> {
        let attachments = self.list()?;
        let selected = if ids.is_empty() {
            attachments
        } else {
            attachments
                .into_iter()
                .filter(|item| ids.iter().any(|id| id == &item.id))
                .collect()
        };
        selected
            .into_iter()
            .map(|attachment| {
                let text_preview = self.text_preview(&attachment)?;
                Ok(AttachmentPreview {
                    attachment,
                    text_preview,
                })
            })
            .collect()
    }

    fn text_preview(&self, attachment: &AttachmentRef) -> Result<Option<String>> {
        if attachment.kind != "text" || attachment.size > MAX_TEXT_PREVIEW_BYTES {
            return Ok(None);
        }
        let Some(path) = self.resolve_attachment_path(attachment) else {
            return Ok(None);
        };
        let content = fs::read_to_string(path).ok();
        Ok(content.map(|value| limit_chars(&value, MAX_TEXT_PREVIEW_CHARS)))
    }

    fn resolve_attachment_path(&self, attachment: &AttachmentRef) -> Option<PathBuf> {
        if let Some(path) = &attachment.workspace_path {
            return Some(self.workspace.join(path));
        }
        attachment.stored_path.clone()
    }

    fn read_index(&self) -> Result<AttachmentIndex> {
        let path = self.index_path();
        if !path.exists() {
            return Ok(AttachmentIndex::default());
        }
        let content = fs::read_to_string(path)?;
        Ok(serde_json::from_str(&content).unwrap_or_default())
    }

    fn write_index(&self, index: &AttachmentIndex) -> Result<()> {
        fs::create_dir_all(&self.root)?;
        fs::write(self.index_path(), serde_json::to_string_pretty(index)?)?;
        Ok(())
    }

    fn index_path(&self) -> PathBuf {
        self.root.join("index.json")
    }
}

fn relative_to_workspace(workspace: &Path, target: &Path) -> Result<PathBuf> {
    Ok(target.strip_prefix(workspace)?.to_path_buf())
}

fn is_inside_workspace(workspace: &Path, target: &Path) -> bool {
    target.starts_with(workspace)
}

fn normalize_path(path: PathBuf) -> PathBuf {
    PathBuf::from(path.to_string_lossy().replace('\\', "/"))
}

fn sanitize_file_name(value: &str) -> String {
    value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
                ch
            } else {
                '-'
            }
        })
        .collect()
}

fn mime_for_path(path: &Path) -> String {
    match path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "json" => "application/json",
        "md" | "txt" | "rs" | "ts" | "tsx" | "js" | "jsx" | "css" | "html" | "csv" => "text/plain",
        _ => "application/octet-stream",
    }
    .to_string()
}

fn kind_for_mime(mime: &str) -> &'static str {
    if mime.starts_with("image/") {
        "image"
    } else if mime.starts_with("text/") || mime == "application/json" {
        "text"
    } else {
        "binary"
    }
}

fn limit_chars(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }
    let mut output = value.chars().take(max_chars).collect::<String>();
    output.push_str("\n[...truncated...]");
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn stores_workspace_attachment_as_reference() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("note.txt"), "hello").unwrap();
        let store = AttachmentStore::new(temp.path(), "session-a").unwrap();

        let attachment = store.add_path("note.txt").unwrap();

        assert_eq!(attachment.source, "workspace");
        assert_eq!(attachment.kind, "text");
        assert_eq!(store.list().unwrap().len(), 1);
        assert_eq!(
            store.previews(&[attachment.id]).unwrap()[0]
                .text_preview
                .as_deref(),
            Some("hello")
        );
    }
}
