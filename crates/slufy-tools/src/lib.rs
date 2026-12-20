pub mod attrs;
pub mod checksum;
pub mod descript;
pub mod diff;
pub mod duplicates;
pub mod export;
pub mod sync;
pub mod tree;
pub mod utilities;

pub use attrs::{FileAttrSnapshot, apply_file_attrs, inspect_file_attrs};
pub use checksum::{
    ChecksumAlgorithm, ChecksumEntry, ChecksumVerifyRow, ChecksumVerifyStatus,
    compute_file_checksum, format_manifest, verify_checksum_manifest,
};
pub use descript::{load_descriptions, set_description};
pub use diff::{
    BinaryDiffByte, BinaryDiffResult, DiffRowKind, SideBySideRow, TextDiffResult,
    compare_binary_files, compare_text_files,
};
pub use duplicates::{DuplicateGroup, find_duplicates};
pub use export::{ExportFormat, export_entries};
pub use sync::{
    SyncAction, SyncItem, SyncOptions, SyncStatus, SyncSummary, compare_directories, execute_sync,
};
pub use tree::{DirTreeNode, DirTreeState};
pub use utilities::{
    SplitResult, combine_files, decode_mime_base64, decode_uue, encode_mime_base64, encode_uue,
    render_printable_html_report, render_printable_html_report_for, split_file,
};
