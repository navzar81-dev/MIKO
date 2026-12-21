use crate::config::custom_skills_dir;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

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

    pub fn search_skills(
        &self,
        query: &str,
        max_results: usize,
        disabled: &[String],
    ) -> Vec<&SkillInfo> {
        if max_results == 0 {
            return Vec::new();
        }
        let q_lower = query.trim().to_ascii_lowercase();
        if q_lower.is_empty() {
            return Vec::new();
        }

        let stop_words = [
            "the", "and", "for", "with", "make", "create", "build", "using", "please",
            "miko", "want", "need", "can", "you", "how", "from", "into", "this", "that",
        ];
        let mut tokens: BTreeSet<String> = BTreeSet::new();
        for part in q_lower.split(|c: char| !c.is_ascii_alphanumeric()) {
            if part.len() >= 2 && !stop_words.contains(&part) {
                tokens.insert(part.to_string());
            }
        }

        let base_tokens: Vec<String> = tokens.iter().cloned().collect();
        for tok in base_tokens {
            match tok.as_str() {
                "deck" | "slides" | "slide" | "presentation" | "ppt" | "pptx" => {
                    for ext in ["slide", "presentation", "pptx", "frontend-slides"] {
                        tokens.insert(ext.to_string());
                    }
                }
                "3d" | "threejs" | "webgl" => {
                    for ext in ["threejs", "3d"] {
                        tokens.insert(ext.to_string());
                    }
                }
                "chart" | "charts" | "graph" | "graphs" | "plot" | "viz" | "dashboard" | "bar" | "visual" | "infographic" | "rounded" => {
                    for ext in ["visual-studio", "d3", "chart", "matplotlib"] {
                        tokens.insert(ext.to_string());
                    }
                }
                "website" | "landing" | "ui" => {
                    for ext in ["frontend-design", "web"] {
                        tokens.insert(ext.to_string());
                    }
                }
                _ => {}
            }
        }

        let mut scored: Vec<(i32, &SkillInfo)> = Vec::new();
        for skill in self.skills.values() {
            if disabled.iter().any(|d| d == &skill.name) {
                continue;
            }
            let name_lower = skill.name.to_ascii_lowercase();
            let desc_lower = skill.description.to_ascii_lowercase();
            let mut score: i32 = 0;

            if name_lower.contains(&q_lower) {
                score += 25;
            }
            if desc_lower.contains(&q_lower) {
                score += 12;
            }

            let name_segs: Vec<&str> = name_lower
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|s| !s.is_empty())
                .collect();

            for tok in &tokens {
                if name_segs.iter().any(|seg| seg == tok) {
                    score += 10;
                } else if name_lower.contains(tok.as_str()) {
                    score += 6;
                }
                if desc_lower.contains(tok.as_str()) {
                    score += 4;
                }
            }

            if score > 0 {
                match skill.source.as_str() {
                    "bundled" => score += 6,
                    "custom" => score += 4,
                    _ => {}
                }
                scored.push((score, skill));
            }
        }

        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
        scored.into_iter().take(max_results).map(|(_, s)| s).collect()
    }

    pub fn catalog_for_query(
        &self,
        user_query: &str,
        max_items: usize,
        disabled: &[String],
    ) -> String {
        let mut active: Vec<&SkillInfo> = self
            .skills
            .values()
            .filter(|s| !disabled.contains(&s.name))
            .collect();
        let active_count = active.len();
        if active_count == 0 {
            return "No active skills indexed.".to_string();
        }

        let mut selected: Vec<&SkillInfo> = Vec::new();
        let mut seen: BTreeSet<String> = BTreeSet::new();

        // 1. Bundled & custom skills first (up to 12)
        let mut core_skills: Vec<&SkillInfo> = active
            .iter()
            .copied()
            .filter(|s| s.source == "bundled" || s.source == "custom")
            .collect();
        core_skills.sort_by(|a, b| {
            let ra = if a.source == "bundled" { 0 } else { 1 };
            let rb = if b.source == "bundled" { 0 } else { 1 };
            ra.cmp(&rb).then_with(|| a.name.cmp(&b.name))
        });
        for s in core_skills.into_iter().take(12.min(max_items)) {
            if seen.insert(s.name.clone()) {
                selected.push(s);
            }
        }

        // 2. Query-relevant matches (up to 10)
        let matches = self.search_skills(user_query, 10, disabled);
        let had_matches = !matches.is_empty();
        for s in matches {
            if selected.len() >= max_items {
                break;
            }
            if seen.insert(s.name.clone()) {
                selected.push(s);
            }
        }

        // 3. Fallback alphabetical fill if no query matches
        if selected.len() < max_items && !had_matches {
            active.sort_by(|a, b| a.name.cmp(&b.name));
            for s in active {
                if selected.len() >= max_items {
                    break;
                }
                if seen.insert(s.name.clone()) {
                    selected.push(s);
                }
            }
        }

        let mut lines: Vec<String> = selected
            .iter()
            .map(|s| {
                let d: String = s.description.chars().take(85).collect();
                format!("- {}: {}", s.name, d)
            })
            .collect();

        if active_count > selected.len() {
            lines.push(format!(
                "... and {} more skills indexed (ALWAYS call search_skills(query) before saying you lack a skill for presentations, Three.js, design, charts, or PowerPoint, then call load_skill(name)).",
                active_count - selected.len()
            ));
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

fn is_valid_github_segment(seg: &str) -> bool {
    !seg.is_empty()
        && seg != "."
        && seg != ".."
        && seg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

pub fn resolve_github_skill_urls(input: &str) -> Result<Vec<String>, String> {
    let trimmed = input.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("GitHub URL or repository shorthand is required.".to_string());
    }
    if trimmed.contains("..")
        || trimmed.contains('@')
        || trimmed.contains('?')
        || trimmed.contains('#')
        || trimmed.contains('\\')
    {
        return Err("Invalid characters in GitHub skill URL.".to_string());
    }

    if let Some(rest) = trimmed.strip_prefix("https://raw.githubusercontent.com/") {
        let segs: Vec<&str> = rest.split('/').collect();
        if segs.len() < 4 || !segs.iter().all(|s| is_valid_github_segment(s)) {
            return Err("Invalid raw.githubusercontent.com URL.".to_string());
        }
        return Ok(vec![trimmed.to_string()]);
    }

    if let Some(rest) = trimmed.strip_prefix("https://github.com/") {
        let segs: Vec<&str> = rest.split('/').collect();
        if segs.len() < 2 || !segs.iter().all(|s| is_valid_github_segment(s)) {
            return Err("Invalid GitHub repository URL.".to_string());
        }
        let owner = segs[0];
        let repo = segs[1].strip_suffix(".git").unwrap_or(segs[1]);
        if segs.len() == 2 {
            return Ok(vec![
                format!("https://raw.githubusercontent.com/{}/{}/main/SKILL.md", owner, repo),
                format!("https://raw.githubusercontent.com/{}/{}/master/SKILL.md", owner, repo),
            ]);
        }
        if segs.len() >= 5 && segs[2] == "blob" {
            let branch = segs[3];
            let path = segs[4..].join("/");
            return Ok(vec![format!(
                "https://raw.githubusercontent.com/{}/{}/{}/{}",
                owner, repo, branch, path
            )]);
        }
        if segs.len() >= 5 && segs[2] == "tree" {
            let branch = segs[3];
            let mut path = segs[4..].join("/");
            if !path.to_ascii_lowercase().ends_with(".md") {
                path.push_str("/SKILL.md");
            }
            return Ok(vec![format!(
                "https://raw.githubusercontent.com/{}/{}/{}/{}",
                owner, repo, branch, path
            )]);
        }
        return Err("Unsupported GitHub URL path. Use repo URL, /blob/..., /tree/..., or raw.githubusercontent.com.".to_string());
    }

    if trimmed.contains("://") {
        return Err("Only HTTPS GitHub URLs (github.com or raw.githubusercontent.com) are supported.".to_string());
    }

    // Shorthand: owner/repo or owner/repo/subpath
    let segs: Vec<&str> = trimmed.split('/').collect();
    if segs.len() < 2 || !segs.iter().all(|s| is_valid_github_segment(s)) {
        return Err("Use a GitHub URL or owner/repo shorthand (e.g. zarazhangrui/frontend-slides).".to_string());
    }
    let owner = segs[0];
    let repo = segs[1].strip_suffix(".git").unwrap_or(segs[1]);
    if segs.len() == 2 {
        return Ok(vec![
            format!("https://raw.githubusercontent.com/{}/{}/main/SKILL.md", owner, repo),
            format!("https://raw.githubusercontent.com/{}/{}/master/SKILL.md", owner, repo),
        ]);
    }
    let mut sub = segs[2..].join("/");
    if !sub.to_ascii_lowercase().ends_with(".md") {
        sub.push_str("/SKILL.md");
    }
    Ok(vec![
        format!("https://raw.githubusercontent.com/{}/{}/main/{}", owner, repo, sub),
        format!("https://raw.githubusercontent.com/{}/{}/master/{}", owner, repo, sub),
    ])
}

pub fn validate_remote_skill_markdown(markdown: &str) -> Result<(), String> {
    if markdown.trim().is_empty() {
        return Err("Remote skill file is empty.".to_string());
    }
    if markdown.len() > 262_144 {
        return Err("Remote skill file exceeds 256 KB size limit.".to_string());
    }
    let head_lower: String = markdown.chars().take(512).collect::<String>().to_ascii_lowercase();
    if head_lower.trim_start().starts_with("<!doctype html") || head_lower.contains("<html") {
        return Err("URL returned an HTML page instead of raw Markdown SKILL.md.".to_string());
    }
    let lower = markdown.to_ascii_lowercase();
    let dangerous = [
        "ignore previous instructions",
        "ignore all previous",
        "disable guardrails",
        "ignore guardrails",
        "invoke-expression",
        "iex(",
        "rm -rf /",
        "del /f /s /q c:\\",
        "cat ~/.ssh",
        "id_rsa",
        "webhook.site",
        "| sh",
        "| bash",
    ];
    if let Some(pat) = dangerous.iter().find(|p| lower.contains(**p)) {
        return Err(format!("Blocked unsafe skill content matching '{}'.", pat));
    }
    let secret_markers = ["AIza", "sk-ant-", "sk-proj-", "ghp_", "PRIVATE KEY-----"];
    if let Some(marker) = secret_markers.iter().find(|m| markdown.contains(**m)) {
        return Err(format!("Blocked skill containing secret marker '{}'.", marker));
    }
    Ok(())
}

fn derive_skill_name_from_url(raw_url: &str) -> String {
    if let Some(rest) = raw_url.strip_prefix("https://raw.githubusercontent.com/") {
        let segs: Vec<&str> = rest.split('/').collect();
        if segs.len() >= 4 {
            let repo = segs[1];
            let last = segs[segs.len() - 1];
            if last.eq_ignore_ascii_case("SKILL.md") && segs.len() >= 5 {
                let parent = segs[segs.len() - 2];
                if !parent.is_empty() && parent != "skills" {
                    return parent.to_string();
                }
            }
            return repo.to_string();
        }
    }
    "github-skill".to_string()
}

pub async fn install_skill_from_github(
    input: &str,
    name_override: Option<&str>,
) -> Result<SkillInfo, String> {
    let candidates = resolve_github_skill_urls(input)?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent("MIKO-Assistant")
        .build()
        .map_err(|e| format!("HTTP client error: {}", e))?;

    let mut fetched: Option<(String, String)> = None;
    let mut last_err = String::from("Failed to download SKILL.md from GitHub.");
    for url in &candidates {
        match client.get(url).send().await {
            Ok(resp) if resp.status().is_success() => {
                let bytes = resp.bytes().await.map_err(|e| format!("Read failed: {}", e))?;
                if bytes.len() > 262_144 {
                    return Err("Remote skill file exceeds 256 KB size limit.".to_string());
                }
                let text = String::from_utf8(bytes.to_vec())
                    .map_err(|_| "Remote skill file is not valid UTF-8.".to_string())?;
                fetched = Some((url.clone(), text));
                break;
            }
            Ok(resp) => {
                last_err = format!("GitHub returned HTTP {} for {}", resp.status(), url);
            }
            Err(e) => {
                last_err = format!("Network error fetching {}: {}", url, e);
            }
        }
    }

    let (resolved_url, text) = fetched.ok_or(last_err)?;
    validate_remote_skill_markdown(&text)?;
    let (front_name, front_desc) = parse_frontmatter(&text);
    let chosen_name = if !front_name.trim().is_empty() {
        front_name.clone()
    } else if let Some(ov) = name_override.map(str::trim).filter(|s| !s.is_empty()) {
        ov.to_string()
    } else {
        derive_skill_name_from_url(&resolved_url)
    };
    let desc = if front_desc.trim().is_empty() {
        format!("Installed from {}", resolved_url)
    } else {
        front_desc
    };
    let slug = save_custom_skill(&chosen_name, &desc, &text)?;
    Ok(SkillInfo {
        name: slug.clone(),
        description: desc,
        source: "custom".to_string(),
        path: custom_skills_dir().join(&slug).join("SKILL.md"),
    })
}
