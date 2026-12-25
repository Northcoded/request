//! The Guardian's review of a film or series: stars, its own one-line summary, and who wrote it.
//! A review only counts when it is certain which title it is about.
use crate::cinema::{bounded, client, secret};
use crate::known::{self, Answer, DAY, HOUR, Newest, Span, keep, recall, tell};
use axum::{extract::Path, http::StatusCode};
use serde_json::{Value, json};

const BAD: StatusCode = StatusCode::BAD_GATEWAY;
/// The Guardian wants its texts gone after a day.
pub(crate) const SPAN: Span = Span::within(DAY, DAY);

struct Subject {
    title: String,
    first: i64,
    last: i64,
    imdb: Option<String>,
    series: bool,
}

fn token() -> Result<String, StatusCode> {
    secret("REQUEST_GUARDIAN_API_KEY")
        .or_else(|_| secret("GUARDIAN_API_KEY"))
        .map(|k| k.trim().to_owned())
}

/// Letters and digits only, so "Amélie" in curly quotes still equals "Amélie".
fn plain(s: &str) -> String {
    s.replace('&', "and")
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
/// "Jaws review – still terrifying" is about "Jaws".
fn about(headline: &str) -> &str {
    let lower = headline.to_ascii_lowercase();
    match lower.find(" review") {
        Some(at) => headline[..at].trim(),
        None => headline.trim(),
    }
}
/// The summary without its markup.
fn words(html: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in html.chars() {
        match c {
            '<' => inside = true,
            '>' if inside => inside = false,
            _ if !inside => out.push(c),
            _ => (),
        }
    }
    let out = out
        .replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&rsquo;", "’")
        .replace("&lsquo;", "‘")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One review as the page shows it.
fn told(item: &Value, text: String, url: &str) -> Value {
    let fields = &item["fields"];
    let stars = fields["starRating"]
        .as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .or(fields["starRating"].as_u64())
        .filter(|n| *n <= 5);
    let paper = match fields["publication"].as_str() {
        Some(p) if p.contains("Observer") => "The Observer",
        _ => "The Guardian",
    };
    let critic = fields["byline"]
        .as_str()
        .map(words)
        .filter(|b| !b.is_empty() && b.chars().count() <= 60 && !b.starts_with("Guardian"));
    let text: String = if text.chars().count() > 260 {
        let cut: String = text.chars().take(258).collect();
        format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |c| c.0))
    } else {
        text
    };
    json!({"stars":stars,"text":text,"critic":critic,"paper":paper,"url":url})
}

/// "The Martian by Andy Weir review", "The Martian by Andy Weir – audiobook review" and
/// "The Martian review" with the author named in the summary are all about the same book.
fn choose_book(data: &Value, title: &str, author: &str) -> Value {
    let (title, by) = (plain(title), plain(author));
    if title.is_empty() || by.is_empty() {
        return Value::Null;
    }
    let family = plain(author.split_whitespace().last().unwrap_or(author));
    let mut found: Vec<((bool, bool), Value)> = Vec::new();
    for item in data["response"]["results"].as_array().into_iter().flatten() {
        let headline = item["fields"]["headline"].as_str().unwrap_or("");
        let text = words(item["fields"]["trailText"].as_str().unwrap_or(""));
        let url = item["webUrl"].as_str().unwrap_or("");
        if text.is_empty() || !url.starts_with("https://www.theguardian.com/") {
            continue;
        }
        let subject = plain(about(headline));
        let subject = subject.strip_suffix("audiobook").unwrap_or(&subject);
        let full = subject == format!("{title}by{by}");
        if !full && !(subject == title && plain(&format!("{headline} {text}")).contains(&family)) {
            continue;
        }
        let told = told(item, text, url);
        found.push(((full, told["stars"].is_u64()), told));
    }
    found
        .into_iter()
        .max_by_key(|f| f.0)
        .map_or(Value::Null, |f| f.1)
}

/// The Guardian's review of a book. The title comes without its subtitle.
pub(crate) async fn book(title: &str, author: &str) -> Result<Value, StatusCode> {
    token()?;
    if recall("review/rest").is_some() {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    match search(title, "books").await {
        Ok(data) => Ok(choose_book(&data, title, author)),
        Err(why) => {
            if why != BAD {
                keep("review/rest".into(), &Value::Null, HOUR / 4);
            }
            Err(why)
        }
    }
}

fn choose(data: &Value, of: &Subject) -> Value {
    let wanted = plain(&of.title);
    let mut found: Vec<((bool, bool, i64), Value)> = Vec::new();
    for item in data["response"]["results"].as_array().into_iter().flatten() {
        let fields = &item["fields"];
        let headline = fields["headline"]
            .as_str()
            .or(item["webTitle"].as_str())
            .unwrap_or("");
        let text = words(fields["trailText"].as_str().unwrap_or(""));
        let url = item["webUrl"].as_str().unwrap_or("");
        if text.is_empty() || !url.starts_with("https://www.theguardian.com/") {
            continue;
        }
        // Some reviews name the film by its IMDb number. That settles it either way.
        let numbers: Vec<_> = item["references"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r["id"].as_str()?.strip_prefix("imdb/"))
            .collect();
        let named = of.imdb.as_deref().is_some_and(|i| numbers.contains(&i));
        if !numbers.is_empty() && !named {
            continue;
        }
        let year = item["webPublicationDate"]
            .as_str()
            .and_then(|d| d.get(..4)?.parse::<i64>().ok())
            .unwrap_or(0);
        if !named {
            if wanted.is_empty() || plain(about(headline)) != wanted {
                continue;
            }
            // The same title may have been filmed twice, so the date has to fit, or the text has to say the year.
            let fits = year >= of.first - 1 && year <= of.last + 1;
            let first = of.first.to_string();
            if !fits && !text.contains(&first) && !headline.contains(&first) {
                continue;
            }
        }
        let told = told(item, text, url);
        let stars = &told["stars"];
        found.push(((named, stars.is_u64(), -(year - of.first).abs()), told));
    }
    found
        .into_iter()
        .max_by_key(|f| f.0)
        .map_or(Value::Null, |f| f.1)
}

/// The words to look for. Punctuation means something in the Guardian's searches, and it may print
/// an apostrophe differently, so a title such as "Avengers: Endgame" is asked for word by word.
fn terms(title: &str) -> String {
    let all: Vec<String> = title
        .split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '’'))
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .map(str::to_lowercase)
        .collect();
    let strong: Vec<_> = all
        .iter()
        .filter(|w| {
            !w.contains(['\'', '’'])
                && !matches!(
                    w.as_str(),
                    "a" | "an"
                        | "and"
                        | "at"
                        | "for"
                        | "in"
                        | "of"
                        | "on"
                        | "or"
                        | "the"
                        | "to"
                        | "with"
                        | "not"
                )
        })
        .cloned()
        .collect();
    if strong.is_empty() {
        return format!("\"{}\"", all.join(" "));
    }
    strong.join(" AND ")
}

async fn search(title: &str, section: &str) -> Result<Value, StatusCode> {
    let key = token()?;
    let phrase = terms(title);
    let request = client()?
        .get(
            crate::cinema::provider(
                "REQUEST_GUARDIAN_API_URL",
                "https://content.guardianapis.com/",
            )?
            .join("search")
            .map_err(|_| BAD)?,
        )
        // The key goes in the address, so this request must never be logged.
        .query(&[
            ("api-key", key.as_str()),
            ("q", phrase.as_str()),
            ("query-fields", "headline"),
            ("tag", "tone/reviews"),
            ("section", section),
            (
                "show-fields",
                "headline,trailText,byline,starRating,publication",
            ),
            ("show-references", "imdb"),
            ("order-by", "relevance"),
            ("page-size", "50"),
        ]);
    let probe = request.try_clone().ok_or(BAD)?;
    match bounded(request, 400_000).await {
        Ok(raw) => serde_json::from_slice(&raw).map_err(|_| BAD),
        // Only a failure is worth a second look, to tell a refused key from a bad moment.
        Err(_) => match probe.send().await.map(|r| r.status().as_u16()) {
            Ok(401 | 403) => Err(StatusCode::UNAUTHORIZED),
            Ok(429) => Err(StatusCode::TOO_MANY_REQUESTS),
            _ => Err(BAD),
        },
    }
}

pub async fn review(
    Path((kind, id)): Path<(String, u64)>,
    Newest(newest): Newest,
) -> Result<Answer, StatusCode> {
    token()?;
    tell(&format!("review/{kind}/{id}"), newest, move || async move {
        Ok((of_title(&kind, id).await?, SPAN))
    })
    .await
}
async fn of_title(kind: &str, id: u64) -> Result<Value, StatusCode> {
    if recall("review/rest").is_some() {
        return Err(StatusCode::TOO_MANY_REQUESTS);
    }
    let info = crate::titles::facts(kind, id).await?;
    let year = |v: &Value| {
        v.as_str()
            .and_then(|d| d.get(..4)?.parse::<i64>().ok())
            .or(v.as_i64())
    };
    let (Some(name), Some(first)) = (
        info["card"]["title"].as_str(),
        year(&info["facts"]["released"]).or_else(|| year(&info["card"]["year"])),
    ) else {
        return Ok(Value::Null);
    };
    let series = kind == "tv";
    let of = Subject {
        title: name.to_owned(),
        first,
        // A series still running can be reviewed in any later year.
        last: if series {
            year(&info["facts"]["ended"]).unwrap_or(9000)
        } else {
            first
        },
        imdb: info["imdb"].as_str().map(str::to_owned),
        series,
    };
    match search(&of.title, if of.series { "tv-and-radio" } else { "film" }).await {
        Ok(data) => Ok(choose(&data, &of)),
        Err(why) => {
            // The free key has a daily allowance. Once it is used up, or refused, asking again won't help.
            if why != BAD {
                keep("review/rest".into(), &Value::Null, HOUR / 4);
            }
            Err(why)
        }
    }
}

/// Looks up one well-known review, for the checks in Settings.
pub(crate) async fn test() -> (bool, &'static str) {
    let of = Subject {
        title: "Avengers: Endgame".into(),
        first: 2019,
        last: 2019,
        imdb: Some("tt4154796".into()),
        series: false,
    };
    known::forget("review/rest");
    match search(&of.title, if of.series { "tv-and-radio" } else { "film" }).await {
        Ok(data) if !choose(&data, &of).is_null() => (true, "The Guardian's reviews are working."),
        Ok(data) if data["response"]["status"] == "ok" => (
            false,
            "The Guardian answered, but no review matched a film it has reviewed.",
        ),
        Ok(_) => (
            false,
            "The Guardian answered in a way Request doesn't know.",
        ),
        Err(StatusCode::SERVICE_UNAVAILABLE) => (
            false,
            "No key reached Request. Pass GUARDIAN_API_KEY to the container.",
        ),
        Err(StatusCode::UNAUTHORIZED) => (false, "The Guardian refused the key."),
        Err(StatusCode::TOO_MANY_REQUESTS) => {
            (false, "Today's free lookups at the Guardian are used up.")
        }
        Err(_) => (false, "The Guardian can't be reached from the container."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(headline: &str, date: &str, text: &str, more: Value) -> Value {
        let mut v = json!({"webTitle":headline,"webPublicationDate":format!("{date}T06:00:00Z"),
            "webUrl":"https://www.theguardian.com/film/x",
            "fields":{"headline":headline,"trailText":text,"byline":"A Critic","starRating":"4","publication":"theguardian.com"}});
        for (k, x) in more.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    }
    fn film(title: &str, year: i64) -> Subject {
        Subject {
            title: title.into(),
            first: year,
            last: year,
            imdb: Some("tt0000001".into()),
            series: false,
        }
    }
    fn pick(items: Vec<Value>, of: &Subject) -> Value {
        choose(&json!({"response":{"results":items}}), of)
    }
    #[test]
    fn only_a_certain_review_is_shown() {
        let of = film("West Side Story", 1961);
        let remake = item(
            "West Side Story review – dazzling",
            "2021-12-02",
            "New take",
            json!({}),
        );
        assert!(
            pick(vec![remake.clone()], &of).is_null(),
            "a remake's review"
        );
        assert_eq!(
            pick(vec![remake], &film("West Side Story", 2021))["stars"],
            4
        );
        let again = item(
            "West Side Story review – classic",
            "2012-09-13",
            "Robert Wise’s 1961 musical",
            json!({}),
        );
        assert_eq!(pick(vec![again], &of)["text"], "Robert Wise’s 1961 musical");
        let other = item(
            "West Side Story review – x",
            "1961-10-02",
            "Old",
            json!({"references":[{"type":"imdb","id":"imdb/tt9"}]}),
        );
        assert!(pick(vec![other], &of).is_null(), "another film's number");
        let ours = item(
            "The Jets are back",
            "2005-01-01",
            "Reissue",
            json!({"references":[{"type":"imdb","id":"imdb/tt0000001"}]}),
        );
        assert_eq!(pick(vec![ours], &of)["text"], "Reissue");
        // A longer title is a different film.
        assert!(
            pick(
                vec![item("Jaws 2 review – again", "1975-06-20", "x", json!({}))],
                &film("Jaws", 1975)
            )
            .is_null()
        );
        assert!(pick(vec![], &of).is_null());
    }
    #[test]
    fn a_book_review_names_the_author() {
        let v = |headline: &str, text: &str| {
            let rows = vec![item(headline, "2014-02-07", text, json!({}))];
            choose_book(
                &json!({"response":{"results":rows}}),
                "The Martian",
                "Andy Weir",
            )
        };
        assert_eq!(v("The Martian by Andy Weir – review", "Fun")["text"], "Fun");
        assert_eq!(
            v("The Martian by Andy Weir review – lost", "Fun")["stars"],
            4
        );
        assert_eq!(
            v("The Martian by Andy Weir audiobook review – lost", "Fun")["stars"],
            4
        );
        assert_eq!(
            v("The Martian review", "Weir's debut")["text"],
            "Weir's debut"
        );
        assert!(v("The Martian review", "Someone else's book").is_null());
        assert!(v("The Martian Chronicles by Ray Bradbury review", "Fun").is_null());
    }
    #[test]
    fn searches_have_no_punctuation() {
        assert_eq!(terms("Avengers: Endgame"), "avengers AND endgame");
        assert_eq!(
            terms("The Lord of the Rings: The Two Towers"),
            "lord AND rings AND two AND towers"
        );
        assert_eq!(terms("Don't Look Up"), "look AND up");
        assert_eq!(terms("Us"), "us");
        assert_eq!(terms("To Be or Not to Be"), "be AND be");
        assert_eq!(terms("The In-Between"), "between");
        assert_eq!(terms("In the"), "\"in the\"");
        let v = pick(
            vec![item(
                "Avengers: Endgame review – brilliant",
                "2019-04-23",
                "x",
                json!({}),
            )],
            &film("Avengers: Endgame", 2019),
        );
        assert_eq!(v["stars"], 4);
    }
    #[test]
    fn summaries_are_plain_text() {
        let v = pick(
            vec![
                item("Tom &amp; Jerry", "2021-01-01", "x", json!({})),
                item(
                    "‘Amélie’ review – sweet",
                    "2001-10-05",
                    "<strong>Jeunet&rsquo;s</strong> <script>a</script>film &amp; more",
                    json!({}),
                ),
            ],
            &film("Amélie", 2001),
        );
        assert!(!v["text"].as_str().unwrap().contains('<'));
        assert_eq!(
            (&v["critic"], &v["paper"]),
            (&json!("A Critic"), &json!("The Guardian"))
        );
        let bad = item(
            "Amélie review",
            "2001-10-05",
            "x",
            json!({"webUrl":"javascript:alert(1)"}),
        );
        assert!(pick(vec![bad], &film("Amélie", 2001)).is_null());
    }
}
