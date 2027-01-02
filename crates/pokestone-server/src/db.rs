//! Dual-backend storage layer for `pokestone-server`.
//!
//! - Production (`DATABASE_URL` set): PostgreSQL (e.g., Neon) via `deadpool-postgres` + `rustls`.
//! - Local dev & unit/integration tests: SQLite WAL mode via `rusqlite`.

use std::path::Path;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use deadpool_postgres::{Manager, ManagerConfig, Pool, RecyclingMethod};
use rusqlite::{Connection, TransactionBehavior};
use thiserror::Error;
use tokio::runtime::Handle;
use tokio_postgres::types::ToSql;
use tokio_postgres_rustls::MakeRustlsConnect;

const MIGRATION_001_INIT: &str = include_str!("../migrations/001_init.sql");
const MIGRATION_002_META: &str = include_str!("../migrations/002_meta_progression.sql");
const MIGRATION_003_EXPANSIONS: &str = include_str!("../migrations/003_expansions.sql");
const MIGRATION_004_PARTNER: &str = include_str!("../migrations/004_partner_pokemon.sql");
const MIGRATION_005_ANTICHEAT: &str = include_str!("../migrations/005_anticheat.sql");
const MIGRATION_006_QUESTS: &str = include_str!("../migrations/006_quest_system.sql");
const MIGRATION_007_TOWER_META: &str = include_str!("../migrations/007_tower_meta_loop.sql");
const MIGRATION_PG_001_INIT: &str = include_str!("../migrations_pg/001_init.sql");

/// Errors produced by the storage layer.
#[derive(Debug, Error)]
pub enum DbError {
    #[error("query returned no rows")]
    NotFound,
    #[error("sqlite error: {0}")]
    Sqlite(rusqlite::Error),
    #[error("postgres error: {0}")]
    Postgres(#[from] tokio_postgres::Error),
    #[error("postgres pool error: {0}")]
    Pool(String),
    #[error("invalid database configuration: {0}")]
    Config(String),
    #[error("data serialization error: {0}")]
    Serialization(String),
    #[error("filesystem error: {0}")]
    Io(#[from] std::io::Error),
    #[error("background task join error: {0}")]
    Join(#[from] tokio::task::JoinError),
    #[error("database mutex poisoned")]
    Poisoned,
}

impl From<rusqlite::Error> for DbError {
    fn from(err: rusqlite::Error) -> Self {
        match err {
            rusqlite::Error::QueryReturnedNoRows => Self::NotFound,
            other => Self::Sqlite(other),
        }
    }
}

/// Extension trait matching `rusqlite::OptionalExtension` for `Result<T, DbError>`.
pub trait OptionalExt<T> {
    fn optional(self) -> Result<Option<T>, DbError>;
}

impl<T> OptionalExt<T> for Result<T, DbError> {
    fn optional(self) -> Result<Option<T>, DbError> {
        match self {
            Ok(v) => Ok(Some(v)),
            Err(DbError::NotFound) => Ok(None),
            Err(err) => Err(err),
        }
    }
}

/// Typed SQL parameter bound uniformly on SQLite and PostgreSQL.
#[derive(Debug, Clone, Copy)]
pub enum DbParam<'a> {
    NullInt,
    NullText,
    Int(i64),
    Text(&'a str),
}

/// Conversion into a typed [`DbParam`] without moving caller values.
pub trait ToDbParam {
    fn to_db_param(&self) -> DbParam<'_>;
}

impl ToDbParam for i64 {
    fn to_db_param(&self) -> DbParam<'_> {
        DbParam::Int(*self)
    }
}

impl ToDbParam for i32 {
    fn to_db_param(&self) -> DbParam<'_> {
        DbParam::Int(i64::from(*self))
    }
}

impl ToDbParam for u32 {
    fn to_db_param(&self) -> DbParam<'_> {
        DbParam::Int(i64::from(*self))
    }
}

impl ToDbParam for usize {
    fn to_db_param(&self) -> DbParam<'_> {
        DbParam::Int(*self as i64)
    }
}

impl ToDbParam for u64 {
    fn to_db_param(&self) -> DbParam<'_> {
        DbParam::Int(*self as i64)
    }
}

impl ToDbParam for bool {
    fn to_db_param(&self) -> DbParam<'_> {
        DbParam::Int(if *self { 1 } else { 0 })
    }
}

impl ToDbParam for str {
    fn to_db_param(&self) -> DbParam<'_> {
        DbParam::Text(self)
    }
}

impl ToDbParam for String {
    fn to_db_param(&self) -> DbParam<'_> {
        DbParam::Text(self.as_str())
    }
}

impl<T: ToDbParam + ?Sized> ToDbParam for &T {
    fn to_db_param(&self) -> DbParam<'_> {
        (*self).to_db_param()
    }
}

impl ToDbParam for Option<i64> {
    fn to_db_param(&self) -> DbParam<'_> {
        match self {
            Some(v) => DbParam::Int(*v),
            None => DbParam::NullInt,
        }
    }
}

impl ToDbParam for Option<i32> {
    fn to_db_param(&self) -> DbParam<'_> {
        match self {
            Some(v) => DbParam::Int(i64::from(*v)),
            None => DbParam::NullInt,
        }
    }
}

impl ToDbParam for Option<u32> {
    fn to_db_param(&self) -> DbParam<'_> {
        match self {
            Some(v) => DbParam::Int(i64::from(*v)),
            None => DbParam::NullInt,
        }
    }
}

impl ToDbParam for Option<String> {
    fn to_db_param(&self) -> DbParam<'_> {
        match self {
            Some(s) => DbParam::Text(s.as_str()),
            None => DbParam::NullText,
        }
    }
}

impl ToDbParam for Option<&str> {
    fn to_db_param(&self) -> DbParam<'_> {
        match self {
            Some(s) => DbParam::Text(s),
            None => DbParam::NullText,
        }
    }
}

/// Builds a `&[DbParam<'_>]` slice ergonomically, analogous to `rusqlite::params![]`.
#[macro_export]
macro_rules! db_params {
    () => {
        &[] as &[$crate::db::DbParam<'_>]
    };
    ($($param:expr),+ $(,)?) => {
        &[$($crate::db::ToDbParam::to_db_param(&$param)),+] as &[$crate::db::DbParam<'_>]
    };
}

/// Row abstraction returned by SQLite or PostgreSQL queries.
pub enum DbRow<'a> {
    Sqlite(&'a rusqlite::Row<'a>),
    Postgres(&'a tokio_postgres::Row),
}

/// Typed column extractor for [`DbRow`].
pub trait FromDbRow: Sized {
    fn from_db_row(row: &DbRow<'_>, idx: usize) -> Result<Self, DbError>;
}

impl DbRow<'_> {
    pub fn get<T: FromDbRow>(&self, idx: usize) -> Result<T, DbError> {
        T::from_db_row(self, idx)
    }
}

impl FromDbRow for i64 {
    fn from_db_row(row: &DbRow<'_>, idx: usize) -> Result<Self, DbError> {
        match row {
            DbRow::Sqlite(r) => r.get(idx).map_err(DbError::from),
            DbRow::Postgres(r) => r
                .try_get::<_, i64>(idx)
                .or_else(|_| r.try_get::<_, i32>(idx).map(i64::from))
                .map_err(DbError::Postgres),
        }
    }
}

impl FromDbRow for Option<i64> {
    fn from_db_row(row: &DbRow<'_>, idx: usize) -> Result<Self, DbError> {
        match row {
            DbRow::Sqlite(r) => r.get(idx).map_err(DbError::from),
            DbRow::Postgres(r) => r
                .try_get::<_, Option<i64>>(idx)
                .or_else(|_| r.try_get::<_, Option<i32>>(idx).map(|v| v.map(i64::from)))
                .map_err(DbError::Postgres),
        }
    }
}

impl FromDbRow for String {
    fn from_db_row(row: &DbRow<'_>, idx: usize) -> Result<Self, DbError> {
        match row {
            DbRow::Sqlite(r) => r.get(idx).map_err(DbError::from),
            DbRow::Postgres(r) => r.try_get(idx).map_err(DbError::Postgres),
        }
    }
}

impl FromDbRow for Option<String> {
    fn from_db_row(row: &DbRow<'_>, idx: usize) -> Result<Self, DbError> {
        match row {
            DbRow::Sqlite(r) => r.get(idx).map_err(DbError::from),
            DbRow::Postgres(r) => r.try_get(idx).map_err(DbError::Postgres),
        }
    }
}

enum PgBind<'a> {
    NullInt(Option<i64>),
    NullText(Option<&'a str>),
    Int(i64),
    Text(&'a str),
}

impl<'a> PgBind<'a> {
    fn as_to_sql(&self) -> &(dyn ToSql + Sync) {
        match self {
            Self::NullInt(v) => v,
            Self::NullText(v) => v,
            Self::Int(v) => v,
            Self::Text(v) => v,
        }
    }
}

fn to_pg_binds<'a>(params: &[DbParam<'a>]) -> Vec<PgBind<'a>> {
    params
        .iter()
        .map(|p| match *p {
            DbParam::NullInt => PgBind::NullInt(None),
            DbParam::NullText => PgBind::NullText(None),
            DbParam::Int(v) => PgBind::Int(v),
            DbParam::Text(s) => PgBind::Text(s),
        })
        .collect()
}

fn to_sqlite_values<'a>(params: &[DbParam<'a>]) -> Vec<rusqlite::types::ToSqlOutput<'a>> {
    params
        .iter()
        .map(|p| {
            rusqlite::types::ToSqlOutput::Borrowed(match *p {
                DbParam::NullInt | DbParam::NullText => rusqlite::types::ValueRef::Null,
                DbParam::Int(v) => rusqlite::types::ValueRef::Integer(v),
                DbParam::Text(s) => rusqlite::types::ValueRef::Text(s.as_bytes()),
            })
        })
        .collect()
}

/// Converts SQLite positional placeholders (`?1`, `?2`, or `?`) into PostgreSQL (`$1`, `$2`, ...),
/// leaving single-quoted string literals untouched.
pub fn translate_placeholders_to_pg(sql: &str) -> String {
    let bytes = sql.as_bytes();
    let mut out = String::with_capacity(sql.len() + 8);
    let mut i = 0;
    let mut in_single_quote = false;
    let mut next_positional: usize = 1;

    while i < bytes.len() {
        if in_single_quote {
            let scalar = sql[i..].chars().next().unwrap();
            out.push(scalar);
            if scalar == '\'' {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    out.push('\'');
                    i += 2;
                    continue;
                }
                in_single_quote = false;
            }
            i += scalar.len_utf8();
            continue;
        }

        let ch = bytes[i] as char;
        if ch == '\'' {
            in_single_quote = true;
            out.push(ch);
            i += 1;
            continue;
        }

        if ch == '?' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            out.push('$');
            if end > start {
                out.push_str(&sql[start..end]);
                i = end;
            } else {
                out.push_str(&next_positional.to_string());
                next_positional += 1;
                i += 1;
            }
            continue;
        }

        // Copy full UTF-8 scalar value safely.
        let scalar = sql[i..].chars().next().unwrap();
        out.push(scalar);
        i += scalar.len_utf8();
    }

    out
}

/// Removes query parameters unsupported by `tokio-postgres` (such as Neon's `channel_binding`).
fn sanitize_postgres_url(url: &str) -> String {
    let Some((base, query)) = url.split_once('?') else {
        return url.to_string();
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|kv| {
            let key = kv.split('=').next().unwrap_or("");
            !key.is_empty() && !key.eq_ignore_ascii_case("channel_binding")
        })
        .collect();
    if kept.is_empty() {
        base.to_string()
    } else {
        format!("{base}?{}", kept.join("&"))
    }
}

/// Shared query interface implemented by both [`DbConn`] and [`DbTx`].
pub trait DbQuery {
    fn execute(&self, sql: &str, params: &[DbParam<'_>]) -> Result<usize, DbError>;

    fn query_row<T, F>(&self, sql: &str, params: &[DbParam<'_>], f: F) -> Result<T, DbError>
    where
        F: FnOnce(&DbRow<'_>) -> Result<T, DbError>;

    fn query_opt<T, F>(
        &self,
        sql: &str,
        params: &[DbParam<'_>],
        f: F,
    ) -> Result<Option<T>, DbError>
    where
        F: FnOnce(&DbRow<'_>) -> Result<T, DbError>,
    {
        self.query_row(sql, params, f).optional()
    }

    fn query_map<T, F>(&self, sql: &str, params: &[DbParam<'_>], f: F) -> Result<Vec<T>, DbError>
    where
        F: FnMut(&DbRow<'_>) -> Result<T, DbError>;
}

/// Active connection handed to closures inside [`Db::call`].
pub enum DbConn<'a> {
    Sqlite(&'a mut Connection),
    Postgres {
        client: deadpool_postgres::Object,
        handle: Handle,
    },
}

impl DbConn<'_> {
    /// Starts a transaction (`BEGIN IMMEDIATE` on SQLite, `BEGIN` on PostgreSQL).
    pub fn transaction(&mut self) -> Result<DbTx<'_>, DbError> {
        self.transaction_immediate()
    }

    /// Starts an authoritative write transaction (`BEGIN IMMEDIATE` on SQLite, `BEGIN` on PostgreSQL).
    pub fn transaction_immediate(&mut self) -> Result<DbTx<'_>, DbError> {
        match self {
            Self::Sqlite(conn) => {
                let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
                Ok(DbTx::Sqlite(Some(tx)))
            }
            Self::Postgres { client, handle } => {
                let tx = handle.block_on(client.transaction())?;
                Ok(DbTx::Postgres {
                    tx: Some(tx),
                    handle: handle.clone(),
                })
            }
        }
    }
}

impl DbQuery for DbConn<'_> {
    fn execute(&self, sql: &str, params: &[DbParam<'_>]) -> Result<usize, DbError> {
        match self {
            Self::Sqlite(conn) => {
                let vals = to_sqlite_values(params);
                let refs: Vec<&dyn rusqlite::ToSql> =
                    vals.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
                conn.execute(sql, refs.as_slice()).map_err(DbError::from)
            }
            Self::Postgres { client, handle } => {
                let pg_sql = translate_placeholders_to_pg(sql);
                let binds = to_pg_binds(params);
                let refs: Vec<&(dyn ToSql + Sync)> = binds.iter().map(PgBind::as_to_sql).collect();
                let count = handle.block_on(client.execute(&pg_sql, &refs))?;
                Ok(count as usize)
            }
        }
    }

    fn query_row<T, F>(&self, sql: &str, params: &[DbParam<'_>], f: F) -> Result<T, DbError>
    where
        F: FnOnce(&DbRow<'_>) -> Result<T, DbError>,
    {
        match self {
            Self::Sqlite(conn) => {
                let vals = to_sqlite_values(params);
                let refs: Vec<&dyn rusqlite::ToSql> =
                    vals.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
                let mut stmt = conn.prepare(sql)?;
                let mut rows = stmt.query(refs.as_slice())?;
                match rows.next()? {
                    Some(row) => f(&DbRow::Sqlite(row)),
                    None => Err(DbError::NotFound),
                }
            }
            Self::Postgres { client, handle } => {
                let pg_sql = translate_placeholders_to_pg(sql);
                let binds = to_pg_binds(params);
                let refs: Vec<&(dyn ToSql + Sync)> = binds.iter().map(PgBind::as_to_sql).collect();
                let maybe = handle.block_on(client.query_opt(&pg_sql, &refs))?;
                match maybe {
                    Some(row) => f(&DbRow::Postgres(&row)),
                    None => Err(DbError::NotFound),
                }
            }
        }
    }

    fn query_map<T, F>(&self, sql: &str, params: &[DbParam<'_>], mut f: F) -> Result<Vec<T>, DbError>
    where
        F: FnMut(&DbRow<'_>) -> Result<T, DbError>,
    {
        match self {
            Self::Sqlite(conn) => {
                let vals = to_sqlite_values(params);
                let refs: Vec<&dyn rusqlite::ToSql> =
                    vals.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
                let mut stmt = conn.prepare(sql)?;
                let mut rows = stmt.query(refs.as_slice())?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    out.push(f(&DbRow::Sqlite(row))?);
                }
                Ok(out)
            }
            Self::Postgres { client, handle } => {
                let pg_sql = translate_placeholders_to_pg(sql);
                let binds = to_pg_binds(params);
                let refs: Vec<&(dyn ToSql + Sync)> = binds.iter().map(PgBind::as_to_sql).collect();
                let rows = handle.block_on(client.query(&pg_sql, &refs))?;
                let mut out = Vec::with_capacity(rows.len());
                for row in &rows {
                    out.push(f(&DbRow::Postgres(row))?);
                }
                Ok(out)
            }
        }
    }
}

/// Active database transaction. Rolls back deterministically on drop unless [`DbTx::commit`] is called.
pub enum DbTx<'a> {
    Sqlite(Option<rusqlite::Transaction<'a>>),
    Postgres {
        tx: Option<deadpool_postgres::Transaction<'a>>,
        handle: Handle,
    },
}

impl DbTx<'_> {
    /// Serializes concurrent write transactions for `account_id` across both backends.
    /// SQLite already holds a database-wide write lock via `BEGIN IMMEDIATE`;
    /// PostgreSQL acquires a transaction-scoped advisory lock (`pg_advisory_xact_lock`).
    pub fn lock_account(&self, account_id: i64) -> Result<(), DbError> {
        match self {
            Self::Sqlite(_) => Ok(()),
            Self::Postgres { tx, handle } => {
                let tx = tx.as_ref().expect("active postgres tx");
                handle.block_on(tx.execute("SELECT pg_advisory_xact_lock($1)", &[&account_id]))?;
                Ok(())
            }
        }
    }

    /// Acquires transaction-scoped locks for two accounts in deterministic ascending order
    /// to prevent deadlocks on PostgreSQL.
    pub fn lock_accounts_ordered(&self, a: i64, b: i64) -> Result<(), DbError> {
        if a == b {
            self.lock_account(a)
        } else {
            let (lo, hi) = if a < b { (a, b) } else { (b, a) };
            self.lock_account(lo)?;
            self.lock_account(hi)
        }
    }

    pub fn commit(mut self) -> Result<(), DbError> {
        match &mut self {
            Self::Sqlite(tx) => {
                if let Some(tx) = tx.take() {
                    tx.commit()?;
                }
                Ok(())
            }
            Self::Postgres { tx, handle } => {
                if let Some(tx) = tx.take() {
                    handle.block_on(tx.commit())?;
                }
                Ok(())
            }
        }
    }
}

impl Drop for DbTx<'_> {
    fn drop(&mut self) {
        if let Self::Postgres { tx, handle } = self {
            if let Some(tx) = tx.take() {
                let _ = handle.block_on(tx.rollback());
            }
        }
    }
}

impl DbQuery for DbTx<'_> {
    fn execute(&self, sql: &str, params: &[DbParam<'_>]) -> Result<usize, DbError> {
        match self {
            Self::Sqlite(tx) => {
                let tx = tx.as_ref().expect("active sqlite tx");
                let vals = to_sqlite_values(params);
                let refs: Vec<&dyn rusqlite::ToSql> =
                    vals.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
                tx.execute(sql, refs.as_slice()).map_err(DbError::from)
            }
            Self::Postgres { tx, handle } => {
                let tx = tx.as_ref().expect("active postgres tx");
                let pg_sql = translate_placeholders_to_pg(sql);
                let binds = to_pg_binds(params);
                let refs: Vec<&(dyn ToSql + Sync)> = binds.iter().map(PgBind::as_to_sql).collect();
                let count = handle.block_on(tx.execute(&pg_sql, &refs))?;
                Ok(count as usize)
            }
        }
    }

    fn query_row<T, F>(&self, sql: &str, params: &[DbParam<'_>], f: F) -> Result<T, DbError>
    where
        F: FnOnce(&DbRow<'_>) -> Result<T, DbError>,
    {
        match self {
            Self::Sqlite(tx) => {
                let tx = tx.as_ref().expect("active sqlite tx");
                let vals = to_sqlite_values(params);
                let refs: Vec<&dyn rusqlite::ToSql> =
                    vals.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
                let mut stmt = tx.prepare(sql)?;
                let mut rows = stmt.query(refs.as_slice())?;
                match rows.next()? {
                    Some(row) => f(&DbRow::Sqlite(row)),
                    None => Err(DbError::NotFound),
                }
            }
            Self::Postgres { tx, handle } => {
                let tx = tx.as_ref().expect("active postgres tx");
                let pg_sql = translate_placeholders_to_pg(sql);
                let binds = to_pg_binds(params);
                let refs: Vec<&(dyn ToSql + Sync)> = binds.iter().map(PgBind::as_to_sql).collect();
                let maybe = handle.block_on(tx.query_opt(&pg_sql, &refs))?;
                match maybe {
                    Some(row) => f(&DbRow::Postgres(&row)),
                    None => Err(DbError::NotFound),
                }
            }
        }
    }

    fn query_map<T, F>(&self, sql: &str, params: &[DbParam<'_>], mut f: F) -> Result<Vec<T>, DbError>
    where
        F: FnMut(&DbRow<'_>) -> Result<T, DbError>,
    {
        match self {
            Self::Sqlite(tx) => {
                let tx = tx.as_ref().expect("active sqlite tx");
                let vals = to_sqlite_values(params);
                let refs: Vec<&dyn rusqlite::ToSql> =
                    vals.iter().map(|v| v as &dyn rusqlite::ToSql).collect();
                let mut stmt = tx.prepare(sql)?;
                let mut rows = stmt.query(refs.as_slice())?;
                let mut out = Vec::new();
                while let Some(row) = rows.next()? {
                    out.push(f(&DbRow::Sqlite(row))?);
                }
                Ok(out)
            }
            Self::Postgres { tx, handle } => {
                let tx = tx.as_ref().expect("active postgres tx");
                let pg_sql = translate_placeholders_to_pg(sql);
                let binds = to_pg_binds(params);
                let refs: Vec<&(dyn ToSql + Sync)> = binds.iter().map(PgBind::as_to_sql).collect();
                let rows = handle.block_on(tx.query(&pg_sql, &refs))?;
                let mut out = Vec::with_capacity(rows.len());
                for row in &rows {
                    out.push(f(&DbRow::Postgres(row))?);
                }
                Ok(out)
            }
        }
    }
}

#[derive(Clone)]
enum Backend {
    Sqlite(Arc<Mutex<Connection>>),
    Postgres(Pool),
}

/// Thread-safe database handle supporting SQLite WAL (local/tests) and PostgreSQL (Neon/Render).
#[derive(Clone)]
pub struct Db {
    backend: Backend,
}

impl Db {
    /// Opens (or creates) a file-backed SQLite database in WAL mode and runs migrations.
    pub fn open_file(path: impl AsRef<Path>) -> Result<Self, DbError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        Self::configure_and_migrate_sqlite(conn)
    }

    /// Opens an in-memory SQLite database (primarily for tests) and runs migrations.
    pub fn open_in_memory() -> Result<Self, DbError> {
        let conn = Connection::open_in_memory()?;
        Self::configure_and_migrate_sqlite(conn)
    }

    /// Connects to a PostgreSQL database (including Neon over rustls TLS) and ensures schema exists.
    pub async fn open_postgres(database_url: &str) -> Result<Self, DbError> {
        #[allow(deprecated)]
        let crypto_provider = Arc::new(rustls::crypto::ring::default_provider());

        let sanitized = sanitize_postgres_url(database_url.trim());
        let pg_config = tokio_postgres::Config::from_str(&sanitized)
            .map_err(|e| DbError::Config(e.to_string()))?;

        let root_store = rustls::RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        let tls_config = rustls::ClientConfig::builder_with_provider(crypto_provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| DbError::Config(e.to_string()))?
            .with_root_certificates(root_store)
            .with_no_client_auth();
        let tls = MakeRustlsConnect::new(tls_config);

        let mgr_config = ManagerConfig {
            recycling_method: RecyclingMethod::Verified,
        };
        let manager = Manager::from_config(pg_config, tls, mgr_config);
        let pool = Pool::builder(manager)
            .max_size(4)
            .wait_timeout(Some(Duration::from_secs(20)))
            .create_timeout(Some(Duration::from_secs(20)))
            .recycle_timeout(Some(Duration::from_secs(10)))
            .runtime(deadpool_postgres::Runtime::Tokio1)
            .build()
            .map_err(|e| DbError::Pool(e.to_string()))?;

        let client = pool.get().await.map_err(|e| DbError::Pool(e.to_string()))?;
        client.batch_execute(MIGRATION_PG_001_INIT).await?;
        client
            .batch_execute(
                "ALTER TABLE accounts ADD COLUMN IF NOT EXISTS equipped_partner_dex_id BIGINT NOT NULL DEFAULT 0;
                 ALTER TABLE accounts ADD COLUMN IF NOT EXISTS equipped_partner_shiny BIGINT NOT NULL DEFAULT 0;
                 ALTER TABLE challenge_quests ADD COLUMN IF NOT EXISTS params_json TEXT NOT NULL DEFAULT '{}';
                 ALTER TABLE tower_runs ADD COLUMN IF NOT EXISTS starters_json TEXT NOT NULL DEFAULT '[]';
                 ALTER TABLE tower_runs ADD COLUMN IF NOT EXISTS luck_score BIGINT NOT NULL DEFAULT 0;
                 ALTER TABLE tower_runs ADD COLUMN IF NOT EXISTS rerolls_remaining BIGINT NOT NULL DEFAULT 1;",
            )
            .await?;

        Ok(Self {
            backend: Backend::Postgres(pool),
        })
    }

    fn configure_and_migrate_sqlite(mut conn: Connection) -> Result<Self, DbError> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA busy_timeout = 5000;
             PRAGMA foreign_keys = ON;
             PRAGMA synchronous = NORMAL;",
        )?;
        conn.execute_batch(MIGRATION_001_INIT)?;
        let user_version: i64 = conn.query_row("PRAGMA user_version;", [], |row| row.get(0))?;
        if user_version < 2 {
            // Guard against partially-migrated DBs that already have `dust` on `accounts`.
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let has_dust: bool = tx
                .prepare("PRAGMA table_info(accounts);")?
                .query_map([], |row| row.get::<_, String>(1))?
                .filter_map(Result::ok)
                .any(|col| col == "dust");
            if !has_dust {
                tx.execute_batch(MIGRATION_002_META)?;
            }
            tx.execute_batch("PRAGMA user_version = 2;")?;
            tx.commit()?;
        }
        if user_version < 3 {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let has_title: bool = tx
                .prepare("PRAGMA table_info(accounts);")?
                .query_map([], |row| row.get::<_, String>(1))?
                .filter_map(Result::ok)
                .any(|col| col == "equipped_title");
            if !has_title {
                tx.execute_batch(MIGRATION_003_EXPANSIONS)?;
            }
            tx.execute_batch("PRAGMA user_version = 3;")?;
            tx.commit()?;
        }
        if user_version < 4 {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let has_partner: bool = tx
                .prepare("PRAGMA table_info(accounts);")?
                .query_map([], |row| row.get::<_, String>(1))?
                .filter_map(Result::ok)
                .any(|col| col == "equipped_partner_dex_id");
            if !has_partner {
                tx.execute_batch(MIGRATION_004_PARTNER)?;
            }
            tx.execute_batch("PRAGMA user_version = 4;")?;
            tx.commit()?;
        }
        if user_version < 5 {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            tx.execute_batch(MIGRATION_005_ANTICHEAT)?;
            tx.execute_batch("PRAGMA user_version = 5;")?;
            tx.commit()?;
        }
        if user_version < 6 {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let has_params_json: bool = tx
                .prepare("PRAGMA table_info(challenge_quests);")?
                .query_map([], |row| row.get::<_, String>(1))?
                .filter_map(Result::ok)
                .any(|col| col == "params_json");
            if !has_params_json {
                tx.execute_batch(MIGRATION_006_QUESTS)?;
            } else {
                // Apply CREATE TABLE IF NOT EXISTS statements idempotently without duplicate ALTER.
                let without_alter = MIGRATION_006_QUESTS
                    .lines()
                    .filter(|l| !l.trim_start().starts_with("ALTER TABLE challenge_quests"))
                    .collect::<Vec<_>>()
                    .join("\n");
                tx.execute_batch(&without_alter)?;
            }
            tx.execute_batch("PRAGMA user_version = 6;")?;
            tx.commit()?;
        }
        if user_version < 7 {
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let has_starters_json: bool = tx
                .prepare("PRAGMA table_info(tower_runs);")?
                .query_map([], |row| row.get::<_, String>(1))?
                .filter_map(Result::ok)
                .any(|col| col == "starters_json");
            if !has_starters_json {
                tx.execute_batch(MIGRATION_007_TOWER_META)?;
            } else {
                let without_alter = MIGRATION_007_TOWER_META
                    .lines()
                    .filter(|l| !l.trim_start().starts_with("ALTER TABLE tower_runs"))
                    .collect::<Vec<_>>()
                    .join("\n");
                tx.execute_batch(&without_alter)?;
            }
            tx.execute_batch("PRAGMA user_version = 7;")?;
            tx.commit()?;
        }
        // Idempotent guard for local DBs that reached v5 before 004_partner_pokemon was applied.
        let has_partner_post: bool = conn
            .prepare("PRAGMA table_info(accounts);")?
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(Result::ok)
            .any(|col| col == "equipped_partner_dex_id");
        if !has_partner_post {
            conn.execute_batch(MIGRATION_004_PARTNER)?;
        }
        Ok(Self {
            backend: Backend::Sqlite(Arc::new(Mutex::new(conn))),
        })
    }

    /// Returns `"postgres"` or `"sqlite"` for startup logs / diagnostics.
    pub fn backend_name(&self) -> &'static str {
        match self.backend {
            Backend::Sqlite(_) => "sqlite",
            Backend::Postgres(_) => "postgres",
        }
    }

    /// Executes a database closure on Tokio's blocking pool against either SQLite or PostgreSQL.
    pub async fn call<F, T>(&self, f: F) -> Result<T, DbError>
    where
        F: FnOnce(&mut DbConn<'_>) -> Result<T, DbError> + Send + 'static,
        T: Send + 'static,
    {
        match &self.backend {
            Backend::Sqlite(conn) => {
                let conn = Arc::clone(conn);
                tokio::task::spawn_blocking(move || {
                    let mut guard = conn.lock().map_err(|_| DbError::Poisoned)?;
                    let mut db_conn = DbConn::Sqlite(&mut guard);
                    f(&mut db_conn)
                })
                .await?
            }
            Backend::Postgres(pool) => {
                let client = pool.get().await.map_err(|e| DbError::Pool(e.to_string()))?;
                let handle = Handle::current();
                tokio::task::spawn_blocking(move || {
                    let _enter = handle.enter();
                    let mut db_conn = DbConn::Postgres {
                        client,
                        handle: handle.clone(),
                    };
                    f(&mut db_conn)
                })
                .await?
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_translation_preserves_quotes_and_rewrites_params() {
        assert_eq!(
            translate_placeholders_to_pg(
                "SELECT * FROM accounts WHERE id = ?1 AND nickname = 'who?2''s?' AND gold >= ?10;"
            ),
            "SELECT * FROM accounts WHERE id = $1 AND nickname = 'who?2''s?' AND gold >= $10;"
        );
        assert_eq!(
            translate_placeholders_to_pg("SELECT ? , ?"),
            "SELECT $1 , $2"
        );
    }

    #[test]
    fn sanitize_strips_channel_binding_only() {
        assert_eq!(
            sanitize_postgres_url(
                "postgresql://u:p@ep-x.neon.tech/neondb?channel_binding=require&sslmode=require"
            ),
            "postgresql://u:p@ep-x.neon.tech/neondb?sslmode=require"
        );
        assert_eq!(
            sanitize_postgres_url("postgresql://u:p@ep-x.neon.tech/neondb?channel_binding=require"),
            "postgresql://u:p@ep-x.neon.tech/neondb"
        );
    }
}
