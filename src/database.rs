use crate::output::FunctionOutput;
use rusqlite::{Connection, OpenFlags, Result, params};
use serde::Serialize;
use std::path::Path;
use tiny_keccak::{Hasher, Keccak};

/// Bump the prefix when selector extraction semantics change.
pub fn fingerprint(source: &str) -> [u8; 32] {
    let mut hash = Keccak::v256();
    hash.update(b"sift:solidity:1\0");
    hash.update(source.as_bytes());
    let mut bytes = [0; 32];
    hash.finalize(&mut bytes);
    bytes
}

#[derive(Debug, Serialize)]
pub struct Origin {
    pub path: String,
    pub contract: Option<String>,
    pub occurrences: u64,
}

pub struct Database(Connection);

#[derive(Debug, Serialize)]
pub struct Entry {
    pub selector: String,
    pub signature: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sources: Option<Vec<Origin>>,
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
        let mut db = Connection::open(path)?;
        db.pragma_update(None, "foreign_keys", true)?;
        let tx = db.transaction()?;
        let legacy = tx.table_exists(None, "occurrences")?
            && !tx
                .prepare("SELECT * FROM occurrences")?
                .column_names()
                .any(|name| name == "contract");
        if legacy {
            tx.execute_batch(
                "DROP TRIGGER IF EXISTS prune_signature;
                DROP INDEX IF EXISTS by_signature;
                ALTER TABLE occurrences RENAME TO old_occurrences;",
            )?;
        }
        tx.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS sources (id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL);
            CREATE TABLE IF NOT EXISTS fingerprints (
                source_id INTEGER PRIMARY KEY REFERENCES sources(id) ON DELETE CASCADE,
                digest BLOB NOT NULL
            );
            CREATE TABLE IF NOT EXISTS signatures (
                id INTEGER PRIMARY KEY, signature TEXT UNIQUE NOT NULL, selector TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS by_selector ON signatures(selector);
            CREATE TABLE IF NOT EXISTS occurrences (
                source_id INTEGER NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
                signature_id INTEGER NOT NULL REFERENCES signatures(id),
                count INTEGER NOT NULL,
                contract TEXT NOT NULL, PRIMARY KEY(source_id, signature_id, contract)
            );
            CREATE INDEX IF NOT EXISTS by_signature ON occurrences(signature_id);
            CREATE TRIGGER IF NOT EXISTS prune_signature AFTER DELETE ON occurrences
            BEGIN
                DELETE FROM signatures WHERE id = OLD.signature_id
                    AND NOT EXISTS (SELECT 1 FROM occurrences WHERE signature_id = OLD.signature_id);
            END;
        ",
        )?;
        if legacy {
            tx.execute_batch(
                "INSERT INTO occurrences(source_id, signature_id, count, contract)
                SELECT source_id, signature_id, count, '' FROM old_occurrences;
                DROP TABLE old_occurrences;",
            )?;
        }
        tx.commit()?;
        Ok(Self(db))
    }

    pub fn read(path: &Path) -> Result<Self> {
        Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).map(Self)
    }

    /// Replace all declarations from one canonical source path atomically.
    pub fn replace(&mut self, path: &str, functions: &[FunctionOutput]) -> Result<()> {
        self.store(path, functions, None)
    }

    pub fn unchanged(&self, path: &str, digest: &[u8; 32]) -> Result<bool> {
        self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM sources s JOIN fingerprints f
            ON s.id=f.source_id WHERE path=? AND digest=?)",
            params![path, digest],
            |r| r.get(0),
        )
    }

    pub fn store(
        &mut self,
        path: &str,
        functions: &[FunctionOutput],
        digest: Option<&[u8; 32]>,
    ) -> Result<()> {
        let tx = self.0.transaction()?;
        tx.execute(
            "INSERT INTO sources(path) VALUES (?) ON CONFLICT DO NOTHING",
            [path],
        )?;
        let source: i64 = tx.query_row("SELECT id FROM sources WHERE path = ?", [path], |row| {
            row.get(0)
        })?;
        tx.execute("DELETE FROM fingerprints WHERE source_id = ?", [source])?;
        if let Some(hash) = digest {
            tx.execute(
                "INSERT INTO fingerprints VALUES (?,?)",
                params![source, hash],
            )?;
        }
        tx.execute("DELETE FROM occurrences WHERE source_id = ?", [source])?;
        {
            let mut insert = tx.prepare(
                "INSERT INTO signatures(signature, selector) VALUES (?, ?) ON CONFLICT DO NOTHING",
            )?;
            let mut record = tx.prepare(
                "INSERT INTO occurrences(source_id, signature_id, count, contract)
                SELECT ?, id, 1, ? FROM signatures WHERE signature = ?
                ON CONFLICT(source_id, signature_id, contract) DO UPDATE SET count = count + 1",
            )?;
            for f in functions {
                insert.execute(params![f.signature, f.selector])?;
                record.execute(params![
                    source,
                    f.contract.as_deref().unwrap_or_default(),
                    f.signature
                ])?;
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
                sources: None,
                selector: row.get(0)?,
                signature: row.get(1)?,
                occurrences: row.get(2)?,
            })
        })?
        .collect()
    }

    pub fn include_sources(&self, entries: &mut [Entry]) -> Result<()> {
        let contract = if self
            .0
            .prepare("SELECT * FROM occurrences")?
            .column_names()
            .any(|name| name == "contract")
        {
            "nullif(o.contract,'')"
        } else {
            "NULL"
        };
        let mut stmt = self.0.prepare(&format!(
            "SELECT path, {contract}, count
            FROM occurrences o JOIN sources s ON o.source_id=s.id
            JOIN signatures f ON f.id=o.signature_id WHERE signature=? ORDER BY 1,2"
        ))?;
        for entry in entries {
            entry.sources = Some(
                stmt.query_map([&entry.signature], |r| {
                    Ok(Origin {
                        path: r.get(0)?,
                        contract: r.get(1)?,
                        occurrences: r.get(2)?,
                    })
                })?
                .collect::<Result<_>>()?,
            );
        }
        Ok(())
    }

    pub fn prune_missing(&mut self, root: &Path) -> Result<usize> {
        let tx = self.0.transaction()?;
        let mut missing = Vec::new();
        {
            let mut stmt = tx.prepare("SELECT id,path FROM sources")?;
            for row in stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
                let (id, path) = row?;
                let path = Path::new(&path);
                if path.starts_with(root) && matches!(path.try_exists(), Ok(false)) {
                    missing.push(id);
                }
            }
        }
        for id in &missing {
            tx.execute("DELETE FROM sources WHERE id=?", [id])?;
        }
        tx.commit()?;
        Ok(missing.len())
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
