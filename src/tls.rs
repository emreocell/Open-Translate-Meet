//! Browsers only allow cameras on HTTPS or localhost, so HTTPS has to be effortless.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::Arc;

use anyhow::Context;
use axum::Router;
use axum::http::uri::Authority;
use axum::http::{StatusCode, Uri};
use axum::response::Redirect;
use axum_server::Handle;
use axum_server::tls_rustls::RustlsConfig;
use futures_util::StreamExt;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;
use rustls::{ClientConfig, RootCertStore};
use rustls_acme::AcmeConfig;
use rustls_acme::caches::DirCache;

use crate::config::{Config, write_private};

pub async fn serve(
    config: &Config,
    router: Router,
    ips: &[IpAddr],
    handle: Handle<SocketAddr>,
) -> anyhow::Result<()> {
    let app = router.into_make_service_with_connect_info::<SocketAddr>();
    if let Some(domain) = &config.domain {
        let cache = config.data_dir.join("certificates");
        let mut acme = AcmeConfig::new([domain.clone()])
            .contact(config.acme_email.iter().map(|e| format!("mailto:{e}")))
            .cache(DirCache::new(cache));
        acme = match &config.acme_directory {
            Some(url) => acme.directory(url),
            None => acme.directory_lets_encrypt(true),
        };
        if let Some(file) = &config.acme_root {
            acme = acme.client_tls_config(trust_only(file)?);
        }
        let mut state = acme.state();
        let acceptor = state.axum_acceptor(state.default_rustls_config());
        tokio::spawn(async move {
            while let Some(event) = state.next().await {
                match event {
                    Ok(event) => tracing::info!("certificate: {event:?}"),
                    Err(e) => tracing::error!("certificate: {e}"),
                }
            }
        });
        tokio::spawn(redirect_to_https(domain.clone()));
        let addr = SocketAddr::from((Ipv4Addr::UNSPECIFIED, 443));
        axum_server::bind(addr)
            .handle(handle)
            .acceptor(acceptor)
            .serve(app)
            .await
            .context("port 443 is not available. Is another web server running?")?;
    } else if config.self_signed {
        let (cert, key) = self_signed(&config.data_dir, ips)?;
        let tls = RustlsConfig::from_pem(cert, key).await?;
        axum_server::bind_rustls(config.listen, tls)
            .handle(handle)
            .serve(app)
            .await?;
    } else {
        axum_server::bind(config.listen)
            .handle(handle)
            .serve(app)
            .await
            .with_context(|| format!("could not listen on {}", config.listen))?;
    }
    Ok(())
}

/// For talking to a private certificate authority, which browsers and we do not know.
fn trust_only(file: &Path) -> anyhow::Result<Arc<ClientConfig>> {
    let mut roots = RootCertStore::empty();
    for cert in CertificateDer::pem_file_iter(file)? {
        roots.add(cert?)?;
    }
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

async fn redirect_to_https(domain: String) {
    let app = Router::new().fallback(move |uri: Uri| async move {
        let mut parts = uri.into_parts();
        parts.scheme = Some(axum::http::uri::Scheme::HTTPS);
        parts.authority = domain.parse::<Authority>().ok();
        parts
            .path_and_query
            .get_or_insert(axum::http::uri::PathAndQuery::from_static("/"));
        Uri::from_parts(parts)
            .map(|uri| Redirect::permanent(&uri.to_string()))
            .map_err(|_| StatusCode::BAD_REQUEST)
    });
    let addr = SocketAddr::from((Ipv4Addr::UNSPECIFIED, 80));
    if let Err(e) = axum_server::bind(addr).serve(app.into_make_service()).await {
        tracing::warn!("no redirect from http, port 80 is not available: {e}");
    }
}

/// Kept on disk, so a browser that accepted the certificate once does not ask again.
fn self_signed(dir: &Path, ips: &[IpAddr]) -> anyhow::Result<(Vec<u8>, Vec<u8>)> {
    let (cert_file, key_file) = (dir.join("self-signed.pem"), dir.join("self-signed.key"));
    if let (Ok(cert), Ok(key)) = (std::fs::read(&cert_file), std::fs::read(&key_file)) {
        return Ok((cert, key));
    }
    let mut names = vec!["localhost".to_string(), "127.0.0.1".to_string()];
    names.extend(ips.iter().map(IpAddr::to_string));
    let made = rcgen::generate_simple_self_signed(names)?;
    let (cert, key) = (
        made.cert.pem().into_bytes(),
        made.signing_key.serialize_pem().into_bytes(),
    );
    std::fs::create_dir_all(dir)?;
    write_private(&cert_file, &cert)?;
    write_private(&key_file, &key)?;
    Ok((cert, key))
}
