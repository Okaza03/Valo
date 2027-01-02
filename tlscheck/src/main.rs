#[path = "../../apps/valo/src/net.rs"]
#[allow(dead_code)]
mod net;
use std::time::{Duration, Instant};

fn main() {
    let agent = net::Builder::new()
        .timeout(Duration::from_secs(40))
        .user_agent("tls-check")
        .build();
    let mut bad = 0;
    // what Valo talks to: any answer means the secure connection worked
    for url in [
        "https://github.com/",
        "https://api.github.com/zen",
        "https://raw.githubusercontent.com/",
        "https://images.metahub.space/",
        "https://image.tmdb.org/",
        "https://v3-cinemeta.strem.io/manifest.json",
        "https://query.wikidata.org/",
        "https://commons.wikimedia.org/",
    ] {
        let t = Instant::now();
        let got = match agent.get(url).call() {
            Ok(r) => format!("ok {}", r.status()),
            Err(net::Error::Status(code, _)) => format!("ok {code}"),
            Err(e) => {
                bad += 1;
                format!("FAILED {e}")
            }
        };
        println!("{got:<60} {url} {:?}", t.elapsed());
    }
    // must be refused
    for url in [
        "https://expired.badssl.com/",
        "https://wrong.host.badssl.com/",
        "https://self-signed.badssl.com/",
        "https://untrusted-root.badssl.com/",
    ] {
        match agent.get(url).call() {
            Err(net::Error::Status(..)) | Ok(_) => {
                bad += 1;
                println!("ACCEPTED a bad certificate: {url}");
            }
            Err(e) => println!("refused: {url}: {e}"),
        }
    }
    std::process::exit(i32::from(bad > 0));
}
