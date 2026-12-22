//! Drives the fake agent through the link, under the daemon's process supervisor, as the daemon will.

#[cfg(test)]
mod fake_agent {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::Duration;

    use agents::ProtocolVersion;
    use agents::acp::{
        AgentNotification, AgentRequest, AgentResponse, CancelNotification, ClientNotification,
        ClientRequest, ClientResponse, ContentBlock, InitializeRequest, NewSessionRequest,
        PromptRequest, SessionId, SessionUpdate, StopReason, TextContent,
    };
    use agents::{Incoming, Link, LinkError, permission};
    use tokio::sync::mpsc;
    use variations::{Processes, Spec, Store};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("senta-agents-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(path.join("copy")).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Answers the agent as the daemon would: permission by decision 0042, and message text collected.
    fn serve(
        link: Arc<Link>,
        mut incoming: mpsc::UnboundedReceiver<Incoming>,
        copy: PathBuf,
    ) -> mpsc::UnboundedReceiver<String> {
        let (said, heard) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Some(message) = incoming.recv().await {
                match message {
                    Incoming::Request {
                        id,
                        request: AgentRequest::RequestPermissionRequest(asked),
                    } => {
                        // Nobody is there to ask, so what the daemon would ask about is refused.
                        let answer = match permission::decide(&asked, &copy) {
                            permission::Decision::Allow(answer)
                            | permission::Decision::Refuse(answer) => answer,
                            permission::Decision::Ask => {
                                permission::choose(&asked, "reject").unwrap().0
                            }
                        };
                        link.respond(&id, Ok(ClientResponse::RequestPermissionResponse(answer)));
                    }
                    Incoming::Request { id, .. } => {
                        link.respond(&id, Err(agents::acp::Error::method_not_found()));
                    }
                    Incoming::Notification(AgentNotification::SessionNotification(
                        notification,
                    )) => {
                        if let SessionUpdate::AgentMessageChunk(chunk) = notification.update
                            && let ContentBlock::Text(text) = chunk.content
                        {
                            let _ = said.send(text.text);
                        }
                    }
                    Incoming::Notification(_) | Incoming::Withdrawn(_) => {}
                }
            }
        });
        heard
    }

    async fn prompt(link: &Link, session: &SessionId, text: &str) -> Result<StopReason, LinkError> {
        let request = PromptRequest::new(
            session.clone(),
            vec![ContentBlock::Text(TextContent::new(text))],
        );
        match link.request(ClientRequest::PromptRequest(request)).await? {
            AgentResponse::PromptResponse(response) => Ok(response.stop_reason),
            other => panic!("unexpected answer {other:?}"),
        }
    }

    async fn new_session(link: &Link, copy: &Path) -> SessionId {
        let initialized = link
            .request(ClientRequest::InitializeRequest(InitializeRequest::new(
                ProtocolVersion::V1,
            )))
            .await
            .unwrap();
        assert!(matches!(initialized, AgentResponse::InitializeResponse(_)));
        match link
            .request(ClientRequest::NewSessionRequest(NewSessionRequest::new(
                copy,
            )))
            .await
            .unwrap()
        {
            AgentResponse::NewSessionResponse(response) => response.session_id,
            other => panic!("unexpected answer {other:?}"),
        }
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_session_streams_edits_inside_the_copy_and_is_refused_outside_it() {
        let dir = TempDir::new("session");
        let copy = dir.0.join("copy");
        let store = Store::open(&dir.0.join("state.sqlite")).unwrap();
        let processes = Processes::new(&store);
        let spec = Spec {
            program: PathBuf::from(env!("CARGO_BIN_EXE_fake-agent")),
            args: vec![],
            dir: copy.clone(),
            env: vec![],
        };
        let (running, pipes) = processes.start_piped(&spec).unwrap();
        let (link, incoming) = Link::new(pipes.stdout, pipes.stdin);
        let link = Arc::new(link);
        let mut heard = serve(Arc::clone(&link), incoming, copy.clone());
        let session = new_session(&link, &copy).await;

        assert_eq!(
            prompt(&link, &session, "say hello world").await.unwrap(),
            StopReason::EndTurn
        );
        let said = format!(
            "{}{}",
            heard.recv().await.unwrap(),
            heard.recv().await.unwrap()
        );
        assert_eq!(said, "hello world");

        assert_eq!(
            prompt(&link, &session, "write note.txt inside")
                .await
                .unwrap(),
            StopReason::EndTurn
        );
        assert_eq!(
            std::fs::read_to_string(copy.join("note.txt")).unwrap(),
            "inside"
        );

        assert_eq!(
            prompt(&link, &session, "write ../outside.txt no")
                .await
                .unwrap(),
            StopReason::EndTurn
        );
        assert!(
            !dir.0.join("outside.txt").exists(),
            "a write outside the copy is refused"
        );

        let stopped = processes.stop(running, Duration::from_secs(5)).unwrap();
        assert_eq!(stopped.survivors, Vec::<u32>::new());
        assert!(matches!(
            prompt(&link, &session, "say again").await,
            Err(LinkError::Closed)
        ));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_turn_can_be_cancelled() {
        let dir = TempDir::new("cancel");
        let copy = dir.0.join("copy");
        let store = Store::open(&dir.0.join("state.sqlite")).unwrap();
        let processes = Processes::new(&store);
        let spec = Spec {
            program: PathBuf::from(env!("CARGO_BIN_EXE_fake-agent")),
            args: vec![],
            dir: copy.clone(),
            env: vec![],
        };
        let (running, pipes) = processes.start_piped(&spec).unwrap();
        let (link, incoming) = Link::new(pipes.stdout, pipes.stdin);
        let link = Arc::new(link);
        let _heard = serve(Arc::clone(&link), incoming, copy.clone());
        let session = new_session(&link, &copy).await;

        let turn = prompt(&link, &session, "wait");
        let cancel = async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            link.notify(&ClientNotification::CancelNotification(
                CancelNotification::new(session.clone()),
            ));
        };
        let (stop, ()) = tokio::join!(turn, cancel);
        assert_eq!(stop.unwrap(), StopReason::Cancelled);
        let stopped = processes.stop(running, Duration::from_secs(5)).unwrap();
        assert_eq!(stopped.survivors, Vec::<u32>::new());
    }
}
