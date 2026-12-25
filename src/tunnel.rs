//! `otm --tunnel`: a public https address for a server on your own computer, through Cloudflare.
//!
//! The tunnel carries the web app and the room messages. Cloudflare does not carry UDP through it,
//! so sound and pictures travel directly, see `MediaNet::keep_open`.

use std::process::Stdio;
use std::time::Duration;

use anyhow::Context;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};

use crate::config::Config;

const INSTALL: &str = "cloudflared was not found. Install it, then start again:

  Windows   winget install Cloudflare.cloudflared
  macOS     brew install cloudflared
  Linux     https://github.com/cloudflare/cloudflared/releases";

pub struct Tunnel {
    child: Child,
    #[cfg(windows)]
    _job: win32job::Job,
    /// None for a named tunnel: its address is set in the Cloudflare dashboard
    pub url: Option<String>,
}

impl Tunnel {
    pub async fn open(config: &Config) -> anyhow::Result<Self> {
        let mut command = Command::new("cloudflared");
        command.args(["tunnel", "--no-autoupdate"]);
        let named = config.tunnel_token.is_some();
        if let Some(token) = &config.tunnel_token {
            // The environment, because other users can read the arguments of a process.
            command.env("TUNNEL_TOKEN", token).arg("run");
        } else {
            // A config file of another tunnel on this computer would get in the way.
            let empty = config.data_dir.join("cloudflared.yml");
            std::fs::create_dir_all(&config.data_dir)?;
            std::fs::write(&empty, "# Kept empty by `otm --tunnel`.\n")?;
            command.arg("--config").arg(empty);
            command.args(["--url", &config.local_url()]);
        }
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => anyhow::bail!("{INSTALL}"),
            Err(e) => return Err(e).context("could not start cloudflared"),
        };
        #[cfg(windows)]
        let job = end_with_us(&child).context("could not guard cloudflared")?;
        let mut log = BufReader::new(child.stderr.take().context("no output")?);
        let ready = wait_until_ready(&mut log, named);
        let url = tokio::time::timeout(Duration::from_secs(40), ready)
            .await
            .context("Cloudflare did not answer in time")??;
        // Nobody reads the rest, but a full pipe would stop cloudflared.
        tokio::spawn(async move {
            let mut line = String::new();
            while log.read_line(&mut line).await.is_ok_and(|n| n > 0) {
                tracing::debug!("cloudflared: {}", line.trim_end());
                line.clear();
            }
        });
        Ok(Self {
            child,
            #[cfg(windows)]
            _job: job,
            url,
        })
    }

    /// Returns when cloudflared ends, which it should not.
    pub async fn closed(&mut self) {
        let _ = self.child.wait().await;
    }
}

/// Windows keeps the children of a process that gets killed. Their address would stay open to
/// whatever listens on that port next.
#[cfg(windows)]
pub fn end_with_us(child: &Child) -> anyhow::Result<win32job::Job> {
    let mut limits = win32job::ExtendedLimitInfo::new();
    limits.limit_kill_on_job_close();
    let job = win32job::Job::create_with_limit_info(&limits)?;
    let handle = child.raw_handle().context("it already ended")?;
    job.assign_process(handle as isize)?;
    Ok(job)
}

async fn wait_until_ready(
    log: &mut (impl AsyncRead + Unpin + Send + AsyncBufReadExt),
    named: bool,
) -> anyhow::Result<Option<String>> {
    let mut line = String::new();
    let mut url = None;
    let mut problem = String::from("no reason given");
    loop {
        line.clear();
        if log.read_line(&mut line).await? == 0 {
            anyhow::bail!("cloudflared stopped: {problem}");
        }
        if line.contains(" ERR ") || line.contains("error") {
            problem = line.trim().to_string();
        }
        url = url.or_else(|| quick_url(&line));
        // The address works once the first connection to Cloudflare stands.
        if line.contains("Registered tunnel connection") && (named || url.is_some()) {
            return Ok(url);
        }
    }
}

fn quick_url(line: &str) -> Option<String> {
    let start = line.find("https://")?;
    let rest = &line[start + 8..];
    let end = rest
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '.')
        .unwrap_or(rest.len());
    let host = &rest[..end];
    (host.ends_with(".trycloudflare.com") && host != "api.trycloudflare.com")
        .then(|| format!("https://{host}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn read(log: &str, named: bool) -> anyhow::Result<Option<String>> {
        wait_until_ready(&mut BufReader::new(log.as_bytes()), named).await
    }

    #[tokio::test]
    async fn finds_the_address_once_the_tunnel_stands() {
        let log = "\
2026-12-25T10:00:00Z INF Requesting new quick Tunnel on trycloudflare.com...
2026-12-25T10:00:02Z INF |  https://calm-blue-sky.trycloudflare.com                |
2026-12-25T10:00:03Z INF Registered tunnel connection connIndex=0
";
        let url = read(log, false).await.unwrap();
        assert_eq!(
            url.as_deref(),
            Some("https://calm-blue-sky.trycloudflare.com")
        );
    }

    #[tokio::test]
    async fn says_why_cloudflare_refused() {
        let log = "2026-12-25T10:00:00Z ERR Error unmarshaling QuickTunnel response: error code: 1015\n\
                   see https://api.trycloudflare.com/tunnel\n";
        let error = read(log, false).await.unwrap_err().to_string();
        assert!(error.contains("1015"), "{error}");
    }

    #[tokio::test]
    async fn a_named_tunnel_has_no_address_of_its_own() {
        let log = "INF Registered tunnel connection connIndex=0\n";
        assert_eq!(read(log, true).await.unwrap(), None);
    }
}
