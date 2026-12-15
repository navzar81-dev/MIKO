use crate::config::custom_skills_dir;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize)]
pub struct SkillInfo {
    pub name: String,
    pub description: String,
    pub source: String, // "custom" | "bundled" | "local"
    #[serde(skip_serializing)]
    pub path: PathBuf,
}

pub struct SkillRegistry {
    pub skills: BTreeMap<String, SkillInfo>,
}

impl SkillRegistry {
    pub fn load(bundled_dirs: Vec<PathBuf>) -> Self {
        let mut skills = BTreeMap::new();
        let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".to_string());
        let mut sources: Vec<(PathBuf, &str)> = vec![(custom_skills_dir(), "custom")];
        for d in bundled_dirs {
            sources.push((d, "bundled"));
        }
        sources.push((PathBuf::from(&home).join(".agents").join("skills"), "local"));
        sources.push((PathBuf::from(&home).join(".gemini").join("config").join("skills"), "local"));

        for (base, src_label) in sources {
            let Ok(entries) = fs::read_dir(&base) else {
                continue;
            };
            for entry in entries.flatten() {
                let skill_file = entry.path().join("SKILL.md");
                if !skill_file.is_file() {
                    continue;
                }
                if let Ok(text) = fs::read_to_string(&skill_file) {
                    let (mut name, mut desc) = parse_frontmatter(&text);
                    if name.is_empty() {
                        name = entry.file_name().to_string_lossy().to_string();
                    }
                    if desc.is_empty() {
                        desc = "MIKO skill".to_string();
                    }
                    skills.entry(name.clone()).or_insert(SkillInfo {
                        name,
                        description: desc,
                        source: src_label.to_string(),
                        path: skill_file,
                    });
                }
            }
        }
        Self { skills }
    }

    pub fn load_skill(&self, name: &str) -> String {
        if let Some(s) = self.skills.get(name) {
            return fs::read_to_string(&s.path).unwrap_or_default();
        }
        let lower = name.to_lowercase();
        for (k, v) in &self.skills {
            if k.to_lowercase().contains(&lower) {
                return fs::read_to_string(&v.path).unwrap_or_default();
            }
        }
        format!("Skill '{}' not found.", name)
    }

    pub fn catalog(&self, max_items: usize, disabled: &[String]) -> String {
        let mut active: Vec<&SkillInfo> = self
            .skills
            .values()
            .filter(|s| !disabled.contains(&s.name))
            .collect();
        if active.is_empty() {
            return "No active skills indexed.".to_string();
        }
        let rank = |src: &str| -> u8 {
            match src {
                "bundled" => 0,
                "custom" => 1,
                _ => 2,
            }
        };
        active.sort_by(|a, b| rank(&a.source).cmp(&rank(&b.source)).then_with(|| a.name.cmp(&b.name)));
        let mut lines: Vec<String> = active
            .iter()
            .take(max_items)
            .map(|s| {
                let d: String = s.description.chars().take(85).collect();
                format!("- {}: {}", s.name, d)
            })
            .collect();
        if active.len() > max_items {
            lines.push(format!("... and {} more skills (call load_skill).", active.len() - max_items));
        }
        lines.join("\n")
    }
    pub fn delete_registered_custom_skill(&self, name: &str) -> Result<(), String> {
        let base_dir = custom_skills_dir();
        if let Some(skill) = self.skills.get(name.trim()) {
            if skill.source != "custom" {
                return Err("Only custom skills can be deleted.".to_string());
            }
            if let Some(folder) = skill.path.parent() {
                let canon_base = fs::canonicalize(&base_dir).map_err(|e| e.to_string())?;
                let canon_folder = fs::canonicalize(folder).map_err(|e| e.to_string())?;
                if canon_folder.parent() != Some(canon_base.as_path()) {
                    return Err("Invalid custom skill path.".to_string());
                }
                return fs::remove_dir_all(&canon_folder).map_err(|e| e.to_string());
            }
        }
        delete_custom_skill_in(&base_dir, name)
    }
}

pub fn save_custom_skill(name: &str, description: &str, raw_markdown: &str) -> Result<String, String> {
    let slug: String = name
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        return Err("Skill name is required.".to_string());
    }
    let dir = custom_skills_dir().join(&slug);
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let content = if raw_markdown.trim_start().starts_with("---") {
        raw_markdown.to_string()
    } else {
        let desc = if description.trim().is_empty() {
            "Custom MIKO skill"
        } else {
            description.trim()
        };
        format!("---\nname: {}\ndescription: {}\n---\n\n{}", slug, desc, raw_markdown)
    };
    fs::write(dir.join("SKILL.md"), content).map_err(|e| e.to_string())?;
    Ok(slug)
}

pub fn delete_custom_skill_in(base_dir: &std::path::Path, name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
        || trimmed.contains(':')
    {
        return Err("Invalid custom skill name.".to_string());
    }
    let dir = base_dir.join(trimmed);
    if !dir.exists() {
        return Ok(());
    }
    let canon_base = fs::canonicalize(base_dir).map_err(|e| e.to_string())?;
    let canon_dir = fs::canonicalize(&dir).map_err(|e| e.to_string())?;
    if canon_dir.parent() != Some(canon_base.as_path()) {
        return Err("Invalid custom skill path.".to_string());
    }
    fs::remove_dir_all(&canon_dir).map_err(|e| e.to_string())
}

pub fn delete_custom_skill(name: &str) -> Result<(), String> {
    delete_custom_skill_in(&custom_skills_dir(), name)
}

fn parse_frontmatter(text: &str) -> (String, String) {
    let mut name = String::new();
    let mut desc = String::new();
    let Some(rest) = text.strip_prefix("---") else {
        return (name, desc);
    };
    let Some(end) = rest.find("\n---") else {
        return (name, desc);
    };
    for line in rest[..end].lines() {
        let trimmed = line.trim();
        if let Some(v) = trimmed.strip_prefix("name:") {
            name = v.trim().trim_matches(|c| c == '"' || c == '\'').to_string();
        } else if let Some(v) = trimmed.strip_prefix("description:") {
            desc = v.trim().trim_matches(|c| c == '"' || c == '\'').to_string();
        }
    }
    (name, desc)
}
