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
    out.replace("<br>", " ")
        .replace("**", "")
        .replace("__", "")
        .replace('`', "")
}

/// Entfernt HTML-Tags und die üblichen Entities aus einer Zeile.
fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .trim()
        .to_string()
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
    // Die vorige Zeile war eine Zitatzeile.
    let mut prev_quote = false;
    for raw in src.lines() {
        let line = raw.trim_end();
        let was_quote = std::mem::take(&mut prev_quote);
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
            // HTML: Tags weg, Text bleibt. Sprunglinks innerhalb der Seite und reine
            // Bild-/Badge-Zeilen tragen hier nichts bei.
            let text = strip_tags(t);
            if text.is_empty() || t.contains("href=\"#") {
                flush(&mut para, &mut out);
                in_item = false;
            } else if t.starts_with("<summary") || t.starts_with("<h") {
                flush(&mut para, &mut out);
                out.push(block(3, inline(&text), 0));
            } else {
                flush(&mut para, &mut out);
                para.push_str(&text);
            }
            continue;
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
            // Folgezeilen eines Zitats gehören zum selben Block.
            match out.last_mut() {
                Some(last) if last.kind == 8 && was_quote => {
                    last.text.push(' ');
                    last.text.push_str(&inline(q.trim()));
                }
                _ => out.push(block(8, inline(q.trim()), 0)),
            }
            prev_quote = true;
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
        assert!(b.iter().any(|x| x.kind == 2));
        assert!(b.len() > 5);
        // Text aus HTML-Tabellen bleibt erhalten, Sprunglinks und Tags nicht.
        assert!(
            b.iter()
                .any(|x| x.kind == 3 && x.text == "Discover new themes")
        );
        assert!(
            b.iter()
                .all(|x| !x.text.contains("<b>") && !x.text.contains("<img"))
        );
    }

    #[test]
    fn html_lines_keep_text_and_drop_tags() {
        let b = parse(
            "<p align=\"center\">
  <a href=\"#a\">Sprung</a> &nbsp;·&nbsp;
  <img alt=\"x\" src=\"y.png\">
</p>
<b>Fett.</b> Rest
geht weiter
<details>
<summary><b>Mehr</b></summary>
",
        );
        let t: Vec<(i32, &str)> = b.iter().map(|x| (x.kind, x.text.as_str())).collect();
        assert_eq!(t, vec![(4, "Fett. Rest geht weiter"), (3, "Mehr")]);
    }

    #[test]
    fn quote_lines_join_and_br_becomes_space() {
        let b = parse("> eins\n> zwei\n\n> drei\n\nA<br>\nB\n");
        let t: Vec<(i32, &str)> = b.iter().map(|x| (x.kind, x.text.as_str())).collect();
        assert_eq!(t, vec![(8, "eins zwei"), (8, "drei"), (4, "A  B")]);
    }
}
