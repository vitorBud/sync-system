use std::{
    io::{self, Read, Write},
    net::{Shutdown, SocketAddr, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use ring::digest::{digest, SHA256};
use rustls::{
    client::{
        danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
        ResolvesClientCert, Resumption,
    },
    crypto::{
        ring::default_provider, verify_tls13_signature_with_raw_key, WebPkiSupportedAlgorithms,
    },
    pki_types::{
        CertificateDer, PrivatePkcs8KeyDer, ServerName, SubjectPublicKeyInfoDer, UnixTime,
    },
    server::{
        danger::{ClientCertVerified, ClientCertVerifier},
        ClientHello, ResolvesServerCert,
    },
    sign::CertifiedKey,
    CertificateError, ClientConfig, ClientConnection, Connection, DigitallySignedStruct,
    DistinguishedName, Error, ServerConfig, ServerConnection, SignatureScheme,
};
use serde::{de::DeserializeOwned, Serialize};

use super::route::Scope;

/// Conversa da 0.2.3, sem troca de capacidades.
const ALPN: &[u8] = b"sync-connect/1";
/// Mesmas mensagens, mais a troca de capacidades. O servidor escolhe a primeira em comum.
const ALPN_FEATURES: &[u8] = b"sync-connect/2";
const MAX_FRAME: usize = 192 * 1024;
const HANDSHAKE: Duration = Duration::from_secs(4);
const MESSAGE: Duration = Duration::from_secs(5);
const ED25519_SPKI_HEADER: &[u8] = &[
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
];

pub(super) fn fingerprint(key: &[u8]) -> String {
    use std::fmt::Write as _;
    digest(&SHA256, key)
        .as_ref()
        .iter()
        .fold(String::with_capacity(64), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid Connect TLS session")
}

#[derive(Debug)]
struct Identity(Arc<CertifiedKey>);
impl ResolvesServerCert for Identity {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }
    fn only_raw_public_keys(&self) -> bool {
        true
    }
}
impl ResolvesClientCert for Identity {
    fn resolve(&self, _: &[&[u8]], _: &[SignatureScheme]) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }
    fn only_raw_public_keys(&self) -> bool {
        true
    }
    fn has_certs(&self) -> bool {
        true
    }
}

#[derive(Debug)]
struct Proof(WebPkiSupportedAlgorithms, Option<String>);
impl Proof {
    fn key(cert: &CertificateDer<'_>, intermediates: &[CertificateDer<'_>]) -> Result<(), Error> {
        let key = cert.as_ref();
        if key.len() == ED25519_SPKI_HEADER.len() + 32
            && key.starts_with(ED25519_SPKI_HEADER)
            && intermediates.is_empty()
        {
            Ok(())
        } else {
            Err(Error::General("expected one Ed25519 public key".into()))
        }
    }

    fn signature(
        &self,
        msg: &[u8],
        cert: &CertificateDer<'_>,
        sig: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        if sig.scheme != SignatureScheme::ED25519 {
            return Err(Error::General("unexpected signature scheme".into()));
        }
        verify_tls13_signature_with_raw_key(
            msg,
            &SubjectPublicKeyInfoDer::from(cert.as_ref()),
            sig,
            &self.0,
        )
    }
}

// TLS verifies possession of each raw key. Trust itself is checked before any
// application operation, using the paired fingerprint or a live code comparison.
impl ServerCertVerifier for Proof {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        Self::key(cert, intermediates)?;
        if self
            .1
            .as_ref()
            .is_some_and(|expected| *expected != fingerprint(cert.as_ref()))
        {
            return Err(Error::InvalidCertificate(
                CertificateError::ApplicationVerificationFailure,
            ));
        }
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::General("TLS 1.3 required".into()))
    }
    fn verify_tls13_signature(
        &self,
        msg: &[u8],
        cert: &CertificateDer<'_>,
        sig: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.signature(msg, cert, sig)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }
    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}
impl ClientCertVerifier for Proof {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }
    fn verify_client_cert(
        &self,
        cert: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        Self::key(cert, intermediates).map(|_| ClientCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        Err(Error::General("TLS 1.3 required".into()))
    }
    fn verify_tls13_signature(
        &self,
        msg: &[u8],
        cert: &CertificateDer<'_>,
        sig: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.signature(msg, cert, sig)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ED25519]
    }
    fn requires_raw_public_keys(&self) -> bool {
        true
    }
}

pub(super) struct Tls {
    client: Arc<ClientConfig>,
    server: Arc<ServerConfig>,
    pub(super) fingerprint: String,
}

impl Tls {
    pub(super) fn new(pkcs8: &[u8]) -> io::Result<Self> {
        Self::with_protocols(pkcs8, vec![ALPN_FEATURES.to_vec(), ALPN.to_vec()])
    }

    /// Identidade que só conhece a conversa da 0.2.3.
    #[cfg(all(test, any(windows, target_os = "macos")))]
    pub(super) fn legacy(pkcs8: &[u8]) -> io::Result<Self> {
        Self::with_protocols(pkcs8, vec![ALPN.to_vec()])
    }

    fn with_protocols(pkcs8: &[u8], protocols: Vec<Vec<u8>>) -> io::Result<Self> {
        let provider = Arc::new(default_provider());
        let key = provider
            .key_provider
            .load_private_key(PrivatePkcs8KeyDer::from(pkcs8.to_vec()).into())
            .map_err(|_| invalid())?;
        let spki = key.public_key().ok_or_else(invalid)?;
        let fingerprint = fingerprint(spki.as_ref());
        let identity = Arc::new(Identity(Arc::new(CertifiedKey::new(
            vec![CertificateDer::from(spki.as_ref().to_vec())],
            key,
        ))));
        let proof = Arc::new(Proof(provider.signature_verification_algorithms, None));
        let mut client = ClientConfig::builder_with_provider(provider.clone())
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|_| invalid())?
            .dangerous()
            .with_custom_certificate_verifier(proof.clone())
            .with_client_cert_resolver(identity.clone());
        client.alpn_protocols.clone_from(&protocols);
        client.resumption = Resumption::disabled();
        let mut server = ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|_| invalid())?
            .with_client_cert_verifier(proof)
            .with_cert_resolver(identity);
        server.alpn_protocols = protocols;
        server.send_tls13_tickets = 0;
        Ok(Self {
            client: Arc::new(client),
            server: Arc::new(server),
            fingerprint,
        })
    }

    pub(super) fn dial(&self, address: SocketAddr, expected: Option<&str>) -> io::Result<Channel> {
        let stream = TcpStream::connect_timeout(&address, Duration::from_secs(2))?;
        let name = ServerName::try_from("sync-connect.local").map_err(|_| invalid())?;
        let config = if let Some(expected) = expected {
            let mut pinned = (*self.client).clone();
            pinned.dangerous().set_certificate_verifier(Arc::new(Proof(
                default_provider().signature_verification_algorithms,
                Some(expected.to_owned()),
            )));
            Arc::new(pinned)
        } else {
            self.client.clone()
        };
        let conn = ClientConnection::new(config, name).map_err(|_| invalid())?;
        Channel::open(Connection::Client(conn), stream).map_err(|error| {
            if matches!(
                error
                    .get_ref()
                    .and_then(|cause| cause.downcast_ref::<Error>()),
                Some(Error::InvalidCertificate(
                    CertificateError::ApplicationVerificationFailure
                ))
            ) {
                io::Error::new(io::ErrorKind::PermissionDenied, "peer identity changed")
            } else {
                error
            }
        })
    }

    pub(super) fn accept(&self, stream: TcpStream) -> io::Result<Channel> {
        let conn = ServerConnection::new(self.server.clone()).map_err(|_| invalid())?;
        Channel::open(Connection::Server(conn), stream)
    }
}

struct Socket {
    tcp: TcpStream,
    deadline: Instant,
    cancelled: Option<Arc<AtomicBool>>,
}
impl Socket {
    fn remaining(&self) -> io::Result<Duration> {
        self.deadline
            .checked_duration_since(Instant::now())
            .filter(|delay| !delay.is_zero())
            .ok_or_else(|| io::ErrorKind::TimedOut.into())
    }

    fn io_timeout(&self) -> io::Result<Duration> {
        let remaining = self.remaining()?;
        if let Some(cancelled) = &self.cancelled {
            if cancelled.load(Ordering::Acquire) {
                return Err(io::ErrorKind::ConnectionAborted.into());
            }
            return Ok(remaining.min(Duration::from_millis(250)));
        }
        Ok(remaining)
    }

    fn retry(&self, error: &io::Error) -> bool {
        self.cancelled.is_some()
            && matches!(
                error.kind(),
                io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
            )
    }
}
impl Read for Socket {
    fn read(&mut self, data: &mut [u8]) -> io::Result<usize> {
        loop {
            self.tcp.set_read_timeout(Some(self.io_timeout()?))?;
            match self.tcp.read(data) {
                Err(error) if self.retry(&error) => continue,
                result => return result,
            }
        }
    }
}
impl Write for Socket {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        loop {
            self.tcp.set_write_timeout(Some(self.io_timeout()?))?;
            match self.tcp.write(data) {
                Err(error) if self.retry(&error) => continue,
                result => return result,
            }
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) struct Channel {
    conn: Connection,
    socket: Socket,
    pub(super) fingerprint: String,
    pub(super) scope: Scope,
    /// O outro lado também sabe trocar capacidades.
    pub(super) features: bool,
    /// Prazo de cada mensagem. Entregas usam um maior, porque o disco do outro lado pode demorar.
    pub(super) patience: Duration,
}
impl Channel {
    fn open(mut conn: Connection, tcp: TcpStream) -> io::Result<Self> {
        tcp.set_nonblocking(false)?;
        tcp.set_nodelay(true)?;
        let mut socket = Socket {
            tcp,
            deadline: Instant::now() + HANDSHAKE,
            cancelled: None,
        };
        while conn.is_handshaking() {
            conn.complete_io(&mut socket)?;
        }
        let features = match conn.alpn_protocol() {
            Some(ALPN) => false,
            Some(ALPN_FEATURES) => true,
            _ => return Err(invalid()),
        };
        let peer = conn
            .peer_certificates()
            .and_then(|certs| certs.first())
            .ok_or_else(invalid)?;
        Ok(Self {
            fingerprint: fingerprint(peer.as_ref()),
            scope: Scope::Local,
            features,
            patience: MESSAGE,
            conn,
            socket,
        })
    }

    pub(super) fn code(&self, request: &str) -> io::Result<String> {
        let bytes = self
            .conn
            .export_keying_material(
                [0u8; 8],
                b"EXPORTER-SYNC-Connect-pairing-v1",
                Some(request.as_bytes()),
            )
            .map_err(|_| invalid())?;
        Ok(format!("{:08}", u64::from_be_bytes(bytes) % 100_000_000))
    }

    pub(super) fn shutdown_handle(&self) -> io::Result<TcpStream> {
        self.socket.tcp.try_clone()
    }

    pub(super) fn cancel_with(&mut self, flag: Arc<AtomicBool>) {
        self.socket.cancelled = Some(flag);
    }

    pub(super) fn message_ready(&mut self, wait: Duration) -> io::Result<bool> {
        match self.conn.reader().into_first_chunk() {
            Ok([]) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(_) => return Ok(true),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            Err(error) => return Err(error),
        }
        self.socket.tcp.set_read_timeout(Some(wait))?;
        match self.socket.tcp.peek(&mut [0]) {
            Ok(0) => Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(_) => Ok(true),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                Ok(false)
            }
            Err(error) => Err(error),
        }
    }

    pub(super) fn check_waiting_sender(&self) -> io::Result<()> {
        self.socket
            .tcp
            .set_read_timeout(Some(Duration::from_millis(200)))?;
        match self.socket.tcp.peek(&mut [0]) {
            Ok(0) => Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(_) => Err(invalid()),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                Ok(())
            }
            Err(error) => Err(error),
        }
    }

    pub(super) fn send<T: Serialize>(&mut self, value: &T) -> io::Result<()> {
        let data = serde_json::to_vec(value).map_err(|_| invalid())?;
        self.send_bytes(&data)
    }

    pub(super) fn send_bytes(&mut self, data: &[u8]) -> io::Result<()> {
        if data.is_empty() || data.len() > MAX_FRAME {
            return Err(invalid());
        }
        self.socket.deadline = Instant::now() + self.patience;
        self.conn
            .writer()
            .write_all(&(data.len() as u32).to_be_bytes())?;
        for chunk in data.chunks(16 * 1024) {
            self.conn.writer().write_all(chunk)?;
            while self.conn.wants_write() {
                self.conn.write_tls(&mut self.socket)?;
            }
        }
        Ok(())
    }

    pub(super) fn receive<T: DeserializeOwned>(
        &mut self,
        timeout: Option<Duration>,
    ) -> io::Result<T> {
        let data = self.receive_bytes(timeout, MAX_FRAME)?;
        serde_json::from_slice(&data).map_err(|_| invalid())
    }

    pub(super) fn receive_bytes(
        &mut self,
        timeout: Option<Duration>,
        limit: usize,
    ) -> io::Result<Vec<u8>> {
        self.socket.deadline = Instant::now() + timeout.unwrap_or(self.patience);
        let mut header = [0u8; 4];
        self.read_plain(&mut header)?;
        let size = u32::from_be_bytes(header) as usize;
        if size == 0 || size > MAX_FRAME.min(limit) {
            return Err(invalid());
        }
        let mut data = vec![0; size];
        self.read_plain(&mut data)?;
        Ok(data)
    }

    fn read_plain(&mut self, mut data: &mut [u8]) -> io::Result<()> {
        while !data.is_empty() {
            match self.conn.reader().read(data) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(read) => data = &mut data[read..],
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    self.conn.complete_io(&mut self.socket)?;
                }
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        let _ = self.socket.tcp.shutdown(Shutdown::Both);
    }
}
