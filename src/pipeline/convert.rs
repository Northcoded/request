use super::*;
use std::{fs, io::Read, os::unix::fs::MetadataExt, process::Stdio};
const BAD: &str = "Chapter conversion failed";
pub(super) const OUTPUT: &str = "recording.m4b";
pub(super) const AUX: [&str; 3] = ["parts.txt", "chapters.txt", OUTPUT];

async fn info(path: &Path) -> Result<(u64, Vec<serde_json::Value>)> {
    let out = tokio::time::timeout(
        Duration::from_secs(60),
        tokio::process::Command::new("ffprobe")
            .kill_on_drop(true)
            .env_clear()
            .args([
                "-v",
                "error",
                "-protocol_whitelist",
                "file",
                "-format_whitelist",
                "mp3,mov",
                "-show_entries",
                "format=duration:chapter=start_time:chapter_tags=title",
                "-of",
                "json",
            ])
            .arg(path)
            .output(),
    )
    .await
    .map_err(|_| BAD)?
    .map_err(|_| BAD)?;
    if !out.status.success() {
        return Err(BAD);
    }
    let data: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| BAD)?;
    let seconds = data["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|s| *s > 0. && *s < 604800.)
        .ok_or(BAD)?;
    Ok((
        (seconds * 1000.).round() as u64,
        data["chapters"].as_array().cloned().unwrap_or_default(),
    ))
}
fn digest(path: &Path) -> Result<(String, i64)> {
    let m = path.symlink_metadata().map_err(|_| BAD)?;
    if !m.is_file() || m.nlink() != 1 || m.len() == 0 || m.len() > 20_000_000_000 {
        return Err(BAD);
    }
    let mut reader = fs::File::open(path).map_err(|_| BAD)?;
    let mut h = Sha256::new();
    let mut buf = [0; 65536];
    loop {
        let n = reader.read(&mut buf).map_err(|_| BAD)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    reader.sync_all().map_err(|_| BAD)?;
    Ok((format!("{:x}", h.finalize()), m.len() as i64))
}
pub(super) async fn check(db: &SqlitePool, s: &Source, path: &Path) -> Result<()> {
    let record=sqlx::query_as::<_,(String,i64)>("SELECT digest,bytes FROM conversions JOIN acquisition_jobs ON job_id=acquisition_jobs.id WHERE fingerprint=? ORDER BY job_id DESC LIMIT 1").bind(s.fingerprint()).fetch_optional(db).await.map_err(|_|DB)?;
    if record != Some(tokio::task::block_in_place(|| digest(path))?) {
        return Err("Destination conflict");
    }
    media::probe(path).await
}
pub(super) async fn merge(db: &SqlitePool, s: &Source, id: i64, stage: &Path) -> Result<()> {
    let mut parts = String::new();
    let mut chapters = String::from(";FFMETADATA1\n");
    let mut elapsed = 0;
    let mut markers: Vec<(u64, String)> = Vec::new();
    for i in 1..=s.tracks.len() {
        let name = format!("{i:04}.mp3");
        let (length, embedded) = info(&stage.join(&name)).await?;
        parts.push_str(&format!("file '{name}'\n"));
        if embedded.is_empty() {
            markers.push((elapsed, format!("Chapter {i}")));
        }
        for chapter in embedded {
            let start = chapter["start_time"]
                .as_str()
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v >= 0.)
                .ok_or(BAD)?;
            let offset = (start * 1000.).round() as u64;
            if offset >= length
                || markers.last().is_some_and(|m| m.0 >= elapsed + offset)
                || markers.len() >= 10000
            {
                return Err(BAD);
            }
            let title = chapter["tags"]["title"].as_str().unwrap_or("").trim();
            let mut escaped = String::new();
            for c in title.chars().take(500) {
                if matches!(c, '\\' | '=' | ';' | '#') {
                    escaped.push('\\')
                }
                escaped.push(if c.is_control() { ' ' } else { c });
            }
            if escaped.is_empty() {
                escaped = format!("Chapter {}", markers.len() + 1)
            }
            markers.push((elapsed + offset, escaped));
        }
        elapsed += length;
    }
    for (i, (start, title)) in markers.iter().enumerate() {
        let end = markers.get(i + 1).map_or(elapsed, |m| m.0);
        chapters.push_str(&format!(
            "[CHAPTER]\nTIMEBASE=1/1000\nSTART={start}\nEND={end}\ntitle={title}\n"
        ));
    }
    fs::write(stage.join(AUX[0]), parts).map_err(|_| BAD)?;
    fs::write(stage.join(AUX[1]), chapters).map_err(|_| BAD)?;
    let mut cmd = tokio::process::Command::new("ffmpeg");
    cmd.kill_on_drop(true)
        .env_clear()
        .current_dir(stage)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .args([
            "-nostdin",
            "-n",
            "-v",
            "error",
            "-xerror",
            "-protocol_whitelist",
            "file",
            "-f",
            "concat",
            "-safe",
            "1",
            "-i",
            "parts.txt",
            "-f",
            "ffmetadata",
            "-i",
            "chapters.txt",
            "-map",
            "0:a:0",
            "-map_metadata",
            "1",
            "-map_chapters",
            "1",
            "-c:a",
            "aac",
            "-b:a",
            "96k",
            "-metadata",
            &format!("title={}", s.title),
            "-metadata",
            &format!("album={}", s.title),
        ]);
    for (tag, text) in [("artist", &s.author), ("composer", &s.narrator)] {
        if !text.is_empty() {
            cmd.args(["-metadata", &format!("{tag}={text}")]);
        }
    }
    let status = tokio::time::timeout(
        Duration::from_secs(14400),
        cmd.args(["-movflags", "+faststart", "-f", "ipod", OUTPUT])
            .status(),
    )
    .await
    .map_err(|_| BAD)?
    .map_err(|_| BAD)?;
    if !status.success() {
        return Err(BAD);
    }
    let path = stage.join(OUTPUT);
    media::probe(&path).await?;
    let (length, output_chapters) = info(&path).await?;
    if output_chapters.len() != markers.len()
        || length.abs_diff(elapsed) > 1500 + 100 * s.tracks.len() as u64
    {
        return Err("Chapter count or duration mismatch");
    }
    let (hash, size) = tokio::task::block_in_place(|| digest(&path))?;
    sqlx::query("INSERT OR REPLACE INTO conversions(job_id,digest,bytes) VALUES(?,?,?)")
        .bind(id)
        .bind(hash)
        .bind(size)
        .execute(db)
        .await
        .map_err(|_| DB)?;
    for i in 1..=s.tracks.len() {
        fs::remove_file(stage.join(format!("{i:04}.mp3"))).map_err(|_| BAD)?
    }
    for f in &AUX[..2] {
        fs::remove_file(stage.join(f)).map_err(|_| BAD)?
    }
    Ok(())
}
