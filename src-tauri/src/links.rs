//! A PDF keeps link addresses apart from its text. This reads them with the words they sit on,
//! and puts them back into the converted resume.
use pdf_extract::{output_doc, Dictionary, Document, MediaBox, Object, OutputDev, OutputError, Transform};
use regex::Regex;

pub struct Link {
    pub label: String,
    pub url: String,
}

/// Every character with the position of its starting point, page by page.
#[derive(Default)]
struct Chars(Vec<Vec<(f64, f64, String)>>);

impl OutputDev for Chars {
    fn begin_page(&mut self, _: u32, _: &MediaBox, _: Option<(f64, f64, f64, f64)>) -> Result<(), OutputError> {
        self.0.push(vec![]);
        Ok(())
    }
    fn output_character(&mut self, trm: &Transform, _: f64, _: f64, _: f64, c: &str) -> Result<(), OutputError> {
        if let Some(page) = self.0.last_mut() {
            page.push((trm.m31, trm.m32, c.to_string()));
        }
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> { Ok(()) }
    fn begin_word(&mut self) -> Result<(), OutputError> { Ok(()) }
    fn end_word(&mut self) -> Result<(), OutputError> { Ok(()) }
    fn end_line(&mut self) -> Result<(), OutputError> { Ok(()) }
}

fn follow<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    doc.dereference(o).map(|(_, o)| o).unwrap_or(o)
}
fn key<'a>(doc: &'a Document, d: &'a Dictionary, name: &[u8]) -> Option<&'a Object> {
    d.get(name).ok().map(|o| follow(doc, o))
}

/// Link address and rectangle (left, bottom, right, top), top of the page first.
fn annotations(doc: &Document, page: &Dictionary) -> Vec<(String, [f64; 4])> {
    let mut found = vec![];
    for a in key(doc, page, b"Annots").and_then(|o| o.as_array().ok()).into_iter().flatten() {
        let Ok(a) = follow(doc, a).as_dict() else { continue };
        let Some(action) = key(doc, a, b"A").and_then(|o| o.as_dict().ok()) else { continue };
        let Some(uri) = key(doc, action, b"URI").and_then(|o| o.as_str().ok()) else { continue };
        let url = String::from_utf8_lossy(uri).into_owned();
        if !["http://", "https://", "mailto:", "tel:"].iter().any(|p| url.to_lowercase().starts_with(p)) {
            continue;
        }
        let n: Vec<f64> = key(doc, a, b"Rect")
            .and_then(|o| o.as_array().ok())
            .into_iter()
            .flatten()
            .filter_map(|v| match follow(doc, v) {
                Object::Integer(i) => Some(*i as f64),
                Object::Real(r) => Some(*r as f64),
                _ => None,
            })
            .collect();
        if n.len() == 4 {
            found.push((url, [n[0].min(n[2]), n[1].min(n[3]), n[0].max(n[2]), n[1].max(n[3])]));
        }
    }
    found.sort_by(|a, b| b.1[3].total_cmp(&a.1[3]).then(a.1[0].total_cmp(&b.1[0])));
    found
}

pub fn from_pdf(path: &str) -> Result<Vec<Link>, String> {
    let doc = Document::load(path).map_err(|e| format!("cannot read PDF links: {e}"))?;
    let mut chars = Chars::default();
    output_doc(&doc, &mut chars).map_err(|e| format!("cannot read PDF links: {e}"))?;
    let mut links: Vec<Link> = vec![];
    for (page, id) in doc.get_pages().values().enumerate() {
        let Ok(dict) = doc.get_dictionary(*id) else { continue };
        for (url, [left, bottom, right, top]) in annotations(&doc, dict) {
            let label: String = chars.0.get(page).into_iter().flatten()
                .filter(|(x, y, _)| *x >= left - 1.0 && *x < right - 0.5 && *y >= bottom - 1.0 && *y <= top)
                .map(|(_, _, c)| c.as_str())
                .collect();
            // A link that wraps onto a second line arrives twice.
            match links.last_mut() {
                Some(last) if last.url == url => last.label.push_str(&label),
                _ => links.push(Link { label, url }),
            }
        }
    }
    Ok(links)
}

/// Finds the label in the page text, not inside a tag or an existing link.
fn locate(html: &str, label: &str, from: usize) -> Option<(usize, usize)> {
    let escaped: Vec<String> = label
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            c => regex::escape(&c.to_string()),
        })
        .collect();
    if escaped.is_empty() {
        return None;
    }
    let re = Regex::new(&format!("(?i){}", escaped.join(r"\s*"))).ok()?;
    let found = re.find_iter(&html[from..]).map(|m| (from + m.start(), from + m.end())).find(|&(a, _)| {
        let before = &html[..a];
        let in_tag = before.rfind('<') > before.rfind('>');
        let in_link = before.rfind("<a ") > before.rfind("</a>");
        !in_tag && !in_link
    });
    found
}

/// Returns the labels that could not be placed.
pub fn apply(html: &mut String, links: &[Link]) -> Vec<String> {
    let body = html.find("<body").unwrap_or(0);
    let mut cursor = body;
    let mut missing = vec![];
    for link in links {
        // Icons such as the arrow after "Play Store" do not always survive conversion.
        let short = link.label.trim_end_matches(|c: char| !c.is_alphanumeric());
        let place = [link.label.as_str(), short].iter().find_map(|l| locate(html, l, cursor).or_else(|| locate(html, l, body)));
        match place {
            Some((a, b)) => {
                let href = link.url.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;");
                let new = format!("<a href=\"{href}\">{}</a>", &html[a..b]);
                cursor = a + new.len();
                html.replace_range(a..b, &new);
            }
            None => missing.push(if link.label.trim().is_empty() { link.url.clone() } else { link.label.clone() }),
        }
    }
    missing
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_links_in_order() {
        let mut html = String::from("<head><title>Store</title></head><body><p>A · Play Store</p><p>B · Play Store</p> me@x.io</body>");
        let link = |label: &str, url: &str| Link { label: label.into(), url: url.into() };
        let missing = apply(&mut html, &[
            link("me@x.io", "mailto:me@x.io"),
            link("PlayStore ↗", "https://one.test/?a=1&b=2"),
            link("Play Store ↗", "https://two.test"),
            link("Nowhere", "https://three.test"),
        ]);
        assert!(html.contains("A · <a href=\"https://one.test/?a=1&amp;b=2\">Play Store</a>"));
        assert!(html.contains("B · <a href=\"https://two.test\">Play Store</a>"));
        assert!(html.contains("<a href=\"mailto:me@x.io\">me@x.io</a>"));
        assert!(html.contains("<title>Store</title>"));
        assert_eq!(missing, ["Nowhere"]);
    }
}
