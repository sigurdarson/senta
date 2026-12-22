//! What the daemon answers when an agent asks for permission (decision 0042).
//!
//! A request whose every location is inside the variation's copy, for an action whose effects stay in
//! those locations, is allowed: every turn can be undone and the copy is isolated. Anything else
//! goes to the person (decision 0069), and is never allowed without them. Running a command or fetching from the network is never judged to stay inside the copy, because
//! what it touches cannot be told from the request.

use std::path::{Component, Path, PathBuf};

use agent_client_protocol_schema::v1::{
    PermissionOption, PermissionOptionKind, RequestPermissionOutcome, RequestPermissionRequest,
    RequestPermissionResponse, SelectedPermissionOutcome, ToolKind,
};

/// The daemon's verdict before it is matched to the options the agent offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    /// Needs the person.
    Ask,
}

/// What to do with a request.
#[derive(Debug, Clone, PartialEq)]
pub enum Decision {
    /// Allowed by the daemon, with this answer.
    Allow(RequestPermissionResponse),
    /// The person decides, by [`choose`].
    Ask,
    /// The agent offered nothing to choose from, so nobody can allow it.
    Refuse(RequestPermissionResponse),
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

/// Decides on a request: allowed only if it stays inside the copy and the agent offers to be allowed
/// once, which keeps every later request subject to the same check.
#[must_use]
pub fn decide(request: &RequestPermissionRequest, copy: &Path) -> Decision {
    if request.options.is_empty() {
        return Decision::Refuse(cancelled());
    }
    let once = request
        .options
        .iter()
        .find(|option| option.kind == PermissionOptionKind::AllowOnce);
    match (judge(request, copy), once) {
        (Verdict::Allow, Some(once)) => Decision::Allow(selected(once)),
        _ => Decision::Ask,
    }
}

/// The answer for what the person chose, by the option's id, and whether it allows the request.
/// Nothing if the agent did not offer that option.
#[must_use]
pub fn choose(
    request: &RequestPermissionRequest,
    option: &str,
) -> Option<(RequestPermissionResponse, bool)> {
    let chosen = request
        .options
        .iter()
        .find(|offered| offered.option_id.to_string() == option)?;
    Some((selected(chosen), allows(chosen.kind)))
}

/// Whether choosing an option of this kind allows the request.
#[must_use]
pub fn allows(kind: PermissionOptionKind) -> bool {
    matches!(
        kind,
        PermissionOptionKind::AllowOnce | PermissionOptionKind::AllowAlways
    )
}

/// The answer to a request nobody will decide on, such as when its turn was stopped.
#[must_use]
pub fn cancelled() -> RequestPermissionResponse {
    RequestPermissionResponse::new(RequestPermissionOutcome::Cancelled)
}

/// The places a request names that are outside `copy`, for the person to see why they are asked. Each
/// is where the path really leads, since a link or `..` can make it look like somewhere else.
#[must_use]
pub fn outside(request: &RequestPermissionRequest, copy: &Path) -> Vec<PathBuf> {
    request
        .tool_call
        .fields
        .locations
        .iter()
        .flatten()
        .filter(|location| !is_inside(&location.path, copy))
        .map(|location| {
            resolve(&copy.join(&location.path)).unwrap_or_else(|| location.path.clone())
        })
        .collect()
}

fn selected(option: &PermissionOption) -> RequestPermissionResponse {
    RequestPermissionResponse::new(RequestPermissionOutcome::Selected(
        SelectedPermissionOutcome::new(option.option_id.clone()),
    ))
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
        ToolCallLocation, ToolCallUpdate, ToolCallUpdateFields,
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
            let Decision::Allow(response) = decide(&asked, &copy) else {
                panic!("{} was not allowed", path.display());
            };
            assert_eq!(chosen(&response).as_deref(), Some("once"));
            assert_eq!(outside(&asked, &copy), Vec::<PathBuf>::new());
        }
    }

    #[test]
    fn anything_reaching_outside_the_copy_is_asked_and_named() {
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
            assert_eq!(decide(&asked, &copy), Decision::Ask);
            // A path that leads through a folder that does not exist is shown as it was given.
            let real = dir.0.canonicalize().unwrap().join("elsewhere.txt");
            let named = outside(&asked, &copy);
            assert!(named == [real] || named == [path], "{named:?}");
        }
    }

    #[test]
    fn commands_network_and_unlocated_requests_are_asked() {
        let dir = TempDir::new("kinds");
        let copy = dir.copy();
        let inside = [copy.join("src")];
        for kind in [ToolKind::Execute, ToolKind::Fetch, ToolKind::Other] {
            assert_eq!(decide(&request(kind, &inside), &copy), Decision::Ask);
        }
        assert_eq!(decide(&request(ToolKind::Edit, &[]), &copy), Decision::Ask);
    }

    #[test]
    fn a_request_that_cannot_be_allowed_once_is_never_allowed_by_the_daemon() {
        let dir = TempDir::new("no-once");
        let copy = dir.copy();
        let mut asked = request(ToolKind::Edit, &[copy.join("src")]);
        asked
            .options
            .retain(|option| option.kind == PermissionOptionKind::AllowAlways);
        assert_eq!(decide(&asked, &copy), Decision::Ask);
        asked.options.clear();
        assert_eq!(decide(&asked, &copy), Decision::Refuse(cancelled()));
    }

    #[test]
    fn only_what_the_agent_offered_can_be_chosen() {
        let asked = request(ToolKind::Execute, &[]);
        for (option, allowed) in [("always", true), ("once", true), ("no", false)] {
            let (response, allows) = choose(&asked, option).unwrap();
            assert_eq!(chosen(&response).as_deref(), Some(option));
            assert_eq!(allows, allowed, "{option}");
        }
        assert_eq!(choose(&asked, "anything"), None);
    }
}
