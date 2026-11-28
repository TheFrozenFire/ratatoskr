//! Spots live in `spots.redb`. The feed answer table is not in that file.

use alloy_primitives::Address;
use num_bigint::BigInt;
use redb::{ReadableDatabase, ReadableTable, TableDefinition};
use store::service::Spots;
use store_model::{Rate, Spot};

fn token(byte: u8) -> Address {
    let mut raw = [0_u8; 20];
    raw[19] = byte;
    Address::from(raw)
}

fn rate(numer: u32, denom: u32) -> Rate {
    Rate {
        numer: BigInt::from(numer),
        denom: BigInt::from(denom),
    }
}

fn spot(token_byte: u8, numeraire_byte: u8, numer: u32) -> Spot {
    Spot {
        token: token(token_byte),
        numeraire: token(numeraire_byte),
        sale: rate(numer, 1),
        other: Some(rate(7, 1)),
        hops: 2,
        block: 42,
    }
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ratatoskr-spots-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_pass_replaces_the_spots_and_leaves_the_answer_table_absent() {
    let dir = temp_dir("store");
    let path = dir.join("spots.redb");
    let kept = spot(1, 2, 9);
    let gone = spot(3, 2, 4);
    let book = Spots::open(&path).unwrap();
    book.replace(&[gone.clone(), kept.clone()]).unwrap();
    let mut stored = book.read().unwrap();
    stored.sort_by_key(|spot| spot.token);
    assert_eq!(stored, vec![kept.clone(), gone]);
    book.replace(&[kept.clone()]).unwrap();
    assert_eq!(book.read().unwrap(), vec![kept.clone()]);
    drop(book);

    let mut builder = redb::Builder::new();
    builder.set_cache_size(1024 * 1024);
    builder.set_concurrency_mode(redb::ConcurrencyMode::SingleWriter);
    let db = builder.open(&path).unwrap();
    let read = db.begin_read().unwrap();
    let answers: TableDefinition<&[u8], &[u8]> = TableDefinition::new("answers");
    match read.open_table(answers) {
        Err(redb::TableError::TableDoesNotExist(_)) => {}
        Ok(_) => panic!("spots file has an answers table"),
        Err(err) => panic!("{err}"),
    }
    let spots: TableDefinition<&[u8], &[u8]> = TableDefinition::new("spots");
    let table = read.open_table(spots).unwrap();
    assert_eq!(table.iter().unwrap().count(), 1);
    assert!(store::service::Spots::default_path().ends_with("spots.redb"));
    assert!(store::service::Feeds::default_path().ends_with("feeds.redb"));
    drop(table);
    drop(read);
    drop(db);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_pair_reads_its_spot_and_another_pair_reads_none() {
    let dir = temp_dir("pair");
    let path = dir.join("spots.redb");
    let kept = spot(1, 2, 9);
    let book = Spots::open(&path).unwrap();
    book.replace(&[kept.clone()]).unwrap();
    assert_eq!(
        book.spot(kept.token, kept.numeraire).unwrap().as_ref(),
        Some(&kept)
    );
    assert!(book.spot(kept.token, token(9)).unwrap().is_none());
    drop(book);
    let read = store::service::SpotRead::open(&path, 1024 * 1024).unwrap();
    assert_eq!(
        read.spot(kept.token, kept.numeraire).unwrap().as_ref(),
        Some(&kept)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_unchanged_pass_leaves_the_spot_file_and_an_edit_reads_back() {
    let dir = temp_dir("diff");
    let path = dir.join("spots.redb");
    let kept = spot(1, 2, 9);
    let gone = spot(3, 2, 4);
    let book = Spots::open(&path).unwrap();
    book.replace(&[gone.clone(), kept.clone()]).unwrap();
    let before = std::fs::read(&path).unwrap();
    book.replace(&[kept.clone(), gone.clone()]).unwrap();
    let after = std::fs::read(&path).unwrap();
    assert_eq!(after.len(), before.len());
    assert!(after == before, "an unchanged pass rewrote the spot file");
    let mut edited = kept.clone();
    edited.sale.numer = BigInt::from(11);
    let added = spot(4, 2, 5);
    book.replace(&[edited.clone(), added.clone()]).unwrap();
    assert_eq!(book.read().unwrap(), vec![edited, added]);
    drop(book);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_older_spot_body_is_skipped_until_the_next_pass() {
    let dir = temp_dir("version");
    let path = dir.join("spots.redb");
    let book = Spots::open(&path).unwrap();
    drop(book);

    let mut key = [0_u8; 40];
    key[..20].copy_from_slice(token(1).as_slice());
    key[20..].copy_from_slice(token(2).as_slice());
    let mut body = vec![1, 2];
    body.extend_from_slice(&42_u64.to_le_bytes());
    for value in [9_u8, 8, 7] {
        body.extend_from_slice(&1_u32.to_le_bytes());
        body.push(value);
    }
    let mut builder = redb::Builder::new();
    builder.set_cache_size(1024 * 1024);
    builder.set_concurrency_mode(redb::ConcurrencyMode::SingleWriter);
    let db = builder.open(&path).unwrap();
    let write = db.begin_write().unwrap();
    {
        let spots: TableDefinition<&[u8], &[u8]> = TableDefinition::new("spots");
        let mut table = write.open_table(spots).unwrap();
        table.insert(key.as_slice(), body.as_slice()).unwrap();
    }
    write.commit().unwrap();
    drop(db);

    let read = store::service::SpotRead::open(&path, 1024 * 1024).unwrap();
    assert!(read.spot(token(1), token(2)).unwrap().is_none());
    assert!(read.page(None, 8).unwrap().is_empty());
    assert_eq!(read.count().unwrap(), 1);
    drop(read);

    let kept = spot(1, 2, 9);
    let book = Spots::open(&path).unwrap();
    assert!(book.read().unwrap().is_empty());
    book.replace(&[kept.clone()]).unwrap();
    assert_eq!(book.read().unwrap(), vec![kept]);
    drop(book);
    let _ = std::fs::remove_dir_all(&dir);
}
