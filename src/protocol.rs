//! Protokół JSON przez WebSocket między klientem a serwerem sesji.
use crate::model::FileKind;
use crate::ot::Op;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StrokeTool { Brush, Eraser }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub id: String,
    pub tool: StrokeTool,
    pub color: String,
    pub size: f32,
    pub points: Vec<[f32; 2]>,
}

/// Jak plik wygląda "na drucie" (i w `workspace.json`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    pub file_name: String,
    #[serde(rename = "type")]
    pub kind: FileKind,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub version: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub strokes: Option<Vec<Stroke>>,
    /// base64 obrazu tła (JPEG/PNG)
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub background: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ClientMsg {
    #[serde(rename_all = "camelCase")]
    OpenFile { req: u64, file_name: String, content: Option<String>, background: Option<String> },
    #[serde(rename_all = "camelCase")]
    TextOp { file_name: String, base_version: u64, op: Op, token: u64 },
    #[serde(rename_all = "camelCase")]
    TextStateRequest { file_name: String },
    #[serde(rename_all = "camelCase")]
    PaintPart { file_name: String, stroke: Stroke },
    #[serde(rename_all = "camelCase")]
    PaintStroke { file_name: String, stroke: Stroke },
    #[serde(rename_all = "camelCase")]
    GraphContentChange { file_name: String, content: String },
    #[serde(rename_all = "camelCase")]
    RenameFile { req: u64, old_name: String, new_name: String },
    #[serde(rename_all = "camelCase")]
    DeleteFile { file_name: String },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub enum AckResult {
    Ok { version: u64 },
    Resync { content: String, version: u64 },
    Error,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ServerMsg {
    FilesState { files: Vec<FileInfo> },
    FileAdded { file: FileInfo },
    #[serde(rename_all = "camelCase")]
    OpenReply { req: u64, file: Option<FileInfo> },
    #[serde(rename_all = "camelCase")]
    TextOp { file_name: String, op: Op, version: u64 },
    #[serde(rename_all = "camelCase")]
    TextAck { file_name: String, token: u64, result: AckResult },
    #[serde(rename_all = "camelCase")]
    TextState { file_name: String, content: String, version: u64 },
    #[serde(rename_all = "camelCase")]
    PaintPart { file_name: String, stroke: Stroke },
    #[serde(rename_all = "camelCase")]
    PaintStroke { file_name: String, stroke: Stroke },
    #[serde(rename_all = "camelCase")]
    GraphContentChange { file_name: String, content: String },
    #[serde(rename_all = "camelCase")]
    FileRenamed { old_name: String, new_name: String },
    #[serde(rename_all = "camelCase")]
    FileDeleted { file_name: String },
    RenameReply { req: u64, ok: bool },
}
