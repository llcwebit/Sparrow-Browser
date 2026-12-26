use aho_corasick::AhoCorasick;

const DEFAULT_BLOCKLIST: &str = r#"
doubleclick.net
googlesyndication.com
googleadservices.com
google-analytics.com
googletagmanager.com
adservice.google.com
connect.facebook.net
pixel.facebook.com
analytics.twitter.com
ads-twitter.com
bat.bing.com
adnxs.com
criteo.com
outbrain.com
taboola.com
scorecardresearch.com
quantserve.com
pubmatic.com
rubiconproject.com
openx.net
casalemedia.com
advertising.com
amazon-adsystem.com
moatads.com
hotjar.com
mixpanel.com
segment.io
sentry.io
bugsnag.com
"#;

pub struct AdBlocker {
    enabled: bool,
    matcher: AhoCorasick,
    blocked_count: u64,
}

impl Default for AdBlocker {
    fn default() -> Self {
        Self::from_rules_str(DEFAULT_BLOCKLIST, true)
    }
}

impl AdBlocker {
    pub fn from_rules_str(raw: &str, enabled: bool) -> Self {
        let mut patterns = Vec::new();
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') {
                continue;
            }
            // Support hosts format ("0.0.0.0 domain.com" or "127.0.0.1 domain.com")
            let domain = if let Some(rest) = trimmed.strip_prefix("0.0.0.0 ") {
                rest.trim()
            } else if let Some(rest) = trimmed.strip_prefix("127.0.0.1 ") {
                rest.trim()
            } else if let Some(rest) = trimmed.strip_prefix("||") {
                rest.trim_end_matches('^').trim()
            } else {
                trimmed
            };
            if !domain.is_empty() {
                patterns.push(domain.to_ascii_lowercase());
            }
        }
        let matcher = AhoCorasick::builder()
            .ascii_case_insensitive(true)
            .build(&patterns)
            .expect("valid AhoCorasick patterns");
        Self {
            enabled,
            matcher,
            blocked_count: 0,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn blocked_count(&self) -> u64 {
        self.blocked_count
    }

    pub fn should_block(&mut self, request_url: &str) -> bool {
        if !self.enabled {
            return false;
        }
        if let Ok(parsed) = url::Url::parse(request_url) {
            if let Some(host) = parsed.host_str() {
                if self.matcher.is_match(host) {
                    self.blocked_count += 1;
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_known_trackers_and_allows_normal_sites() {
        let mut blocker = AdBlocker::default();
        assert!(blocker.should_block("https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js"));
        assert!(blocker.should_block("https://www.google-analytics.com/analytics.js"));
        assert!(!blocker.should_block("https://app.uniswap.org/swap"));
        assert_eq!(blocker.blocked_count(), 2);

        blocker.set_enabled(false);
        assert!(!blocker.should_block("https://doubleclick.net/pixel"));
    }
}
