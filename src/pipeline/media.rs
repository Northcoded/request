use super::*;
use std::{
    ffi::CString,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
};
const IO: &str = "Check approved paths, free space and permissions";
pub(super) fn copy_file(src: &Path, out: Option<&Path>, track: &Track) -> Result<()> {
    let actual = hash_file(src, out, track.bytes)?;
    if !actual.eq_ignore_ascii_case(&track.sha256) {
        return Err("Checksum mismatch");
    }
    Ok(())
}
pub(super) fn hash_file(src: &Path, out: Option<&Path>, bytes: i64) -> Result<String> {
    // Resolve each component against an already-open directory descriptor.
    let mut input = File::open("/").map_err(|_| IO)?;
    for component in src.components().skip(1) {
        use std::os::fd::AsRawFd;
        let std::path::Component::Normal(part) = component else {
            return Err(IO);
        };
        input = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(PathBuf::from(format!("/proc/self/fd/{}", input.as_raw_fd())).join(part))
            .map_err(|_| IO)?;
    }
    let meta = input.metadata().map_err(|_| IO)?;
    if !meta.is_file() || meta.len() != bytes as u64 || meta.nlink() != 1 {
        return Err("Unexpected file type or size");
    }
    let mut output = out.map(File::create_new).transpose().map_err(|_| IO)?;
    let mut hash = Sha256::new();
    let mut buf = [0; 65536];
    let mut remaining = bytes;
    while remaining > 0 {
        let n = input.read(&mut buf).map_err(|_| IO)?;
        if n == 0 || n as i64 > remaining {
            return Err(IO);
        }
        hash.update(&buf[..n]);
        if let Some(f) = &mut output {
            f.write_all(&buf[..n]).map_err(|_| IO)?
        }
        remaining -= n as i64;
    }

    if let Some(f) = output {
        f.sync_all().map_err(|_| IO)?
    }
    Ok(format!("{:x}", hash.finalize()))
}
pub(super) async fn probe(path: &Path) -> Result<()> {
    let bad = "Audio verification failed";
    let output = tokio::time::timeout(
        Duration::from_secs(45),
        tokio::process::Command::new("ffprobe")
            .kill_on_drop(true)
            .env_clear()
            .args([
                "-v",
                "error",
                "-protocol_whitelist",
                "file",
                "-format_whitelist",
                "mov,mp3,flac,ogg",
                "-select_streams",
                "a:0",
                "-show_entries",
                "stream=codec_name:format=duration",
                "-of",
                "json",
            ])
            .arg(path)
            .output(),
    )
    .await
    .map_err(|_| bad)?
    .map_err(|_| bad)?;
    let data: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|_| bad)?;
    if !output.status.success()
        || !output.stderr.is_empty()
        || !data["streams"][0]["codec_name"].is_string()
        || !data["format"]["duration"]
            .as_str()
            .and_then(|s| s.parse::<f64>().ok())
            .is_some_and(|v| v.is_finite() && v > 0.)
    {
        return Err(bad);
    }
    Ok(())
}
pub(super) fn publish_dir(stage: &Path, dest: &Path) -> Result<()> {
    let a = CString::new(stage.as_os_str().as_encoded_bytes()).map_err(|_| IO)?;
    let b = CString::new(dest.as_os_str().as_encoded_bytes()).map_err(|_| IO)?;
    // Both paths are NUL-terminated and live until the syscall returns.
    if unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            a.as_ptr(),
            libc::AT_FDCWD,
            b.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    } != 0
    {
        return Err("Atomic import refused");
    }
    Ok(())
}
impl Worker {
    pub(super) async fn publish(&self, s: &Source, id: i64, dest: &Path) -> Result<()> {
        self.publish_from(s, id, dest, &self.inbox).await
    }
    pub(super) async fn publish_from(
        &self,
        s: &Source,
        id: i64,
        dest: &Path,
        inbox: &Path,
    ) -> Result<()> {
        let parent = dest.parent().ok_or(IO)?;
        if parent != self.library {
            if parent.parent() != Some(self.library.as_path()) {
                return Err(IO);
            }
            match fs::create_dir(parent) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(_) => return Err(IO),
            }
            if !parent.symlink_metadata().map_err(|_| IO)?.is_dir() {
                return Err("Unsafe author folder");
            }
        }
        // Single writer, private staging root. Only discard known partial track names.
        let stage = self.stage.join(format!("request-{id}-{}", s.fingerprint()));
        if let Ok(meta) = stage.symlink_metadata() {
            if !meta.is_dir() {
                return Err("Unsafe staging directory");
            }
            let mut allowed: std::collections::HashSet<_> = s
                .tracks
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    stage.join(format!(
                        "{:04}.{}",
                        i + 1,
                        t.path.rsplit('.').next().unwrap()
                    ))
                })
                .collect();
            if s.merge_m4b {
                allowed.extend(convert::AUX.map(|n| stage.join(n)))
            }
            let mut partial = Vec::new();
            for entry in stage.read_dir().map_err(|_| IO)? {
                let entry = entry.map_err(|_| IO)?;
                if !entry.file_type().map_err(|_| IO)?.is_file() || !allowed.contains(&entry.path())
                {
                    return Err("Unknown staging content");
                }
                partial.push(entry.path());
            }
            for path in partial {
                fs::remove_file(path).map_err(|_| IO)?
            }
            fs::remove_dir(&stage).map_err(|_| IO)?;
        }
        let existing = dest.symlink_metadata().is_ok();
        if existing && s.merge_m4b {
            if !dest.symlink_metadata().map_err(|_| IO)?.is_dir()
                || dest.read_dir().map_err(|_| IO)?.count() != 1
            {
                return Err("Destination conflict");
            }
            return convert::check(&self.db, s, &dest.join(convert::OUTPUT)).await;
        }
        if existing {
            if !dest.symlink_metadata().map_err(|_| IO)?.is_dir()
                || dest.read_dir().map_err(|_| IO)?.count() != s.tracks.len()
            {
                return Err("Destination conflict");
            }
        } else {
            fs::create_dir(&stage).map_err(|_| IO)?
        }
        let result = async {
            for (index, t) in s.tracks.iter().enumerate() {
                let name = format!("{:04}.{}", index + 1, t.path.rsplit('.').next().ok_or(IO)?);
                let path = if existing { dest } else { &stage }.join(name);
                let src = if existing {
                    path.clone()
                } else {
                    inbox.join(&t.path)
                };
                if src.canonicalize().map_err(|_| IO)? != src {
                    return Err("Symlink refused");
                }
                tokio::task::block_in_place(|| {
                    copy_file(&src, (!existing).then_some(path.as_path()), t)
                })?;
                probe(&path).await?;
            }
            if !existing {
                if s.merge_m4b {
                    convert::merge(&self.db, s, id, &stage).await?;
                }
                File::open(&stage)
                    .and_then(|f| f.sync_all())
                    .map_err(|_| IO)?;
                publish_dir(&stage, dest)?;
                File::open(parent)
                    .and_then(|f| f.sync_all())
                    .map_err(|_| IO)?;
            }
            Ok(())
        }
        .await;
        if result.is_err() && !existing {
            for (i, t) in s.tracks.iter().enumerate() {
                let _ = fs::remove_file(stage.join(format!(
                    "{:04}.{}",
                    i + 1,
                    t.path.rsplit('.').next().unwrap()
                )));
            }
            if s.merge_m4b {
                for f in convert::AUX {
                    let _ = fs::remove_file(stage.join(f));
                }
            }
            let _ = fs::remove_dir(&stage);
        }
        result
    }
}
