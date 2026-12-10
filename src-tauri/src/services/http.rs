use reqwest::blocking::ClientBuilder;
use std::sync::Arc;

/// Blocking client builder for every outbound request: Rustls with the `ring`
/// provider and the bundled Mozilla roots, as reqwest 0.12's `rustls-tls` did.
/// The OS verifier is not used, so Android needs no JNI setup and no C toolchain
/// beyond what `ring` already needs.
pub fn client_builder() -> ClientBuilder {
    let roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    // shortcut: rustls 0.23.48 deprecates the ring provider for lacking post-quantum key exchange.
    // reqwest 0.12's rustls-tls used this same provider, and aws-lc-rs would add a C/cmake build to
    // mobile and Windows; revisit if a post-quantum provider without that cost appears.
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    let mut tls = rustls::ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .expect("ring supports the default TLS versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    tls.alpn_protocols = vec![b"http/1.1".to_vec()];
    ClientBuilder::new().tls_backend_preconfigured(tls)
}
