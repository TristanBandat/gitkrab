//! Splits the output of `git show` into coloured sections and files.

/// Very long lines (minified code, for example) make text widgets crawl.
const MAX_LINE_CHARS: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Plain,
    /// Commit, Parents, Author and Committer, before the message.
    CommitHeader,
    FileHeader,
    HunkHeader,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub style: Style,
    /// Counted in characters, not bytes, because GTK does the same.
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub name: String,
    /// Where its part of the patch starts, in characters.
    pub start: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Patch {
    pub text: String,
    pub sections: Vec<Section>,
    pub files: Vec<File>,
}

#[derive(Clone, Copy)]
enum Place {
    CommitHeader,
    /// The commit's description, before the first file.
    Top,
    FileHeader,
    /// Inside the changes. A merge has one column of +/- signs per parent.
    Hunk {
        columns: usize,
    },
}

pub fn parse(raw: &str) -> Patch {
    let mut patch = Patch { text: String::with_capacity(raw.len()), ..Patch::default() };
    // Uncommitted changes have no commit header.
    let mut place = if raw.starts_with("Commit: ") { Place::CommitHeader } else { Place::Top };
    let mut position = 0;
    for line in raw.split_inclusive('\n') {
        // An empty line separates the header from the message.
        if matches!(place, Place::CommitHeader) && line == "\n" {
            place = Place::Top;
        }
        // Changed lines always start with '+', '-', ' ' or '\', and commit
        // messages are indented, so this can't be mistaken for content.
        if let Some(rest) = line.strip_prefix("diff --") {
            place = Place::FileHeader;
            patch.files.push(File { name: file_name(rest.trim_end()), start: position });
        } else if line.starts_with("@@") && !matches!(place, Place::Top) {
            let columns = line.chars().take_while(|c| *c == '@').count() - 1;
            place = Place::Hunk { columns };
        }

        let style = match place {
            Place::CommitHeader => Style::CommitHeader,
            Place::Top => Style::Plain,
            Place::FileHeader => {
                if let Some(name) = line.strip_prefix("rename to ")
                    && let Some(file) = patch.files.last_mut()
                {
                    file.name = name.trim_end().to_string();
                }
                Style::FileHeader
            }
            Place::Hunk { .. } if line.starts_with("@@") => Style::HunkHeader,
            Place::Hunk { columns } => {
                let signs = || line.chars().take(columns);
                if signs().any(|c| c == '+') {
                    Style::Added
                } else if signs().any(|c| c == '-') {
                    Style::Removed
                } else {
                    Style::Plain
                }
            }
        };

        let length = push_line(&mut patch.text, line);
        match patch.sections.last_mut() {
            Some(last) if last.style == style => last.end += length,
            _ => patch.sections.push(Section { style, start: position, end: position + length }),
        }
        position += length;
    }
    patch
}

/// Appends the line, shortened if necessary, and returns its length.
fn push_line(text: &mut String, line: &str) -> usize {
    let mut length = 0;
    for c in line.chars().take(MAX_LINE_CHARS) {
        // GTK doesn't accept NUL characters in text.
        text.push(if c == '\0' { char::REPLACEMENT_CHARACTER } else { c });
        length += 1;
    }
    if length == MAX_LINE_CHARS && !text.ends_with('\n') {
        const NOTE: &str = " [line shortened]\n";
        text.push_str(NOTE);
        length += NOTE.len();
    }
    length
}

/// `header` is `git a/NAME b/NAME`, or `cc NAME` for a merge.
fn file_name(header: &str) -> String {
    let Some(names) = header.strip_prefix("git ") else {
        return header.split_once(' ').map_or(header, |(_, name)| name).to_string();
    };
    // Names may contain spaces, but both halves are equally long, unless it is
    // a rename. In that case a "rename to" line follows.
    let half = names.len() / 2;
    let name = names.get(half + 1..).unwrap_or(names);
    name.strip_prefix("b/").unwrap_or(name).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styles(patch: &Patch) -> Vec<(Style, String)> {
        let chars: Vec<char> = patch.text.chars().collect();
        patch.sections.iter().map(|s| (s.style, chars[s.start..s.end].iter().collect())).collect()
    }

    #[test]
    fn colours_a_normal_patch() {
        let raw = "Commit: x\n\n    +not a change\n\ndiff --git a/ä b.txt b/ä b.txt\n--- a/ä b.txt\n\
                   +++ b/ä b.txt\n@@ -1,2 +1,2 @@\n same\n--- old\n+++ new\n";
        let patch = parse(raw);
        assert_eq!(patch.text, raw);
        assert_eq!(patch.files[0].name, "ä b.txt");
        let styles = styles(&patch);
        assert_eq!(styles[0], (Style::CommitHeader, "Commit: x\n".into()));
        assert_eq!(styles[1].0, Style::Plain);
        assert_eq!(styles[2].0, Style::FileHeader);
        assert_eq!(styles[3], (Style::HunkHeader, "@@ -1,2 +1,2 @@\n".into()));
        assert_eq!(styles[4], (Style::Plain, " same\n".into()));
        // Content that looks like a file header.
        assert_eq!(styles[5], (Style::Removed, "--- old\n".into()));
        assert_eq!(styles[6], (Style::Added, "+++ new\n".into()));
    }

    #[test]
    fn colours_the_commit_header() {
        let raw = "Commit: x\nParents: y z\nAuthor: A\n\n    Message\n";
        let commit = styles(&parse(raw));
        assert_eq!(commit[0], (Style::CommitHeader, "Commit: x\nParents: y z\nAuthor: A\n".into()));
        assert_eq!(commit[1], (Style::Plain, "\n    Message\n".into()));
        // Uncommitted changes start with the list of files.
        let uncommitted = styles(&parse(" a.txt | 1 +\n\ndiff --git a/a.txt b/a.txt\n"));
        assert_eq!(uncommitted[0].0, Style::Plain);
    }

    #[test]
    fn colours_a_merge() {
        let patch = parse("diff --cc a b.txt\n@@@ -1 -1 +1 @@@\n- x\n +y\n  + z\n");
        assert_eq!(patch.files[0].name, "a b.txt");
        let styles: Vec<Style> = patch.sections.iter().map(|s| s.style).collect();
        use Style::*;
        assert_eq!(styles, [FileHeader, HunkHeader, Removed, Added, Plain]);
    }

    #[test]
    fn renamed_files_use_the_new_name() {
        let patch = parse("diff --git a/old b/newer\nrename from old\nrename to newer\n");
        assert_eq!(patch.files[0].name, "newer");
    }

    #[test]
    fn long_lines_are_shortened() {
        let patch = parse(&format!("{}\nnext\n", "x".repeat(5000)));
        assert!(patch.text.ends_with("x [line shortened]\nnext\n"));
        assert_eq!(patch.sections.last().unwrap().end, patch.text.chars().count());
    }
}
