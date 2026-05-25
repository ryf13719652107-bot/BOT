use anyhow::{Context, Result};
use crossbeam_queue::ArrayQueue;
use poly_bot_common::events::TelemetryRecord;
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use std::sync::Arc;
use std::time::Duration;
use tracing::{debug, error, info};
use uuid::Uuid;

const QUEUE_CAPACITY: usize = 10000;

pub struct TelemetryStore {
    pool: Pool<SqliteConnectionManager>,
    write_queue: Arc<ArrayQueue<TelemetryRecord>>,
}

impl TelemetryStore {
    pub fn new(db_path: &str) -> Result<Self> {
        let manager = SqliteConnectionManager::file(db_path).with_init(|conn| {
            conn.pragma_update(None, "journal_mode", "WAL")?;
            conn.pragma_update(None, "synchronous", "NORMAL")?;
            Ok(())
        });
        let pool = Pool::builder()
            .max_size(4)
            .build(manager)
            .context("Failed to create SQLite connection pool")?;

        {
            let conn = pool.get().context("Failed to get DB connection")?;
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS telemetry (
                    id TEXT PRIMARY KEY,
                    order_id TEXT NOT NULL,
                    target_address TEXT NOT NULL,
                    market TEXT NOT NULL,
                    t1_signal_captured_us INTEGER NOT NULL,
                    t2_parsed_us INTEGER NOT NULL,
                    t3_order_sent_us INTEGER NOT NULL,
                    t4_filled_us INTEGER NOT NULL,
                    expected_price REAL NOT NULL,
                    actual_price REAL NOT NULL,
                    slippage_pct REAL NOT NULL,
                    created_at TEXT DEFAULT (datetime('now'))
                );

                CREATE INDEX IF NOT EXISTS idx_telemetry_order_id ON telemetry(order_id);
                CREATE INDEX IF NOT EXISTS idx_telemetry_market ON telemetry(market);
                CREATE INDEX IF NOT EXISTS idx_telemetry_created_at ON telemetry(created_at);
                ",
            ).context("Failed to create telemetry tables")?;
        }

        info!("Telemetry database initialized at {}", db_path);

        Ok(Self {
            pool,
            write_queue: Arc::new(ArrayQueue::new(QUEUE_CAPACITY)),
        })
    }

    pub fn enqueue(&self, record: TelemetryRecord) {
        if self.write_queue.push(record).is_err() {
            error!("Telemetry write queue full, dropping record");
        }
    }

    pub async fn flush_loop(&self, interval_ms: u64) {
        let mut interval = tokio::time::interval(Duration::from_millis(interval_ms));
        loop {
            interval.tick().await;
            self.flush().await;
        }
    }

    pub async fn flush(&self) {
        let mut records = Vec::with_capacity(256);
        while let Some(record) = self.write_queue.pop() {
            records.push(record);
        }

        if records.is_empty() {
            return;
        }

        let pool = self.pool.clone();
        tokio::task::spawn_blocking(move || {
            if let Ok(conn) = pool.get() {
                for record in &records {
                    let id = Uuid::new_v4().to_string();
                    if let Err(e) = conn.execute(
                        "INSERT INTO telemetry (id, order_id, target_address, market, t1_signal_captured_us, t2_parsed_us, t3_order_sent_us, t4_filled_us, expected_price, actual_price, slippage_pct) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                        rusqlite::params![
                            id,
                            record.order_id,
                            record.target_address,
                            record.market,
                            record.t1_signal_captured_us,
                            record.t2_parsed_us,
                            record.t3_order_sent_us,
                            record.t4_filled_us,
                            record.expected_price,
                            record.actual_price,
                            record.slippage_pct,
                        ],
                    ) {
                        error!(error = %e, "Failed to insert telemetry record");
                    }
                }
                debug!(count = records.len(), "Telemetry records flushed");
            }
        })
        .await
        .ok();
    }

    pub fn get_recent_records(&self, limit: usize) -> Result<Vec<TelemetryRecord>> {
        let conn = self.pool.get().context("Failed to get DB connection")?;
        let mut stmt = conn.prepare(
            "SELECT order_id, target_address, market, t1_signal_captured_us, t2_parsed_us, t3_order_sent_us, t4_filled_us, expected_price, actual_price, slippage_pct FROM telemetry ORDER BY created_at DESC LIMIT ?1",
        )?;

        let records = stmt
            .query_map([limit], |row| {
                Ok(TelemetryRecord {
                    order_id: row.get(0)?,
                    target_address: row.get(1)?,
                    market: row.get(2)?,
                    t1_signal_captured_us: row.get(3)?,
                    t2_parsed_us: row.get(4)?,
                    t3_order_sent_us: row.get(5)?,
                    t4_filled_us: row.get(6)?,
                    expected_price: row.get(7)?,
                    actual_price: row.get(8)?,
                    slippage_pct: row.get(9)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()
            .context("Failed to query telemetry records")?;

        Ok(records)
    }

    pub fn get_avg_latency_us(&self, hours: u32) -> Result<f64> {
        let conn = self.pool.get().context("Failed to get DB connection")?;
        let mut stmt = conn.prepare(
            "SELECT AVG(t4_filled_us - t1_signal_captured_us) FROM telemetry WHERE created_at >= datetime('now', ?1)",
        )?;

        let offset = format!("-{} hours", hours);
        let avg: f64 = stmt.query_row([&offset], |row| row.get(0)).unwrap_or(0.0);
        Ok(avg)
    }

    pub fn get_avg_slippage(&self, hours: u32) -> Result<f64> {
        let conn = self.pool.get().context("Failed to get DB connection")?;
        let mut stmt = conn.prepare(
            "SELECT AVG(slippage_pct) FROM telemetry WHERE created_at >= datetime('now', ?1)",
        )?;

        let offset = format!("-{} hours", hours);
        let avg: f64 = stmt.query_row([&offset], |row| row.get(0)).unwrap_or(0.0);
        Ok(avg)
    }
}
