//! Resume reading, safe tailoring and PDF export. Tailoring only reorders existing blocks and rewrites the summary.
use crate::jd::decode;
use regex::Regex;
use std::{collections::HashSet, path::Path, process::Stdio};

pub fn text_of(html: &str) -> String {
    let body = Regex::new(r"(?is)<(style|script)[^>]*>.*?</(style|script)>").unwrap().replace_all(html, " ");
    let plain = Regex::new(r"(?s)<[^>]+>").unwrap().replace_all(&body, " ");
    decode(&plain).split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn read(path: &str) -> Result<(String, bool), String> {
    let p = Path::new(path);
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    if ext == "pdf" {
        let text = pdf_extract::extract_text(p).map_err(|e| format!("cannot read PDF: {e}"))?;
        return Ok((text, false));
    }
    let raw = std::fs::read_to_string(p).map_err(|e| format!("cannot read resume: {e}"))?;
    Ok((raw, ext == "html" || ext == "htm"))
}

const SUMMARY: &str = r#"(?is)(class="[^"]*summary[^"]*".*?<p[^>]*>)(.*?)(</p>)"#;
const SKILL: &str = r#"(?is)<div class="skill-row">.*?</div>"#;
const LIST: &str = r"(?is)<ul[^>]*>.*?</ul>";
const ITEM: &str = r"(?is)<li[^>]*>.*?</li>";

fn matches(re: &str, s: &str) -> Vec<(usize, usize)> {
    Regex::new(re).unwrap().find_iter(s).map(|m| (m.start(), m.end())).collect()
}

/// The editable parts, numbered, for the model prompt.
pub fn blocks(html: &str) -> serde_json::Value {
    let summary = Regex::new(SUMMARY).unwrap().captures(html).map(|c| text_of(&c[2])).unwrap_or_default();
    let skills: Vec<String> = matches(SKILL, html).iter().map(|&(a, b)| text_of(&html[a..b])).collect();
    let lists: Vec<Vec<String>> = matches(LIST, html)
        .iter()
        .map(|&(a, b)| matches(ITEM, &html[a..b]).iter().map(|&(x, y)| text_of(&html[a..b][x..y])).collect())
        .collect();
    serde_json::json!({"summary": summary, "skills": skills, "lists": lists})
}

/// Reorders the matched pieces in place. An order that is not a full permutation is ignored.
fn reorder(s: &str, spans: &[(usize, usize)], order: &[usize]) -> String {
    let unique: HashSet<_> = order.iter().collect();
    if order.len() != spans.len() || unique.len() != spans.len() || order.iter().any(|&i| i >= spans.len()) {
        return s.to_string();
    }
    let (mut out, mut last) = (String::new(), 0);
    for (&(a, b), &i) in spans.iter().zip(order) {
        out.push_str(&s[last..a]);
        out.push_str(&s[spans[i].0..spans[i].1]);
        last = b;
    }
    out.push_str(&s[last..]);
    out
}

fn indexes(v: &serde_json::Value) -> Vec<usize> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|n| n as usize)).collect()).unwrap_or_default()
}

/// Numbers, and job post terms, that show up in `text` although the resume never had them.
pub fn invented(text: &str, resume: &str, jd: &str) -> Vec<String> {
    let token = Regex::new(r"[A-Za-z0-9][A-Za-z0-9+#.]*").unwrap();
    let set = |s: &str| -> HashSet<String> { token.find_iter(s).map(|m| m.as_str().trim_end_matches('.').to_lowercase()).collect() };
    let (have, asked) = (set(resume), set(jd));
    let mut bad: Vec<String> = token
        .find_iter(text)
        .map(|m| m.as_str().trim_end_matches('.').to_string())
        .filter(|w| {
            let l = w.to_lowercase();
            let number = w.chars().any(|c| c.is_ascii_digit());
            let term = w.chars().skip(1).any(|c| c.is_uppercase() || c == '+' || c == '#' || c == '.');
            !have.contains(&l) && (number || (term && asked.contains(&l)))
        })
        .collect();
    bad.sort();
    bad.dedup();
    bad
}

/// Dashes used as punctuation read as machine written. Date ranges have no spaced em dash and stay.
pub fn undash(s: &str) -> String {
    s.replace(" — ", ", ")
}

/// A capitalised word taken from the job post, such as a tool name, that the bullet did not have.
fn adds_name(new: &str, old: &str, jd: &str) -> bool {
    let words = |s: &str| -> HashSet<String> { s.split(|c: char| !c.is_alphanumeric()).map(str::to_lowercase).collect() };
    let (had, asked) = (words(old), words(jd));
    new.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .skip(1)
        .any(|w| w.starts_with(char::is_uppercase) && !had.contains(&w.to_lowercase()) && asked.contains(&w.to_lowercase()))
}

/// Takes the model's wording only for a plain bullet, and only if no fact moved.
fn rewrite(list: &str, new: &serde_json::Value, jd: &str, count: &mut usize) -> String {
    let numbers = |s: &str| -> Vec<String> {
        let mut n: Vec<String> = Regex::new(r"\d+").unwrap().find_iter(s).map(|m| m.as_str().to_string()).collect();
        n.sort();
        n
    };
    let mut out = list.to_string();
    // Back to front, so earlier positions stay valid.
    for (i, (a, b)) in matches(ITEM, list).into_iter().enumerate().rev() {
        let Some(text) = new[i].as_str().map(|t| undash(t.trim())) else { continue };
        let item = &list[a..b];
        let open = item.find('>').unwrap_or(0) + 1;
        let inner = &item[open..item.len() - "</li>".len()];
        if text.is_empty() || inner.contains('<') {
            continue;
        }
        let old = decode(inner);
        let (before, after) = (old.chars().count(), text.chars().count());
        if text == old.trim() || after * 5 > before * 6 || after * 2 < before || numbers(&text) != numbers(&old) || !invented(&text, &old, jd).is_empty() || adds_name(&text, &old, jd) {
            continue;
        }
        let safe = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        out.replace_range(a + open..b - "</li>".len(), &safe);
        *count += 1;
    }
    out
}

pub fn tailor(html: &str, plan: &serde_json::Value, jd: &str, warnings: &mut Vec<String>) -> String {
    let resume_text = text_of(html);
    let mut out = reorder(html, &matches(SKILL, html), &indexes(&plan["skills_order"]));
    let count = matches(LIST, &out).len();
    let mut reworded = 0;
    for i in 0..count {
        let (a, b) = matches(LIST, &out)[i];
        let list = out[a..b].to_string();
        let worded = rewrite(&list, &plan["rewrites"][i], jd, &mut reworded);
        let new = reorder(&worded, &matches(ITEM, &worded), &indexes(&plan["list_orders"][i]));
        out.replace_range(a..b, &new);
    }
    if reworded > 0 {
        warnings.push(format!("{reworded} resume bullets were reworded for this job. Read the PDF before sending."));
    }
    if let Some(summary) = plan["summary"].as_str().filter(|s| !s.trim().is_empty()) {
        let bad = invented(summary, &resume_text, jd);
        if bad.is_empty() {
            let safe = undash(summary).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            out = Regex::new(SUMMARY).unwrap().replace(&out, |c: &regex::Captures| format!("{}{}{}", &c[1], safe, &c[3])).into_owned();
        } else {
            warnings.push(format!("Kept your original summary: the new one mentioned things your resume does not ({}).", bad.join(", ")));
        }
    }
    out
}

fn chrome() -> Result<String, String> {
    let candidates: &[&str] = if cfg!(target_os = "macos") {
        &["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/Applications/Chromium.app/Contents/MacOS/Chromium", "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"]
    } else if cfg!(windows) {
        &[r"C:\Program Files\Google\Chrome\Application\chrome.exe", r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe", r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"]
    } else {
        &["/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser", "/usr/bin/microsoft-edge"]
    };
    candidates.iter().find(|p| Path::new(p).exists()).map(|p| p.to_string()).ok_or("Install Google Chrome or Edge to create PDFs.".into())
}

pub async fn print_pdf(html_path: &Path, pdf: &Path) -> Result<(), String> {
    let url = reqwest::Url::from_file_path(html_path).map_err(|_| "bad resume path")?;
    let profile = std::env::temp_dir().join("job-apply-chrome");
    let mut child = tokio::process::Command::new(chrome()?)
        .args(["--headless=new", "--disable-gpu", "--no-pdf-header-footer", "--no-first-run"])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(format!("--print-to-pdf={}", pdf.display()))
        .arg(url.as_str())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| e.to_string())?;
    // Headless Chrome can stay open after writing the file, so wait for the file and not only for exit.
    let mut size = 0;
    for _ in 0..120 {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        let now = std::fs::metadata(pdf).map(|m| m.len()).unwrap_or(0);
        let done = child.try_wait().map_err(|e| e.to_string())?.is_some();
        if now > 0 && (done || now == size) {
            return Ok(());
        }
        if done {
            break;
        }
        size = now;
    }
    Err("Chrome did not create the PDF".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    const R: &str = r#"<div class="summary"><p>5 years of React Native.</p></div><ul><li>a</li><li>b</li></ul>"#;
    #[test]
    fn reorders_and_blocks_invented_facts() {
        let mut w = vec![];
        let plan = serde_json::json!({"summary": "9 years of GraphQL.", "list_orders": [[1, 0]]});
        let out = tailor(R, &plan, "GraphQL needed", &mut w);
        assert!(out.contains("<li>b</li><li>a</li>"));
        assert!(out.contains("5 years of React Native."));
        assert_eq!(w.len(), 1);
    }
    #[test]
    fn ignores_bad_order() {
        let plan = serde_json::json!({"list_orders": [[0, 0]]});
        assert_eq!(tailor(R, &plan, "", &mut vec![]), R);
    }

    #[test]
    fn rewrites_only_when_facts_hold() {
        let html = "<ul><li>Cut startup time by 40% with lazy loading</li><li>Wrote tests with Jest for checkout</li><li>Built <b>offline</b> sync</li></ul>";
        let plan = serde_json::json!({"rewrites": [["Lazy loading cut startup time by 40%", "Wrote Jest and Detox tests for checkout", "Made offline sync"]]});
        let mut warnings = vec![];
        let out = tailor(html, &plan, "We need Jest and Detox. TypeScript.", &mut warnings);
        assert!(out.contains("<li>Lazy loading cut startup time by 40%</li>"));
        assert!(out.contains("<li>Wrote tests with Jest for checkout</li>"));
        assert!(out.contains("<b>offline</b>"));
    }
}
