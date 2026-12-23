use slufy_core::{DirEntry, EntryKind, format_bytes};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Tsv,
    Csv,
}

fn sanitize_formula_trigger(val: &str) -> String {
    if val.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{val}")
    } else {
        val.to_string()
    }
}

fn escape_csv(val: &str) -> String {
    let safe = sanitize_formula_trigger(val);
    if safe.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

fn escape_tsv(val: &str) -> String {
    let safe = sanitize_formula_trigger(val);
    if safe.contains(['\t', '\n', '\r']) {
        safe.chars()
            .map(|c| {
                if matches!(c, '\t' | '\n' | '\r') {
                    ' '
                } else {
                    c
                }
            })
            .collect()
    } else {
        safe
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
                    escape_tsv(&e.name),
                    escape_tsv(&e.ext),
                    kind,
                    size,
                    escape_tsv(&e.modified_display),
                    escape_tsv(&e.full_path.to_string_lossy())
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

    #[test]
    fn export_neutralizes_spreadsheet_formula_injection_triggers() {
        let triggers = [
            "=CMD|' /C calc'!A0.txt",
            "+SUM(1,2).csv",
            "-2+3.txt",
            "@IMPORTXML().txt",
            "\tleading_tab.txt",
            "\rleading_cr.txt",
        ];
        let entries: Vec<DirEntry> = triggers
            .iter()
            .map(|name| {
                DirEntry::from_virtual((*name).to_string(), PathBuf::from(name), false, 10, 0)
            })
            .collect();

        let csv = export_entries(&entries, ExportFormat::Csv);
        for line in csv.lines().skip(1) {
            let first_cell = line.split(',').next().unwrap_or("");
            let unquoted = first_cell.trim_start_matches('"');
            assert!(
                unquoted.starts_with('\''),
                "CSV cell `{first_cell}` must be prefixed with single quote"
            );
        }

        let tsv = export_entries(&entries, ExportFormat::Tsv);
        for line in tsv.lines().skip(1) {
            let first_cell = line.split('\t').next().unwrap_or("");
            assert!(
                first_cell.starts_with('\''),
                "TSV cell `{first_cell}` must be prefixed with single quote"
            );
        }
    }
}
