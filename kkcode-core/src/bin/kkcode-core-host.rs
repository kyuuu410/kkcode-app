use kkcode_core::{default_agents, ComposerOptions, CoreApi, CoreEvent, EventEmitter, EventSink};
use serde::{Deserialize, Serialize};
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum HostRequest {
    ListAgents,
    ListCapabilities {
        workspace: PathBuf,
    },
    ListSessions {
        workspace: PathBuf,
    },
    CreateSession {
        workspace: PathBuf,
        title: String,
        agent: Option<String>,
        model: Option<String>,
    },
    SwitchSession {
        workspace: PathBuf,
        id_or_title: String,
    },
    RenameSession {
        workspace: PathBuf,
        session_id: String,
        title: String,
    },
    DeleteSession {
        workspace: PathBuf,
        session_id: String,
    },
    ReadTranscript {
        workspace: PathBuf,
        session_id: String,
    },
    ReadRunEvents {
        workspace: PathBuf,
        session_id: String,
    },
    ClearTranscript {
        workspace: PathBuf,
        session_id: String,
    },
    AddAttachment {
        workspace: PathBuf,
        session_id: String,
        path: PathBuf,
    },
    RemoveAttachment {
        workspace: PathBuf,
        session_id: String,
        attachment_id: String,
    },
    ReadAttachments {
        workspace: PathBuf,
        session_id: String,
    },
    SendMessage {
        workspace: PathBuf,
        session_id: String,
        agent: Option<String>,
        model: Option<String>,
        #[serde(default)]
        composer_options: ComposerOptions,
        content: String,
    },
    SendMessageStream {
        workspace: PathBuf,
        session_id: String,
        agent: Option<String>,
        model: Option<String>,
        #[serde(default)]
        composer_options: ComposerOptions,
        content: String,
    },
    GetApprovalQueue {
        workspace: PathBuf,
    },
    Approve {
        workspace: PathBuf,
        approval_id: String,
    },
    Reject {
        workspace: PathBuf,
        approval_id: String,
        note: Option<String>,
    },
    RequestChanges {
        workspace: PathBuf,
        approval_id: String,
        message: String,
    },
    ApplyApprovedFilePayload {
        workspace: PathBuf,
        approval_id: String,
    },
    RequestDirectoryAccess {
        workspace: PathBuf,
        path: PathBuf,
    },
    ListGrantedDirs {
        workspace: PathBuf,
    },
    RevokeDirectory {
        workspace: PathBuf,
        path: PathBuf,
    },
    RollbackRun {
        workspace: PathBuf,
        run_id: String,
    },
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum HostResponse<T: Serialize> {
    Ok {
        data: T,
        events: Vec<CoreEvent>,
    },
    Err {
        error: String,
        events: Vec<CoreEvent>,
    },
}

#[derive(Clone, Default)]
struct CollectingSink {
    events: Arc<Mutex<Vec<CoreEvent>>>,
}

impl CollectingSink {
    fn events(&self) -> Vec<CoreEvent> {
        self.events
            .lock()
            .map(|events| events.clone())
            .unwrap_or_default()
    }
}

impl EventSink for CollectingSink {
    fn emit(&self, event: CoreEvent) {
        if let Ok(mut events) = self.events.lock() {
            events.push(event);
        }
    }
}

#[derive(Clone)]
struct StreamingSink {
    run_id: String,
    stream: Arc<Mutex<TcpStream>>,
}

impl EventSink for StreamingSink {
    fn emit(&self, event: CoreEvent) {
        if let Ok(mut stream) = self.stream.lock() {
            let _ = write_stream_json_line(
                &mut stream,
                serde_json::json!({
                    "type": "event",
                    "run_id": self.run_id.clone(),
                    "event": event,
                }),
            );
        }
    }
}

fn main() {
    if std::env::args().any(|arg| arg == "serve") {
        if let Err(error) = serve_http() {
            eprintln!("kkcode-core-host server error: {error}");
            std::process::exit(1);
        }
        return;
    }

    let mut input = String::new();
    if let Err(error) = io::stdin().read_to_string(&mut input) {
        println!(
            "{}",
            encode_error(format!("요청을 읽을 수 없습니다: {error}"), Vec::new())
        );
        return;
    }

    let request = match serde_json::from_str::<HostRequest>(&input) {
        Ok(request) => request,
        Err(error) => {
            println!(
                "{}",
                encode_error(
                    format!("요청 JSON을 해석할 수 없습니다: {error}"),
                    Vec::new()
                )
            );
            return;
        }
    };

    println!("{}", handle_host_request(request));
}

fn serve_http() -> io::Result<()> {
    let port = std::env::var("KKCODE_CORE_HOST_PORT").unwrap_or_else(|_| "47851".to_string());
    let listener = TcpListener::bind(format!("127.0.0.1:{port}"))?;
    eprintln!("kkcode-core-host listening on 127.0.0.1:{port}");

    for stream in listener.incoming() {
        match stream {
            Ok(mut stream) => {
                if let Err(error) = handle_http_request(&mut stream) {
                    let body = encode_error(error, Vec::new());
                    let _ = write_http_response(&mut stream, 500, &body);
                }
            }
            Err(error) => eprintln!("connection error: {error}"),
        }
    }

    Ok(())
}

fn handle_http_request(stream: &mut TcpStream) -> Result<(), String> {
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 8192];
    loop {
        let read = stream.read(&mut chunk).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if request_body_complete(&buffer) {
            break;
        }
        if buffer.len() > 10 * 1024 * 1024 {
            return Err("요청 본문이 너무 큽니다.".to_string());
        }
    }

    let request = String::from_utf8_lossy(&buffer);
    let mut parts = request.splitn(2, "\r\n\r\n");
    let header = parts.next().unwrap_or_default();
    let body = parts.next().unwrap_or_default();
    let first_line = header.lines().next().unwrap_or_default();

    if first_line.starts_with("OPTIONS ") {
        return write_http_response(stream, 204, "").map_err(|error| error.to_string());
    }

    if !first_line.starts_with("POST ") {
        return write_http_response(
            stream,
            405,
            &encode_error("POST 요청만 지원합니다.".to_string(), Vec::new()),
        )
        .map_err(|error| error.to_string());
    }

    let request = serde_json::from_str::<HostRequest>(body)
        .map_err(|error| format!("요청 JSON을 해석할 수 없습니다: {error}"))?;
    if matches!(request, HostRequest::SendMessageStream { .. }) {
        return handle_stream_request(stream, request).map_err(|error| error.to_string());
    }
    let response = handle_host_request(request);
    write_http_response(stream, 200, &response).map_err(|error| error.to_string())
}

fn request_body_complete(buffer: &[u8]) -> bool {
    let request = String::from_utf8_lossy(buffer);
    let Some(header_end) = request.find("\r\n\r\n") else {
        return false;
    };
    let header = &request[..header_end];
    let content_length = header
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            if name.eq_ignore_ascii_case("content-length") {
                value.trim().parse::<usize>().ok()
            } else {
                None
            }
        })
        .unwrap_or(0);
    buffer.len() >= header_end + 4 + content_length
}

fn write_http_response(stream: &mut TcpStream, status: u16, body: &str) -> io::Result<()> {
    let status_text = match status {
        200 => "OK",
        204 => "No Content",
        405 => "Method Not Allowed",
        500 => "Internal Server Error",
        _ => "OK",
    };
    let response = format!(
        "HTTP/1.1 {status} {status_text}\r\nContent-Type: application/json; charset=utf-8\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: content-type\r\nAccess-Control-Allow-Methods: POST, OPTIONS\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    stream.write_all(response.as_bytes())
}

fn write_stream_response_header(stream: &mut TcpStream) -> io::Result<()> {
    stream.write_all(
        b"HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson; charset=utf-8\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: content-type\r\nAccess-Control-Allow-Methods: POST, OPTIONS\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n",
    )?;
    stream.flush()
}

fn write_stream_json_line(stream: &mut TcpStream, value: serde_json::Value) -> io::Result<()> {
    serde_json::to_writer(&mut *stream, &value)?;
    stream.write_all(b"\n")?;
    stream.flush()
}

fn handle_stream_request(stream: &mut TcpStream, request: HostRequest) -> io::Result<()> {
    let HostRequest::SendMessageStream {
        workspace,
        session_id,
        agent,
        model,
        composer_options,
        content,
    } = request
    else {
        return Ok(());
    };

    write_stream_response_header(stream)?;
    let run_id = Uuid::new_v4().to_string();
    write_stream_json_line(
        stream,
        serde_json::json!({
            "type": "run_started",
            "run_id": run_id,
            "session_id": session_id.clone(),
        }),
    )?;
    let stream_writer = Arc::new(Mutex::new(stream.try_clone()?));
    let sink = StreamingSink {
        run_id: run_id.clone(),
        stream: stream_writer,
    };
    let api = CoreApi::new(EventEmitter::new(Arc::new(sink)));

    match api.send_message_with_run_id(
        workspace,
        &session_id,
        Some(run_id.clone()),
        agent,
        model,
        content,
        composer_options,
    ) {
        Ok(response) => write_stream_json_line(
            stream,
            serde_json::json!({
                "type": "done",
                "run_id": run_id,
                "data": response,
            }),
        ),
        Err(error) => write_stream_json_line(
            stream,
            serde_json::json!({
                "type": "err",
                "run_id": run_id,
                "error": error.to_string(),
            }),
        ),
    }
}

fn handle_host_request(request: HostRequest) -> String {
    let sink = CollectingSink::default();
    let api = CoreApi::new(EventEmitter::new(Arc::new(sink.clone())));

    match request {
        HostRequest::ListAgents => encode_ok(default_agents(), sink.events()),
        HostRequest::ListCapabilities { workspace } => match api.list_capabilities(workspace) {
            Ok(capabilities) => encode_ok(capabilities, sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::ListSessions { workspace } => match api.list_sessions(workspace) {
            Ok(index) => encode_ok(index, sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::CreateSession {
            workspace,
            title,
            agent,
            model,
        } => match api.create_session(workspace, &title, agent, model) {
            Ok(session) => encode_ok(session, sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::SwitchSession {
            workspace,
            id_or_title,
        } => match api.switch_session(workspace, &id_or_title) {
            Ok(session) => encode_ok(session, sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::RenameSession {
            workspace,
            session_id,
            title,
        } => match api.rename_session(workspace, &session_id, &title) {
            Ok(session) => encode_ok(session, sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::DeleteSession {
            workspace,
            session_id,
        } => match api.delete_session(workspace, &session_id) {
            Ok(()) => encode_ok((), sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::ReadTranscript {
            workspace,
            session_id,
        } => match api.read_transcript(workspace, &session_id) {
            Ok(entries) => encode_ok(entries, sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::ReadRunEvents {
            workspace,
            session_id,
        } => match api.read_run_events(workspace, &session_id) {
            Ok(entries) => encode_ok(entries, sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::ClearTranscript {
            workspace,
            session_id,
        } => match api.clear_transcript(workspace, &session_id) {
            Ok(()) => encode_ok((), sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::AddAttachment {
            workspace,
            session_id,
            path,
        } => match api.add_attachment(workspace, &session_id, path) {
            Ok(attachment) => encode_ok(attachment, sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::RemoveAttachment {
            workspace,
            session_id,
            attachment_id,
        } => match api.remove_attachment(workspace, &session_id, &attachment_id) {
            Ok(()) => encode_ok((), sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::ReadAttachments {
            workspace,
            session_id,
        } => match api.read_attachments(workspace, &session_id) {
            Ok(attachments) => encode_ok(attachments, sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::SendMessage {
            workspace,
            session_id,
            agent,
            model,
            composer_options,
            content,
        } => match api.send_message_with_run_id(
            workspace,
            &session_id,
            None,
            agent,
            model,
            content,
            composer_options,
        ) {
            Ok(response) => encode_ok(response, sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::SendMessageStream { .. } => encode_error(
            "send_message_stream is only available over HTTP streaming.".to_string(),
            sink.events(),
        ),
        HostRequest::GetApprovalQueue { workspace } => match api.get_approval_queue(workspace) {
            Ok(queue) => encode_ok(queue, sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::Approve {
            workspace,
            approval_id,
        } => match api.approve(workspace, &approval_id) {
            Ok(bundle) => encode_ok(bundle, sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::Reject {
            workspace,
            approval_id,
            note,
        } => match api.reject(workspace, &approval_id, note) {
            Ok(bundle) => encode_ok(bundle, sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::RequestChanges {
            workspace,
            approval_id,
            message,
        } => match api.request_changes(workspace, &approval_id, message) {
            Ok(bundle) => encode_ok(bundle, sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::ApplyApprovedFilePayload {
            workspace,
            approval_id,
        } => match api.apply_approved_file_payload(workspace, &approval_id) {
            Ok(paths) => encode_ok(paths, sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::RequestDirectoryAccess { workspace, path } => {
            match api.request_directory_access(workspace, path) {
                Ok(bundle) => encode_ok(bundle, sink.events()),
                Err(error) => encode_error(error.to_string(), sink.events()),
            }
        }
        HostRequest::ListGrantedDirs { workspace } => match api.list_granted_dirs(workspace) {
            Ok(dirs) => encode_ok(dirs, sink.events()),
            Err(error) => encode_error(error.to_string(), sink.events()),
        },
        HostRequest::RevokeDirectory { workspace, path } => {
            match api.revoke_directory(workspace, path) {
                Ok(()) => encode_ok((), sink.events()),
                Err(error) => encode_error(error.to_string(), sink.events()),
            }
        }
        HostRequest::RollbackRun { workspace, run_id } => {
            match api.rollback_run(workspace, &run_id) {
                Ok(()) => encode_ok((), sink.events()),
                Err(error) => encode_error(error.to_string(), sink.events()),
            }
        }
    }
}

fn encode_ok<T: Serialize>(data: T, events: Vec<CoreEvent>) -> String {
    let response = HostResponse::Ok { data, events };
    serde_json::to_string(&response).unwrap_or_else(|error| {
        format!(r#"{{"type":"err","error":"응답 직렬화 실패: {error}","events":[]}}"#)
    })
}

fn encode_error(error: String, events: Vec<CoreEvent>) -> String {
    let response: HostResponse<()> = HostResponse::Err { error, events };
    serde_json::to_string(&response).unwrap_or_else(|error| {
        format!(r#"{{"type":"err","error":"응답 직렬화 실패: {error}","events":[]}}"#)
    })
}
