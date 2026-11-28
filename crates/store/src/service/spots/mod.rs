//! `spots.redb`. One row is one token in one numeraire.
//!
//! A pass writes the rows that changed, so a token that lost its price is gone.
//! A body from an older version is skipped. The table is not the feed answer
//! table, and this file is not `feeds.redb`.

mod pass;
mod row;

use crate::storage::Database;
use alloy_primitives::Address;
use redb::{ReadableDatabase, ReadableTableMetadata, TableDefinition};
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Store(String),
}

const SPOTS: TableDefinition<&[u8], &[u8]> = TableDefinition::new("spots");
const VERSION: u8 = 2;

fn db_err(err: impl std::fmt::Display) -> Error {
    Error::Store(err.to_string())
}

pub struct Spots {
    db: Database,
}

/// `spots.redb` while another process writes it.
pub struct SpotRead {
    db: crate::storage::ReadDatabase,
}

/// Reads of the spot table. The writer and a read-only open share this.
pub trait SpotView: Send + Sync {
    fn page(
        &self,
        after: Option<(Address, Address)>,
        limit: usize,
    ) -> Result<Vec<store_model::Spot>, Error>;

    fn for_token(&self, token: Address) -> Result<Vec<store_model::Spot>, Error>;

    fn spot(&self, token: Address, numeraire: Address) -> Result<Option<store_model::Spot>, Error>;

    fn count(&self) -> Result<u64, Error>;
}

impl SpotRead {
    pub fn open(path: &Path, cache: usize) -> Result<Self, Error> {
        Ok(Self {
            db: crate::storage::ReadDatabase::open(path, cache).map_err(db_err)?,
        })
    }

    pub fn page(
        &self,
        after: Option<(Address, Address)>,
        limit: usize,
    ) -> Result<Vec<store_model::Spot>, Error> {
        page_rows(&*self.db, after, limit)
    }

    pub fn for_token(&self, token: Address) -> Result<Vec<store_model::Spot>, Error> {
        token_rows(&*self.db, token)
    }

    pub fn spot(
        &self,
        token: Address,
        numeraire: Address,
    ) -> Result<Option<store_model::Spot>, Error> {
        one_row(&*self.db, token, numeraire)
    }

    pub fn count(&self) -> Result<u64, Error> {
        row_count(&*self.db)
    }
}

impl SpotView for SpotRead {
    fn page(
        &self,
        after: Option<(Address, Address)>,
        limit: usize,
    ) -> Result<Vec<store_model::Spot>, Error> {
        SpotRead::page(self, after, limit)
    }

    fn for_token(&self, token: Address) -> Result<Vec<store_model::Spot>, Error> {
        SpotRead::for_token(self, token)
    }

    fn spot(&self, token: Address, numeraire: Address) -> Result<Option<store_model::Spot>, Error> {
        SpotRead::spot(self, token, numeraire)
    }

    fn count(&self) -> Result<u64, Error> {
        SpotRead::count(self)
    }
}

fn page_rows(
    db: &impl ReadableDatabase,
    after: Option<(Address, Address)>,
    limit: usize,
) -> Result<Vec<store_model::Spot>, Error> {
    let cursor = after.map(|(token, numeraire)| row::pair_key(token, numeraire));
    with_table(db, Vec::new(), |table| {
        let mut page = Vec::new();
        let rows = match cursor.as_ref() {
            Some(after) => table.range::<&[u8]>(after.as_slice()..).map_err(db_err)?,
            None => table.range::<&[u8]>(..).map_err(db_err)?,
        };
        for item in rows {
            if page.len() == limit {
                break;
            }
            let (key, value) = item.map_err(db_err)?;
            if cursor
                .as_ref()
                .is_some_and(|cursor| key.value() == cursor.as_slice())
            {
                continue;
            }
            if let Some(spot) = row::decode(key.value(), value.value())? {
                page.push(spot);
            }
        }
        Ok(page)
    })
}

fn token_rows(db: &impl ReadableDatabase, token: Address) -> Result<Vec<store_model::Spot>, Error> {
    with_table(db, Vec::new(), |table| {
        let mut page = Vec::new();
        for item in table.range::<&[u8]>(token.as_slice()..).map_err(db_err)? {
            let (key, value) = item.map_err(db_err)?;
            if !key.value().starts_with(token.as_slice()) {
                break;
            }
            if let Some(spot) = row::decode(key.value(), value.value())? {
                page.push(spot);
            }
        }
        Ok(page)
    })
}

fn one_row(
    db: &impl ReadableDatabase,
    token: Address,
    numeraire: Address,
) -> Result<Option<store_model::Spot>, Error> {
    let key = row::pair_key(token, numeraire);
    with_table(db, None, |table| {
        match table.get(key.as_slice()).map_err(db_err)? {
            Some(value) => row::decode(&key, value.value()),
            None => Ok(None),
        }
    })
}

fn row_count(db: &impl ReadableDatabase) -> Result<u64, Error> {
    with_table(db, 0, |table| table.len().map_err(db_err))
}

fn with_table<T>(
    db: &impl ReadableDatabase,
    absent: T,
    read: impl FnOnce(redb::ReadOnlyTable<&[u8], &[u8]>) -> Result<T, Error>,
) -> Result<T, Error> {
    let txn = db.begin_read().map_err(db_err)?;
    match txn.open_table(SPOTS) {
        Ok(table) => read(table),
        Err(redb::TableError::TableDoesNotExist(_)) => Ok(absent),
        Err(err) => Err(db_err(err)),
    }
}

impl Spots {
    pub fn default_path() -> std::path::PathBuf {
        crate::storage::data_file("spots.redb")
    }

    pub fn open(path: &Path) -> Result<Self, Error> {
        Self::open_with(path, config::Store::default().spots)
    }

    pub fn open_with(path: &Path, cache: usize) -> Result<Self, Error> {
        let db = Database::open_or_create(path, cache).map_err(db_err)?;
        db.watch();
        Ok(Self { db })
    }

    pub fn page(
        &self,
        after: Option<(Address, Address)>,
        limit: usize,
    ) -> Result<Vec<store_model::Spot>, Error> {
        page_rows(&*self.db, after, limit)
    }

    pub fn for_token(&self, token: Address) -> Result<Vec<store_model::Spot>, Error> {
        token_rows(&*self.db, token)
    }

    pub fn spot(
        &self,
        token: Address,
        numeraire: Address,
    ) -> Result<Option<store_model::Spot>, Error> {
        one_row(&*self.db, token, numeraire)
    }

    pub fn count(&self) -> Result<u64, Error> {
        row_count(&*self.db)
    }
}

impl SpotView for Spots {
    fn page(
        &self,
        after: Option<(Address, Address)>,
        limit: usize,
    ) -> Result<Vec<store_model::Spot>, Error> {
        Spots::page(self, after, limit)
    }

    fn for_token(&self, token: Address) -> Result<Vec<store_model::Spot>, Error> {
        Spots::for_token(self, token)
    }

    fn spot(&self, token: Address, numeraire: Address) -> Result<Option<store_model::Spot>, Error> {
        Spots::spot(self, token, numeraire)
    }

    fn count(&self) -> Result<u64, Error> {
        Spots::count(self)
    }
}
