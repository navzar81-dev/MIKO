use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize)]
pub struct SkillInfo {
    pub name: String,
    pub description: String,
    #[serde(skip_serializing)]
    pub path: PathBuf,
}

pub struct SkillRegistry {
    pub skills: BTreeMap<String, SkillInfo>,
}

impl SkillRegistry {
    pub fn load(extra_dirs: Vec<PathBuf>) -> Self {
        let mut skills = BTreeMap::new();
        let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".to_string());
        let mut dirs = extra_dirs;
        dirs.push(PathBuf::from(&home).join(".agents").join("skills"));
        dirs.push(PathBuf::from(&home).join(".gemini").join("config").join("skills"));

        for base in dirs {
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
                    skills.insert(
                        name.clone(),
                        SkillInfo {
                            name,
                            description: desc,
                            path: skill_file,
                        },
                    );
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

    pub fn catalog(&self, max_items: usize) -> String {
        if self.skills.is_empty() {
            return "No skills indexed.".to_string();
        }
        let mut lines: Vec<String> = self
            .skills
            .values()
            .take(max_items)
            .map(|s| {
                let d: String = s.description.chars().take(120).collect();
                format!("- {}: {}", s.name, d)
            })
            .collect();
        if self.skills.len() > max_items {
            lines.push(format!("... and {} more skills (call load_skill).", self.skills.len() - max_items));
        }
        lines.join("\n")
    }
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
