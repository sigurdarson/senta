//! A JSON-RPC link to an agent over its standard input and output: one JSON message per line, as the
//! Agent Client Protocol specifies. The message types are the protocol's own; only the link is ours
//! (decision 0040).
//!
//! Reading and writing happen on two threads of their own, so a slow or stuck agent never blocks the
//! daemon. Requests the agent sends arrive on a channel; answers to the daemon's requests arrive at
//! whoever is waiting for them.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::{Arc, Mutex, PoisonError, mpsc as std_mpsc};

use agent_client_protocol_schema::v1::{
    AgentNotification, AgentRequest, AgentResponse, ClientNotification, ClientRequest,
    ClientResponse, Error as RpcError, ProtocolLevelNotification, RequestId,
};
use serde_json::{Map, Value, json};
use tokio::sync::{mpsc, oneshot};

/// Something the agent sent that the daemon must handle.
#[derive(Debug)]
pub enum Incoming {
    /// A request that needs an answer through [`Link::respond`].
    Request {
        id: RequestId,
        request: AgentRequest,
    },
    Notification(AgentNotification),
    /// The agent no longer wants an answer to a request it sent.
    Withdrawn(RequestId),
}

#[derive(Debug)]
pub enum LinkError {
    /// The agent's output ended, so it will never answer.
    Closed,
    /// The agent answered with an error.
    Agent(RpcError),
    /// The agent's answer did not match the request it answers.
    Invalid(String),
}

impl std::fmt::Display for LinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Closed => write!(f, "the agent's connection closed"),
            Self::Agent(error) => write!(f, "the agent answered with an error: {}", error.message),
            Self::Invalid(message) => write!(f, "the agent sent an invalid answer: {message}"),
        }
    }
}

/// The agent's answer to a request.
pub type Answer = Result<AgentResponse, LinkError>;

/// Requests sent and not yet answered, by id, with the method each answer must be read as.
#[derive(Default)]
struct Pending {
    next_id: i64,
    waiting: HashMap<i64, (String, oneshot::Sender<Answer>)>,
    closed: bool,
}

/// The daemon's side of a connection to one agent.
pub struct Link {
    outgoing: std_mpsc::Sender<Value>,
    pending: Arc<Mutex<Pending>>,
}

impl Link {
    /// Starts talking over `input`, the agent's output, and `output`, the agent's input. Returns the
    /// link and the channel on which the agent's own requests and notifications arrive. The channel
    /// ends when the agent's output does.
    pub fn new(
        input: impl Read + Send + 'static,
        output: impl Write + Send + 'static,
    ) -> (Self, mpsc::UnboundedReceiver<Incoming>) {
        let (outgoing, to_write) = std_mpsc::channel();
        let pending = Arc::new(Mutex::new(Pending::default()));
        let (incoming, received) = mpsc::unbounded_channel();
        std::thread::spawn(move || write_lines(output, &to_write));
        let reader = Reader {
            pending: Arc::clone(&pending),
            incoming,
            outgoing: outgoing.clone(),
        };
        std::thread::spawn(move || reader.run(input));
        (Self { outgoing, pending }, received)
    }

    /// Sends a request and waits for its answer.
    ///
    /// # Errors
    /// If the agent answers with an error, answers with something else, or its connection closes.
    pub async fn request(&self, request: ClientRequest) -> Answer {
        self.send(&request).await
    }

    /// Sends a request now, and returns the wait for its answer. Anything sent after this call
    /// reaches the agent after the request, even before the answer is awaited, which a caller needs
    /// when, for example, a cancel must not overtake the prompt it cancels.
    ///
    /// # Errors
    /// The answer is an error if the agent answers with one, answers with something else, or its
    /// connection closes.
    pub fn send(&self, request: &ClientRequest) -> impl Future<Output = Answer> + Send + 'static {
        let sent = self.enqueue(request);
        async move {
            match sent {
                Ok(answered) => answered.await.unwrap_or(Err(LinkError::Closed)),
                Err(error) => Err(error),
            }
        }
    }

    fn enqueue(&self, request: &ClientRequest) -> Result<oneshot::Receiver<Answer>, LinkError> {
        let method = request.method().to_owned();
        let params =
            serde_json::to_value(request).map_err(|e| LinkError::Invalid(e.to_string()))?;
        let (answer, answered) = oneshot::channel();
        let id = {
            let mut pending = lock(&self.pending);
            if pending.closed {
                return Err(LinkError::Closed);
            }
            pending.next_id += 1;
            let id = pending.next_id;
            pending.waiting.insert(id, (method.clone(), answer));
            id
        };
        let message = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        if self.outgoing.send(message).is_err() {
            lock(&self.pending).waiting.remove(&id);
            return Err(LinkError::Closed);
        }
        Ok(answered)
    }

    /// Sends a notification, which has no answer.
    pub fn notify(&self, notification: &ClientNotification) {
        if let Ok(params) = serde_json::to_value(notification) {
            let method = notification.method();
            let _ = self
                .outgoing
                .send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
        }
    }

    /// Answers a request the agent sent.
    pub fn respond(&self, id: &RequestId, answer: Result<ClientResponse, RpcError>) {
        let message = match answer {
            Ok(result) => serde_json::to_value(result)
                .map(|result| json!({ "jsonrpc": "2.0", "id": id, "result": result })),
            Err(error) => serde_json::to_value(error)
                .map(|error| json!({ "jsonrpc": "2.0", "id": id, "error": error })),
        };
        if let Ok(message) = message {
            let _ = self.outgoing.send(message);
        }
    }
}

fn lock(pending: &Mutex<Pending>) -> std::sync::MutexGuard<'_, Pending> {
    pending.lock().unwrap_or_else(PoisonError::into_inner)
}

fn write_lines(mut output: impl Write, messages: &std_mpsc::Receiver<Value>) {
    for message in messages {
        let mut line = message.to_string();
        line.push('\n');
        if output
            .write_all(line.as_bytes())
            .and_then(|()| output.flush())
            .is_err()
        {
            return;
        }
    }
}

struct Reader {
    pending: Arc<Mutex<Pending>>,
    incoming: mpsc::UnboundedSender<Incoming>,
    outgoing: std_mpsc::Sender<Value>,
}

impl Reader {
    fn run(self, input: impl Read) {
        for line in BufReader::new(input).lines() {
            let Ok(line) = line else { break };
            // Anything that is not a JSON object is not a message, such as a stray log line.
            if let Ok(Value::Object(message)) = serde_json::from_str::<Value>(&line) {
                self.handle(message);
            }
        }
        let mut pending = lock(&self.pending);
        pending.closed = true;
        for (_, (_, answer)) in pending.waiting.drain() {
            let _ = answer.send(Err(LinkError::Closed));
        }
    }

    fn handle(&self, mut message: Map<String, Value>) {
        let params = message.remove("params").unwrap_or(Value::Null);
        let id = message.remove("id");
        match (message.get("method").and_then(Value::as_str), id) {
            (Some(method), Some(id)) => {
                let Ok(id) = serde_json::from_value::<RequestId>(id) else {
                    return;
                };
                match AgentRequest::from_method_and_params(method, &params) {
                    Ok(request) => {
                        let _ = self.incoming.send(Incoming::Request { id, request });
                    }
                    Err(error) => {
                        let reply = match error {
                            agent_client_protocol_schema::MethodDispatchError::UnknownMethod {
                                ..
                            } => RpcError::method_not_found(),
                            _ => RpcError::invalid_params(),
                        };
                        if let Ok(reply) = serde_json::to_value(reply) {
                            let _ = self
                                .outgoing
                                .send(json!({ "jsonrpc": "2.0", "id": id, "error": reply }));
                        }
                    }
                }
            }
            (Some(method), None) => {
                // A notification the daemon does not know is ignored, as JSON-RPC allows.
                if let Ok(ProtocolLevelNotification::CancelRequestNotification(withdrawn)) =
                    ProtocolLevelNotification::from_method_and_params(method, &params)
                {
                    let _ = self
                        .incoming
                        .send(Incoming::Withdrawn(withdrawn.request_id));
                } else if let Ok(notification) =
                    AgentNotification::from_method_and_params(method, &params)
                {
                    let _ = self.incoming.send(Incoming::Notification(notification));
                }
            }
            (None, Some(id)) => self.answer(&id, message),
            (None, None) => {}
        }
    }

    fn answer(&self, id: &Value, mut message: Map<String, Value>) {
        let Some(id) = id.as_i64() else { return };
        let Some((method, answer)) = lock(&self.pending).waiting.remove(&id) else {
            return;
        };
        let result = if let Some(error) = message.remove("error") {
            Err(serde_json::from_value(error)
                .map_or_else(|e| LinkError::Invalid(e.to_string()), LinkError::Agent))
        } else {
            let result = message.remove("result").unwrap_or(Value::Null);
            AgentResponse::from_method_and_result(&method, result)
                .map_err(|e| LinkError::Invalid(e.to_string()))
        };
        let _ = answer.send(result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_client_protocol_schema::v1::{
        CancelNotification, ContentBlock, PromptRequest, TextContent,
    };

    /// The agent's side of the link: output it never writes to, until the test ends.
    struct Silent(std_mpsc::Receiver<Vec<u8>>);

    impl Read for Silent {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            // Blocks until the test drops its sender, then reports the end of the output.
            let _ = self.0.recv();
            Ok(0)
        }
    }

    /// What the daemon writes to the agent, kept for the test to read.
    #[derive(Clone, Default)]
    struct Written(Arc<Mutex<Vec<u8>>>);

    impl Write for Written {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            lock_bytes(&self.0).extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn lock_bytes(bytes: &Mutex<Vec<u8>>) -> std::sync::MutexGuard<'_, Vec<u8>> {
        bytes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[test]
    fn a_request_reaches_the_agent_before_anything_sent_after_it() {
        let (keep_open, silent) = std_mpsc::channel();
        let written = Written::default();
        let (link, _incoming) = Link::new(Silent(silent), written.clone());
        // Sent but not awaited, as the daemon does with a prompt it may cancel at once.
        let prompt = PromptRequest::new("s", vec![ContentBlock::Text(TextContent::new("wait"))]);
        let _answer = link.send(&ClientRequest::PromptRequest(prompt));
        link.notify(&ClientNotification::CancelNotification(
            CancelNotification::new("s"),
        ));
        let lines = loop {
            let text = String::from_utf8_lossy(&lock_bytes(&written.0)).into_owned();
            if text.lines().count() >= 2 {
                break text;
            }
            std::thread::yield_now();
        };
        let methods: Vec<String> = lines
            .lines()
            .map(|line| {
                serde_json::from_str::<Value>(line).unwrap()["method"]
                    .as_str()
                    .unwrap()
                    .to_owned()
            })
            .collect();
        assert_eq!(methods, ["session/prompt", "session/cancel"]);
        drop(keep_open);
    }
}
