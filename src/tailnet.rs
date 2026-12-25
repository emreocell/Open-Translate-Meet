//! `otm --tailscale`: an https address for every device in your own Tailscale network.
//!
//! `tailscale serve` carries the web app and the room messages, with a real certificate, which
//! browsers want before they allow a camera. Sound and pictures travel directly between the
//! Tailscale addresses, see `MediaNet::punch`.

use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use anyhow::Context;
use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::Command;

const INSTALL: &str = "Tailscale was not found. Install it from https://tailscale.com/download, \
                       sign in, then start again";

/// Where the installers put the program when it is not in the PATH
const PLACES: [&str; 3] = [
    "tailscale",
    r"C:\Program Files\Tailscale\tailscale.exe",
    "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
];

pub struct Tailnet {
    program: PathBuf,
    /// This computer, like `laptop.example.ts.net`
    pub name: String,
    pub ips: Vec<IpAddr>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Status {
    backend_state: String,
    #[serde(rename = "Self")]
    this: Option<Device>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Device {
    #[serde(rename = "DNSName", default)]
    name: String,
    #[serde(rename = "TailscaleIPs", default)]
    ips: Option<Vec<IpAddr>>,
}

impl Tailnet {
    pub async fn find() -> anyhow::Result<Self> {
        for place in PLACES {
            let asked = Command::new(place)
                .args(["status", "--json"])
                .stdin(Stdio::null())
                .output();
            match asked.await {
                Ok(answer) => return read_status(Path::new(place), &answer.stdout),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e).context("could not start tailscale"),
            }
        }
        anyhow::bail!("{INSTALL}")
    }

    /// Keeps the address open for as long as we run. Nothing stays behind in Tailscale.
    pub async fn share(self, port_url: String, address: Arc<OnceLock<String>>) {
        let mut told = false;
        loop {
            match self.serve(&port_url, &mut told, &address).await {
                // Someone still has to allow it. Ask again until they did.
                Ok(()) if told => tokio::time::sleep(Duration::from_secs(5)).await,
                Ok(()) => return,
                Err(e) => return tracing::error!("tailscale cannot share this server: {e:#}"),
            }
        }
    }

    async fn serve(
        &self,
        port_url: &str,
        told: &mut bool,
        address: &OnceLock<String>,
    ) -> anyhow::Result<()> {
        let mut child = Command::new(&self.program)
            .args(["serve", port_url])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        #[cfg(windows)]
        let _job = crate::tunnel::end_with_us(&child).context("could not guard tailscale")?;
        let out = BufReader::new(child.stdout.take().context("no output")?);
        let err = BufReader::new(child.stderr.take().context("no output")?);
        // It writes problems to one and the address to the other.
        let log = tokio::io::AsyncReadExt::chain(out, err);
        let (mut waiting, mut open, mut last) = (false, false, String::new());
        let mut log = BufReader::new(log);
        while let Some(news) = next(&mut log, &mut last).await? {
            match news {
                News::Allow(link) => {
                    waiting = true;
                    if !std::mem::replace(told, true) {
                        println!(
                            "  Tailscale wants you to allow this once. Open this page, then come back:\n\n  {link}\n"
                        );
                    }
                }
                News::Open if !open => {
                    open = true;
                    let _ = address.set(format!("https://{}", self.name));
                    println!(
                        "  Share     https://{} (for every device in your Tailscale network)\n",
                        self.name
                    );
                }
                News::Open => {}
            }
        }
        let _ = child.wait().await;
        anyhow::ensure!(waiting || open, "{last}");
        if open {
            anyhow::bail!("it stopped, so its address stopped working. Start otm again");
        }
        Ok(())
    }
}

#[derive(Debug, PartialEq)]
enum News {
    /// The page where the owner of the network turns this on
    Allow(String),
    Open,
}

/// Reads on until something matters. None at the end, and `last` then holds the last words.
async fn next(
    log: &mut (impl AsyncRead + Unpin + AsyncBufReadExt),
    last: &mut String,
) -> std::io::Result<Option<News>> {
    let mut line = String::new();
    loop {
        line.clear();
        if log.read_line(&mut line).await? == 0 {
            return Ok(None);
        }
        let text = line.trim();
        tracing::debug!("tailscale: {text}");
        if text.starts_with("https://login.tailscale.com/") {
            return Ok(Some(News::Allow(text.into())));
        }
        if text.starts_with("Available within your tailnet") {
            return Ok(Some(News::Open));
        }
        if !text.is_empty() {
            *last = text.into();
        }
    }
}

fn read_status(program: &Path, json: &[u8]) -> anyhow::Result<Tailnet> {
    let status: Status =
        serde_json::from_slice(json).context("Tailscale does not run on this computer")?;
    anyhow::ensure!(
        status.backend_state == "Running",
        "Tailscale is not connected. Sign in with `tailscale up`, then start again"
    );
    let this = status
        .this
        .context("Tailscale does not know this computer")?;
    let name = this.name.trim_end_matches('.').to_string();
    anyhow::ensure!(
        !name.is_empty(),
        "this computer has no name in Tailscale. Turn on MagicDNS in its admin console"
    );
    Ok(Tailnet {
        program: program.into(),
        name,
        ips: this.ips.unwrap_or_default(),
    })
}

/// The range that Tailscale gives to devices, 100.64.0.0/10.
pub fn contains(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    a == 100 && (64..128).contains(&b)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn read(log: &str) -> (Vec<News>, String) {
        let (mut all, mut last) = (Vec::new(), String::new());
        let mut log = BufReader::new(log.as_bytes());
        while let Some(news) = next(&mut log, &mut last).await.unwrap() {
            all.push(news);
        }
        (all, last)
    }

    #[test]
    fn reads_who_we_are() {
        let json = br#"{"BackendState":"Running","Self":{"DNSName":"laptop.example.ts.net.",
            "TailscaleIPs":["100.64.0.7","fd7a:115c:a1e0::7"],"Online":true},"Peer":{}}"#;
        let found = read_status(Path::new("tailscale"), json).unwrap();
        assert_eq!(found.name, "laptop.example.ts.net");
        assert_eq!(found.ips[0], IpAddr::from([100, 64, 0, 7]));
    }

    #[test]
    fn says_what_is_missing() {
        let problem = |json: &str| {
            let found = read_status(Path::new("tailscale"), json.as_bytes());
            found.err().unwrap().to_string()
        };
        assert!(problem(r#"{"BackendState":"NeedsLogin"}"#).contains("tailscale up"));
        assert!(problem("").contains("does not run"));
        let nameless = r#"{"BackendState":"Running","Self":{"DNSName":"","TailscaleIPs":null}}"#;
        assert!(problem(nameless).contains("MagicDNS"));
    }

    #[tokio::test]
    async fn understands_what_tailscale_prints() {
        let (news, _) = read(
            "Available within your tailnet:\n\nhttps://laptop.example.ts.net/\n\
             |-- proxy http://127.0.0.1:8080\n\nPress Ctrl+C to exit.\n",
        )
        .await;
        assert_eq!(news, [News::Open]);
        let (news, _) = read(
            "Serve is not enabled on your tailnet.\nTo enable, visit:\n\n\
             \t https://login.tailscale.com/f/serve?node=abc\n",
        )
        .await;
        let link = "https://login.tailscale.com/f/serve?node=abc".into();
        assert_eq!(news, [News::Allow(link)]);
        let (news, last) = read("error: Access denied: serve config denied\n").await;
        assert!(news.is_empty() && last.contains("denied"));
    }

    #[test]
    fn knows_its_own_range() {
        assert!(contains([100, 64, 0, 1].into()) && contains([100, 127, 255, 1].into()));
        assert!(!contains([100, 63, 0, 1].into()) && !contains([100, 128, 0, 1].into()));
    }
}
