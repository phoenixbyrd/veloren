//! Code and utils for Initializing the connection to the server.
use std::sync::Arc;

use common_net::msg::ServerInfo;
use network::{ConnectAddr, Network};
use rustls::client::danger::ServerCertVerified;
use tracing::warn;

use crate::{Error, addr};

#[derive(Clone)]
pub enum Credentials {
    UsernamePassword(String, String),
    Username(String),
}

pub trait CredentialProvider {
    ///provides a quick check to verify if a Auth Server is expected and
    /// trusted This function is expected to return quickly.
    fn auth_trusted(&self, auth_provider: &Option<String>) -> bool;

    ///Called by the client once we are connected to the server and the server
    /// is requiring us to provide Credentials.
    /// This function is expected to trigger UI to wait for a result. So the
    /// User might take a minute or so to log in.
    /// Throw Error in case you want to abort login.
    fn get_credentials(
        &self,
        auth_provider: &Option<String>,
    ) -> impl std::future::Future<Output = Result<Credentials, ()>> + Send;
}

/// Use in case you already know your Auth provider Username and Password
/// upfront.
#[derive(Default)]
pub struct StaticCredentialProvider {
    pub credentials_by_auth: std::collections::HashMap<Option<String>, Credentials>,
}

impl CredentialProvider for StaticCredentialProvider {
    fn auth_trusted(&self, auth_provider: &Option<String>) -> bool {
        self.credentials_by_auth.contains_key(auth_provider)
    }

    async fn get_credentials(&self, auth_provider: &Option<String>) -> Result<Credentials, ()> {
        self.credentials_by_auth
            .get(auth_provider)
            .cloned()
            .ok_or(())
    }
}

#[derive(Debug)]
pub enum ClientInitStage {
    /// A connection to the server is being created
    ConnectionEstablish,
    /// Waiting for server version
    WatingForServerVersion,
    /// Server Version successfuly arrived, do a first PING
    ServerVersionArrived(ServerInfo),
    /// We're currently authenticating with the server
    Authentication,
    /// Loading map data, site information, recipe information and other
    /// initialization data
    LoadingInitData,
    /// Prepare data received by the server to be used by the client (insert
    /// data into the ECS, render map)
    StartingClient,
    /// Requesting Plugins from Server and downloading them
    RequestingPlugins,
}

/// Use this to get the "token_or_username" which is required by a server, token
/// if auth is used, username if it runs without auth.
/// NOTE: only call it if you trust the auth_provider!

/// Android: `authc::AuthClient::new` loads native roots via
/// rustls-native-certs, which finds none on Android ("no native
/// root CA certificates found"). Build the same hyper-rustls
/// connector with roots parsed from the Android system CA store
/// and hand it to `AuthClient::with_client`. Desktop unchanged.
#[cfg(target_os = "android")]
fn android_auth_client(
    scheme: authc::Scheme,
    authority: authc::Authority,
) -> Result<authc::AuthClient, authc::AuthClientError> {
    fn b64_decode(input: &str) -> Option<Vec<u8>> {
        let mut table = [255u8; 256];
        for (i, c) in b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
            .iter()
            .enumerate()
        {
            table[*c as usize] = i as u8;
        }
        let mut out = Vec::new();
        let mut acc = 0u32;
        let mut bits = 0u32;
        for c in input.bytes() {
            if c == b'=' {
                break;
            }
            let v = table[c as usize];
            if v == 255 {
                continue;
            }
            acc = (acc << 6) | v as u32;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push((acc >> bits) as u8);
            }
        }
        Some(out)
    }

    let mut roots = rustls::RootCertStore::empty();
    let mut parsed = 0usize;
    if let Ok(entries) = std::fs::read_dir("/system/etc/security/cacerts") {
        for entry in entries.flatten() {
            let Ok(pem) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            for block in pem.split("-----BEGIN CERTIFICATE-----").skip(1) {
                let Some(end) = block.find("-----END CERTIFICATE-----") else {
                    continue;
                };
                if let Some(der) = b64_decode(&block[..end]) {
                    let (added, _) = roots.add_parsable_certificates([
                        rustls::pki_types::CertificateDer::from(der),
                    ]);
                    parsed += added;
                }
            }
        }
    }
    tracing::info!("android auth TLS: loaded {parsed} root CA certificates from system store");
    if parsed == 0 {
        return Err(authc::AuthClientError::CertificateLoad(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no root CA certificates in /system/etc/security/cacerts",
        )));
    }
    let tls = rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let https = hyper_rustls::HttpsConnectorBuilder::new()
        .with_tls_config(tls)
        .https_or_http()
        .enable_http1()
        .build();
    let client = hyper_util::client::legacy::Client::builder(
        hyper_util::rt::TokioExecutor::new(),
    )
    .build::<_, http_body_util::Full<bytes::Bytes>>(https);
    authc::AuthClient::with_client(scheme, authority, client)
}

pub(crate) async fn resolve_token_or_username(
    credentials: Credentials,
    trusted_auth_provider: &Option<String>,
) -> Result<String, Error> {
    match credentials {
        Credentials::Username(username) => Ok(username),
        Credentials::UsernamePassword(username, password) => match &trusted_auth_provider {
            Some(addr) => {
                let (scheme, authority) = match addr.split_once("://") {
                    Some((s, a)) => (s, a),
                    None => return Err(Error::AuthServerUrlInvalid(addr.to_string())),
                };

                let scheme = match scheme.parse::<authc::Scheme>() {
                    Ok(s) => s,
                    Err(_) => return Err(Error::AuthServerUrlInvalid(addr.to_string())),
                };

                let authority = match authority.parse::<authc::Authority>() {
                    Ok(a) => a,
                    Err(_) => return Err(Error::AuthServerUrlInvalid(addr.to_string())),
                };

                #[cfg(target_os = "android")]
                let auth_client = android_auth_client(scheme, authority)?;
                #[cfg(not(target_os = "android"))]
                let auth_client = authc::AuthClient::new(scheme, authority)?;
                Ok(auth_client
                    .sign_in(username, password)
                    .await?
                    .serialize())
            },
            None => Ok(username),
        },
    }
}

pub(crate) async fn connect_quic(
    network: &Network,
    hostname: String,
    override_port: Option<u16>,
    prefer_ipv6: bool,
    validate_tls: bool,
) -> Result<network::Participant, crate::error::Error> {
    let config = if validate_tls {
        quinn::ClientConfig::try_with_platform_verifier()?
    } else {
        warn!(
            "skipping validation of server identity. There is no guarantee that the server you're \
             connected to is the one you expect to be connecting to."
        );
        #[derive(Debug)]
        struct Verifier;
        impl rustls::client::danger::ServerCertVerifier for Verifier {
            fn verify_server_cert(
                &self,
                _end_entity: &rustls::pki_types::CertificateDer<'_>,
                _intermediates: &[rustls::pki_types::CertificateDer<'_>],
                _server_name: &rustls::pki_types::ServerName<'_>,
                _ocsp_response: &[u8],
                _now: rustls::pki_types::UnixTime,
            ) -> Result<ServerCertVerified, rustls::Error> {
                Ok(ServerCertVerified::assertion())
            }

            fn verify_tls12_signature(
                &self,
                _message: &[u8],
                _cert: &rustls::pki_types::CertificateDer<'_>,
                _dss: &rustls::DigitallySignedStruct,
            ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error>
            {
                Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
            }

            fn verify_tls13_signature(
                &self,
                _message: &[u8],
                _cert: &rustls::pki_types::CertificateDer<'_>,
                _dss: &rustls::DigitallySignedStruct,
            ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error>
            {
                Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
            }

            fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
                vec![
                    rustls::SignatureScheme::RSA_PKCS1_SHA1,
                    rustls::SignatureScheme::ECDSA_SHA1_Legacy,
                    rustls::SignatureScheme::RSA_PKCS1_SHA256,
                    rustls::SignatureScheme::ECDSA_NISTP256_SHA256,
                    rustls::SignatureScheme::RSA_PKCS1_SHA384,
                    rustls::SignatureScheme::ECDSA_NISTP384_SHA384,
                    rustls::SignatureScheme::RSA_PKCS1_SHA512,
                    rustls::SignatureScheme::ECDSA_NISTP521_SHA512,
                    rustls::SignatureScheme::RSA_PSS_SHA256,
                    rustls::SignatureScheme::RSA_PSS_SHA384,
                    rustls::SignatureScheme::RSA_PSS_SHA512,
                    rustls::SignatureScheme::ED25519,
                    rustls::SignatureScheme::ED448,
                ]
            }
        }

        let mut cfg = rustls::ClientConfig::builder()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Verifier))
            .with_no_client_auth();
        cfg.enable_early_data = true;

        quinn::ClientConfig::new(Arc::new(
            quinn::crypto::rustls::QuicClientConfig::try_from(cfg).unwrap(),
        ))
    };

    addr::try_connect(network, &hostname, override_port, prefer_ipv6, |a| {
        ConnectAddr::Quic(a, config.clone(), hostname.clone())
    })
    .await
}
