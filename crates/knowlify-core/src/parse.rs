//! Finding `#tags` and `[[links]]` in Markdown.

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};
use unicode_normalization::char::is_combining_mark;

use crate::path::NoteKind;

fn options() -> Options {
    Options::ENABLE_WIKILINKS
        | Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
}

/// The notes a note names in `[[links]]`, in order of appearance, each once: `Plan` for
/// `[[Plan#Goals|the plan]]`. Links in code do not count.
pub fn links(markdown: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for event in Parser::new_ext(markdown, options()) {
        // `![[…]]` shows a picture or another file, so it only counts if it names a note.
        let (link_type, dest_url, embed) = match event {
            Event::Start(Tag::Link {
                link_type,
                dest_url,
                ..
            }) => (link_type, dest_url, false),
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                ..
            }) => (link_type, dest_url, true),
            _ => continue,
        };
        let LinkType::WikiLink { has_pothole } = link_type else {
            continue;
        };
        // Tables need `[[Plan\|the plan]]`.
        let name = match dest_url.strip_suffix('\\') {
            Some(name) if has_pothole => name,
            _ => &dest_url,
        };
        let name = name.split('#').next().unwrap_or_default().trim();
        let file = name.rsplit('/').next().unwrap_or_default();
        if embed && file.contains('.') && NoteKind::of(name).is_none() {
            continue;
        }
        if !name.is_empty() && !found.iter().any(|f| f == name) {
            found.push(name.to_owned());
        }
    }
    found
}

/// The tags of a note without `#`, in order of appearance, each spelling once.
/// `#` inside code, links, headings' own marks or words does not count.
pub fn tags(markdown: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut skip = 0_u32;
    for (event, range) in Parser::new_ext(markdown, options()).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(_) | Tag::MetadataBlock(_)) => skip += 1,
            Event::End(TagEnd::CodeBlock | TagEnd::MetadataBlock(_)) => skip -= 1,
            Event::Text(_) if skip == 0 => {
                // Read from the source, not the event: `#a_b` arrives in several pieces, and
                // `\#a` is only visible as escaped in the source.
                for (at, _) in markdown[range.clone()].match_indices('#') {
                    if let Some(tag) = tag_at(markdown, range.start + at) {
                        if !found.iter().any(|f| f == tag) {
                            found.push(tag.to_owned());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    found
}

/// The tag whose `#` stands at byte `at` of `source`.
fn tag_at(source: &str, at: usize) -> Option<&str> {
    let before = source[..at].chars().next_back();
    if before.is_some_and(|c| !c.is_whitespace() && !matches!(c, '(' | '>')) {
        return None;
    }
    let rest = &source[at + 1..];
    let end = rest
        .find(|c: char| {
            !(c.is_alphanumeric() || matches!(c, '_' | '-' | '/') || is_combining_mark(c))
        })
        .unwrap_or(rest.len());
    let tag = rest[..end].trim_end_matches('/');
    let real = !tag.starts_with('/') && tag.chars().any(char::is_alphabetic);
    real.then_some(tag)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_name_notes() {
        let text =
            "[[Plan]] [[Games/Idea#Goals|the idea]] ![[Plan]] `[[code]]` [web](x.md) [[#here]]";
        assert_eq!(links(text), ["Plan", "Games/Idea"]);
        let table = "| a | b |\n|---|---|\n| [[Plan\\|the plan]] | ![[pic.png]] |\n";
        assert_eq!(links(table), ["Plan"]);
    }

    #[test]
    fn tags_in_text_lists_and_headings() {
        assert_eq!(
            tags("#start and (#Büro/Plan)\n\n- #foo_bar, #a-b.\n\n# Heading #tag\n\n> #quote\n"),
            ["start", "Büro/Plan", "foo_bar", "a-b", "tag", "quote"]
        );
        assert_eq!(tags("#Bu\u{308}ro"), ["Bu\u{308}ro"]);
        assert_eq!(tags("- [ ] task #todo #todo"), ["todo"]);
        assert_eq!(tags("#heading"), ["heading"]);
        assert_eq!(tags("#a/"), ["a"]);
    }

    #[test]
    fn things_that_are_no_tags() {
        for text in [
            "`#code`",
            "```\n#code\n```",
            "text\n\n    #code\n",
            "# Heading",
            "# Heading #",
            "\\#no",
            "a \\#no",
            "word#no",
            "https://x.y/#frag",
            "[[Note#Part]] [[#Part]]",
            "[text](page.html#part)",
            "#1 #2026 #",
            "---\ntitle: #no\n---\n",
        ] {
            assert_eq!(tags(text), Vec::<String>::new(), "{text}");
        }
    }
}
