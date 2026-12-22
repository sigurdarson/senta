//! What agents wait for the person to allow (decision 0069). An ask is kept, with the way back to the
//! agent that sent it, until the person answers, the agent withdraws it, or its turn is over.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use agents::acp::{
    ClientResponse, ContentBlock, PermissionOptionKind, RequestId, RequestPermissionRequest,
    RequestPermissionResponse, SessionId, SessionNotification, SessionUpdate, ToolCallContent,
    ToolCallId, ToolCallStatus,
};
use agents::{Link, permission};
use protocol::{Ask, AskOption, TranscriptEntry};

use crate::platform;
use crate::transcript::Transcript;

/// A request an agent waits to have answered.
pub struct Open {
    /// As clients are shown it.
    pub shown: Ask,
    request: RequestPermissionRequest,
    /// The agent's own number for it, which only means something on its link.
    number: RequestId,
    link: Arc<Link>,
}

impl Open {
    pub fn new(
        id: String,
        subagent: Option<String>,
        request: RequestPermissionRequest,
        number: RequestId,
        link: Arc<Link>,
        copy: &Path,
        transcript: &Transcript,
    ) -> Self {
        let shown = Ask {
            id,
            subagent,
            title: request
                .tool_call
                .fields
                .title
                .as_deref()
                .map(|title| transcript.redact(title)),
            detail: detail(&request).map(|detail| transcript.redact(&detail)),
            outside: permission::outside(&request, copy)
                .iter()
                .map(|path| transcript.redact(&platform::shown(path)))
                .collect(),
            options: request
                .options
                .iter()
                .map(|option| AskOption {
                    id: option.option_id.to_string(),
                    name: transcript.redact(&option.name),
                    allows: permission::allows(option.kind),
                    lasting: matches!(
                        option.kind,
                        PermissionOptionKind::AllowAlways | PermissionOptionKind::RejectAlways
                    ),
                })
                .collect(),
        };
        Self {
            shown,
            request,
            number,
            link,
        }
    }

    /// The agent's answer for what the person chose, or for refusing without choosing, and whether it
    /// allows the request. Nothing if the agent did not offer that option.
    pub fn chosen(&self, option: Option<&str>) -> Option<(RequestPermissionResponse, bool)> {
        match option {
            Some(option) => permission::choose(&self.request, option),
            None => Some((permission::cancelled(), false)),
        }
    }

    /// Whether this is the request an agent numbered `number` on `link`.
    pub fn is(&self, link: &Arc<Link>, number: &RequestId) -> bool {
        Arc::ptr_eq(&self.link, link) && self.number == *number
    }

    pub fn respond(&self, response: RequestPermissionResponse) {
        self.link.respond(
            &self.number,
            Ok(ClientResponse::RequestPermissionResponse(response)),
        );
    }

    /// What the transcript says about it once it is decided.
    pub fn decided(&self, allowed: bool) -> TranscriptEntry {
        decided(&self.request, allowed)
    }
}

/// What agents called the tools they are using, since a request to use one may leave that out, and a
/// person cannot decide on a tool without a name.
#[derive(Default)]
pub struct Titles(HashMap<(SessionId, ToolCallId), String>);

impl Titles {
    /// Notes a tool's name as an agent reports it, until the tool is done.
    pub fn note(&mut self, notification: &SessionNotification) {
        let (tool, title, status) = match &notification.update {
            SessionUpdate::ToolCall(call) => {
                (&call.tool_call_id, Some(&call.title), Some(call.status))
            }
            SessionUpdate::ToolCallUpdate(update) => (
                &update.tool_call_id,
                update.fields.title.as_ref(),
                update.fields.status,
            ),
            _ => return,
        };
        let key = (notification.session_id.clone(), tool.clone());
        if matches!(
            status,
            Some(ToolCallStatus::Completed | ToolCallStatus::Failed)
        ) {
            self.0.remove(&key);
        } else if let Some(title) = title {
            self.0.insert(key, title.clone());
        }
    }

    /// Names the tool a request is about, if the request does not.
    pub fn fill(&self, request: &mut RequestPermissionRequest) {
        if request.tool_call.fields.title.is_none() {
            let key = (
                request.session_id.clone(),
                request.tool_call.tool_call_id.clone(),
            );
            request.tool_call.fields.title = self.0.get(&key).cloned();
        }
    }
}

/// What the transcript says about a request that was decided.
pub fn decided(request: &RequestPermissionRequest, allowed: bool) -> TranscriptEntry {
    TranscriptEntry::Permission {
        tool_call: request.tool_call.tool_call_id.to_string(),
        title: request.tool_call.fields.title.clone(),
        allowed,
    }
}

/// What the agent wrote about the request, beside its title.
fn detail(request: &RequestPermissionRequest) -> Option<String> {
    let said: Vec<&str> = request
        .tool_call
        .fields
        .content
        .iter()
        .flatten()
        .filter_map(|content| match content {
            ToolCallContent::Content(content) => match &content.content {
                ContentBlock::Text(text) => Some(text.text.trim()),
                _ => None,
            },
            _ => None,
        })
        .filter(|text| !text.is_empty())
        .collect();
    (!said.is_empty()).then(|| said.join("\n\n"))
}
