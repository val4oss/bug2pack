use b2p_store::annotation_migrations;
use rusqlite::Connection;

#[test]
fn empty_database_migrates_to_latest() {
    let mut conn = Connection::open_in_memory().expect("open db");
    let version: i64 = conn
        .query_row("PRAGMA user_version;", [], |row| row.get(0))
        .expect("user_version");
    assert_eq!(version, 0);

    let migrations = annotation_migrations();
    migrations
        .to_latest(&mut conn)
        .expect("migration to latest succeeds");

    let version: i64 = conn
        .query_row("PRAGMA user_version;", [], |row| row.get(0))
        .expect("user_version");
    assert_eq!(version, 1);

    // Verify recent_search table exists and can accept rows
    conn.execute(
        "INSERT INTO recent_search (query, used_at) VALUES (?1, ?2);",
        rusqlite::params!["curl crash", "2024-01-01T00:00:00Z"],
    )
    .expect("insert row into recent_search");

    let count: i64 = conn
        .query_row("SELECT count(*) FROM recent_search;", [], |row| row.get(0))
        .expect("count rows");
    assert_eq!(count, 1);
}

#[test]
fn data_persists_across_migrations() {
    let mut conn = Connection::open_in_memory().expect("open db");
    let migrations = annotation_migrations();

    // Migrate to version 1
    migrations.to_version(&mut conn, 1).expect("migrate to v1");

    conn.execute(
        "INSERT INTO recent_search (query, used_at) VALUES (?1, ?2);",
        rusqlite::params!["bsc#12345", "2024-01-01T12:00:00Z"],
    )
    .expect("insert row");

    // Migrate to latest (idempotent, no data loss)
    migrations.to_latest(&mut conn).expect("migrate to latest");

    let query: String = conn
        .query_row("SELECT query FROM recent_search WHERE id = 1;", [], |row| {
            row.get(0)
        })
        .expect("query row");
    assert_eq!(query, "bsc#12345");
}
