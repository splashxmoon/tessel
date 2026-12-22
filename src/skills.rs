//! Skills: folders of instructions the person already has for their agents.
//! Tessel tells its agent which there are and lets it read them, nothing more.
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize, Debug)]
pub struct Skill {
    pub name: String,
    pub about: String,
    pub dir: PathBuf,
}

/// The skills on this computer, with those of the account at `config` first.
pub fn all(config: &str) -> Vec<Skill> {
    let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) else {
        return Vec::new();
    };
    let home = PathBuf::from(home);
    let mut roots = Vec::new();
    if !config.is_empty() {
        roots.push(Path::new(config).join("skills"));
    }
    roots.extend([".claude", ".agents", ".codex"].map(|d| home.join(d).join("skills")));
    within(&roots, &home)
}

fn within(roots: &[PathBuf], home: &Path) -> Vec<Skill> {
    let mut found: Vec<Skill> = Vec::new();
    for e in roots.iter().flat_map(std::fs::read_dir).flatten().flatten() {
        // Often a link to where the skill really is.
        let Ok(dir) = e.path().canonicalize() else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(dir.join("SKILL.md")) else {
            continue;
        };
        let Some((name, about)) = head(&text) else {
            continue;
        };
        if !home.starts_with(&dir) && !found.iter().any(|s| s.name == name) {
            found.push(Skill { name, about, dir });
        }
    }
    found.sort_by_key(|s| s.name.to_lowercase());
    found
}

/// Name and description from the lines between the first two `---`.
fn head(text: &str) -> Option<(String, String)> {
    let mut lines = text.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    let (mut name, mut about, mut in_about) = (String::new(), String::new(), false);
    for l in lines.take_while(|l| l.trim() != "---") {
        if let Some(v) = l.strip_prefix("name:") {
            (name, in_about) = (v.trim().trim_matches(['"', '\'']).into(), false);
        } else if let Some(v) = l.strip_prefix("description:") {
            let v = v.trim();
            in_about = true;
            if !matches!(v, ">" | "|" | ">-" | "|-") {
                about = v.into();
            }
        } else if in_about && l.starts_with(char::is_whitespace) {
            about.push(' ');
            about.push_str(l.trim());
        } else {
            in_about = false;
        }
    }
    let about = about.trim().trim_matches(['"', '\'']).trim();
    (!name.is_empty()).then(|| (name, about.chars().take(240).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_skills_once() {
        let home = std::env::temp_dir().join(format!("tessel-skills-{}", std::process::id()));
        let put = |at: &str, text: &str| {
            let d = home.join(at);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("SKILL.md"), text).unwrap();
        };
        put(
            "a/fits",
            "---\nname: fits\ndescription: \"Press and slip fits\"\n---\nBody",
        );
        put("b/fits", "---\nname: fits\ndescription: another\n---\n");
        put(
            "b/logo",
            "---\nname: logo\ndescription: >\n  Logos\n  on parts\nother: x\n---\n",
        );
        put("b/plain", "no head");
        let l = within(&[home.join("a"), home.join("b"), home.join("none")], &home);
        let told: Vec<_> = l.iter().map(|s| (&*s.name, &*s.about)).collect();
        assert_eq!(
            told,
            [("fits", "Press and slip fits"), ("logo", "Logos on parts")]
        );
        let _ = std::fs::remove_dir_all(&home);
    }
}
