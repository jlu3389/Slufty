use slufy_core::{DirEntry, EntryKind, format_bytes};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Tsv,
    Csv,
}

fn escape_csv(val: &str) -> String {
    if val.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", val.replace('"', "\"\""))
    } else {
        val.to_string()
    }
}

pub fn export_entries(entries: &[DirEntry], format: ExportFormat) -> String {
    let mut out = String::new();
    match format {
        ExportFormat::Tsv => {
            out.push_str("Name\tExtension\tKind\tSize\tModified\tPath\n");
            for e in entries {
                if e.kind == EntryKind::ParentDir {
                    continue;
                }
                let is_dir = e.kind.is_dir_like();
                let kind = if is_dir { "DIR" } else { "FILE" };
                let size = if is_dir {
                    "<DIR>".to_string()
                } else {
                    format_bytes(e.size)
                };
                out.push_str(&format!(
                    "{}\t{}\t{}\t{}\t{}\t{}\n",
                    e.name,
                    e.ext,
                    kind,
                    size,
                    e.modified_display,
                    e.full_path.display()
                ));
            }
        }
        ExportFormat::Csv => {
            out.push_str("Name,Extension,Kind,Size,Modified,Path\n");
            for e in entries {
                if e.kind == EntryKind::ParentDir {
                    continue;
                }
                let is_dir = e.kind.is_dir_like();
                let kind = if is_dir { "DIR" } else { "FILE" };
                let size = if is_dir {
                    "<DIR>".to_string()
                } else {
                    e.size.to_string()
                };
                out.push_str(&format!(
                    "{},{},{},{},{},{}\n",
                    escape_csv(&e.name),
                    escape_csv(&e.ext),
                    kind,
                    size,
                    escape_csv(&e.modified_display),
                    escape_csv(&e.full_path.to_string_lossy())
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn export_tsv_and_csv_formats_entries() {
        let entries = vec![DirEntry::from_virtual(
            "a,b.txt".to_string(),
            PathBuf::from("a,b.txt"),
            false,
            42,
            0,
        )];
        let csv = export_entries(&entries, ExportFormat::Csv);
        assert!(csv.contains("\"a,b.txt\""));
        let tsv = export_entries(&entries, ExportFormat::Tsv);
        assert!(tsv.contains("a,b.txt\ttxt\tFILE"));
    }
}
