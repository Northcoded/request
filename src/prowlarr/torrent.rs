//! Info hashes from magnets and untrusted .torrent files. Reads only, never downloads media.
const DEPTH: usize = 48;
const MAX_FILES: usize = 20_000;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Torrent {
    pub(crate) hash: String,
    pub(crate) files: Vec<(String, u64)>,
    pub(crate) trackers: Vec<String>,
}

#[derive(Debug)]
enum Item<'a> {
    Number(i64),
    Text(&'a [u8]),
    List(Vec<Item<'a>>),
    Map(Vec<(&'a [u8], Item<'a>)>),
}

impl<'a> Item<'a> {
    fn get(&self, key: &str) -> Option<&Item<'a>> {
        match self {
            Item::Map(rows) => rows
                .iter()
                .find(|(k, _)| *k == key.as_bytes())
                .map(|r| &r.1),
            _ => None,
        }
    }
    fn text(&self) -> Option<String> {
        match self {
            Item::Text(raw) => Some(String::from_utf8_lossy(raw).into_owned()),
            _ => None,
        }
    }
    fn size(&self) -> Option<u64> {
        match self {
            Item::Number(n) => u64::try_from(*n).ok(),
            _ => None,
        }
    }
    fn list(&self) -> Option<&[Item<'a>]> {
        match self {
            Item::List(rows) => Some(rows),
            _ => None,
        }
    }
}

struct Reader<'a> {
    raw: &'a [u8],
    at: usize,
    info: Option<(usize, usize)>,
    items: usize,
}

impl<'a> Reader<'a> {
    fn until(&mut self, end: u8) -> Option<&'a str> {
        let rest = self.raw.get(self.at..)?;
        let len = rest.iter().take(21).position(|b| *b == end)?;
        self.at += len + 1;
        std::str::from_utf8(&rest[..len]).ok()
    }
    fn text(&mut self) -> Option<&'a [u8]> {
        if !self.raw.get(self.at)?.is_ascii_digit() {
            return None;
        }
        let len: usize = self.until(b':')?.parse().ok()?;
        let end = self.at.checked_add(len)?;
        let found = self.raw.get(self.at..end)?;
        self.at = end;
        Some(found)
    }
    fn item(&mut self, depth: usize) -> Option<Item<'a>> {
        self.items += 1;
        if depth > DEPTH || self.items > 400_000 {
            return None;
        }
        match *self.raw.get(self.at)? {
            b'i' => {
                self.at += 1;
                self.until(b'e')?.parse().ok().map(Item::Number)
            }
            b'l' => {
                self.at += 1;
                let mut rows = Vec::new();
                while *self.raw.get(self.at)? != b'e' {
                    rows.push(self.item(depth + 1)?);
                }
                self.at += 1;
                Some(Item::List(rows))
            }
            b'd' => {
                self.at += 1;
                let mut rows: Vec<(&[u8], Item)> = Vec::new();
                while *self.raw.get(self.at)? != b'e' {
                    let key = self.text()?;
                    let start = self.at;
                    let value = self.item(depth + 1)?;
                    if depth == 0 && key == b"info" {
                        // Two info dictionaries would let a file show one hash and hide another.
                        if self.info.is_some() {
                            return None;
                        }
                        self.info = Some((start, self.at));
                    }
                    rows.push((key, value));
                }
                self.at += 1;
                Some(Item::Map(rows))
            }
            _ => self.text().map(Item::Text),
        }
    }
}

fn hex(raw: &[u8]) -> String {
    raw.iter().map(|b| format!("{b:02x}")).collect()
}

/// The info hash is the SHA-1 of the exact `info` bytes, so hash the original span.
pub(crate) fn parse(raw: &[u8]) -> Option<Torrent> {
    if raw.first() != Some(&b'd') {
        return None;
    }
    let mut reader = Reader {
        raw,
        at: 0,
        info: None,
        items: 0,
    };
    let root = reader.item(0)?;
    let (start, end) = reader.info?;
    let info = root.get("info")?;
    // Torrents without v1 pieces have no 40-character hash that TorBox can look up.
    info.get("pieces")?;
    let name = info
        .get("name.utf-8")
        .or_else(|| info.get("name"))?
        .text()?;
    let mut files = Vec::new();
    if let Some(rows) = info.get("files") {
        for row in rows.list()?.iter().take(MAX_FILES) {
            let path = row.get("path.utf-8").or_else(|| row.get("path"))?.list()?;
            let parts: Option<Vec<_>> = path.iter().map(Item::text).collect();
            files.push((
                format!("{name}/{}", parts?.join("/")),
                row.get("length")?.size()?,
            ));
        }
    } else {
        files.push((name, info.get("length")?.size()?));
    }
    let digest = ring::digest::digest(
        &ring::digest::SHA1_FOR_LEGACY_USE_ONLY,
        raw.get(start..end)?,
    );
    let mut trackers: Vec<String> = root
        .get("announce")
        .and_then(Item::text)
        .into_iter()
        .collect();
    for tier in root
        .get("announce-list")
        .and_then(Item::list)
        .unwrap_or(&[])
    {
        trackers.extend(tier.list().unwrap_or(&[]).iter().filter_map(Item::text));
    }
    Some(Torrent {
        hash: hex(digest.as_ref()),
        files,
        trackers: public(trackers),
    })
}

/// Tracker addresses that are safe to pass on. One with a query or a long path can hold a personal
/// key, so it stays here.
fn public(found: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for raw in found {
        let Ok(url) = reqwest::Url::parse(raw.trim()) else {
            continue;
        };
        let fine = matches!(url.scheme(), "udp" | "http" | "https" | "ws" | "wss")
            && url.host_str().is_some_and(|h| h.contains('.'))
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.path().len() <= 20
            && raw.len() <= 120
            && !raw.contains(['\n', '\r']);
        if fine && kept.len() < 12 && !kept.contains(&raw) {
            kept.push(raw);
        }
    }
    kept
}
pub(crate) fn trackers(raw: &str) -> Vec<String> {
    if magnet(raw).is_none() {
        return vec![];
    }
    reqwest::Url::parse(raw).map_or(vec![], |url| {
        public(
            url.query_pairs()
                .filter(|(k, _)| k == "tr" || k.starts_with("tr."))
                .map(|(_, v)| v.into_owned()),
        )
    })
}

/// Accepts 40 hexadecimal characters or the older 32-character base32 form.
pub(crate) fn info_hash(raw: &str) -> Option<String> {
    if raw.len() == 40 && raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(raw.to_ascii_lowercase());
    }
    if raw.len() != 32 {
        return None;
    }
    let (mut out, mut bits, mut held) = (Vec::with_capacity(20), 0u32, 0u32);
    for b in raw.bytes() {
        let n = match b.to_ascii_uppercase() {
            c @ b'A'..=b'Z' => c - b'A',
            c @ b'2'..=b'7' => c - b'2' + 26,
            _ => return None,
        };
        held = (held << 5) | u32::from(n);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
            held &= (1 << bits) - 1;
        }
    }
    Some(hex(&out))
}

pub(crate) fn magnet(raw: &str) -> Option<String> {
    if !raw.get(..8)?.eq_ignore_ascii_case("magnet:?") {
        return None;
    }
    let url = reqwest::Url::parse(raw).ok()?;
    url.query_pairs()
        .filter(|(k, _)| k == "xt" || k.starts_with("xt."))
        .find_map(|(_, v)| info_hash(v.strip_prefix("urn:btih:")?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const INFO: &str = "d6:lengthi700e4:name8:Film.mkv12:piece lengthi16384e6:pieces0:e";

    #[test]
    fn hashes_the_exact_info_bytes() {
        let raw = format!("d8:announce9:udp://x:14:info{INFO}e");
        let found = parse(raw.as_bytes()).unwrap();
        // python3: hashlib.sha1(INFO).hexdigest()
        assert_eq!(found.hash, "f2e15b9f95c9c028f95c3cbda5a590a4240bbc5b");
        assert_eq!(found.files, [("Film.mkv".into(), 700)]);
    }
    #[test]
    fn passes_on_only_public_trackers() {
        let raw = format!(
            "d8:announce22:udp://a.example:80/ann13:announce-listll34:https://b.example/announce?key=ab1el26:udp://c.example:1/announceee4:info{INFO}e"
        );
        assert_eq!(
            parse(raw.as_bytes()).unwrap().trackers,
            ["udp://a.example:80/ann", "udp://c.example:1/announce"]
        );
        let hex = "c9e15763f722f23e98a29decdfae341b98d53056";
        let link = format!(
            "magnet:?xt=urn:btih:{hex}&tr=udp%3A%2F%2Fa.example%3A80&tr=https%3A%2F%2Ft.example%2F0123456789abcdef0123456789abcdef%2Fannounce&tr=udp%3A%2F%2Fa.example%3A80&tr=file%3A%2F%2F%2Fetc"
        );
        assert_eq!(trackers(&link), ["udp://a.example:80"]);
        assert!(trackers("https://a.example/?tr=udp://b.example").is_empty());
    }
    #[test]
    fn lists_folder_files() {
        let raw = b"d4:infod5:filesld6:lengthi5e4:pathl3:sub5:a.exeeee4:name4:Film6:pieces0:ee";
        assert_eq!(parse(raw).unwrap().files, [("Film/sub/a.exe".into(), 5)]);
    }
    #[test]
    fn hostile_files_are_refused() {
        let twice = format!("d4:info{INFO}4:info{INFO}e");
        for raw in [
            b"".as_slice(),
            b"<html>",
            b"d4:info",
            b"d4:info99999999999999999999:e",
            b"d4:infod4:name3:abc9:meta versioni2eee",
            twice.as_bytes(),
            "l".repeat(100_000).as_bytes(),
            format!("d1:a{}", "l".repeat(100_000)).as_bytes(),
        ] {
            assert!(parse(raw).is_none());
        }
    }
    #[test]
    fn reads_both_magnet_forms() {
        let hex = "c9e15763f722f23e98a29decdfae341b98d53056";
        assert_eq!(
            magnet(&format!("magnet:?dn=x&xt=urn:btih:{hex}")),
            Some(hex.into())
        );
        assert_eq!(
            magnet("magnet:?xt=urn:btih:ZHQVOY7XELZD5GFCTXWN7LRUDOMNKMCW"),
            Some(hex.into())
        );
        for bad in ["https://x/?xt=urn:btih:aa", "magnet:?xt=urn:btih:zz", "é"] {
            assert!(magnet(bad).is_none());
        }
    }
}
