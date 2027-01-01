//! As much of HTTP as two programs of ours need to talk to each other.

use std::io::{self, BufRead, BufReader, Read, Write};

use serde_json::Value;

const HEAD: u64 = 16 << 10;
pub const BODY: usize = 9 << 20;

pub struct Asked {
    pub method: String,
    pub path: String,
    pub heads: Vec<(String, String)>,
    pub body: Vec<u8>,
}
impl Asked {
    pub fn head(&self, name: &str) -> &str {
        self.heads.iter().find(|(n, _)| n == name).map_or("", |(_, v)| v)
    }
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
}

/// None: the other side went.
pub fn read(from: &mut BufReader<impl Read>) -> io::Result<Option<Asked>> {
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "not http");
    let mut head = from.by_ref().take(HEAD);
    let mut row = String::new();
    if head.read_line(&mut row)? == 0 {
        return Ok(None);
    }
    let mut words = row.split_whitespace();
    let (Some(method), Some(path)) = (words.next(), words.next()) else {
        return Err(bad());
    };
    let (method, path) = (method.to_string(), path.to_string());
    let mut heads = Vec::new();
    loop {
        let mut row = String::new();
        if head.read_line(&mut row)? == 0 {
            return Err(bad());
        }
        let row = row.trim_end();
        if row.is_empty() {
            break;
        }
        let (name, value) = row.split_once(':').ok_or_else(bad)?;
        heads.push((name.trim().to_lowercase(), value.trim().to_string()));
    }
    let mut asked = Asked { method, path, heads, body: Vec::new() };
    if !asked.head("transfer-encoding").is_empty() {
        return Err(bad());
    }
    let size: usize = match asked.head("content-length") {
        "" => 0,
        text => text.parse().map_err(|_| bad())?,
    };
    if size > BODY {
        return Err(bad());
    }
    asked.body = vec![0; size];
    from.read_exact(&mut asked.body)?;
    Ok(Some(asked))
}

pub fn answer(to: &mut impl Write, code: u16, kind: &str, body: &[u8]) -> io::Result<()> {
    write!(
        to,
        "HTTP/1.1 {code} {}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'self'; img-src 'self' https: data:; style-src 'self' 'unsafe-inline'\r\n\r\n",
        if code == 200 { "OK" } else { "No" },
        body.len()
    )?;
    to.write_all(body)?;
    to.flush()
}
pub fn json(to: &mut impl Write, body: &Value) -> io::Result<()> {
    answer(to, 200, "application/json; charset=utf-8", body.to_string().as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_whole_and_small_requests_are_read() {
        let ask = |text: &str| read(&mut BufReader::new(text.as_bytes()));
        let one = ask("POST /a HTTP/1.1\r\nContent-Length: 2\r\n\r\n{}").unwrap().unwrap();
        assert_eq!((one.path.as_str(), one.body.len()), ("/a", 2));
        assert!(ask("").unwrap().is_none());
        for bad in ["X\r\n\r\n", "POST / HTTP/1.1\r\nContent-Length: 99999999999\r\n\r\n", "POST / HTTP/1.1\r\nContent-Length: 9\r\n\r\n{}", "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n"] {
            assert!(ask(bad).is_err(), "{bad}");
        }
        assert!(ask(&format!("GET / HTTP/1.1\r\nA: {}\r\n\r\n", "x".repeat(20 << 10))).is_err());
    }
}
