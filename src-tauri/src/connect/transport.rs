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

use super::{
    internet::{self, Tunnel},
    route::Scope,
};
use crate::remote::guard::Duct;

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
        self.greet(Stream::tcp(stream)?, expected)
    }

    /// A mesma conversa da rede local, por dentro de um túnel. A chave é sempre fixada.
    pub(super) fn dial_over(&self, tunnel: Tunnel, expected: &str) -> io::Result<Channel> {
        self.greet(Stream::Tunnel(tunnel), Some(expected))
    }

    fn greet(&self, stream: Stream, expected: Option<&str>) -> io::Result<Channel> {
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
        self.answer(Stream::tcp(stream)?)
    }

    pub(super) fn accept_over(&self, tunnel: Tunnel) -> io::Result<Channel> {
        let scope = Scope::Internet(tunnel.id());
        let mut channel = self.answer(Stream::Tunnel(tunnel))?;
        channel.scope = scope;
        Ok(channel)
    }

    /// Começa outra conversa, com a mesma chave fixada, por uma conexão que o par repassa.
    pub(super) fn dial_through(&self, stream: Stream, expected: &str) -> io::Result<Channel> {
        self.greet(stream, Some(expected))
    }

    /// O outro lado de `dial_through`, no serviço do sistema.
    pub(super) fn accept_through(&self, duct: Box<dyn Duct>) -> io::Result<Channel> {
        let mut channel = self.answer(Stream::through(duct))?;
        channel.scope = Scope::Inside;
        Ok(channel)
    }

    fn answer(&self, stream: Stream) -> io::Result<Channel> {
        let conn = ServerConnection::new(self.server.clone()).map_err(|_| invalid())?;
        Channel::open(Connection::Server(conn), stream)
    }
}

/// O que carrega os bytes já cifrados pelo TLS do Connect.
pub(super) enum Stream {
    Tcp(TcpStream),
    Tunnel(Tunnel),
    /// Um canal deste computador com o serviço do sistema, e o que `ready` já leu dele.
    Duct(Box<dyn Duct>, Vec<u8>),
}

fn waited(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
    )
}

impl Stream {
    fn tcp(stream: TcpStream) -> io::Result<Self> {
        stream.set_nonblocking(false)?;
        stream.set_nodelay(true)?;
        Ok(Self::Tcp(stream))
    }

    pub(super) fn through(duct: Box<dyn Duct>) -> Self {
        Self::Duct(duct, Vec::new())
    }

    /// Uma metade para ler e outra para escrever, em threads diferentes.
    fn split(mut self) -> io::Result<(Self, Self)> {
        let reader = match &mut self {
            Self::Tcp(tcp) => Self::Tcp(tcp.try_clone()?),
            Self::Tunnel(tunnel) => Self::Tunnel(tunnel.take_reader()),
            Self::Duct(duct, ahead) => Self::Duct(duct.twin(), std::mem::take(ahead)),
        };
        Ok((reader, self))
    }

    fn closer(&self) -> io::Result<Closer> {
        Ok(match self {
            Self::Tcp(tcp) => Closer::Tcp(tcp.try_clone()?),
            Self::Tunnel(tunnel) => Closer::Tunnel(tunnel.closer()),
            Self::Duct(duct, _) => Closer::Duct(duct.twin()),
        })
    }

    fn read(&mut self, data: &mut [u8], wait: Duration) -> io::Result<usize> {
        match self {
            Self::Duct(duct, ahead) => {
                if ahead.is_empty() {
                    return duct.read(data, wait);
                }
                let size = data.len().min(ahead.len());
                data[..size].copy_from_slice(&ahead[..size]);
                ahead.drain(..size);
                Ok(size)
            }
            Self::Tcp(tcp) => {
                tcp.set_read_timeout(Some(wait))?;
                tcp.read(data)
            }
            Self::Tunnel(tunnel) => tunnel.read(data, wait),
        }
    }

    fn write(&mut self, data: &[u8], wait: Duration) -> io::Result<usize> {
        match self {
            Self::Tcp(tcp) => {
                tcp.set_write_timeout(Some(wait))?;
                tcp.write(data)
            }
            Self::Tunnel(tunnel) => tunnel.write(data, wait),
            Self::Duct(duct, _) => duct.write(data, wait),
        }
    }

    /// Há bytes para ler? Um fim de conversa é um erro.
    fn ready(&mut self, wait: Duration) -> io::Result<bool> {
        match self {
            Self::Tcp(tcp) => {
                tcp.set_read_timeout(Some(wait))?;
                match tcp.peek(&mut [0]) {
                    Ok(0) => Err(io::ErrorKind::UnexpectedEof.into()),
                    Ok(_) => Ok(true),
                    Err(error) if waited(&error) => Ok(false),
                    Err(error) => Err(error),
                }
            }
            Self::Tunnel(tunnel) => tunnel.ready(wait),
            Self::Duct(duct, ahead) => {
                if !ahead.is_empty() {
                    return Ok(true);
                }
                let mut data = [0; 4096];
                match duct.read(&mut data, wait) {
                    Ok(0) => Err(io::ErrorKind::UnexpectedEof.into()),
                    Ok(size) => {
                        ahead.extend_from_slice(&data[..size]);
                        Ok(true)
                    }
                    Err(error) if waited(&error) => Ok(false),
                    Err(error) => Err(error),
                }
            }
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        match self {
            Self::Tcp(tcp) => {
                let _ = tcp.shutdown(Shutdown::Both);
            }
            Self::Duct(duct, _) => duct.close(),
            Self::Tunnel(_) => {}
        }
    }
}

/// Repassa bytes nos dois sentidos até um dos lados terminar. O conteúdo segue cifrado entre
/// as duas pontas, e daqui não dá para lê-lo.
pub(super) fn join(outside: Stream, duct: Box<dyn Duct>) -> io::Result<()> {
    fn pump(mut from: Stream, mut to: Stream) {
        let mut data = vec![0; 64 * 1024];
        loop {
            let mut left = match from.read(&mut data, Duration::from_secs(30)) {
                Ok(0) => return,
                Ok(size) => &data[..size],
                Err(error) if waited(&error) => continue,
                Err(_) => return,
            };
            while !left.is_empty() {
                match to.write(left, MESSAGE) {
                    Ok(size) if size > 0 => left = &left[size..],
                    _ => return,
                }
            }
        }
    }
    let inside = Stream::through(duct);
    let ends = [outside.closer()?, inside.closer()?];
    let (outside_reader, outside_writer) = outside.split()?;
    let (inside_reader, inside_writer) = inside.split()?;
    let over = || ends.iter().for_each(Closer::close);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            pump(outside_reader, inside_writer);
            over();
        });
        pump(inside_reader, outside_writer);
        over();
    });
    Ok(())
}

/// Encerra uma conversa a partir de outra thread.
pub(super) enum Closer {
    Tcp(TcpStream),
    Tunnel(internet::Closer),
    Duct(Box<dyn Duct>),
}

impl Closer {
    pub(super) fn close(&self) {
        match self {
            Self::Tcp(tcp) => {
                let _ = tcp.shutdown(Shutdown::Both);
            }
            Self::Tunnel(tunnel) => tunnel.close(),
            Self::Duct(duct) => duct.close(),
        }
    }
}

struct Socket {
    stream: Stream,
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
        self.cancelled.is_some() && waited(error)
    }
}
impl Read for Socket {
    fn read(&mut self, data: &mut [u8]) -> io::Result<usize> {
        loop {
            let wait = self.io_timeout()?;
            match self.stream.read(data, wait) {
                Err(error) if self.retry(&error) => continue,
                result => return result,
            }
        }
    }
}
impl Write for Socket {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        loop {
            let wait = self.io_timeout()?;
            match self.stream.write(data, wait) {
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
    fn open(mut conn: Connection, stream: Stream) -> io::Result<Self> {
        let mut socket = Socket {
            stream,
            deadline: Instant::now() + HANDSHAKE,
            cancelled: None,
        };
        while conn.is_handshaking() {
            if let Err(error) = conn.complete_io(&mut socket) {
                if let (Stream::Tunnel(tunnel), true) = (&socket.stream, waited(&error)) {
                    tunnel.abandon();
                }
                return Err(error);
            }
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

    pub(super) fn closer(&self) -> io::Result<Closer> {
        self.socket.stream.closer()
    }

    /// Encerra este TLS e devolve a conexão, para outra conversa cifrada começar nela. Só vale
    /// quando os dois lados já leram tudo: quem chama combina isso numa pergunta e uma resposta.
    pub(super) fn release(self) -> Stream {
        self.socket.stream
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
        self.socket.stream.ready(wait)
    }

    pub(super) fn check_waiting_sender(&mut self) -> io::Result<()> {
        if self.socket.stream.ready(Duration::from_millis(200))? {
            return Err(invalid());
        }
        Ok(())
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
