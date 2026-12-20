use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomColumnDef {
    pub title: String,
    pub field_expr: String,
    pub width_px: u16,
    pub align_right: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomColumnSet {
    pub id: String,
    pub name: String,
    pub columns: Vec<CustomColumnDef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewModeAction {
    DetailTable,
    ThumbnailGrid,
    CustomColumns,
}

impl ViewModeAction {
    pub fn label(self) -> &'static str {
        self.label_for(false)
    }

    pub const fn label_for(self, is_en: bool) -> &'static str {
        match (self, is_en) {
            (Self::DetailTable, false) => "标准四列详情",
            (Self::DetailTable, true) => "Detail Table (4 Columns)",
            (Self::ThumbnailGrid, false) => "缩略图卡片网格",
            (Self::ThumbnailGrid, true) => "Thumbnail Card Grid",
            (Self::CustomColumns, false) => "自定义扩展列 (WDX)",
            (Self::CustomColumns, true) => "Custom Columns (WDX)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewModeRule {
    pub name: String,
    pub path_pattern: String,
    pub mode: ViewModeAction,
    pub enabled: bool,
}

impl ViewModeRule {
    pub fn display_name(&self, is_en: bool) -> &str {
        if !is_en {
            return &self.name;
        }
        match self.name.as_str() {
            "图片与素材目录自动缩略图" => {
                "Auto Thumbnail Grid for Image & Media Folders"
            }
            "Rust / 代码源码目录显示 WDX 行数列" => {
                "Show WDX Line Count Columns in Rust / Source Folders"
            }
            "归档与下载目录保持标准详情" => {
                "Keep Standard Detail Table for Downloads & Archives"
            }
            _ => &self.name,
        }
    }

    pub fn default_rules() -> Vec<Self> {
        vec![
            Self {
                name: "图片与素材目录自动缩略图".to_string(),
                path_pattern: "pictures|images|screenshots|assets|thumbs".to_string(),
                mode: ViewModeAction::ThumbnailGrid,
                enabled: true,
            },
            Self {
                name: "Rust / 代码源码目录显示 WDX 行数列".to_string(),
                path_pattern: "crates|src|packages".to_string(),
                mode: ViewModeAction::CustomColumns,
                enabled: true,
            },
            Self {
                name: "归档与下载目录保持标准详情".to_string(),
                path_pattern: "downloads|archives|releases".to_string(),
                mode: ViewModeAction::DetailTable,
                enabled: true,
            },
        ]
    }

    pub fn matches_dir(&self, dir: &Path) -> bool {
        if !self.enabled {
            return false;
        }
        let lower = dir.to_string_lossy().to_ascii_lowercase();
        self.path_pattern
            .split('|')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .any(|kw| lower.contains(&kw.to_ascii_lowercase()))
    }
}

impl CustomColumnSet {
    pub fn display_name(&self, is_en: bool) -> &str {
        if !is_en {
            return &self.name;
        }
        match self.id.as_str() {
            "code-metrics" => "Code Engineering View (WDX)",
            _ => &self.name,
        }
    }

    pub fn display_column_title(col: &CustomColumnDef, is_en: bool) -> &str {
        if !is_en {
            return &col.title;
        }
        match col.title.as_str() {
            "名称" => "Name",
            "类别 (WDX)" => "Category (WDX)",
            "行数 (WDX)" => "Lines (WDX)",
            "大小" => "Size",
            _ => &col.title,
        }
    }

    pub fn default_sets() -> Vec<Self> {
        vec![Self {
            id: "code-metrics".to_string(),
            name: "代码工程视图 (WDX)".to_string(),
            columns: vec![
                CustomColumnDef {
                    title: "名称".to_string(),
                    field_expr: "[=slufy.name]".to_string(),
                    width_px: 240,
                    align_right: false,
                },
                CustomColumnDef {
                    title: "类别 (WDX)".to_string(),
                    field_expr: "[=wdx.ext_group]".to_string(),
                    width_px: 90,
                    align_right: false,
                },
                CustomColumnDef {
                    title: "行数 (WDX)".to_string(),
                    field_expr: "[=wdx.lines]".to_string(),
                    width_px: 84,
                    align_right: true,
                },
                CustomColumnDef {
                    title: "大小".to_string(),
                    field_expr: "[=slufy.size]".to_string(),
                    width_px: 82,
                    align_right: true,
                },
            ],
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_mode_rules_match_expected_directories() {
        let rules = ViewModeRule::default_rules();
        assert!(rules[0].matches_dir(Path::new(
            "C:\\Workspace\\SampleProject\\target\\screenshots"
        )));
        assert!(rules[1].matches_dir(Path::new(
            "C:\\Workspace\\SampleProject\\crates\\slufy-core\\src"
        )));
        assert!(!rules[0].matches_dir(Path::new("C:\\Windows\\System32")));
    }
}
