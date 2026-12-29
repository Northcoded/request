//! A full season or one aired episode. Both use the same search and verification as movies.
use super::*;
use crate::stream::seasons;

pub(crate) fn enabled() -> bool {
    super::enabled() && seasons::enabled()
}

/// The same choices as for a movie.
#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Show {
    pub(super) tmdb: i64,
    pub(super) season: u32,
    #[serde(default)]
    pub(super) episode: Option<u32>,
    /// Recheck the subscription under the acquisition lock before starting new work.
    #[serde(skip)]
    pub(super) order: Option<i64>,
    #[serde(skip)]
    pub(super) gap: Option<i64>,
    #[serde(skip)]
    pub(super) subscription: Option<i64>,
    #[serde(default)]
    pub(super) poll: bool,
    #[serde(default)]
    pub(super) next: bool,
    #[serde(default)]
    pub(super) quality: Option<String>,
    #[serde(default)]
    pub(super) switch: bool,
    #[serde(skip)]
    pub(super) instant: bool,
}

impl Show {
    pub(super) fn key(&self) -> String {
        let season = format!("tv:{}:{}", self.tmdb, self.season);
        match self.episode {
            Some(n) => format!("{season}:{n}"),
            None => season,
        }
    }
    pub(super) fn body(&self) -> Value {
        json!({"tmdb":self.tmdb,"season":self.season,"episode":self.episode,"quality":self.quality,"switch":self.switch})
    }
}

fn missing_note(missing: &[u32]) -> Option<String> {
    let list: Vec<_> = missing.iter().map(u32::to_string).collect();
    match list.len() {
        0 => None,
        1 => Some(format!("Episode {} isn't in this copy.", list[0])),
        _ => Some(format!("Episodes {} aren't in this copy.", list.join(", "))),
    }
}

/// Jellyfin lists every episode, and TorBox sends a range for each file.
async fn verify(db: &SqlitePool, id: i64, shelf: &Shelf<'_>) -> Result<Json<Value>, Refusal> {
    let (mut seen, mut problem) = seasons::look(db, id).await?;
    let mut gone = false;
    if problem == Some(stream::Problem::TorBox) {
        match lost::revive(db, seen.transfer).await {
            lost::Back::Here => (seen, problem) = seasons::look(db, id).await?,
            lost::Back::Gone => gone = true,
            lost::Back::Unsure => problem = Some(stream::Problem::Quiet),
        }
    }
    if let Some(stream::Problem::Bytes(status)) = problem {
        let failure = unsent(status);
        return Err(if status == StatusCode::BAD_GATEWAY {
            shelf.offer(replaceable(failure)).await
        } else {
            failure
        });
    }
    if let Some(problem) = problem {
        if problem == stream::Problem::NotListed && seen.listed > 0 {
            return Err(refuse(
                StatusCode::CONFLICT,
                format!(
                    "Jellyfin has added {} of {} episodes. Scan the Shows library, then check again.",
                    seen.listed, seen.total
                ),
            ));
        }
        let mut refusal = refuse(StatusCode::CONFLICT, problem.message(true));
        refusal.gone = gone;
        return Err(if problem == stream::Problem::TorBox {
            shelf.offer(replaceable(refusal)).await
        } else {
            refusal
        });
    }
    let (Some(item), Some(episode)) = (seen.item, seen.episode) else {
        return Ok(Json(
            json!({"state":"scanning","listed":seen.listed,"total":seen.total}),
        ));
    };
    let Json(mut answer) = ready(&item, stream::probe(&episode).await)?;
    answer["total"] = json!(seen.total);
    Ok(Json(answer))
}

/// The season in Jellyfin when something other than Request put it there.
async fn in_jellyfin(show: &Show, wanted: &Season) -> Result<Option<Json<Value>>, Refusal> {
    let library = crate::cinema::look(crate::cinema::Search {
        q: wanted.titles[0].clone(),
        page: 0,
        match_only: false,
    })
    .await?;
    let id = show.tmdb.to_string();
    for i in library["items"].as_array().ok_or(UPSTREAM)? {
        if i["kind"] == "tv"
            && i["tmdb"] == id.as_str()
            && let Some(series) = i["id"].as_str().and_then(|s| s.strip_prefix("jf:"))
            && let Some(found) =
                seasons::elsewhere(series, show.season, wanted.episodes.len(), show.episode).await?
        {
            let Json(mut answer) = ready(&found, true)?;
            answer["existing"] = json!(true);
            return Ok(Some(Json(answer)));
        }
    }
    Ok(None)
}

/// Never mix an incoming season pack with individual transfers in the same folder.
pub(super) async fn allow_pack(db: &SqlitePool, tmdb: i64, season: u32) -> Result<(), Refusal> {
    let episodes: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM show_subscriptions WHERE tmdb=?1 AND first_season<=?2)
         OR EXISTS(SELECT 1 FROM stream_seasons WHERE tmdb=?1 AND season=?2 AND episode>0
                  AND state NOT IN ('removed','failed'))
         OR EXISTS(SELECT 1 FROM follows WHERE subject LIKE 'tv:'||?1||':'||?2||':%')",
    )
    .bind(tmdb)
    .bind(season)
    .fetch_one(db)
    .await
    .map_err(|_| DB)?;
    if episodes {
        return Err(refuse(
            StatusCode::CONFLICT,
            "This season is set up for individual episodes. A season pack could duplicate them.",
        ));
    }
    Ok(())
}

pub(crate) async fn request(
    State(db): State<SqlitePool>,
    Json(mut show): Json<Show>,
) -> Result<Json<Value>, Refusal> {
    let answer = attempt(&db, &show).await;
    if !show.poll && !show.next && matches!(&answer, Err(refusal) if refusal.gone) {
        show.next = true;
        return attempt(&db, &show).await;
    }
    answer
}
async fn attempt(db: &SqlitePool, show: &Show) -> Result<Json<Value>, Refusal> {
    if !enabled() {
        return Err(StatusCode::FORBIDDEN.into());
    }
    if show.tmdb <= 0
        || !(1..=100).contains(&show.season)
        || show.episode.is_some_and(|e| !(1..=999).contains(&e))
        || (show.poll && show.next)
        || (show.switch && !(show.next && show.quality.is_some()))
    {
        return Err(StatusCode::BAD_REQUEST.into());
    }
    let chosen = quality::read(show.quality.as_deref())?;
    let mut shelf = Shelf {
        db,
        // The colons keep it apart from movie keys, which are only letters and digits.
        key: show.key(),
        year: 0,
        want: chosen,
        only: chosen.filter(|_| show.switch),
        patient: downloads() && !show.instant,
    };
    let lock = turn().await?;
    if let Some(id) = show.subscription
        && !sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM show_subscriptions WHERE id=? AND tmdb=?)",
        )
        .bind(id)
        .bind(show.tmdb)
        .fetch_one(db)
        .await
        .map_err(|_| DB)?
    {
        return Err(StatusCode::GONE.into());
    }
    if let Some(id) = show.order
        && !sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM finales WHERE id=? AND tmdb=? AND season=?)",
        )
        .bind(id)
        .bind(show.tmdb)
        .bind(show.season)
        .fetch_one(db)
        .await
        .map_err(|_| DB)?
    {
        return Err(StatusCode::GONE.into());
    }
    if let Some(id)=show.gap
        && !sqlx::query_scalar::<_,bool>("SELECT EXISTS(SELECT 1 FROM season_gaps g JOIN finales f ON f.id=g.request WHERE f.id=? AND f.tmdb=? AND f.season=? AND g.episode=?)")
        .bind(id).bind(show.tmdb).bind(show.season).bind(show.episode).fetch_one(db).await.map_err(|_|DB)?{
        return Err(StatusCode::GONE.into())
    }
    let shown: Option<Shown> = sqlx::query_as(
        "SELECT id,transfer_id AS transfer FROM stream_seasons WHERE tmdb=? AND season=? AND episode=?
         AND state NOT IN ('removed','failed')",
    )
    .bind(show.tmdb)
    .bind(show.season)
    .bind(show.episode.unwrap_or(0))
    .fetch_optional(db)
    .await
    .map_err(|_| DB)?;
    let want = quality::wanted(db, chosen, "season", shown).await;
    shelf.want = want;
    if let Some(shown) = shown
        && !show.next
        && !shelf.moving("tv", Some(shown)).await?
    {
        drop(lock);
        let answer = verify(db, shown.id, &shelf).await?;
        return Ok(explain(&shelf, answer, &[]).await);
    }
    seasons::preflight()?;
    let mut wanted = match show.episode {
        Some(n) => crate::titles::episode(show.tmdb, show.season, n).await,
        None => crate::titles::season(show.tmdb, show.season).await,
    }
    .map_err(|why| refuse(StatusCode::CONFLICT, why))?;
    if shown.is_none() && !show.poll {
        if show.episode.is_some() {
            let packed: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM titles t WHERE subject=?1 AND
                    (?5 IS NULL OR state!='available' OR EXISTS(
                       SELECT 1 FROM stream_episodes e WHERE e.season_id=t.id AND ?6 BETWEEN e.first AND e.last)))
                 OR EXISTS(SELECT 1 FROM follows WHERE subject=?1)
                 OR EXISTS(SELECT 1 FROM finales WHERE tmdb=?2 AND season=?3 AND id IS NOT ?4)",
            )
            .bind(format!("tv:{}:{}", show.tmdb, show.season))
            .bind(show.tmdb)
            .bind(show.season)
            .bind(show.gap)
            .bind(show.subscription).bind(show.episode)
            .fetch_one(db)
            .await
            .map_err(|_| DB)?;
            if packed {
                return Err(refuse(
                    StatusCode::CONFLICT,
                    "This season already has a pack here or on the way.",
                ));
            }
        } else {
            allow_pack(db, show.tmdb, show.season).await?;
        }
    }
    wanted.quality = want;
    let title = stream::safe_name(&wanted.titles[0]).ok_or(REVIEW)?;
    let ask = Ask {
        rights: match show.episode {
            Some(n) => format!(
                "Household-approved TV indexers ({}) episode {n}",
                show.key()
            ),
            None => format!("Household-approved TV indexers (season {})", show.season),
        },
        title: title.clone(),
        media: "tv",
        tmdb: None,
        poll: show.poll,
        next: show.next,
        want,
        only: want.filter(|_| show.switch),
        patient: downloads() && !show.instant,
        goal: Goal::Season(wanted.clone()),
    };
    if shown.is_none()
        && !ask.working(db, &shelf).await?
        && let Some(answer) = in_jellyfin(show, &wanted).await?
    {
        return Ok(answer);
    }
    let (id, info, mut notes) = match obtain(db, &ask, &shelf, shown).await? {
        Step::Waiting(answer) => return Ok(answer),
        Step::Ready(id, info, notes) => (id, info, notes),
    };
    if let Some(shown) = shown
        && shown.transfer == id
    {
        drop(lock);
        let answer = verify(db, shown.id, &shelf).await?;
        return Ok(explain(&shelf, answer, &notes).await);
    }
    let rows = info["files"].as_array().ok_or(UPSTREAM)?;
    let picked = season::episodes(&wanted, &listed(&info)).and_then(|(found, missing)| {
        let files: Option<Vec<_>> = found
            .iter()
            .map(|e| {
                let file = rows.get(e.at)?["id"].as_i64().filter(|id| *id >= 0)?;
                Some((e.first, e.last, file))
            })
            .collect();
        Some((files?, missing))
    });
    let Some((episodes, missing)) = picked else {
        return Err(reject(
            &shelf,
            shown,
            if show.episode.is_some() {
                "This copy was refused. Its files don't match the requested episode."
            } else {
                "This copy was refused. It doesn't hold the full season as safe, separate episodes."
            },
        )
        .await?);
    };
    notes.extend(missing_note(&missing));
    if let Some(shown) = shown {
        if on_screen(db, "season", shown).await {
            return Ok(after_the_show(&shelf, &notes).await);
        }
        seasons::remove(db, shown.id).await.map_err(changed)?;
    }
    let published = seasons::create(
        db,
        &seasons::Publish {
            transfer_id: id,
            tmdb: show.tmdb,
            season: show.season,
            episode: show.episode,
            title,
            year: wanted.year,
            episodes,
        },
    )
    .await?;
    notes.extend(adopt(db, "season", shown, published, &wanted.titles[0]).await?);
    drop(lock);
    let answer = verify(db, published, &shelf).await?;
    Ok(explain(&shelf, answer, &notes).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_what_is_missing() {
        assert_eq!(missing_note(&[]), None);
        assert_eq!(missing_note(&[7]).unwrap(), "Episode 7 isn't in this copy.");
        assert!(missing_note(&[7, 9]).unwrap().contains("7, 9"));
    }
}
