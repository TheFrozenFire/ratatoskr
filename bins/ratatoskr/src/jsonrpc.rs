//! Local JSON-RPC for the spot table.
//!
//! `spot` reads one token in one numeraire. `spots` reads a page, or every
//! numeraire of one token. `spots_count` is the number of rows. Each row is
//! the sale slope. `other` is the opposite direction in the same units, and
//! `ratio` is the sale over that direction. Both are omitted when the other
//! direction is absent. The listener reads the open spot file.

use alloy_primitives::Address;
use serde_json::{json, Value};
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use store::service::{SpotError, SpotRead, SpotView, Spots};
use store_model::{Rate, Spot};

const DEFAULT_LIMIT: usize = 64;
const MAX_LIMIT: usize = 256;
const MAX_BODY: usize = 1024 * 1024;

pub(crate) struct Books {
    pub(crate) view: Arc<dyn SpotView>,
    pub(crate) writer: Option<Arc<Spots>>,
}

/// Open the spot file the listener will read.
///
/// The spots pipeline is the writer. A process that does not run it opens the
/// file read-only when the file is already there. A missing file with no
/// pipeline answers with an empty table and does not create one.
pub(crate) fn open_book(write: bool, path: &Path, cache: usize) -> eyre::Result<Books> {
    if write {
        let writer = Arc::new(
            Spots::open_with(path, cache)
                .map_err(|err| eyre::eyre!("spots {}: {err}", path.display()))?,
        );
        let view: Arc<dyn SpotView> = writer.clone();
        return Ok(Books {
            view,
            writer: Some(writer),
        });
    }
    if !path.exists() {
        return Ok(Books {
            view: Arc::new(NoSpots),
            writer: None,
        });
    }
    let read = SpotRead::open(path, cache)
        .map_err(|err| eyre::eyre!("spots {}: {err}", path.display()))?;
    Ok(Books {
        view: Arc::new(read),
        writer: None,
    })
}

pub(crate) fn serve(addr: &str, book: Arc<dyn SpotView>) -> eyre::Result<SocketAddr> {
    let parsed: SocketAddr = addr
        .parse()
        .map_err(|err| eyre::eyre!("jsonrpc address {addr}: {err}"))?;
    let listener =
        TcpListener::bind(parsed).map_err(|err| eyre::eyre!("jsonrpc {parsed}: {err}"))?;
    let bound = listener
        .local_addr()
        .map_err(|err| eyre::eyre!("jsonrpc {parsed}: {err}"))?;
    std::thread::Builder::new()
        .name("jsonrpc".into())
        .spawn(move || listen(listener, book))
        .map_err(|err| eyre::eyre!("jsonrpc thread: {err}"))?;
    observability::info!(%bound, "jsonrpc");
    Ok(bound)
}

struct NoSpots;

impl SpotView for NoSpots {
    fn page(&self, _: Option<(Address, Address)>, _: usize) -> Result<Vec<Spot>, SpotError> {
        Ok(Vec::new())
    }

    fn for_token(&self, _: Address) -> Result<Vec<Spot>, SpotError> {
        Ok(Vec::new())
    }

    fn spot(&self, _: Address, _: Address) -> Result<Option<Spot>, SpotError> {
        Ok(None)
    }

    fn count(&self) -> Result<u64, SpotError> {
        Ok(0)
    }
}

fn listen(listener: TcpListener, book: Arc<dyn SpotView>) {
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else {
            continue;
        };
        let _ = stream.set_nodelay(true);
        let _ = answer(&mut stream, book.as_ref());
        finish(&mut stream);
    }
}

fn answer(stream: &mut TcpStream, book: &dyn SpotView) -> io::Result<()> {
    let (headers, body) = read_http(stream)?;
    let method = headers.split_whitespace().next().unwrap_or("");
    if method != "POST" {
        return write_json(stream, &failure(Value::Null, -32600, "json-rpc uses POST"));
    }
    match reply(book, &body) {
        Some(bytes) => write_bytes(stream, &bytes),
        None => {
            let response = "HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n";
            stream.write_all(response.as_bytes())?;
            stream.flush()
        }
    }
}

fn write_json(stream: &mut TcpStream, value: &Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(value).map_err(io::Error::other)?;
    write_bytes(stream, &bytes)
}

fn write_bytes(stream: &mut TcpStream, body: &[u8]) -> io::Result<()> {
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn read_http(stream: &mut TcpStream) -> io::Result<(String, Vec<u8>)> {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut buf = Vec::with_capacity(256);
    let mut tmp = [0_u8; 2048];
    let header_end = loop {
        if let Some(at) = buf.windows(4).position(|window| window == b"\r\n\r\n") {
            break at + 4;
        }
        if buf.len() > 8192 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "headers"));
        }
        read_some(stream, &mut buf, &mut tmp, deadline)?;
    };
    let header_text = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let length = content_length(&header_text)?;
    let mut body = buf[header_end..].to_vec();
    while body.len() < length {
        read_some(stream, &mut body, &mut tmp, deadline)?;
    }
    body.truncate(length);
    Ok((header_text, body))
}

fn read_some(
    stream: &mut TcpStream,
    buf: &mut Vec<u8>,
    tmp: &mut [u8],
    deadline: Instant,
) -> io::Result<()> {
    if Instant::now() >= deadline {
        return Err(io::Error::new(io::ErrorKind::TimedOut, "json-rpc"));
    }
    match stream.read(tmp) {
        Ok(0) => Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "json-rpc closed",
        )),
        Ok(n) => {
            buf.extend_from_slice(&tmp[..n]);
            Ok(())
        }
        Err(err)
            if err.kind() == io::ErrorKind::WouldBlock || err.kind() == io::ErrorKind::TimedOut =>
        {
            Ok(())
        }
        Err(err) => Err(err),
    }
}

fn content_length(headers: &str) -> io::Result<usize> {
    for line in headers.lines() {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if !name.eq_ignore_ascii_case("content-length") {
            continue;
        }
        let length: usize = value
            .trim()
            .parse()
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "content-length"))?;
        if length > MAX_BODY {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "body"));
        }
        return Ok(length);
    }
    Ok(0)
}

fn reply(book: &dyn SpotView, body: &[u8]) -> Option<Vec<u8>> {
    let value = match serde_json::from_slice::<Value>(body) {
        Ok(value) => value,
        Err(_) => return Some(bytes(&failure(Value::Null, -32700, "parse error"))),
    };
    dispatch(book, &value).map(|value| bytes(&value))
}

fn bytes(value: &Value) -> Vec<u8> {
    serde_json::to_vec(value).unwrap_or_else(|_| {
        serde_json::to_vec(&failure(Value::Null, -32603, "internal error")).unwrap_or_default()
    })
}

fn dispatch(book: &dyn SpotView, value: &Value) -> Option<Value> {
    let Some(items) = value.as_array() else {
        return one(book, value);
    };
    if items.is_empty() {
        return Some(failure(Value::Null, -32600, "empty batch"));
    }
    let replies: Vec<Value> = items.iter().filter_map(|item| one(book, item)).collect();
    if replies.is_empty() {
        None
    } else {
        Some(Value::Array(replies))
    }
}

fn one(book: &dyn SpotView, value: &Value) -> Option<Value> {
    let Some(object) = value.as_object() else {
        return Some(failure(Value::Null, -32600, "invalid call"));
    };
    let id = match object.get("id") {
        None => None,
        Some(id) if id.is_null() || id.is_string() || id.is_number() => Some(id.clone()),
        Some(_) => return Some(failure(Value::Null, -32600, "invalid id")),
    };
    let respond = |value: Value| -> Option<Value> {
        if object.get("id").is_none() {
            None
        } else {
            Some(value)
        }
    };
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return respond(failure(id.unwrap_or(Value::Null), -32600, "jsonrpc is 2.0"));
    }
    let Some(method) = object.get("method").and_then(Value::as_str) else {
        return respond(failure(
            id.unwrap_or(Value::Null),
            -32600,
            "method is a string",
        ));
    };
    let id = id.unwrap_or(Value::Null);
    let params = object.get("params");
    let result = match method {
        "spot" => spot_call(book, params),
        "spots" => spots_call(book, params),
        "spots_count" => count_call(book, params),
        _ => return respond(failure(id, -32601, "method not found")),
    };
    respond(match result {
        Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
        Err(CallError::Params(message)) => failure(id, -32602, &message),
        Err(CallError::Store(err)) => failure(id, -32603, &err.to_string()),
    })
}

enum CallError {
    Params(String),
    Store(SpotError),
}

fn spot_call(book: &dyn SpotView, params: Option<&Value>) -> Result<Value, CallError> {
    let (token, numeraire) = spot_pair(params)?;
    match book.spot(token, numeraire).map_err(CallError::Store)? {
        Some(spot) => Ok(spot_json(&spot)),
        None => Ok(Value::Null),
    }
}

fn spots_call(book: &dyn SpotView, params: Option<&Value>) -> Result<Value, CallError> {
    let page = page_params(params)?;
    let rows = if let Some(token) = page.token {
        let mut rows = book.for_token(token).map_err(CallError::Store)?;
        if let Some((after_token, after_numeraire)) = page.after {
            if after_token != token {
                return Err(CallError::Params("after is a spot of that token".into()));
            }
            rows.retain(|spot| spot.numeraire > after_numeraire);
        }
        rows.truncate(page.limit);
        rows
    } else {
        book.page(page.after, page.limit)
            .map_err(CallError::Store)?
    };
    Ok(Value::Array(rows.iter().map(spot_json).collect()))
}

fn count_call(book: &dyn SpotView, params: Option<&Value>) -> Result<Value, CallError> {
    if !params_absent(params) {
        return Err(CallError::Params("spots_count takes no params".into()));
    }
    let count = book.count().map_err(CallError::Store)?;
    Ok(json!(count))
}

fn params_absent(params: Option<&Value>) -> bool {
    match params {
        None | Some(Value::Null) => true,
        Some(Value::Array(items)) => items.is_empty(),
        Some(Value::Object(map)) => map.is_empty(),
        Some(_) => false,
    }
}

struct Page {
    token: Option<Address>,
    after: Option<(Address, Address)>,
    limit: usize,
}

fn page_params(params: Option<&Value>) -> Result<Page, CallError> {
    let Some(params) = params.filter(|value| !value.is_null()) else {
        return Ok(Page {
            token: None,
            after: None,
            limit: DEFAULT_LIMIT,
        });
    };
    let Value::Object(map) = params else {
        return Err(CallError::Params(
            "spots takes a token, an after pair, and a limit".into(),
        ));
    };
    let token = match map.get("token") {
        None => None,
        Some(value) => Some(parse_address(value).map_err(CallError::Params)?),
    };
    let after = match map.get("after") {
        None | Some(Value::Null) => None,
        Some(value) => Some(pair_value(value).map_err(CallError::Params)?),
    };
    let limit = match map.get("limit") {
        None | Some(Value::Null) => DEFAULT_LIMIT,
        Some(value) => parse_limit(value).map_err(CallError::Params)?,
    };
    Ok(Page {
        token,
        after,
        limit,
    })
}

fn spot_pair(params: Option<&Value>) -> Result<(Address, Address), CallError> {
    match params {
        Some(Value::Array(items)) if items.len() == 2 => Ok((
            parse_address(&items[0]).map_err(CallError::Params)?,
            parse_address(&items[1]).map_err(CallError::Params)?,
        )),
        Some(Value::Object(_)) => pair_value(params.unwrap()).map_err(CallError::Params),
        _ => Err(CallError::Params(
            "spot takes a token and a numeraire".into(),
        )),
    }
}

fn pair_value(value: &Value) -> Result<(Address, Address), String> {
    let token = match value.get("token") {
        Some(token) => parse_address(token)?,
        None => return Err("token is required".into()),
    };
    let numeraire = match value.get("numeraire") {
        Some(numeraire) => parse_address(numeraire)?,
        None => return Err("numeraire is required".into()),
    };
    Ok((token, numeraire))
}

fn parse_address(value: &Value) -> Result<Address, String> {
    let text = value.as_str().ok_or("address is a string")?;
    text.parse()
        .map_err(|_| format!("address {text} is not hex"))
}

fn parse_limit(value: &Value) -> Result<usize, String> {
    let Some(limit) = value.as_u64() else {
        return Err("limit is an integer".into());
    };
    let limit = usize::try_from(limit).map_err(|_| "limit is an integer".to_string())?;
    if limit == 0 || limit > MAX_LIMIT {
        return Err(format!("limit is between 1 and {MAX_LIMIT}"));
    }
    Ok(limit)
}

fn spot_json(spot: &Spot) -> Value {
    let mut value = json!({
        "token": spot.token.to_string(),
        "numeraire": spot.numeraire.to_string(),
        "sale": rate_json(&spot.sale),
        "hops": spot.hops,
        "block": spot.block,
    });
    if let Some(other) = &spot.other {
        value["other"] = rate_json(other);
        value["ratio"] = json!({
            "numer": (&spot.sale.numer * &other.denom).to_string(),
            "denom": (&spot.sale.denom * &other.numer).to_string(),
        });
    }
    value
}

fn rate_json(rate: &Rate) -> Value {
    json!({
        "numer": rate.numer.to_string(),
        "denom": rate.denom.to_string(),
    })
}

fn failure(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {"code": code, "message": message},
    })
}

fn finish(stream: &mut TcpStream) {
    let _ = stream.shutdown(Shutdown::Write);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(20)));
    let mut junk = [0_u8; 256];
    loop {
        match stream.read(&mut junk) {
            Ok(0) | Err(_) => break,
            Ok(_) => continue,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use num_bigint::BigInt;
    use std::io::Write;

    fn token(byte: u8) -> Address {
        let mut raw = [0_u8; 20];
        raw[19] = byte;
        Address::from(raw)
    }

    fn rate(numer: i64, denom: i64) -> Rate {
        Rate {
            numer: BigInt::from(numer),
            denom: BigInt::from(denom),
        }
    }

    fn spot(token_byte: u8, numeraire_byte: u8) -> Spot {
        Spot {
            token: token(token_byte),
            numeraire: token(numeraire_byte),
            sale: rate(100, 50),
            other: Some(rate(80, 40)),
            hops: 1,
            block: 40,
        }
    }

    fn book(rows: &[Spot]) -> Arc<Spots> {
        let dir = std::env::temp_dir().join(format!(
            "ratatoskr-jsonrpc-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let opened = Arc::new(Spots::open(&dir.join("spots.redb")).unwrap());
        opened.replace(rows).unwrap();
        opened
    }

    fn exchange(book: Arc<dyn SpotView>, body: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            answer(&mut stream, book.as_ref()).unwrap();
            finish(&mut stream);
        });
        let mut client = TcpStream::connect(addr).unwrap();
        client.write_all(body.as_bytes()).unwrap();
        let mut buf = String::new();
        client.read_to_string(&mut buf).unwrap();
        server.join().unwrap();
        buf
    }

    fn post(book: &Arc<Spots>, payload: Value) -> Value {
        let text = serde_json::to_string(&payload).unwrap();
        let raw = format!(
            "POST / HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
            text.len()
        );
        let response = exchange(book.clone(), &raw);
        assert!(response.starts_with("HTTP/1.1 200 "), "{response}");
        let body = response.split("\r\n\r\n").nth(1).unwrap();
        serde_json::from_str(body).unwrap()
    }

    fn call(method: &str, params: Value, id: u64) -> Value {
        json!({"jsonrpc": "2.0", "method": method, "params": params, "id": id})
    }

    #[test]
    fn a_spot_call_returns_the_sale_the_other_direction_and_their_ratio() {
        let row = spot(1, 2);
        let book = book(std::slice::from_ref(&row));
        let value = post(
            &book,
            call(
                "spot",
                json!({"token": row.token.to_string(), "numeraire": row.numeraire.to_string()}),
                1,
            ),
        );
        let result = &value["result"];
        assert_eq!(result["token"], row.token.to_string());
        assert_eq!(result["numeraire"], row.numeraire.to_string());
        assert_eq!(result["sale"]["numer"], "100");
        assert_eq!(result["sale"]["denom"], "50");
        assert_eq!(result["other"]["numer"], "80");
        assert_eq!(result["other"]["denom"], "40");
        assert_eq!(result["ratio"]["numer"], "4000");
        assert_eq!(result["ratio"]["denom"], "4000");
        assert_eq!(result["hops"], 1);
        assert_eq!(result["block"], 40);
        assert!(result.get("size").is_none());
        assert!(value.get("error").is_none());
        let mut bare = row.clone();
        bare.other = None;
        book.replace(std::slice::from_ref(&bare)).unwrap();
        let bare_value = post(
            &book,
            call(
                "spot",
                json!([row.token.to_string(), row.numeraire.to_string()]),
                11,
            ),
        );
        assert!(bare_value["result"].get("other").is_none());
        assert!(bare_value["result"].get("ratio").is_none());
        assert_eq!(bare_value["result"]["sale"]["numer"], "100");
    }

    #[test]
    fn an_unknown_pair_returns_no_spot() {
        let row = spot(1, 2);
        let book = book(&[row]);
        let value = post(
            &book,
            call(
                "spot",
                json!([token(1).to_string(), token(9).to_string()]),
                2,
            ),
        );
        assert!(value["result"].is_null());
        assert_eq!(value["id"], 2);
    }

    #[test]
    fn spots_lists_one_token_and_a_page_walks_the_table() {
        let first = spot(1, 2);
        let second = spot(1, 3);
        let third = spot(4, 2);
        let book = book(&[first.clone(), second.clone(), third.clone()]);
        let listed = post(
            &book,
            call("spots", json!({"token": first.token.to_string()}), 3),
        );
        let rows = listed["result"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["numeraire"], first.numeraire.to_string());
        assert_eq!(rows[1]["numeraire"], second.numeraire.to_string());
        let page = post(&book, call("spots", json!({"limit": 1}), 4));
        let rows = page["result"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["token"], first.token.to_string());
        let next = post(
            &book,
            call(
                "spots",
                json!({
                    "limit": 1,
                    "after": {"token": first.token.to_string(), "numeraire": first.numeraire.to_string()},
                }),
                5,
            ),
        );
        let rows = next["result"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["token"], second.token.to_string());
        assert_eq!(rows[0]["numeraire"], second.numeraire.to_string());
        let count = post(&book, call("spots_count", Value::Null, 6));
        assert_eq!(count["result"], 3);
    }

    #[test]
    fn a_later_pass_is_the_next_spot() {
        let row = spot(1, 2);
        let book = book(std::slice::from_ref(&row));
        let first = post(
            &book,
            call(
                "spot",
                json!([row.token.to_string(), row.numeraire.to_string()]),
                7,
            ),
        );
        assert_eq!(first["result"]["sale"]["numer"], "100");
        let mut replaced = row.clone();
        replaced.sale = rate(2, 1);
        book.replace(std::slice::from_ref(&replaced)).unwrap();
        let second = post(
            &book,
            call(
                "spot",
                json!([row.token.to_string(), row.numeraire.to_string()]),
                8,
            ),
        );
        assert_eq!(second["result"]["sale"]["numer"], "2");
        assert_eq!(second["result"]["sale"]["denom"], "1");
        assert_eq!(second["result"]["ratio"]["numer"], "80");
        assert_eq!(second["result"]["ratio"]["denom"], "80");
    }

    #[test]
    fn an_unknown_method_and_a_bad_body_are_errors() {
        let book = book(&[]);
        let missing = post(&book, call("price", json!({}), 9));
        assert_eq!(missing["error"]["code"], -32601);
        assert!(missing.get("result").is_none());
        let raw =
            "POST / HTTP/1.1\r\nHost: localhost\r\nContent-Length: 1\r\nConnection: close\r\n\r\n{";
        let response = exchange(book.clone(), raw);
        let body = response.split("\r\n\r\n").nth(1).unwrap();
        let parsed: Value = serde_json::from_str(body).unwrap();
        assert_eq!(parsed["error"]["code"], -32700);
        let note_body = r#"{"jsonrpc":"2.0","method":"spots_count"}"#;
        let note = format!(
            "POST / HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{note_body}",
            note_body.len()
        );
        let quiet = exchange(book, &note);
        assert!(quiet.starts_with("HTTP/1.1 204 "), "{quiet}");
    }

    #[test]
    fn the_listen_address_is_localhost_by_default() {
        let addr: SocketAddr = config::Process::default().jsonrpc.parse().unwrap();
        assert!(addr.ip().is_loopback());
        assert_eq!(config::Process::default().jsonrpc, "127.0.0.1:9738");
        let bound = serve("127.0.0.1:0", book(&[])).unwrap();
        assert!(bound.ip().is_loopback());
    }
}
