use rusqlite::{params, Connection, TransactionBehavior};
use uuid::Uuid;

use super::models::{MemoryError, MemoryResult, SCHEMA_VERSION};

pub(super) const APPLICATION_ID: i32 = 0x53594E43; // SYNC

pub(super) fn migrate(connection: &mut Connection, now: i64) -> MemoryResult<()> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version: i32 = transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let application_id: i32 =
        transaction.pragma_query_value(None, "application_id", |row| row.get(0))?;

    if version > SCHEMA_VERSION {
        return Err(MemoryError::UnsupportedSchema {
            found: version,
            supported: SCHEMA_VERSION,
        });
    }

    match version {
        0 if application_id == 0 => {
            let has_objects: bool = transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name NOT GLOB 'sqlite_*')",
                [],
                |row| row.get(0),
            )?;
            if has_objects {
                return Err(MemoryError::InvalidSchema);
            }
            transaction.execute_batch(include_str!("schema_v1.sql"))?;
            let id = Uuid::new_v4().to_string();
            transaction.execute(
                "INSERT INTO devices (id, created_at_utc_ms) VALUES (?1, ?2)",
                params![id, now],
            )?;
            transaction.execute(
                "INSERT INTO memory_settings (singleton, local_device_id) VALUES (1, ?1)",
                [&id],
            )?;
            transaction.pragma_update(None, "application_id", APPLICATION_ID)?;
            transaction.pragma_update(None, "user_version", 1)?;
        }
        1..=SCHEMA_VERSION if application_id == APPLICATION_ID => {}
        _ => return Err(MemoryError::InvalidSchema),
    }
    if version < 2 {
        transaction.execute_batch(include_str!("schema_v2.sql"))?;
    }
    if version < 3 {
        transaction.execute_batch(include_str!("schema_v3.sql"))?;
    }
    if version < 4 {
        transaction.execute_batch(include_str!("schema_v4.sql"))?;
    }
    if version < 5 {
        transaction.execute_batch(include_str!("schema_v5.sql"))?;
    }
    if version < 6 {
        transaction.execute_batch(include_str!("schema_v6.sql"))?;
        transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    transaction.commit()?;
    Ok(())
}
