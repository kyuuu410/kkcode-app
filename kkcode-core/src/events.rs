use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CoreEvent {
    WorkspaceOpened {
        path: String,
        name: String,
    },
    AgentStarted {
        session_id: String,
        agent: String,
        model: String,
    },
    AgentMessage {
        session_id: String,
        agent: String,
        content: String,
    },
    TaskStarted {
        task_id: String,
        title: String,
        agent: String,
    },
    TaskProgress {
        task_id: String,
        message: String,
    },
    TaskCompleted {
        task_id: String,
        summary: String,
    },
    TaskFailed {
        task_id: String,
        error: String,
    },
    FileChanged {
        path: String,
        kind: String,
    },
    PatchProposed {
        approval_id: String,
        summary: String,
    },
    ApprovalRequired {
        approval_id: String,
        risk: String,
        summary: String,
    },
    ApprovalResolved {
        approval_id: String,
        decision: String,
    },
    CommandStarted {
        command_id: String,
        command: String,
    },
    CommandOutput {
        command_id: String,
        stream: String,
        content: String,
    },
    CommandFinished {
        command_id: String,
        exit_code: Option<i32>,
    },
    ToolCallRequested {
        call_id: String,
        tool: String,
        summary: String,
    },
    ToolCallCompleted {
        call_id: String,
        result_summary: String,
    },
    GitOperationStarted {
        operation_id: String,
        operation: String,
    },
    GitOperationCompleted {
        operation_id: String,
        summary: String,
    },
    GitOperationFailed {
        operation_id: String,
        error: String,
    },
}

pub trait EventSink: Send + Sync {
    fn emit(&self, event: CoreEvent);
}

#[derive(Debug, Clone, Default)]
pub struct NullEventSink;

impl EventSink for NullEventSink {
    fn emit(&self, _event: CoreEvent) {}
}

#[derive(Clone)]
pub struct EventEmitter {
    sink: Arc<dyn EventSink>,
}

impl EventEmitter {
    pub fn new(sink: Arc<dyn EventSink>) -> Self {
        Self { sink }
    }

    pub fn null() -> Self {
        Self::new(Arc::new(NullEventSink))
    }

    pub fn emit(&self, event: CoreEvent) {
        self.sink.emit(event);
    }
}

impl Default for EventEmitter {
    fn default() -> Self {
        Self::null()
    }
}

pub trait EventSource {
    fn event_emitter(&self) -> &EventEmitter;
}
