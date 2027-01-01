//! The door for paired devices. Every line is encrypted, and both ends show a
//! certificate: this PC lets in only the ones it knows.

use std::io::BufReader;
use std::net::{IpAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use ring::digest::{SHA256, digest};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{DigitallySignedStruct, DistinguishedName, ServerConfig, ServerConnection, SignatureScheme, StreamOwned};
use serde_json::json;

use crate::desk::put;
use crate::pair::hex;
use crate::{App, api, http, os};

const AT_ONCE: u32 = 24;

pub fn print(certificate: &[u8]) -> String {
    hex(digest(&SHA256, certificate).as_ref())
}

/// This PC's own certificate. Its key is sealed by Windows for this user.
fn own(folder: &Path) -> Result<(CertificateDer<'static>, PrivateKeyDer<'static>), String> {
    let (cert, key) = (folder.join("pc.crt"), folder.join("pc.key"));
    if let (Ok(cert), Ok(sealed)) = (std::fs::read(&cert), std::fs::read(&key)) {
        let key = os::reveal(&sealed)?;
        return Ok((cert.into(), PrivatePkcs8KeyDer::from(key).into()));
    }
    let made = rcgen::generate_simple_self_signed(vec!["gamehub-pc".to_string()]).map_err(|e| e.to_string())?;
    let bytes = made.signing_key.serialize_der();
    put(&key, &os::hide(&bytes)?).map_err(|e| e.to_string())?;
    put(&cert, made.cert.der()).map_err(|e| e.to_string())?;
    Ok((made.cert.der().clone(), PrivatePkcs8KeyDer::from(bytes).into()))
}

/// Anybody may show a certificate, and has to prove that its key is theirs.
/// Whether it is a known one is looked at with every question.
#[derive(Debug)]
struct Shown(Arc<rustls::crypto::CryptoProvider>);
impl ClientCertVerifier for Shown {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }
    fn verify_client_cert(&self, _: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: UnixTime) -> Result<ClientCertVerified, rustls::Error> {
        Ok(ClientCertVerified::assertion())
    }
    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }
    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

/// The home network, Tailscale and this PC. The open internet never.
pub fn is_near(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local() || (ip.octets()[0] == 100 && ip.octets()[1] & 0xC0 == 64),
        IpAddr::V6(ip) => ip.is_loopback() || ip.segments()[0] & 0xFFC0 == 0xFE80 || ip.segments()[0] & 0xFE00 == 0xFC00,
    }
}

/// The print devices know this PC by.
pub fn open(app: Arc<App>) -> Result<String, String> {
    let (cert, key) = own(&app.folder)?;
    let own = print(&cert);
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = ServerConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| e.to_string())?
        .with_client_cert_verifier(Arc::new(Shown(provider)))
        .with_single_cert(vec![cert], key)
        .map_err(|e| e.to_string())?;
    let config = Arc::new(config);
    let port = app.desk().port;
    let door = TcpListener::bind(("0.0.0.0", port)).map_err(|e| format!("port {port}: {e}"))?;
    let (pc, count) = (own.clone(), Arc::new(AtomicU32::new(0)));
    std::thread::spawn(move || {
        for line in door.incoming().flatten() {
            let near = line.peer_addr().is_ok_and(|a| is_near(a.ip()));
            if !near || count.load(Ordering::Relaxed) >= AT_ONCE {
                continue;
            }
            count.fetch_add(1, Ordering::Relaxed);
            let (app, config, pc, count) = (app.clone(), config.clone(), pc.clone(), count.clone());
            std::thread::spawn(move || {
                let _ = serve(&app, config, line, &pc);
                count.fetch_sub(1, Ordering::Relaxed);
            });
        }
    });
    Ok(own)
}

fn serve(app: &Arc<App>, config: Arc<ServerConfig>, line: TcpStream, pc: &str) -> std::io::Result<()> {
    line.set_read_timeout(Some(Duration::from_secs(20)))?;
    line.set_write_timeout(Some(Duration::from_secs(20)))?;
    line.set_nodelay(true)?;
    let mut tls = ServerConnection::new(config).map_err(std::io::Error::other)?;
    let mut line = line;
    while tls.is_handshaking() {
        tls.complete_io(&mut line)?;
    }
    let Some(device) = tls.peer_certificates().and_then(|c| c.first()).map(|c| print(c)) else {
        return Ok(());
    };
    let mut both = BufReader::new(StreamOwned::new(tls, line));
    while let Some(asked) = http::read(&mut both)? {
        let Some(what) = asked.path.strip_prefix("/v1/").filter(|_| asked.method == "POST") else {
            return http::answer(both.get_mut(), 404, "text/plain", b"");
        };
        match api::far(app, &device, pc, what, &asked) {
            api::Answer::Json(one) => http::json(both.get_mut(), &one)?,
            api::Answer::Bytes(bytes) => http::answer(both.get_mut(), 200, "application/octet-stream", &bytes)?,
            api::Answer::No(code) => http::json(both.get_mut(), &json!({ "error": code }))?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_near_addresses_get_in() {
        for (ip, near) in [("192.168.1.9", true), ("100.90.1.2", true), ("100.128.0.1", false), ("8.8.8.8", false), ("127.0.0.1", true), ("::ffff:8.8.8.8", false), ("fd7a:115c::1", true), ("2001:db8::1", false)] {
            assert_eq!(is_near(ip.parse().unwrap()), near, "{ip}");
        }
    }
}
