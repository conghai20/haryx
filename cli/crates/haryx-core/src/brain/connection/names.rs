//! Remote titles as vault file names that work on macOS, Linux and Windows, and back.

/// Characters no file name may hold on one of the three systems.
const FORBIDDEN: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|'];
/// Windows refuses these names whatever the extension.
const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];
/// Characters kept of a long title (file systems cap names near 255 bytes).
const MAX_CHARS: usize = 120;
pub const UNTITLED: &str = "Untitled";

/// `a/b: c?` → `a-b- c-`; empty → `Untitled`; `CON` → `CON _`.
pub fn file_stem(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| {
            if FORBIDDEN.contains(&c) || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .take(MAX_CHARS)
        .collect();
    let trimmed = cleaned.trim().trim_end_matches(['.', ' ']).to_owned();
    let stem = if trimmed.is_empty() || trimmed.starts_with('.') {
        format!("{UNTITLED}{trimmed}")
    } else {
        trimmed
    };
    if RESERVED.iter().any(|r| r.eq_ignore_ascii_case(&stem)) {
        format!("{stem} _")
    } else {
        stem
    }
}

/// The title a vault file gives its remote item: the name without the extension.
pub fn title_of(path: &str, ext: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.strip_suffix(ext).unwrap_or(name).to_owned()
}

/// `dir/name` with `/`; `dir` empty gives `name`.
pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

/// The folder part of a vault path (`a/b/c.md` → `a/b`).
pub fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

/// `stem + ext` in `dir`, or `stem (2) + ext`, `stem (3) + ext`… until `taken` says no.
pub fn unique(dir: &str, stem: &str, ext: &str, taken: impl Fn(&str) -> bool) -> String {
    let first = join(dir, &format!("{stem}{ext}"));
    if !taken(&first) {
        return first;
    }
    (2..)
        .map(|n| join(dir, &format!("{stem} ({n}){ext}")))
        .find(|p| !taken(p))
        .unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_become_names_every_system_takes() {
        assert_eq!(file_stem("Plans: Q1/Q2?"), "Plans- Q1-Q2-");
        assert_eq!(file_stem("  "), "Untitled");
        assert_eq!(file_stem("ends with dots..."), "ends with dots");
        assert_eq!(file_stem("con"), "con _");
        assert_eq!(file_stem(".hidden"), "Untitled.hidden");
        assert_eq!(file_stem(&"x".repeat(300)).chars().count(), MAX_CHARS);
    }

    #[test]
    fn paths_split_and_clash() {
        assert_eq!(title_of("notion/A/B c.md", ".md"), "B c");
        assert_eq!(dir_of("notion/A/B.md"), "notion/A");
        assert_eq!(dir_of("B.md"), "");
        let taken = ["n/A.md", "n/A (2).md"];
        assert_eq!(
            unique("n", "A", ".md", |p| taken.contains(&p)),
            "n/A (3).md"
        );
        assert_eq!(unique("n", "B", ".md", |p| taken.contains(&p)), "n/B.md");
    }
}
