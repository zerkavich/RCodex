//! User-defined slash prompt templates loaded from local `.md` files.
//! Priority: `<project>/.codex/prompts` > `CODEX_HOME/prompts` > `{DATA}/prompts`.
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PromptTemplate {
    pub name: String,
    pub title: String,
    pub description: String,
    pub body: String,
    pub path: PathBuf,
    pub is_project: bool,
}

fn same_dir(a: &Path, b: &Path) -> bool {
    let sa = a.to_string_lossy().replace('/', "\\");
    let sb = b.to_string_lossy().replace('/', "\\");
    let sa = sa.trim_end_matches('\\');
    let sb = sb.trim_end_matches('\\');
    if cfg!(windows) {
        sa.eq_ignore_ascii_case(sb)
    } else {
        sa == sb
    }
}

pub(super) fn prompt_dirs(
    project_cwd: &str,
    codex_home: &Path,
    data_dir: &Path,
) -> Vec<(PathBuf, bool)> {
    let mut dirs = Vec::with_capacity(3);
    if !project_cwd.is_empty() {
        dirs.push((Path::new(project_cwd).join(".codex").join("prompts"), true));
    }
    let home_prompts = codex_home.join("prompts");
    dirs.push((home_prompts.clone(), false));
    let data_prompts = data_dir.join("prompts");
    if !same_dir(&home_prompts, &data_prompts) {
        dirs.push((data_prompts, false));
    }
    dirs
}

pub(super) fn preferred_global_dir(codex_home: &Path, data_dir: &Path) -> PathBuf {
    let home_prompts = codex_home.join("prompts");
    if codex_home.is_dir() {
        home_prompts
    } else {
        data_dir.join("prompts")
    }
}

pub(super) fn preferred_open_dir(project_cwd: &str, codex_home: &Path, data_dir: &Path) -> PathBuf {
    if !project_cwd.is_empty() {
        Path::new(project_cwd).join(".codex").join("prompts")
    } else {
        preferred_global_dir(codex_home, data_dir)
    }
}

pub(super) fn ensure_dir(dir: &Path) -> std::io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    Ok(dir.to_path_buf())
}

fn unquote(val: &str) -> &str {
    let t = val.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        &t[1..t.len() - 1]
    } else {
        t
    }
}

fn first_nonempty_line(text: &str) -> String {
    let line = text
        .lines()
        .map(|l| l.trim().trim_start_matches('#').trim())
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let mut out = String::new();
    for ch in line.chars().take(80) {
        out.push(ch);
    }
    out
}

pub(super) fn parse_prompt_markdown(
    stem: &str,
    raw: &str,
    path: PathBuf,
    is_project: bool,
) -> Option<PromptTemplate> {
    let name = stem.trim().to_ascii_lowercase();
    if name.is_empty() || name.contains(['/', '\\']) {
        return None;
    }
    let normalized = raw.strip_prefix('\u{feff}').unwrap_or(raw).replace("\r\n", "\n");
    let mut title = String::new();
    let mut description = String::new();
    let body = if let Some(rest) = normalized.strip_prefix("---\n") {
        if let Some(end) = rest.find("\n---\n").or_else(|| {
            rest.ends_with("\n---")
                .then(|| rest.len().saturating_sub(4))
        }) {
            let fm = &rest[..end];
            for line in fm.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    match k.trim().to_ascii_lowercase().as_str() {
                        "title" => title = unquote(v).to_owned(),
                        "description" => description = unquote(v).to_owned(),
                        _ => {}
                    }
                }
            }
            let after = rest
                .get(end + 5..)
                .unwrap_or("")
                .trim_start_matches('\n')
                .to_owned();
            after
        } else {
            normalized
        }
    } else {
        normalized
    };
    let body = body.trim().to_owned();
    if body.is_empty() {
        return None;
    }
    if title.is_empty() {
        title = name.clone();
    }
    if description.is_empty() {
        description = first_nonempty_line(&body);
    }
    Some(PromptTemplate {
        name,
        title,
        description,
        body,
        path,
        is_project,
    })
}

pub(super) fn load_prompts_from_dirs(dirs: &[(PathBuf, bool)]) -> Vec<PromptTemplate> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (dir, is_project) in dirs {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|e| e.eq_ignore_ascii_case("md"))
            })
            .collect();
        files.sort();
        for path in files {
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
                continue;
            };
            let key = stem.trim().to_ascii_lowercase();
            if key.is_empty() || seen.contains(&key) {
                continue;
            }
            let Ok(raw) = fs::read_to_string(&path) else {
                continue;
            };
            if let Some(tpl) = parse_prompt_markdown(&stem, &raw, path, *is_project) {
                seen.insert(key);
                out.push(tpl);
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

pub(super) fn load_prompts(project_cwd: &str) -> Vec<PromptTemplate> {
    let codex_home = crate::transport::codex_home();
    let data_dir = Path::new(crate::transport::DATA);
    load_prompts_from_dirs(&prompt_dirs(project_cwd, &codex_home, data_dir))
}

pub(super) fn is_builtin_collision(name: &str, builtins: &[(&str, &str, &str)]) -> bool {
    let cmd = format!("/{}", name.trim_start_matches('/').to_ascii_lowercase());
    builtins.iter().any(|(b, _, _)| b.eq_ignore_ascii_case(&cmd))
}

pub(super) fn substitute_arguments(body: &str, args: &str) -> String {
    let trimmed = args.trim();
    if !trimmed.is_empty() && body.contains("$ARGUMENTS") {
        body.replace("$ARGUMENTS", trimmed)
    } else {
        body.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_frontmatter_and_falls_back_to_first_line() {
        let with_fm = "---\ntitle: \"Code Audit\"\ndescription: 'Check safety'\n---\n\nInspect $ARGUMENTS carefully.\n";
        let t = parse_prompt_markdown("Audit", with_fm, PathBuf::from("audit.md"), true).unwrap();
        assert_eq!(t.name, "audit");
        assert_eq!(t.title, "Code Audit");
        assert_eq!(t.description, "Check safety");
        assert_eq!(t.body, "Inspect $ARGUMENTS carefully.");
        assert!(t.is_project);

        let no_fm = "\n# Quick Fix\nDo the thing.\n";
        let t2 = parse_prompt_markdown("quick", no_fm, PathBuf::from("quick.md"), false).unwrap();
        assert_eq!(t2.title, "quick");
        assert_eq!(t2.description, "Quick Fix");
        assert!(!t2.is_project);

        assert!(parse_prompt_markdown("empty", "---\ntitle: X\n---\n   \n", PathBuf::from("e.md"), false).is_none());
    }

    #[test]
    fn project_dir_overrides_global_and_detects_builtin_collision() {
        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path().join("proj");
        let home = tmp.path().join("codex-home");
        let data = tmp.path().join("data");
        fs::create_dir_all(proj.join(".codex/prompts")).unwrap();
        fs::create_dir_all(home.join("prompts")).unwrap();
        fs::create_dir_all(data.join("prompts")).unwrap();

        fs::write(home.join("prompts/check.md"), "global body").unwrap();
        fs::write(proj.join(".codex/prompts/check.md"), "project body").unwrap();
        fs::write(data.join("prompts/extra.md"), "data body").unwrap();
        fs::write(home.join("prompts/fork.md"), "custom fork").unwrap();

        let dirs = prompt_dirs(proj.to_str().unwrap(), &home, &data);
        let list = load_prompts_from_dirs(&dirs);
        assert_eq!(list.len(), 3);
        let check = list.iter().find(|p| p.name == "check").unwrap();
        assert_eq!(check.body, "project body");
        assert!(check.is_project);
        assert!(list.iter().any(|p| p.name == "extra" && !p.is_project));

        let builtins = &[("/fork", "Fork", "git-fork"), ("/compact", "Compact", "minimize-2")];
        assert!(is_builtin_collision("fork", builtins));
        assert!(!is_builtin_collision("check", builtins));
    }

    #[test]
    fn substitutes_arguments_only_when_present_and_nonempty() {
        assert_eq!(
            substitute_arguments("Review $ARGUMENTS now", "src/main.rs"),
            "Review src/main.rs now"
        );
        assert_eq!(
            substitute_arguments("Review $ARGUMENTS now", "   "),
            "Review $ARGUMENTS now"
        );
        assert_eq!(
            substitute_arguments("Static prompt", "ignored args"),
            "Static prompt"
        );
    }
}
