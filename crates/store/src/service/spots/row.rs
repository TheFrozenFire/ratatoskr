//! Spot row bytes.

use alloy_primitives::Address;
use num_bigint::BigInt;
use store_model::{Rate, Spot};

use super::{Error, VERSION};

pub(super) fn pair_key(token: Address, numeraire: Address) -> [u8; 40] {
    let mut key = [0_u8; 40];
    key[..20].copy_from_slice(token.as_slice());
    key[20..].copy_from_slice(numeraire.as_slice());
    key
}

pub(super) fn key_of(spot: &Spot) -> [u8; 40] {
    pair_key(spot.token, spot.numeraire)
}

pub(super) fn encode(spot: &Spot) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(VERSION);
    out.push(spot.hops);
    out.extend_from_slice(&spot.block.to_le_bytes());
    push_int(&mut out, &spot.sale.numer);
    push_int(&mut out, &spot.sale.denom);
    match &spot.other {
        None => out.push(0),
        Some(other) => {
            out.push(1);
            push_int(&mut out, &other.numer);
            push_int(&mut out, &other.denom);
        }
    }
    out
}

/// A body from another version is skipped. A short current body is an error.
pub(super) fn decode(key: &[u8], body: &[u8]) -> Result<Option<Spot>, Error> {
    if key.len() != 40 {
        return Err(Error::Store(
            "spot key is not a token and a numeraire".into(),
        ));
    }
    if body.is_empty() {
        return Err(Error::Store("spot row is short".into()));
    }
    if body[0] != VERSION {
        return Ok(None);
    }
    if body.len() < 10 {
        return Err(Error::Store("spot row is short".into()));
    }
    let hops = body[1];
    let mut block = [0_u8; 8];
    block.copy_from_slice(&body[2..10]);
    let mut at = 10;
    let sale = rate(body, &mut at)?;
    if at >= body.len() {
        return Err(Error::Store("spot row is short".into()));
    }
    let other = match body[at] {
        0 => {
            at += 1;
            None
        }
        1 => {
            at += 1;
            Some(rate(body, &mut at)?)
        }
        _ => return Err(Error::Store("spot other is not a flag".into())),
    };
    if at != body.len() {
        return Err(Error::Store("spot row has trailing bytes".into()));
    }
    Ok(Some(Spot {
        token: Address::from_slice(&key[..20]),
        numeraire: Address::from_slice(&key[20..]),
        sale,
        other,
        hops,
        block: u64::from_le_bytes(block),
    }))
}

fn rate(body: &[u8], at: &mut usize) -> Result<Rate, Error> {
    let numer = take_int(body, at)?;
    let denom = take_int(body, at)?;
    if numer <= BigInt::from(0) || denom <= BigInt::from(0) {
        return Err(Error::Store("spot slope is not positive".into()));
    }
    Ok(Rate { numer, denom })
}

fn push_int(out: &mut Vec<u8>, value: &BigInt) {
    let (_, bytes) = value.to_bytes_be();
    let len = u32::try_from(bytes.len()).expect("a spot integer fits in a u32 length");
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&bytes);
}

fn take_int(body: &[u8], at: &mut usize) -> Result<BigInt, Error> {
    if *at + 4 > body.len() {
        return Err(Error::Store("spot integer is short".into()));
    }
    let mut len_bytes = [0_u8; 4];
    len_bytes.copy_from_slice(&body[*at..*at + 4]);
    *at += 4;
    let len = u32::from_le_bytes(len_bytes) as usize;
    if *at + len > body.len() {
        return Err(Error::Store("spot integer is short".into()));
    }
    let bytes = &body[*at..*at + len];
    *at += len;
    Ok(BigInt::from_bytes_be(num_bigint::Sign::Plus, bytes))
}
