//! Open Translate Meet: video meetings where everyone speaks their own language.

mod admin;
mod audio;
mod bot;
mod config;
mod files;
mod glossary;
mod hub;
mod limits;
mod mail;
mod mcp;
mod net;
mod page;
mod pool;
mod room;
mod say;
mod server;
mod tailnet;
mod text;
mod tls;
mod translate;
mod tunnel;
mod voice;

use std::io::{Read, Write};
use std::time::Duration;

use anyhow::Context;
use tracing_subscriber::EnvFilter;

use config::{Cli, Command, Config};

fn main() -> anyhow::Result<()> {
    let cli = Cli::load();
    let config = cli.config.normalized();
    match cli.command {
        Some(Command::Setup) => return config::setup(),
        Some(Command::Health) => return health(&config),
        None => {}
    }
    let filter =
        EnvFilter::try_from_env("OTM_LOG").unwrap_or_else(|_| EnvFilter::new("warn,otm=info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .init();
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .map_err(|_| anyhow::anyhow!("TLS was set up twice"))?;
    str0m::crypto::from_feature_flags().install_process_default();
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(run(config))
}

async fn run(config: Config) -> anyhow::Result<()> {
    let config = admin::with_stored_keys(config)?;
    let ai = room::Ai::new(&config)?;
    let mailer = mail::Mailer::new(&config)?;
    let glossary = glossary::Glossary::of_server(&config)?;
    anyhow::ensure!(
        !((config.tunneling() || config.tailscale) && config.https()),
        "a tunnel and Tailscale bring their own https address. \
         Leave out OTM_DOMAIN and OTM_SELF_SIGNED"
    );
    let tailnet = if config.tailscale {
        Some(tailnet::Tailnet::find().await?)
    } else {
        None
    };
    let mut ips = net::resolve_public_ips(&config.public_ip, config.domain.as_deref()).await;
    for ip in tailnet.iter().flat_map(|t| &t.ips) {
        if ip.is_ipv4() && !ips.contains(ip) {
            ips.push(*ip);
        }
    }
    let net = net::MediaNet::bind(config.media_port, ips, config.tailscale).await?;
    let ips = net.addresses().to_vec();
    let external = match config.stun() {
        Some(server) => net.keep_open(server).await,
        None => None,
    };
    let tunnel = if config.tunneling() {
        println!("\n  Opening the tunnel...");
        Some(tunnel::Tunnel::open(&config).await?)
    } else {
        None
    };
    greet(&config, &ai.speech, &ips, external, tunnel.as_ref());
    // Where guests reach us, once that is known. An address for everyone goes before one for Tailscale.
    let address = std::sync::Arc::new(std::sync::OnceLock::new());
    if let Some(url) = tunnel.as_ref().and_then(|t| t.url.clone()) {
        let _ = address.set(url);
    }
    if let Some(tailnet) = tailnet {
        tokio::spawn(tailnet.share(config.local_url(), address.clone()));
    }
    let mut ctx = room::Context::new(net, ai, &config, glossary);
    ctx.mail = mailer.clone();
    let hub =
        hub::Hub::new(ctx, config.clone(), address).context("could not open the data folder")?;
    if let Some(mailer) = &mailer {
        mailer.check();
    }
    let handle = axum_server::Handle::new();
    tokio::spawn({
        let handle = handle.clone();
        async move {
            shutdown_signal().await;
            handle.graceful_shutdown(Some(Duration::from_secs(1)));
        }
    });
    if let Some(mut tunnel) = tunnel {
        tokio::spawn(async move {
            tunnel.closed().await;
            // Ctrl+C reaches cloudflared too. Then we are about to end as well.
            tokio::time::sleep(Duration::from_secs(2)).await;
            tracing::error!("the tunnel closed, so its address stopped working. Start otm again");
        });
    }
    let result = tls::serve(&config, server::router(hub.clone()), &ips, handle).await;
    hub.save();
    if let Some(mailer) = mailer {
        // Docker gives a container ten seconds.
        hub.stop(Duration::from_secs(1)).await;
        mailer.finish(Duration::from_secs(6)).await;
    }
    result
}

fn greet(
    config: &Config,
    speech: &translate::Engine,
    ips: &[std::net::IpAddr],
    external: Option<std::net::SocketAddr>,
    tunnel: Option<&tunnel::Tunnel>,
) {
    let scheme = if config.https() { "https" } else { "http" };
    let port = config.listen.port();
    println!("\n  Open Translate Meet {}\n", env!("CARGO_PKG_VERSION"));
    match &config.domain {
        Some(domain) => println!("  Open      https://{domain}"),
        None => {
            println!("  Open      {scheme}://localhost:{port}");
            if config.self_signed {
                println!("  Network   https://{}:{port}", ips[0]);
            }
        }
    }
    match tunnel.map(|t| &t.url) {
        Some(Some(url)) => println!("  Share     {url}"),
        Some(None) => println!("  Share     the address of your tunnel at Cloudflare"),
        None => {}
    }
    println!(
        "  Media     port {} (UDP and TCP) on {}",
        config.media_port, ips[0]
    );
    if speech.enabled() {
        println!("  Speech    {}", speech.summary);
    } else {
        println!("  Speech    off. Run `otm setup` to add a key");
    }
    if speech.enabled() && !config.paid_only_in.is_empty() && !speech.has_paid() {
        println!(
            "            and off for {}: no paid key",
            config.paid_only_in.join(", ")
        );
    }
    if config.stun().is_some() {
        match external {
            Some(addr) => println!("  Router    lets sound and pictures through at {addr}"),
            None => println!(
                "  Router    no way through found. Forward port {}/udp to this computer",
                config.media_port
            ),
        }
    }
    if (config.domain.is_some() || tunnel.is_some()) && config.create_key.is_none() {
        println!(
            "\n  Anyone can start a meeting here and use your key. Set OTM_CREATE_KEY to limit that."
        );
    }
    println!();
}

async fn shutdown_signal() {
    let ctrl_c = async { drop(tokio::signal::ctrl_c().await) };
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let Ok(mut term) = signal(SignalKind::terminate()) else {
            return ctrl_c.await;
        };
        tokio::select! { _ = ctrl_c => {}, _ = term.recv() => {} }
    }
    #[cfg(not(unix))]
    ctrl_c.await;
}

/// The Docker image has no shell or curl, so the binary checks itself.
fn health(config: &Config) -> anyhow::Result<()> {
    let port = if config.domain.is_some() {
        443
    } else {
        config.listen.port()
    };
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(3))?;
    if config.https() {
        return Ok(());
    }
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.write_all(b"GET /health HTTP/1.0\r\nHost: localhost\r\n\r\n")?;
    let mut answer = String::new();
    stream.take(1024).read_to_string(&mut answer)?;
    anyhow::ensure!(answer.contains(" 200 "), "the server is not healthy");
    Ok(())
}

/// Random text for keys, safe to put in URLs.
pub fn secret(bytes: usize) -> String {
    use base64::Engine as _;
    let raw: Vec<u8> = (0..bytes).map(|_| rand::random()).collect();
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw)
}

/// Compares without revealing through timing how much of a secret was right.
pub fn same_secret(a: &str, b: &str) -> bool {
    use subtle::ConstantTimeEq;
    a.as_bytes().ct_eq(b.as_bytes()).into()
}
