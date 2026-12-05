// SPDX-License-Identifier: GPL-3.0-or-later
//! Einfacher Markdown-Leser für die README-Seite des Installers: Überschriften, Absätze,
//! Aufzählungen, Code, Zitate, Linien und Tabellen (als Zeilen). Bilder und HTML werden
//! ausgelassen, Links zeigen nur ihren Text.

/// Ein Block der README (Arten wie `MdBlock` in `setup.slint`).
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// 1–3 Überschrift, 4 Absatz, 5 Aufzählung, 6 Code, 7 Linie, 8 Zitat
    pub kind: i32,
    pub text: String,
    pub indent: i32,
}

fn block(kind: i32, text: String, indent: i32) -> Block {
    Block { kind, text, indent }
}

/// Entfernt Inline-Auszeichnungen: `**fett**`, `` `code` ``, `[Text](Ziel)`, `![Bild](…)`.
pub fn inline(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(['[', '!']) {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let image = tail.starts_with("![");
        let open = if image { 1 } else { 0 };
        if tail[open..].starts_with('[')
            && let Some(close) = tail[open..].find("](")
            && let Some(end) = tail[open + close..].find(')')
        {
            if !image {
                out.push_str(&tail[open + 1..open + close]);
            }
            rest = &tail[open + close + end + 1..];
            continue;
        }
        out.push_str(&tail[..1]);
        rest = &tail[1..];
    }
    out.push_str(rest);
    out.replace("**", "").replace("__", "").replace('`', "")
}

/// Zerlegt Markdown in Blöcke.
pub fn parse(src: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut para = String::new();
    let mut code: Option<String> = None;
    // Letzter Block ist eine Aufzählung, deren Text in der nächsten Zeile weitergehen kann.
    let mut in_item = false;
    let flush = |para: &mut String, out: &mut Vec<Block>| {
        let text = inline(para.trim());
        if !text.trim().is_empty() {
            out.push(block(4, text.trim().to_string(), 0));
        }
        para.clear();
    };
    for raw in src.lines() {
        let line = raw.trim_end();
        if line.trim_start().starts_with("```") {
            match code.take() {
                Some(c) => out.push(block(6, c.trim_end().to_string(), 0)),
                None => {
                    flush(&mut para, &mut out);
                    code = Some(String::new());
                }
            }
            continue;
        }
        if let Some(c) = code.as_mut() {
            c.push_str(line);
            c.push('\n');
            continue;
        }
        let t = line.trim_start();
        if t.is_empty() {
            flush(&mut para, &mut out);
            in_item = false;
            continue;
        }
        if t.starts_with('<') {
            continue; // HTML
        }
        if let Some(h) = t.strip_prefix('#') {
            flush(&mut para, &mut out);
            let level = 1 + h.chars().take_while(|&c| c == '#').count();
            out.push(block(
                level.min(3) as i32,
                inline(h.trim_start_matches('#').trim()),
                0,
            ));
            continue;
        }
        if t.chars().all(|c| c == '-' || c == '*' || c == '_') && t.len() >= 3 {
            flush(&mut para, &mut out);
            out.push(block(7, String::new(), 0));
            continue;
        }
        if let Some(q) = t.strip_prefix('>') {
            flush(&mut para, &mut out);
            out.push(block(8, inline(q.trim()), 0));
            continue;
        }
        let indent = ((line.len() - t.len()) / 2) as i32;
        let item = t
            .strip_prefix("- ")
            .or_else(|| t.strip_prefix("* "))
            .or_else(|| t.strip_prefix("+ "))
            .or_else(|| {
                let n = t.chars().take_while(char::is_ascii_digit).count();
                (n > 0).then(|| t[n..].strip_prefix(". ")).flatten()
            });
        if let Some(it) = item {
            flush(&mut para, &mut out);
            out.push(block(5, inline(it.trim()), indent));
            in_item = true;
            continue;
        }
        if in_item
            && !t.starts_with('|')
            && let Some(last) = out.last_mut()
        {
            last.text.push(' ');
            last.text.push_str(&inline(t));
            continue;
        }
        if t.starts_with('|') {
            flush(&mut para, &mut out);
            let cells: Vec<&str> = t.trim_matches('|').split('|').map(str::trim).collect();
            if cells
                .iter()
                .all(|c| c.chars().all(|ch| ch == '-' || ch == ':'))
            {
                continue; // Trennzeile
            }
            out.push(block(5, inline(&cells.join("  ·  ")), 0));
            continue;
        }
        if !para.is_empty() {
            para.push(' ');
        }
        para.push_str(t);
    }
    if let Some(c) = code {
        out.push(block(6, c.trim_end().to_string(), 0));
    }
    flush(&mut para, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_headings_lists_code_and_paragraphs() {
        let md = "# Titel\n\nErste Zeile\nzweite **fett** mit [Link](http://x).\n\n## Teil\n- eins\n  - zwei\n1. drei\n\n```\ncode  hier\n```\n---\n> Zitat\n![bild](a.png)\n| A | B |\n|---|---|\n| 1 | 2 |\n";
        let b = parse(md);
        let kinds: Vec<i32> = b.iter().map(|x| x.kind).collect();
        assert_eq!(kinds, vec![1, 4, 2, 5, 5, 5, 6, 7, 8, 5, 5]);
        assert_eq!(b[1].text, "Erste Zeile zweite fett mit Link.");
        assert_eq!(b[4].indent, 1);
        assert_eq!(b[5].text, "drei");
        assert_eq!(b[6].text, "code  hier");
        assert_eq!(b[9].text, "A  ·  B");
    }

    #[test]
    fn list_items_continue_on_the_next_line() {
        let b = parse(
            "- eins
  geht weiter
- zwei

Absatz
",
        );
        let t: Vec<(i32, &str)> = b.iter().map(|x| (x.kind, x.text.as_str())).collect();
        assert_eq!(t, vec![(5, "eins geht weiter"), (5, "zwei"), (4, "Absatz")]);
    }

    #[test]
    fn inline_drops_images_and_keeps_link_text() {
        assert_eq!(inline("a ![x](y.png) b [c](d) `e`!"), "a  b c e!");
    }

    #[test]
    fn project_readme_has_content() {
        let b = parse(include_str!("../../../README.md"));
        assert!(b.iter().any(|x| x.kind == 1));
        assert!(b.len() > 5);
    }
}
