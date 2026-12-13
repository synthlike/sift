use crate::output::FunctionOutput;
use rusqlite::{Connection, OpenFlags, Result, params};
use serde::Serialize;
use std::path::Path;

pub struct Database(Connection);

#[derive(Debug, Serialize)]
pub struct Entry {
    pub selector: String,
    pub signature: String,
    pub occurrences: u64,
}

#[derive(Debug, Serialize)]
pub struct Stats {
    pub files: u64,
    pub signatures: u64,
    pub selectors: u64,
    pub occurrences: u64,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch(
            "
            PRAGMA foreign_keys = ON;
            CREATE TABLE IF NOT EXISTS sources (id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL);
            CREATE TABLE IF NOT EXISTS signatures (
                id INTEGER PRIMARY KEY, signature TEXT UNIQUE NOT NULL, selector TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS by_selector ON signatures(selector);
            CREATE TABLE IF NOT EXISTS occurrences (
                source_id INTEGER NOT NULL REFERENCES sources(id),
                signature_id INTEGER NOT NULL REFERENCES signatures(id),
                count INTEGER NOT NULL,
                PRIMARY KEY(source_id, signature_id)
            );
            CREATE INDEX IF NOT EXISTS by_signature ON occurrences(signature_id);
            CREATE TRIGGER IF NOT EXISTS prune_signature AFTER DELETE ON occurrences
            BEGIN
                DELETE FROM signatures WHERE id = OLD.signature_id
                    AND NOT EXISTS (SELECT 1 FROM occurrences WHERE signature_id = OLD.signature_id);
            END;
        ",
        )?;
        Ok(Self(db))
    }

    pub fn read(path: &Path) -> Result<Self> {
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map(Self)
    }

    /// Replace all declarations from one canonical source path atomically.
    pub fn replace(&mut self, path: &str, functions: &[FunctionOutput]) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute(
            "INSERT INTO sources(path) VALUES (?) ON CONFLICT DO NOTHING",
            [path],
        )?;
        let source: i64 = tx.query_row("SELECT id FROM sources WHERE path = ?", [path], |row| {
            row.get(0)
        })?;
        tx.execute("DELETE FROM occurrences WHERE source_id = ?", [source])?;
        {
            let mut insert = tx.prepare(
                "INSERT INTO signatures(signature, selector) VALUES (?, ?) ON CONFLICT DO NOTHING",
            )?;
            let mut record = tx.prepare(
                "INSERT INTO occurrences(source_id, signature_id, count)
                SELECT ?, id, 1 FROM signatures WHERE signature = ?
                ON CONFLICT(source_id, signature_id) DO UPDATE SET count = count + 1",
            )?;
            for f in functions {
                insert.execute(params![f.signature, f.selector])?;
                record.execute(params![source, f.signature])?;
            }
        }
        tx.commit()
    }

    pub fn lookup(&self, selector: &str) -> Result<Vec<Entry>> {
        self.entries("selector = ?1", selector)
    }

    pub fn search(&self, query: &str) -> Result<Vec<Entry>> {
        self.entries("instr(lower(signature), lower(?1)) > 0", query)
    }

    fn entries(&self, predicate: &str, value: &str) -> Result<Vec<Entry>> {
        let mut stmt = self.0.prepare(&format!(
            "SELECT selector, signature, sum(count)
            FROM signatures JOIN occurrences ON signatures.id = signature_id
            WHERE {predicate} GROUP BY signatures.id ORDER BY signature"
        ))?;
        stmt.query_map([value], |row| {
            Ok(Entry {
                selector: row.get(0)?,
                signature: row.get(1)?,
                occurrences: row.get(2)?,
            })
        })?
        .collect()
    }

    pub fn stats(&self) -> Result<Stats> {
        self.0.query_row(
            "SELECT (SELECT count(*) FROM sources), count(*), count(DISTINCT selector),
            (SELECT coalesce(sum(count),0) FROM occurrences) FROM signatures",
            [],
            |row| {
                Ok(Stats {
                    files: row.get(0)?,
                    signatures: row.get(1)?,
                    selectors: row.get(2)?,
                    occurrences: row.get(3)?,
                })
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract_functions;

    #[test]
    fn reindex_preserves_collisions_and_shared_signatures() {
        let mut db = Database::open(Path::new(":memory:")).unwrap();
        let both = extract_functions(
            "function burn(uint) external; function collate_propagate_storage(bytes16) external;",
        );
        for _ in 0..2 {
            db.replace("a", &both).unwrap();
        }
        db.replace(
            "b",
            &extract_functions("function burn(uint) external; function burn(uint) external;"),
        )
        .unwrap();
        let matches = db.lookup("0x42966c68").unwrap();
        assert_eq!(matches.len(), 2);
        assert_eq!(matches[0].occurrences, 3);
        assert_eq!(db.stats().unwrap().selectors, 1);
        db.replace("a", &[]).unwrap();
        assert_eq!(db.search("BURN").unwrap()[0].occurrences, 2);
        assert_eq!(db.stats().unwrap().signatures, 1);
    }
}
