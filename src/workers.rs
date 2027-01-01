//! Supervise the periodic jobs. Each pass finishes before its successor starts.
use crate::{
    alarm,
    debrid::movies::{follow, lost, subscriptions},
    pipeline::Stop,
};
use axum::{Extension, Json, extract::State, http::StatusCode};
use serde_json::{Value, json};
use sqlx::SqlitePool;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{sync::Notify, task::JoinSet};

pub static REPAIR: Notify = Notify::const_new();
pub static SCHEDULE: Notify = Notify::const_new();
const STALL: Duration = Duration::from_secs(600);

#[derive(Clone, Copy)]
enum Job {
    Follow,
    Subscriptions,
    Repair,
    Alerts,
    Catalogue,
    Lists,
    Semantic,
    Style,
}
impl Job {
    fn name(self) -> &'static str {
        match self {
            Self::Follow => "requests",
            Self::Subscriptions => "subscriptions",
            Self::Repair => "repairs",
            Self::Alerts => "alerts",
            Self::Catalogue => "catalogue",
            Self::Lists => "recommendations",
            Self::Semantic => "plot embeddings",
            Self::Style => "story characteristics",
        }
    }
    fn delay(self) -> u64 {
        match self {
            Self::Repair => 3,
            Self::Catalogue => 60,
            Self::Lists => 10,
            Self::Alerts => alarm::every(),
            _ => 5,
        }
    }
    async fn wake(self) {
        match self {
            Self::Subscriptions => SCHEDULE.notified().await,
            Self::Repair => REPAIR.notified().await,
            _ => std::future::pending().await,
        }
    }
}
struct Beat {
    job: Job,
    started: Option<Instant>,
    completed: Option<Instant>,
    failures: u32,
    restarts: u64,
}
impl Beat {
    fn new(job: Job) -> Self {
        Self {
            job,
            started: None,
            completed: None,
            failures: 0,
            restarts: 0,
        }
    }
    fn stalled(&self) -> bool {
        self.started.is_some_and(|t| t.elapsed() > STALL) || self.failures >= 3
    }
    fn finish(&mut self, result: Option<u64>) -> u64 {
        self.started = None;
        if let Some(delay) = result {
            self.failures = 0;
            self.completed = Some(Instant::now());
            delay
        } else {
            self.restarts += 1;
            self.failures = self.failures.saturating_add(1);
            eprintln!("{} worker failed, restarting", self.job.name());
            (1 << self.failures.min(6)).min(60)
        }
    }
}
#[derive(Clone)]
pub struct Monitor(Arc<Mutex<[Beat; 8]>>);
impl Monitor {
    fn summary(&self) -> (bool, Vec<Value>) {
        let jobs = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let ready = !jobs.iter().any(Beat::stalled);
        let rows=jobs.iter().map(|b|json!({
            "name":b.job.name(),
            "state":if b.stalled(){"stalled"}else if b.failures>0{"retrying"}else if b.started.is_some(){"running"}else{"waiting"},
            "lastCompletedSecondsAgo":b.completed.map(|t|t.elapsed().as_secs()),
            "restarts":b.restarts
        })).collect();
        (ready, rows)
    }
}

pub fn start(db: &SqlitePool, stop: Stop) -> (Monitor, JoinSet<()>) {
    let jobs = [
        Job::Follow,
        Job::Subscriptions,
        Job::Repair,
        Job::Alerts,
        Job::Catalogue,
        Job::Lists,
        Job::Semantic,
        Job::Style,
    ];
    let monitor = Monitor(Arc::new(Mutex::new(jobs.map(Beat::new))));
    let mut tasks = JoinSet::new();
    for (n, job) in jobs.into_iter().enumerate() {
        let (mut stop, db, beats) = (stop.clone(), db.clone(), monitor.clone());
        tasks.spawn(async move {
            let mut delay = job.delay();
            let mut next_search = Instant::now();
            let mut passes = JoinSet::new();
            loop {
                tokio::select! {
                    biased;
                    _=stop.wait_for(|v|*v)=>break,
                    _=tokio::time::sleep(Duration::from_secs(delay))=>{},
                    _=job.wake()=>{},
                }
                beats.0.lock().unwrap_or_else(|e| e.into_inner())[n].started = Some(Instant::now());
                let pool = db.clone();
                passes.spawn(async move {
                    let delay = match job {
                        Job::Follow => follow::pass(&pool).await,
                        Job::Subscriptions => subscriptions::pass(&pool, &mut next_search).await,
                        Job::Repair => lost::pass(&pool).await,
                        Job::Catalogue => crate::insights::pass(&pool).await,
                        Job::Style => crate::discovery::style::pass().await,
                        Job::Semantic => crate::discovery::semantic::pass().await,
                        Job::Lists => crate::foryou::pass(&pool).await,
                        Job::Alerts => alarm::pass(&pool).await,
                    };
                    (delay, next_search)
                });
                let result = passes.join_next().await.and_then(Result::ok);
                if let Some((_, next)) = result {
                    next_search = next
                }
                delay = beats.0.lock().unwrap_or_else(|e| e.into_inner())[n]
                    .finish(result.map(|r| r.0));
            }
        });
    }
    (monitor, tasks)
}
async fn database(db: &SqlitePool) -> bool {
    matches!(
        tokio::time::timeout(
            Duration::from_secs(2),
            sqlx::query_scalar::<_, i64>("SELECT 1").fetch_one(db)
        )
        .await,
        Ok(Ok(1))
    )
}
pub async fn ready(State(db): State<SqlitePool>, Extension(m): Extension<Monitor>) -> StatusCode {
    if database(&db).await && m.summary().0 {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}
pub async fn health(State(db): State<SqlitePool>, Extension(m): Extension<Monitor>) -> Json<Value> {
    let db_ok = database(&db).await;
    let (jobs_ok, jobs) = m.summary();
    let (age, services) = crate::checks::last();
    let downloads = crate::pipeline::problem().is_none();
    let ok = db_ok
        && jobs_ok
        && services.is_empty()
        && downloads
        && !jobs.iter().any(|j| j["state"] == "retrying");
    Json(
        json!({"status":if ok{"ok"}else{"degraded"},"mode":"foundation","database":db_ok,
        "workers":jobs,"downloadSetupOk":downloads,"degradedServices":services,"servicesCheckedSecondsAgo":age}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sleeping_is_not_stalled_and_recovery_clears_failures() {
        let mut b = Beat::new(Job::Alerts);
        b.completed = Some(Instant::now() - STALL);
        assert!(!b.stalled());
        b.started = Some(Instant::now() - STALL - Duration::from_secs(1));
        assert!(b.stalled());
        for delay in [2, 4, 8] {
            assert_eq!(b.finish(None), delay)
        }
        assert!(b.stalled());
        assert_eq!(b.finish(Some(5)), 5);
        assert!(!b.stalled());
        assert_eq!(b.restarts, 3);
    }
    #[tokio::test]
    async fn readiness_tracks_workers_and_database() {
        let db = SqlitePool::connect_lazy("sqlite::memory:").unwrap();
        let (_send, stop) = tokio::sync::watch::channel(false);
        let (m, _tasks) = start(&db, stop);
        let probe = || ready(State(db.clone()), Extension(m.clone()));
        assert_eq!(probe().await, StatusCode::OK);
        m.0.lock().unwrap()[0].failures = 3;
        assert_eq!(probe().await, StatusCode::SERVICE_UNAVAILABLE);
        m.0.lock().unwrap()[0].finish(Some(5));
        assert_eq!(probe().await, StatusCode::OK);
        db.close().await;
        assert_eq!(probe().await, StatusCode::SERVICE_UNAVAILABLE);
    }
    #[tokio::test]
    async fn shutdown_interrupts_every_sleep() {
        let (send, stop) = tokio::sync::watch::channel(false);
        let db = SqlitePool::connect_lazy("sqlite::memory:").unwrap();
        let (m, mut tasks) = start(&db, stop);
        assert_eq!(m.summary().1.len(), 8);
        send.send(true).unwrap();
        tokio::time::timeout(Duration::from_secs(1), async {
            while let Some(r) = tasks.join_next().await {
                r.unwrap()
            }
        })
        .await
        .unwrap();
    }
}
