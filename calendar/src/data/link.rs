//! The link of an event: to a page, a video call, a document. Only what a
//! browser opens counts, so nothing that came with an event from elsewhere
//! can start another program.

use url::{Host, Url};

/// The whole address of what was typed, `https://` added where it was left
/// out. None if it is not a link.
pub fn read(text: &str) -> Option<String> {
    let text = text.trim();
    let whole = text.contains("://");
    let url = match whole {
        true => Url::parse(text),
        false => Url::parse(&format!("https://{text}")),
    };
    let url = url.ok()?;
    let named = match url.host()? {
        // A name without a dot is a word, unless the address is written out:
        // things at home are called that.
        Host::Domain(name) => {
            let parts: Vec<_> = name.trim_end_matches('.').split('.').collect();
            (whole || parts.len() > 1) && parts.iter().all(|part| !part.is_empty())
        }
        // "12.30" would be read as one too.
        Host::Ipv4(ip) => text.contains(&ip.to_string()),
        Host::Ipv6(_) => true,
    };
    // Someone before an "@" is a mail address, or a trick.
    let plain = url.username().is_empty() && url.password().is_none();
    (named && plain && ["http", "https"].contains(&url.scheme())).then(|| url.into())
}

/// The address as it is shown, without what every one of them has.
pub fn shown(address: &str) -> &str {
    let address = address.strip_prefix("https://").unwrap_or(address);
    address.strip_suffix('/').unwrap_or(address)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_a_browser_opens_is_a_link() {
        for (text, link) in [
            ("example.com", Some("https://example.com/")),
            (
                " https://meet.example.com/a-b?pwd=1#x ",
                Some("https://meet.example.com/a-b?pwd=1#x"),
            ),
            ("HTTP://Example.com/A", Some("http://example.com/A")),
            ("example.com:8080/a", Some("https://example.com:8080/a")),
            ("http://nas/cal", Some("http://nas/cal")),
            ("192.168.0.10", Some("https://192.168.0.10/")),
            ("пример.рф", Some("https://xn--e1afmkfd.xn--p1ai/")),
            ("", None),
            ("https://", None),
            ("созвон", None),
            ("созвон в зуме", None),
            ("два слова.рф", None),
            ("12.30", None),
            ("a..b", None),
            (".com", None),
            ("someone@example.com", None),
            ("mailto:someone@example.com", None),
            ("https://bank.com@example.com", None),
            ("tel:+70000000000", None),
            ("javascript:alert(1)", None),
            ("file:///etc/passwd", None),
            ("ftp://example.com", None),
        ] {
            assert_eq!(read(text).as_deref(), link, "{text:?}");
        }
    }

    #[test]
    fn what_was_read_reads_the_same_again() {
        for text in ["example.com", "пример.рф/путь?в=1", "http://nas"] {
            let once = read(text).unwrap();
            assert_eq!(read(&once), Some(once));
        }
    }

    #[test]
    fn shown_short() {
        assert_eq!(shown("https://example.com/"), "example.com");
        assert_eq!(shown("http://example.com/a"), "http://example.com/a");
    }
}
