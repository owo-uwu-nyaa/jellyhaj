use std::{future::Future, path::Path, rc::Rc, time::Duration};

use sqlx::{ConnectOptions, SqliteConnection, query, sqlite::SqliteConnectOptions};

use color_eyre::{Result, eyre::Context};
use tokio::{
    sync::Mutex,
    time::{MissedTickBehavior, interval},
};
use tracing::{Instrument, error, info, info_span, instrument};

pub type DB = Rc<Mutex<SqliteConnection>>;

#[instrument]
async fn open_db(file: &Path) -> Result<SqliteConnection> {
    let create = async || {
        info!("opening sqlite db at {}", file.display());
        SqliteConnectOptions::new()
            .filename(file)
            .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
            .create_if_missing(true)
            .pragma("foreign_keys", "ON")
            .connect()
            .await
    };
    match create().await {
        Ok(db) => Ok(db),
        Err(e) => {
            tracing::error!("error opening db: {e:?}");
            info!("cache db might be corrupted. deleting...");
            std::fs::remove_file(file).context("removing corrupted db")?;
            create().await.context("creating new db")
        }
    }
}

async fn cache_maintainance<Fut: Future<Output = Result<()>>>(
    mut f: impl FnMut(Rc<Mutex<SqliteConnection>>) -> Fut,
    db: Rc<Mutex<SqliteConnection>>,
) {
    let mut interval = interval(Duration::from_hours(1));
    interval.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        interval.tick().await;
        if let Err(err) = f(db.clone()).await {
            error!("Error maintaining cache: {err:?}");
        }
    }
}

#[instrument(skip_all)]
async fn migrate(db: &mut SqliteConnection) -> Result<()> {
    sqlx::migrate!("../migrations").run(db).await?;
    info!("migrations applied");
    Ok(())
}

#[instrument(skip_all)]
pub async fn cache(file: &Path) -> Result<Rc<Mutex<SqliteConnection>>> {
    let mut db = open_db(file).await?;
    migrate(&mut db).await?;
    let db = Rc::new(Mutex::new(db));
    spawn::spawn_future(
        cache_maintainance(clean_images, db.clone()).instrument(info_span!("cache_maintainance")),
        "cache_maintainance",
    );
    Ok(db)
}

#[instrument]
async fn clean_images(db: Rc<Mutex<SqliteConnection>>) -> Result<()> {
    let res = query!("delete from image_cache where (added+7*24*60*60)<unixepoch()")
        .execute(&mut *db.lock().await)
        .await
        .context("deleting old images from cache")?;
    if res.rows_affected() > 0 {
        info!("removed {} images from cache", res.rows_affected());
    }
    Ok(())
}

pub async fn in_memory_db() -> SqliteConnection {
    let mut db = SqliteConnectOptions::new()
        .pragma("foreign_keys", "ON")
        .connect()
        .await
        .expect("in memory should always work");
    migrate(&mut db)
        .await
        .expect("applying migrations on clean db must work");
    db
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn apply_migrations_empty() {
        super::in_memory_db().await;
    }
}
