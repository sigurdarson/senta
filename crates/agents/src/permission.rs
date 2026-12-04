//! What the daemon answers when an agent asks for permission (decision 0042).
//!
//! A request whose every location is inside the variation's copy, for an action whose effects stay in
//! those locations, is allowed: every turn can be undone and the copy is isolated. Anything else
//! would go to the person. Until the interface can show it, it is denied, never allowed by default.
//! Running a command or fetching from the network is never judged to stay inside the copy, because
//! what it touches cannot be told from the request.

use std::path::{Component, Path, PathBuf};

use agent_client_protocol_schema::v1::{
    PermissionOptionKind, RequestPermissionOutcome, RequestPermissionRequest,
    RequestPermissionResponse, SelectedPermissionOutcome, ToolKind,
};

/// The daemon's verdict before it is matched to the options the agent offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    /// Needs the person. Denied while the interface cannot ask.
    Ask,
}

/// Judges a request from an agent working in `copy`.
#[must_use]
pub fn judge(request: &RequestPermissionRequest, copy: &Path) -> Verdict {
    let fields = &request.tool_call.fields;
    let stays_in_place = matches!(
        fields.kind,
        Some(
            ToolKind::Read
                | ToolKind::Edit
                | ToolKind::Delete
                | ToolKind::Move
                | ToolKind::Search
                | ToolKind::Think
        )
    );
    let locations = fields.locations.as_deref().unwrap_or_default();
    if stays_in_place
        && !locations.is_empty()
        && locations
            .iter()
            .all(|location| is_inside(&location.path, copy))
    {
        Verdict::Allow
    } else {
        Verdict::Ask
    }
}

/// Answers a request: the verdict, matched to the options the agent offered.
#[must_use]
pub fn answer(request: &RequestPermissionRequest, copy: &Path) -> RequestPermissionResponse {
    // Allowing only once keeps every later request subject to the same check.
    let wanted: &[PermissionOptionKind] = match judge(request, copy) {
        Verdict::Allow => &[PermissionOptionKind::AllowOnce],
        Verdict::Ask => &[
            PermissionOptionKind::RejectOnce,
            PermissionOptionKind::RejectAlways,
        ],
    };
    let chosen = wanted.iter().find_map(|kind| {
        request
            .options
            .iter()
            .find(|option| option.kind == *kind)
            .map(|option| option.option_id.clone())
    });
    RequestPermissionResponse::new(chosen.map_or(RequestPermissionOutcome::Cancelled, |id| {
        RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(id))
    }))
}

/// Whether `path`, taken relative to `copy` if it is relative, is inside `copy` once `..` and
/// symbolic links are resolved. A path that cannot be resolved is treated as outside.
fn is_inside(path: &Path, copy: &Path) -> bool {
    let Ok(root) = copy.canonicalize() else {
        return false;
    };
    let joined = copy.join(path);
    resolve(&joined).is_some_and(|resolved| resolved.starts_with(&root))
}

/// Resolves a path that may not exist yet, such as a file an agent is about to create: the deepest
/// part that exists is resolved by the file system, and the rest is added back without `..`.
fn resolve(path: &Path) -> Option<PathBuf> {
    let mut missing = Vec::new();
    let mut existing = path;
    let base = loop {
        if let Ok(resolved) = existing.canonicalize() {
            break resolved;
        }
        missing.push(existing.file_name()?);
        existing = existing.parent()?;
    };
    let mut resolved = base;
    for part in missing.iter().rev() {
        match Path::new(part).components().next() {
            Some(Component::Normal(_)) => resolved.push(part),
            _ => return None,
        }
    }
    Some(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_client_protocol_schema::v1::{
        PermissionOption, ToolCallLocation, ToolCallUpdate, ToolCallUpdateFields,
    };

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("senta-permission-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(path.join("copy").join("src")).unwrap();
            Self(path)
        }

        fn copy(&self) -> PathBuf {
            self.0.join("copy")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn request(kind: ToolKind, paths: &[PathBuf]) -> RequestPermissionRequest {
        let locations = paths.iter().map(ToolCallLocation::new).collect::<Vec<_>>();
        let fields = ToolCallUpdateFields::new().kind(kind).locations(locations);
        RequestPermissionRequest::new(
            "session",
            ToolCallUpdate::new("call", fields),
            vec![
                PermissionOption::new("always", "Always", PermissionOptionKind::AllowAlways),
                PermissionOption::new("once", "Once", PermissionOptionKind::AllowOnce),
                PermissionOption::new("no", "No", PermissionOptionKind::RejectOnce),
            ],
        )
    }

    fn chosen(response: &RequestPermissionResponse) -> Option<String> {
        match &response.outcome {
            RequestPermissionOutcome::Selected(selected) => Some(selected.option_id.to_string()),
            _ => None,
        }
    }

    #[test]
    fn an_edit_inside_the_copy_is_allowed_once() {
        let dir = TempDir::new("inside");
        let copy = dir.copy();
        for path in [
            copy.join("src").join("new-file.ts"),
            PathBuf::from("src/existing.ts"),
            copy.join("src").join("new-folder").join("deeper.ts"),
        ] {
            let asked = request(ToolKind::Edit, std::slice::from_ref(&path));
            assert_eq!(judge(&asked, &copy), Verdict::Allow, "{}", path.display());
            assert_eq!(chosen(&answer(&asked, &copy)).as_deref(), Some("once"));
        }
    }

    #[test]
    fn anything_reaching_outside_the_copy_is_denied() {
        let dir = TempDir::new("outside");
        let copy = dir.copy();
        for path in [
            dir.0.join("elsewhere.txt"),
            PathBuf::from("../elsewhere.txt"),
            copy.join("src").join("..").join("..").join("elsewhere.txt"),
            PathBuf::from("src/missing/../../../elsewhere.txt"),
        ] {
            let asked = request(
                ToolKind::Edit,
                &[copy.join("src").join("ok.ts"), path.clone()],
            );
            assert_eq!(judge(&asked, &copy), Verdict::Ask, "{}", path.display());
            assert_eq!(chosen(&answer(&asked, &copy)).as_deref(), Some("no"));
        }
    }

    #[test]
    fn commands_network_and_unlocated_requests_are_denied() {
        let dir = TempDir::new("kinds");
        let copy = dir.copy();
        let inside = [copy.join("src")];
        for kind in [ToolKind::Execute, ToolKind::Fetch, ToolKind::Other] {
            assert_eq!(judge(&request(kind, &inside), &copy), Verdict::Ask);
        }
        assert_eq!(judge(&request(ToolKind::Edit, &[]), &copy), Verdict::Ask);
    }

    #[test]
    fn a_denial_with_no_reject_option_cancels_rather_than_allows() {
        let dir = TempDir::new("no-reject");
        let copy = dir.copy();
        let mut asked = request(ToolKind::Execute, &[]);
        asked
            .options
            .retain(|option| option.kind == PermissionOptionKind::AllowAlways);
        assert_eq!(chosen(&answer(&asked, &copy)), None);
    }
}
