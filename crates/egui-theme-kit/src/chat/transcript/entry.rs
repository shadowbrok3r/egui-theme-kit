//! Transcript entries the app hands the kit, as borrowed or owned views.

use std::borrow::Cow;

use egui::TextureId;

use super::cards::{ApprovalCard, PlanCard, QuestionCard};
use crate::chat::types::{CowList, CowStr, Tone, UnixMs};

/// One row of a transcript.
#[derive(Clone, Debug)]
pub enum ChatEntry<'a> {
    User(UserMessage<'a>),
    Agent(AgentMessage<'a>),
    Notice(Notice<'a>),
    Divider {
        key: CowStr<'a>,
        caption: CowStr<'a>,
    },
    /// Folded with its neighbours into one work group.
    Work(WorkItem<'a>),
    Approval(ApprovalCard<'a>),
    Question(QuestionCard<'a>),
    Plan(PlanCard<'a>),
    /// Drawn by the app's callback.
    Custom {
        key: CowStr<'a>,
    },
}

impl ChatEntry<'_> {
    pub fn key(&self) -> &str {
        match self {
            Self::User(m) => &m.key,
            Self::Agent(m) => &m.key,
            Self::Notice(n) => &n.key,
            Self::Divider { key, .. } | Self::Custom { key } => key,
            Self::Work(w) => &w.key,
            Self::Approval(c) => &c.key,
            Self::Question(c) => &c.key,
            Self::Plan(c) => &c.key,
        }
    }

    /// The words of the entry, to find text in; empty for one that the app draws.
    pub fn plain_text(&self) -> String {
        let lines = |parts: Vec<&str>| {
            parts
                .into_iter()
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        };
        match self {
            Self::User(m) => crate::chat::mention::segments(&m.text)
                .map(|s| match s {
                    crate::chat::mention::WireSegment::Text(text) => text.to_owned(),
                    crate::chat::mention::WireSegment::Mention(m) => m.label,
                })
                .collect(),
            Self::Agent(m) => m.text.to_string(),
            Self::Notice(n) => n.text.to_string(),
            Self::Divider { caption, .. } => caption.to_string(),
            Self::Work(w) => w.plain_text(),
            Self::Approval(c) => lines(vec![
                &c.context,
                &c.title,
                c.command.as_deref().unwrap_or(""),
                c.reason.as_deref().unwrap_or(""),
                c.state.outcome(),
            ]),
            Self::Question(c) => lines(
                [c.header.as_deref(), c.why.as_deref()]
                    .into_iter()
                    .flatten()
                    .chain(c.questions.iter().map(|q| q.prompt.as_ref()))
                    .chain([c.state.outcome()])
                    .collect(),
            ),
            Self::Plan(c) => lines(
                [c.title.as_deref(), c.explanation.as_deref()]
                    .into_iter()
                    .flatten()
                    .chain(c.steps.iter().map(|s| s.text.as_ref()))
                    .collect(),
            ),
            Self::Custom { .. } => String::new(),
        }
    }

    pub fn kind(&self) -> EntryKind {
        match self {
            Self::User(_) => EntryKind::User,
            Self::Agent(_) => EntryKind::Agent,
            Self::Notice(_) => EntryKind::Notice,
            Self::Divider { .. } => EntryKind::Divider,
            Self::Work(w) => EntryKind::Work(w.kind),
            Self::Approval(_) => EntryKind::Approval,
            Self::Question(_) => EntryKind::Question,
            Self::Plan(_) => EntryKind::Plan,
            Self::Custom { .. } => EntryKind::Custom,
        }
    }
}

/// The variant of an entry without its data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EntryKind {
    User,
    Agent,
    Notice,
    Divider,
    Work(WorkKind),
    Approval,
    Question,
    Plan,
    Custom,
}

/// A message the user sent.
#[derive(Clone, Debug)]
pub struct UserMessage<'a> {
    pub key: CowStr<'a>,
    /// Wire form, mentions encoded.
    pub text: CowStr<'a>,
    pub author: Option<CowStr<'a>>,
    pub time: Option<UnixMs>,
    pub attachments: CowList<'a, AttachmentChip<'a>>,
    pub delivery: Delivery,
}

/// How far a user message got.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Delivery {
    #[default]
    Sent,
    Queued,
    Steered,
    Failed,
}

/// A markdown reply from the agent.
#[derive(Clone, Debug)]
pub struct AgentMessage<'a> {
    pub key: CowStr<'a>,
    pub text: CowStr<'a>,
    pub author: Option<CowStr<'a>>,
    pub time: Option<UnixMs>,
    /// Text is still arriving.
    pub streaming: bool,
}

/// A faint centred line, such as a reconnect or compaction note.
#[derive(Clone, Debug)]
pub struct Notice<'a> {
    pub key: CowStr<'a>,
    pub text: CowStr<'a>,
    pub time: Option<UnixMs>,
    pub tone: Tone,
}

/// A reasoning step, tool call, command or file change.
#[derive(Clone, Debug)]
pub struct WorkItem<'a> {
    pub key: CowStr<'a>,
    pub kind: WorkKind,
    /// Short label, such as the tool name.
    pub name: CowStr<'a>,
    /// One-line summary after the label.
    pub summary: CowStr<'a>,
    pub status: WorkStatus,
    pub started: Option<UnixMs>,
    pub duration_ms: Option<u64>,
    pub arguments: Option<Payload<'a>>,
    pub result: Option<Payload<'a>>,
    /// Reasoning text or command output.
    pub body: Option<CowStr<'a>>,
    /// Paths a file change touched.
    pub files: CowList<'a, CowStr<'a>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WorkKind {
    Reasoning,
    Tool,
    Command,
    FileChange,
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WorkStatus {
    Running,
    #[default]
    Ok,
    Failed,
    Declined,
    Pending,
}

/// Tool arguments or results; text is parsed as JSON when it is JSON, cached by content.
#[derive(Clone, Debug)]
pub enum Payload<'a> {
    Json(Cow<'a, serde_json::Value>),
    Text(CowStr<'a>),
    /// Monospace text drawn as written, never parsed as JSON.
    Plain(CowStr<'a>),
}

impl Payload<'_> {
    /// The payload as text.
    pub fn plain_text(&self) -> String {
        match self {
            Self::Json(value) => serde_json::to_string_pretty(value).unwrap_or_default(),
            Self::Text(text) | Self::Plain(text) => text.to_string(),
        }
    }
}

impl WorkItem<'_> {
    /// All that the item holds as text, whether it is open or not.
    pub fn plain_text(&self) -> String {
        let details = self.details();
        let title = match self.kind {
            WorkKind::Reasoning | WorkKind::Command | WorkKind::FileChange
                if !details.is_empty() =>
            {
                String::new()
            }
            // Often it is the arguments, or the first line of the result.
            _ if details.iter().any(|d| d.contains(self.summary.trim())) => self.name.to_string(),
            _ => format!("{} {}", self.name, self.summary),
        };
        let prompt = match self.kind {
            WorkKind::Command if !self.summary.is_empty() => "$ ",
            _ => "",
        };
        let text = [&[title], details.as_slice()].concat();
        let text = text.iter().map(|p| p.trim()).filter(|p| !p.is_empty());
        format!("{prompt}{}", text.collect::<Vec<_>>().join("\n"))
    }

    /// What is drawn of the item while it is open: its line, and what that opened.
    pub fn painted_text(&self) -> String {
        let first = |text: &str| {
            text.lines()
                .find(|l| !l.trim().is_empty())
                .map(str::to_owned)
        };
        let summary = match (self.kind, self.summary.is_empty()) {
            (WorkKind::Reasoning, true) => first(self.body.as_deref().unwrap_or("")),
            _ => self.summary.lines().next().map(str::to_owned),
        };
        let line = format!("{}  {}", self.name, summary.unwrap_or_default());
        [&[line], self.details().as_slice()].concat().join("\n")
    }

    /// The parts that the item opens to.
    fn details(&self) -> Vec<String> {
        let mut parts = Vec::new();
        match self.kind {
            WorkKind::Command => parts.push(self.summary.to_string()),
            WorkKind::FileChange => parts.push(self.files.join("\n")),
            _ => {}
        }
        parts.extend(self.arguments.as_ref().map(Payload::plain_text));
        parts.extend(self.result.as_ref().map(Payload::plain_text));
        parts.extend(self.body.as_deref().map(str::to_owned));
        parts.retain(|p| !p.trim().is_empty());
        parts
    }
}

/// A file or image attached to a user message.
#[derive(Clone, Debug, Default)]
pub struct AttachmentChip<'a> {
    pub name: CowStr<'a>,
    pub image: Option<TextureId>,
    /// The app is still reading the file.
    pub reading: bool,
    /// The file did not load: transcript chips offer a retry ([`ChatAction::RetryAttachment`]) and composer chips tint the name; ignored while `reading`.
    ///
    /// [`ChatAction::RetryAttachment`]: crate::chat::ChatAction::RetryAttachment
    pub failed: bool,
}

impl<'a> AttachmentChip<'a> {
    /// A loaded chip named `name` without a thumbnail.
    pub fn new(name: impl Into<CowStr<'a>>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }
}

/// UV rect cropping `texture` to its centred square; the whole texture when its size is unknown.
pub(crate) fn cover_uv(ctx: &egui::Context, texture: TextureId) -> egui::Rect {
    let size = ctx.tex_manager().read().meta(texture).map(|m| m.resolution);
    match size {
        Some([w, h]) if w > 0 && h > 0 => square_uv(w as f32, h as f32),
        _ => egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
    }
}

/// UV rect of the centred square of a `w` by `h` image.
fn square_uv(w: f32, h: f32) -> egui::Rect {
    let side = w.min(h);
    let (u, v) = ((1.0 - side / w) / 2.0, (1.0 - side / h) / 2.0);
    egui::Rect::from_min_max(egui::pos2(u, v), egui::pos2(1.0 - u, 1.0 - v))
}
