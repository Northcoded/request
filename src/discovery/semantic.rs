//! Optional compact plot signatures. No viewer data or prompts leave Request.
use super::{env, providers};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

static OFFLINE: AtomicBool = AtomicBool::new(false);
pub fn model() -> String {
    if env("OLLAMA_URL").trim().is_empty() {
        return String::new();
    }
    env("OLLAMA_EMBED_MODEL").trim().to_owned()
}
pub fn status() -> &'static str {
    if model().is_empty() {
        "disabled"
    } else if OFFLINE.load(Ordering::Relaxed) {
        "offline"
    } else {
        "enabled"
    }
}

// Binary quantization keeps 768-dimensional embeddings under 200 bytes on the wire.
fn signature(row: &Value) -> Option<String> {
    let values = row.as_array()?;
    if !(64..=8192).contains(&values.len()) {
        return None;
    }
    let mut out = Vec::new();
    let mut nonzero = false;
    for chunk in values[..values.len().min(1024)].chunks(4) {
        let mut bits = 0;
        for v in chunk {
            let n = v.as_f64()?;
            nonzero |= n != 0.;
            bits = (bits << 1) | u8::from(n > 0.);
        }
        out.push(char::from_digit(bits.into(), 16)?);
    }
    nonzero.then(|| out.into_iter().collect())
}
async fn batch(db: &SqlitePool, model: &str) -> Option<usize> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT m.id,m.card FROM media m
      LEFT JOIN plot_vectors v ON v.id=m.id AND v.model=?
      WHERE v.id IS NULL AND m.id GLOB 'tmdb:movie:*' AND m.gone>unixepoch()
      AND json_type(m.card,'$.poster')='text' AND (length(json_extract(m.card,'$.overview'))>15 OR json_array_length(m.card,'$.keywords')>0)
      ORDER BY m.detailed DESC,m.gone DESC,m.id LIMIT 16",
    )
    .bind(model)
    .fetch_all(db)
    .await
    .ok()?;
    if rows.is_empty() {
        return Some(0);
    }
    let mut input = vec![];
    for (_, raw) in &rows {
        let card: Value = serde_json::from_str(raw).ok()?;
        let topics = crate::titles::list(&card["keywords"])
            .filter_map(|k| k["name"].as_str())
            .take(20)
            .collect::<Vec<_>>()
            .join(", ");
        let plot = card["overview"].as_str().unwrap_or("");
        input.push(
            format!("{topics}\n{plot}")
                .chars()
                .take(1800)
                .collect::<String>(),
        );
    }
    let url = providers::endpoint("OLLAMA", "", "/api/embed").ok()?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(45))
        .build()
        .ok()?;
    let reply = providers::read(client.post(url).json(&json!({"model":model,"input":input})))
        .await
        .ok()?;
    let embeddings = reply["embeddings"].as_array()?;
    if embeddings.len() != rows.len() {
        return None;
    }
    let mut tx = db.begin().await.ok()?;
    for ((id, card), vector) in rows.iter().zip(embeddings) {
        let code = signature(vector)?;
        sqlx::query("INSERT OR REPLACE INTO plot_vectors(id,model,code) SELECT id,?,? FROM media WHERE id=? AND card=?")
        .bind(model).bind(code).bind(id).bind(card).execute(&mut *tx).await.ok()?;
    }
    tx.commit().await.ok()?;
    Some(rows.len())
}
pub async fn pass() -> u64 {
    let model = model();
    if model.is_empty() {
        return 3600;
    }
    let Some(db) = crate::local::DB.get() else {
        return 30;
    };
    let n = batch(db, &model).await;
    OFFLINE.store(n.is_none(), Ordering::Relaxed);
    match n {
        Some(0) => 180,
        Some(_) => 5,
        None => 120,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packs_and_checks_vectors() {
        assert_eq!(signature(&json!(vec![1.; 768])), Some("f".repeat(192)));
        assert_eq!(signature(&json!(vec![0.; 768])), None);
        assert_eq!(signature(&json!([1, "bad"])), None);
    }
}
