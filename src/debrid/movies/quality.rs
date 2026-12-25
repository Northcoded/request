//! Which picture quality to look for first: what the household usually wants, or what someone chose
//! for one title.
use super::*;

const SETTING: &str = "usual_quality";

/// Choosing nothing is fine. Anything else must be one of the choices.
pub(super) fn read(raw: Option<&str>) -> Result<Option<Quality>, StatusCode> {
    raw.map(|label| Quality::parse(label).ok_or(StatusCode::BAD_REQUEST))
        .transpose()
}
/// Empty until someone chooses in Settings. Then 1080p goes first, as it always did.
pub(super) async fn usual(db: &SqlitePool) -> Option<Quality> {
    let label: Option<String> = sqlx::query_scalar("SELECT value FROM app_metadata WHERE key=?")
        .bind(SETTING)
        .fetch_optional(db)
        .await
        .ok()
        .flatten();
    label.as_deref().and_then(Quality::parse)
}

/// What to look for first: what someone chose, or else the quality the copy in Jellyfin has, or else
/// what the household usually wants.
pub(super) async fn wanted(
    db: &SqlitePool,
    chosen: Option<Quality>,
    kind: &str,
    shown: Option<Shown>,
) -> Option<Quality> {
    if chosen.is_some() {
        return chosen;
    }
    if let Some(shown) = shown
        && let Ok(title) = Title::one(db, kind, shown.id).await
        && let Some(quality) = title.quality.as_deref().and_then(Quality::parse)
    {
        return Some(quality);
    }
    usual(db).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Usual {
    usual: String,
}
pub(crate) async fn get(State(db): State<SqlitePool>) -> Json<Value> {
    let quality = usual(&db).await.unwrap_or(Quality::Hd1080);
    Json(json!({"usual":quality.label()}))
}
pub(crate) async fn set(
    State(db): State<SqlitePool>,
    Json(input): Json<Usual>,
) -> Result<Json<Value>, StatusCode> {
    let quality = Quality::parse(&input.usual).ok_or(StatusCode::BAD_REQUEST)?;
    sqlx::query(
        "INSERT INTO app_metadata(key,value) VALUES(?,?)
         ON CONFLICT(key) DO UPDATE SET value=excluded.value",
    )
    .bind(SETTING)
    .bind(quality.label())
    .execute(&db)
    .await
    .map_err(|_| DB)?;
    Ok(Json(json!({"usual":quality.label()})))
}
