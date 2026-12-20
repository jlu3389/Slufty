pub mod clipboard;
pub mod drag_out;
pub mod fast_index;
pub mod single_instance;
pub mod trash_ops;
pub mod watcher;

pub use clipboard::{
    FileClipboardOp, FileClipboardPayload, read_files_from_clipboard, write_files_to_clipboard,
};
pub use drag_out::{ExternalDragPayload, external_drag_backend_label};
pub use fast_index::{
    ExternalIndexKind, ExternalIndexStatus, detect_external_index, query_external_index,
};
pub use single_instance::{
    DEFAULT_INSTANCE_IPC_PORT, InstanceAcquireResult, SingleInstanceGuard, try_acquire_or_handoff,
};
pub use trash_ops::move_to_trash;
pub use watcher::DirectoryWatcher;
