use std::sync::Arc;

use futures_util::{SinkExt, StreamExt};
use meetesh_core::sync::protocol::{encode_audio, encode_late_audio, ClientMsg, ServerMsg};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerifier, ServerCertVerified};
use rustls::crypto::{ring, verify_tls12_signature, verify_tls13_signature, CryptoProvider};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

use crate::identity::fingerprint_of;

/// Accepts one certificate only: the one whose fingerprint was in the QR code. Names and dates do not matter.
#[derive(Debug)]
struct Pinned {
    fingerprint: String,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(&self, end_entity: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
        if fingerprint_of(end_entity.as_ref()) == self.fingerprint {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General("this is not the laptop that was paired".into()))
        }
    }
    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }
    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

/// One connection from the phone's side (also used by the tests).
pub struct Client {
    ws: WebSocketStream<TlsStream<TcpStream>>,
}

/// Connect to `host:port` and trust only the certificate with this fingerprint.
pub async fn connect(addr: &str, fingerprint: &str) -> Result<Client, String> {
    let provider = Arc::new(ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Pinned { fingerprint: fingerprint.to_lowercase(), provider }))
        .with_no_client_auth();
    let tcp = TcpStream::connect(addr).await.map_err(|e| e.to_string())?;
    let name = ServerName::try_from("meetesh.local").map_err(|e| e.to_string())?;
    let tls = tokio_rustls::TlsConnector::from(Arc::new(config)).connect(name, tcp).await.map_err(|e| e.to_string())?;
    let (ws, _) = tokio_tungstenite::client_async("wss://meetesh.local/", tls).await.map_err(|e| e.to_string())?;
    Ok(Client { ws })
}

impl Client {
    pub async fn send(&mut self, m: &ClientMsg) -> Result<(), String> {
        let text = serde_json::to_string(m).map_err(|e| e.to_string())?;
        self.ws.send(Message::text(text)).await.map_err(|e| e.to_string())
    }

    pub async fn send_audio(&mut self, seq: u32, samples: &[f32]) -> Result<(), String> {
        self.ws.send(Message::binary(encode_audio(seq, samples))).await.map_err(|e| e.to_string())
    }

    /// A frame sent late, while catching up (see [`meetesh_core::sync::protocol::LATE_FLAG`]).
    pub async fn send_late_audio(&mut self, seq: u32, samples: &[f32]) -> Result<(), String> {
        self.ws.send(Message::binary(encode_late_audio(seq, samples))).await.map_err(|e| e.to_string())
    }

    /// The next message from the laptop, or None when the connection is closed.
    pub async fn recv(&mut self) -> Option<ServerMsg> {
        loop {
            match self.ws.next().await? {
                Ok(Message::Text(t)) => {
                    if let Ok(m) = serde_json::from_str(t.as_str()) {
                        return Some(m);
                    }
                }
                Ok(Message::Close(_)) | Err(_) => return None,
                Ok(_) => {}
            }
        }
    }
}
