//! Remember the Jellyfin page containing each STRM. Every hit still needs
//! live path and identity checks. A moved entry falls back to normal paging.
use serde_json::Value;
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
};

#[derive(Default)]
struct Index {
    pages: HashMap<(String, String), usize>,
}
static INDEX: LazyLock<Mutex<Index>> = LazyLock::new(Default::default);

fn key(kind: &str, path: &str) -> (String, String) {
    (
        kind.into(),
        path.rsplit(['/', '\\']).next().unwrap_or("").to_owned(),
    )
}
pub(super) fn remember(kind: &str, page: usize, items: &[Value]) {
    let mut index = INDEX.lock().unwrap_or_else(|e| e.into_inner());
    for path in items
        .iter()
        .filter_map(|i| i["Path"].as_str())
        .filter(|p| p.ends_with(".strm"))
    {
        if index.pages.len() >= 50_000 {
            index.pages.clear()
        }
        index.pages.insert(key(kind, path), page);
    }
}

pub(super) fn order(kind: &str, path: &str, end: usize) -> impl Iterator<Item = usize> {
    let page = INDEX
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .pages
        .get(&key(kind, path))
        .copied()
        .filter(|p| *p < end);
    page.into_iter()
        .chain((0..end).filter(move |n| Some(*n) != page))
}

#[test]
fn page_hints_preserve_the_full_fallback() {
    remember(
        "Movie",
        3,
        &[serde_json::json!({"Path":"/video/index-example.strm"})],
    );
    assert_eq!(
        order("Movie", "other/index-example.strm", 5).collect::<Vec<_>>(),
        [3, 0, 1, 2, 4]
    );
    assert_eq!(
        order("Episode", "index-example.strm", 3).collect::<Vec<_>>(),
        [0, 1, 2]
    );
}
