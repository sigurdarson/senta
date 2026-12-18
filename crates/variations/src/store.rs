//! The daemon's state, in an embedded SQLite database (decisions 0011 and 0033).
//!
//! The schema has a version number. Each migration runs once, in order, inside a transaction, so a
//! crash part-way through leaves the database at the previous version.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};

/// Each entry upgrades the schema by one version. Entries are never edited once released.
const MIGRATIONS: &[&str] = &[
    "CREATE TABLE copies (
        id TEXT PRIMARY KEY,
        repo TEXT NOT NULL,
        path TEXT NOT NULL UNIQUE,
        base TEXT NOT NULL,
        state TEXT NOT NULL CHECK (state IN ('creating', 'ready', 'removing')),
        created_at INTEGER NOT NULL
    );",
    "CREATE TABLE processes (
        id TEXT PRIMARY KEY,
        leader INTEGER NOT NULL,
        program TEXT NOT NULL,
        started_at INTEGER NOT NULL
    );",
    "CREATE TABLE sessions (
        id TEXT PRIMARY KEY REFERENCES copies (id) ON DELETE CASCADE,
        agent TEXT NOT NULL,
        project TEXT NOT NULL,
        base TEXT NOT NULL,
        agent_session TEXT,
        turns INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL
    );",
    "ALTER TABLE sessions ADD COLUMN forked_from TEXT;",
    "CREATE TABLE kept (
        session TEXT NOT NULL REFERENCES sessions (id) ON DELETE CASCADE,
        snapshot TEXT NOT NULL,
        name TEXT NOT NULL,
        kept_at INTEGER NOT NULL,
        PRIMARY KEY (session, snapshot)
    );",
    "ALTER TABLE kept ADD COLUMN promoted_branch TEXT;
     ALTER TABLE kept ADD COLUMN promoted_url TEXT;",
    "ALTER TABLE sessions ADD COLUMN title TEXT;",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyState {
    /// Recorded before the copy is made, so a crash during creation can be cleaned up.
    Creating,
    Ready,
    /// Recorded before the copy is removed, so a crash during removal can be finished.
    Removing,
}

impl CopyState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Creating => "creating",
            Self::Ready => "ready",
            Self::Removing => "removing",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "creating" => Some(Self::Creating),
            "ready" => Some(Self::Ready),
            "removing" => Some(Self::Removing),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyRecord {
    pub id: String,
    pub repo: PathBuf,
    pub path: PathBuf,
    pub base: String,
    pub state: CopyState,
    pub created_at_ms: i64,
}

#[derive(Debug)]
pub enum StoreError {
    Database(rusqlite::Error),
    /// A path that is not valid Unicode, which the store cannot record faithfully.
    Path(PathBuf),
    /// A stored value the store does not recognise, which means the database was changed outside it.
    Corrupt(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Database(error) => write!(f, "state database: {error}"),
            Self::Path(path) => write!(f, "path is not valid Unicode: {}", path.display()),
            Self::Corrupt(what) => write!(f, "state database holds an unexpected value: {what}"),
        }
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

pub struct Store {
    connection: Connection,
}

fn text(path: &Path) -> Result<&str, StoreError> {
    path.to_str()
        .ok_or_else(|| StoreError::Path(path.to_path_buf()))
}

impl Store {
    /// Opens the database at `path`, creating it if needed, and brings its schema up to date.
    ///
    /// # Errors
    /// If the database cannot be opened or migrated, or its schema is newer than this code.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let mut connection = Connection::open(path)?;
        connection.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        migrate(&mut connection)?;
        Ok(Self { connection })
    }

    /// # Errors
    /// If the database cannot be read or written.
    pub fn schema_version(&self) -> Result<usize, StoreError> {
        current_version(&self.connection)
    }

    /// # Errors
    /// If the database cannot be read or written.
    pub fn insert_copy(&self, copy: &CopyRecord) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO copies (id, repo, path, base, state, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                copy.id,
                text(&copy.repo)?,
                text(&copy.path)?,
                copy.base,
                copy.state.as_str(),
                copy.created_at_ms
            ],
        )?;
        Ok(())
    }

    /// # Errors
    /// If the database cannot be read or written.
    pub fn set_copy_state(&self, id: &str, state: CopyState) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE copies SET state = ?1 WHERE id = ?2",
            params![state.as_str(), id],
        )?;
        Ok(())
    }

    /// # Errors
    /// If the database cannot be read or written.
    pub fn delete_copy(&self, id: &str) -> Result<(), StoreError> {
        self.connection
            .execute("DELETE FROM copies WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// # Errors
    /// If the database cannot be read or written.
    pub fn copy(&self, id: &str) -> Result<Option<CopyRecord>, StoreError> {
        self.connection
            .query_row(
                "SELECT id, repo, path, base, state, created_at FROM copies WHERE id = ?1",
                params![id],
                row_to_parts,
            )
            .optional()?
            .map(record_from_parts)
            .transpose()
    }

    /// # Errors
    /// If the database cannot be read or written.
    pub fn copies(&self) -> Result<Vec<CopyRecord>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT id, repo, path, base, state, created_at FROM copies ORDER BY created_at, id",
        )?;
        let rows = statement.query_map([], row_to_parts)?;
        rows.map(|row| record_from_parts(row?)).collect()
    }
}

/// A process tree the daemon started, recorded so a crash cannot leave it running unnoticed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessRecord {
    pub id: String,
    /// The tree's first process: its process group on macOS and Linux.
    pub leader: u32,
    /// The program's file name, to tell our leftover from a process that later reused the id.
    pub program: String,
    pub started_at_ms: i64,
}

impl Store {
    /// # Errors
    /// If the database cannot be written.
    pub fn insert_process(&self, process: &ProcessRecord) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO processes (id, leader, program, started_at) VALUES (?1, ?2, ?3, ?4)",
            params![
                process.id,
                process.leader,
                process.program,
                process.started_at_ms
            ],
        )?;
        Ok(())
    }

    /// # Errors
    /// If the database cannot be written.
    pub fn delete_process(&self, id: &str) -> Result<(), StoreError> {
        self.connection
            .execute("DELETE FROM processes WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// # Errors
    /// If the database cannot be read.
    pub fn processes(&self) -> Result<Vec<ProcessRecord>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT id, leader, program, started_at FROM processes ORDER BY started_at, id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(ProcessRecord {
                id: row.get(0)?,
                leader: row.get(1)?,
                program: row.get(2)?,
                started_at_ms: row.get(3)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

/// An agent session, recorded so it can be brought back after the daemon restarts. It belongs to the
/// copy with the same id and is removed with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRecord {
    pub id: String,
    pub agent: String,
    pub project: String,
    pub base: String,
    /// The agent's own id for the session, once it has one, so the agent can resume it.
    pub agent_session: Option<String>,
    pub turns: u32,
    pub created_at_ms: i64,
    /// The session this one was forked from, if it was.
    pub forked_from: Option<String>,
    /// What the session is about, in a few words: the agent's title for it, or the start of its
    /// first prompt until the agent gives one.
    pub title: Option<String>,
}

impl Store {
    /// # Errors
    /// If the database cannot be written, or no copy has the session's id.
    pub fn insert_session(&self, session: &SessionRecord) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO sessions
             (id, agent, project, base, agent_session, turns, created_at, forked_from)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                session.id,
                session.agent,
                session.project,
                session.base,
                session.agent_session,
                session.turns,
                session.created_at_ms,
                session.forked_from
            ],
        )?;
        Ok(())
    }

    /// # Errors
    /// If the database cannot be written.
    pub fn set_session_agent_session(
        &self,
        id: &str,
        agent_session: &str,
    ) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE sessions SET agent_session = ?1 WHERE id = ?2",
            params![agent_session, id],
        )?;
        Ok(())
    }

    /// # Errors
    /// If the database cannot be written.
    pub fn set_session_title(&self, id: &str, title: &str) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE sessions SET title = ?1 WHERE id = ?2",
            params![title, id],
        )?;
        Ok(())
    }

    /// # Errors
    /// If the database cannot be written.
    pub fn set_session_turns(&self, id: &str, turns: u32) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE sessions SET turns = ?1 WHERE id = ?2",
            params![turns, id],
        )?;
        Ok(())
    }

    /// # Errors
    /// If the database cannot be read.
    pub fn sessions(&self) -> Result<Vec<SessionRecord>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT id, agent, project, base, agent_session, turns, created_at, forked_from, title
             FROM sessions ORDER BY created_at, id",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(SessionRecord {
                id: row.get(0)?,
                agent: row.get(1)?,
                project: row.get(2)?,
                base: row.get(3)?,
                agent_session: row.get(4)?,
                turns: row.get(5)?,
                created_at_ms: row.get(6)?,
                forked_from: row.get(7)?,
                title: row.get(8)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

/// A point a person marked as worth keeping: one of a session's snapshots, with their name for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptPoint {
    pub snapshot: String,
    pub name: String,
    pub kept_at_ms: i64,
    /// The branch it was promoted to, once it is (decision 0054).
    pub promoted_branch: Option<String>,
    /// Its pull request, once one is open.
    pub promoted_url: Option<String>,
}

impl Store {
    /// Marks a snapshot of a session as kept, or renames it if it already is.
    ///
    /// # Errors
    /// If the database cannot be written, or there is no such session.
    pub fn keep(&self, session: &str, point: &KeptPoint) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO kept (session, snapshot, name, kept_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (session, snapshot) DO UPDATE SET name = excluded.name",
            params![session, point.snapshot, point.name, point.kept_at_ms],
        )?;
        Ok(())
    }

    /// Records where a kept point was promoted to.
    ///
    /// # Errors
    /// If the database cannot be written.
    pub fn set_promoted(
        &self,
        session: &str,
        snapshot: &str,
        branch: &str,
        url: Option<&str>,
    ) -> Result<(), StoreError> {
        self.connection.execute(
            "UPDATE kept SET promoted_branch = ?1, promoted_url = ?2 WHERE session = ?3 AND snapshot = ?4",
            params![branch, url, session, snapshot],
        )?;
        Ok(())
    }

    /// # Errors
    /// If the database cannot be written.
    pub fn unkeep(&self, session: &str, snapshot: &str) -> Result<(), StoreError> {
        self.connection.execute(
            "DELETE FROM kept WHERE session = ?1 AND snapshot = ?2",
            params![session, snapshot],
        )?;
        Ok(())
    }

    /// A session's kept points, oldest first.
    ///
    /// # Errors
    /// If the database cannot be read.
    pub fn kept(&self, session: &str) -> Result<Vec<KeptPoint>, StoreError> {
        let mut statement = self.connection.prepare(
            "SELECT snapshot, name, kept_at, promoted_branch, promoted_url
             FROM kept WHERE session = ?1 ORDER BY kept_at, snapshot",
        )?;
        let rows = statement.query_map(params![session], |row| {
            Ok(KeptPoint {
                snapshot: row.get(0)?,
                name: row.get(1)?,
                kept_at_ms: row.get(2)?,
                promoted_branch: row.get(3)?,
                promoted_url: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

type Parts = (String, String, String, String, String, i64);

fn row_to_parts(row: &rusqlite::Row<'_>) -> rusqlite::Result<Parts> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
    ))
}

fn record_from_parts(
    (id, repo, path, base, state, created_at_ms): Parts,
) -> Result<CopyRecord, StoreError> {
    let state = CopyState::parse(&state)
        .ok_or_else(|| StoreError::Corrupt(format!("copy state {state}")))?;
    Ok(CopyRecord {
        id,
        repo: repo.into(),
        path: path.into(),
        base,
        state,
        created_at_ms,
    })
}

fn current_version(connection: &Connection) -> Result<usize, StoreError> {
    let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    usize::try_from(version).map_err(|_| StoreError::Corrupt(format!("schema version {version}")))
}

fn migrate(connection: &mut Connection) -> Result<(), StoreError> {
    let current = current_version(connection)?;
    if current > MIGRATIONS.len() {
        return Err(StoreError::Corrupt(format!(
            "schema version {current} is newer than this daemon understands"
        )));
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current) {
        let transaction = connection.transaction()?;
        transaction.execute_batch(sql)?;
        transaction.execute_batch(&format!("PRAGMA user_version = {}", index + 1))?;
        transaction.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;
    use std::path::PathBuf;

    fn record(id: &str) -> CopyRecord {
        CopyRecord {
            id: id.into(),
            repo: "/repo".into(),
            path: format!("/copies/{id}").into(),
            base: "HEAD".into(),
            state: CopyState::Creating,
            created_at_ms: 1,
        }
    }

    #[test]
    fn opening_creates_the_schema_once() {
        let dir = TempDir::new("store-schema");
        let path = dir.path().join("state.sqlite");
        assert_eq!(
            Store::open(&path).unwrap().schema_version().unwrap(),
            MIGRATIONS.len()
        );
        assert_eq!(
            Store::open(&path).unwrap().schema_version().unwrap(),
            MIGRATIONS.len()
        );
    }

    #[test]
    fn records_survive_reopening() {
        let dir = TempDir::new("store-reopen");
        let path = dir.path().join("state.sqlite");
        let store = Store::open(&path).unwrap();
        store.insert_copy(&record("a")).unwrap();
        store.set_copy_state("a", CopyState::Ready).unwrap();
        drop(store);
        let copy = Store::open(&path).unwrap().copy("a").unwrap().unwrap();
        assert_eq!(copy.state, CopyState::Ready);
        assert_eq!(copy.path, PathBuf::from("/copies/a"));
    }

    #[test]
    fn a_session_is_kept_with_its_copy_and_removed_with_it() {
        let dir = TempDir::new("store-sessions");
        let store = Store::open(&dir.path().join("state.sqlite")).unwrap();
        let session = SessionRecord {
            id: "a".into(),
            agent: "fake".into(),
            project: "/repo".into(),
            base: "HEAD".into(),
            agent_session: None,
            turns: 0,
            created_at_ms: 1,
            forked_from: Some("b".into()),
            title: None,
        };
        assert!(
            store.insert_session(&session).is_err(),
            "a session needs its copy"
        );
        store.insert_copy(&record("a")).unwrap();
        store.insert_session(&session).unwrap();
        store.set_session_agent_session("a", "agent-1").unwrap();
        store.set_session_turns("a", 3).unwrap();
        store.set_session_title("a", "Fix the header").unwrap();
        assert_eq!(
            store.sessions().unwrap(),
            [SessionRecord {
                agent_session: Some("agent-1".into()),
                turns: 3,
                title: Some("Fix the header".into()),
                ..session
            }]
        );
        store.delete_copy("a").unwrap();
        assert_eq!(store.sessions().unwrap(), []);
    }

    #[test]
    fn kept_points_belong_to_their_session_and_go_with_it() {
        let dir = TempDir::new("store-kept");
        let store = Store::open(&dir.path().join("state.sqlite")).unwrap();
        store.insert_copy(&record("a")).unwrap();
        store
            .insert_session(&SessionRecord {
                id: "a".into(),
                agent: "fake".into(),
                project: "/repo".into(),
                base: "HEAD".into(),
                agent_session: None,
                turns: 0,
                created_at_ms: 1,
                forked_from: None,
                title: None,
            })
            .unwrap();
        let point = |snapshot: &str, name: &str, at| KeptPoint {
            snapshot: snapshot.into(),
            name: name.into(),
            kept_at_ms: at,
            promoted_branch: None,
            promoted_url: None,
        };
        assert!(
            store.keep("nope", &point("c1", "x", 1)).is_err(),
            "only for a session"
        );
        store.keep("a", &point("c1", "first try", 1)).unwrap();
        store.keep("a", &point("c2", "header works", 2)).unwrap();
        store.keep("a", &point("c1", "renamed", 3)).unwrap();
        assert_eq!(
            store.kept("a").unwrap(),
            [point("c1", "renamed", 1), point("c2", "header works", 2)]
        );
        store.unkeep("a", "c1").unwrap();
        assert_eq!(store.kept("a").unwrap(), [point("c2", "header works", 2)]);
        store
            .set_promoted(
                "a",
                "c2",
                "me/header-works",
                Some("https://example.invalid/pull/1"),
            )
            .unwrap();
        assert_eq!(
            store.kept("a").unwrap()[0].promoted_url.as_deref(),
            Some("https://example.invalid/pull/1")
        );
        store.delete_copy("a").unwrap();
        assert_eq!(store.kept("a").unwrap(), []);
    }

    #[test]
    fn a_newer_schema_is_refused_rather_than_misread() {
        let dir = TempDir::new("store-newer");
        let path = dir.path().join("state.sqlite");
        drop(Store::open(&path).unwrap());
        Connection::open(&path)
            .unwrap()
            .execute_batch("PRAGMA user_version = 999")
            .unwrap();
        assert!(matches!(Store::open(&path), Err(StoreError::Corrupt(_))));
    }

    #[test]
    fn an_unknown_state_is_reported_as_corruption() {
        let dir = TempDir::new("store-corrupt");
        let path = dir.path().join("state.sqlite");
        let store = Store::open(&path).unwrap();
        store.insert_copy(&record("a")).unwrap();
        store
            .connection
            .execute_batch("PRAGMA ignore_check_constraints = ON; UPDATE copies SET state = 'odd'")
            .unwrap();
        assert!(matches!(store.copy("a"), Err(StoreError::Corrupt(_))));
    }
}
