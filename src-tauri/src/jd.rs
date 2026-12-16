//! Reading a job post. Recipients come only from the post text, never from the model.
use regex::Regex;

pub fn decode(s: &str) -> String {
    let numeric = Regex::new(r"&#(x?)([0-9a-fA-F]+);").unwrap();
    let s = numeric.replace_all(s, |c: &regex::Captures| {
        u32::from_str_radix(&c[2], if &c[1] == "x" { 16 } else { 10 })
            .ok()
            .and_then(char::from_u32)
            .map(String::from)
            .unwrap_or_default()
    });
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&nbsp;", " ").replace("&amp;", "&")
}

pub fn is_link(input: &str) -> bool {
    let t = input.trim();
    t.starts_with("https://") && !t.contains(char::is_whitespace)
}

pub async fn fetch(url: &str) -> Result<String, String> {
    let host = reqwest::Url::parse(url).map_err(|e| e.to_string())?.host_str().unwrap_or("").to_string();
    if !(host == "lnkd.in" || host == "linkedin.com" || host.ends_with(".linkedin.com")) {
        return Err("Only LinkedIn links can be read. Paste the job description text instead.".into());
    }
    let client = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 Chrome/120 Safari/537.36")
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let html = client.get(url).send().await.map_err(|e| e.to_string())?.text().await.map_err(|e| e.to_string())?;
    let meta = Regex::new(r#"<meta property="og:description" content="([^"]*)""#).unwrap();
    meta.captures(&html)
        .map(|c| decode(&c[1]))
        .filter(|t| t.len() > 80)
        .ok_or("LinkedIn did not show this post without login. Open it, copy the text and paste it here.".into())
}

pub fn email(text: &str) -> String {
    let re = Regex::new(r"[A-Za-z0-9_+\-]+(\.[A-Za-z0-9_+\-]+)*@[A-Za-z0-9\-]+(\.[A-Za-z0-9\-]+)+").unwrap();
    re.find(text).map(|m| m.as_str().to_string()).unwrap_or_default()
}

/// Returns digits with country code. Only accepts numbers written like phone numbers, so salaries are not picked up.
pub fn phone(text: &str, country: &str) -> String {
    let re = Regex::new(r"\+?\(?\d(?:[ \-()]{0,2}\d){8,14}").unwrap();
    let cue = Regex::new(r"(?i)(whats\s?app|wa\.me|call|contact|phone|mobile no|mob|📞|📱|☎)[^\n]{0,30}$").unwrap();
    let country = country.trim().trim_start_matches('+');
    let country = if country.is_empty() { "91" } else { country };
    for m in re.find_iter(text) {
        let digits: String = m.as_str().chars().filter(char::is_ascii_digit).collect();
        let prefixed = m.as_str().starts_with('+');
        let indian_mobile = digits.len() == 10 && digits.starts_with(['6', '7', '8', '9']);
        let cued = cue.is_match(&text[..m.start()]);
        if !(prefixed || indian_mobile || cued) || !(10..=15).contains(&digits.len()) {
            continue;
        }
        return if digits.len() == 10 && !prefixed { format!("{country}{digits}") } else { digits };
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_recipients() {
        assert_eq!(email("send to careers@talentdivas.com."), "careers@talentdivas.com");
        assert_eq!(phone("WhatsApp: 98765 43210", "91"), "919876543210");
        assert_eq!(phone("Call +971 50 123 4567", "91"), "971501234567");
        assert_eq!(phone("Salary 1000000 - 2000000, 3-5 years", "91"), "");
    }
}
