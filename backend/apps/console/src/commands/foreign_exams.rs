//! `foreign:generate-exams`: generates listening exams with the `claude` CLI (run by cron).
use app_config::{ConfigSource, DatabaseConfig};
use foreign::application::exam_generation::{self, ExamGenConfig};
use foreign::infrastructure::claude_cli::ClaudeCli;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DRY_RUN_FLAG: &str = "--dry-run";
const POOL_SIZE: u32 = 3; // one connection holds the advisory lock, the rest do the work

/// Small xorshift generator; scheduling only needs a non-constant pick, not cryptographic randomness.
fn seeded_rng() -> impl FnMut(usize) -> usize {
    let mut state = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0x9E37_79B9_7F4A_7C15, |d| d.as_nanos() as u64)
        | 1;
    move |n| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n.max(1) as u64) as usize
    }
}

pub async fn run(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let dry_run = match args {
        [] => false,
        [flag] if flag == DRY_RUN_FLAG => true,
        _ => return Err(format!("Usage: foreign:generate-exams [{DRY_RUN_FLAG}]").into()),
    };
    let source = ConfigSource::load()?;
    let cfg = ExamGenConfig::from_source(&source)?;
    let database = DatabaseConfig::from_source(&source)?;
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(POOL_SIZE)
        .connect_with(database.connect_options())
        .await?;
    let mut rng = seeded_rng();
    let result = if dry_run {
        dry(&pool, &mut rng).await
    } else {
        let model = ClaudeCli::new(
            cfg.claude_bin.clone(),
            cfg.claude_model.clone(),
            Duration::from_secs(cfg.timeout_secs),
        );
        let outcome = exam_generation::run_once(&pool, &model, &cfg, &chrono_now, &mut rng).await;
        outcome.map(|o| {
            if o.locked {
                println!("Another foreign:generate-exams run is active; nothing to do.");
            } else if let (Some(until), false) = (o.paused_until, o.hit_limit) {
                println!("Generator paused until {until}.");
            } else {
                println!(
                    "Manual: {} done, {} failed. Scheduled: {} created, {} failed.{}",
                    o.manual_done,
                    o.manual_failed,
                    o.cron_created,
                    o.cron_failed,
                    if o.hit_limit {
                        " Limit reached; generator paused."
                    } else {
                        ""
                    }
                );
            }
        })
    };
    pool.close().await;
    Ok(result?)
}

fn chrono_now() -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now()
}

async fn dry(pool: &sqlx::PgPool, rng: &mut dyn FnMut(usize) -> usize) -> Result<(), sqlx::Error> {
    match exam_generation::select_scheduled(pool, &[], rng).await? {
        Some(s) => println!(
            "Would generate: media {} \"{}\" level {}",
            s.media_id, s.title, s.level
        ),
        None => println!("No media to generate exams for."),
    }
    Ok(())
}
