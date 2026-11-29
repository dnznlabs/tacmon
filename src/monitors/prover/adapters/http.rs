//! The prover's API over HTTP. Every request is a GET: the same paths take a POST that switches a job on or off,
//! and nothing here can make one.

use super::wire;
pub use crate::monitors::common::http::create_http_client;
use crate::monitors::{
    common::http::get,
    prover::{
        model::{Ceremony, Health, HelpDesk, Mining, PoolState},
        ports::{Fut, Pool, Prover},
    },
};
use anyhow::Context;

pub struct HttpProver {
    http: reqwest::Client,
    base: String,
}

pub fn create_http_prover(http: reqwest::Client, base: &str) -> HttpProver {
    HttpProver { http, base: base.trim_end_matches('/').to_string() }
}

impl Prover for HttpProver {
    fn health(&self) -> Fut<'_, Health> {
        Box::pin(async move { wire::health(&get(&self.http, &format!("{}/health", self.base)).await?).context("/health did not say the prover is well") })
    }
    fn mining(&self) -> Fut<'_, Mining> {
        Box::pin(async move { wire::mining(&get(&self.http, &format!("{}/mine", self.base)).await?).context("/mine answered without saying on or off") })
    }
    fn helpdesk(&self) -> Fut<'_, HelpDesk> {
        Box::pin(
            async move { wire::helpdesk(&get(&self.http, &format!("{}/helpdesk", self.base)).await?).context("/helpdesk answered without saying on or off") },
        )
    }
    fn ceremony(&self) -> Fut<'_, Ceremony> {
        Box::pin(async move { wire::ceremony(&get(&self.http, &format!("{}/ceremony", self.base)).await?).context("/ceremony answered without a state") })
    }
}

pub struct HttpPool {
    http: reqwest::Client,
    base: String,
}

pub fn create_http_pool(http: reqwest::Client, base: &str) -> HttpPool {
    HttpPool { http, base: base.trim_end_matches('/').to_string() }
}

impl Pool for HttpPool {
    /// The pool's public count, the same for whoever asks: no address goes with the request.
    fn state(&self) -> Fut<'_, PoolState> {
        Box::pin(
            async move { wire::pool(&get(&self.http, &format!("{}/prover/pool", self.base)).await?).context("the pool answered without saying what waits") },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitors::common::http::testing::serve_once;
    use std::time::Duration;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        time::timeout,
    };

    /// Answers every request with `body`, and sends on the first line of each.
    async fn serve_and_note(body: &'static str) -> (String, tokio::sync::mpsc::UnboundedReceiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let base = format!("http://{}", listener.local_addr().expect("an address"));
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0; 2048];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let _ = tx.send(String::from_utf8_lossy(&buf[..n]).lines().next().unwrap_or("").to_string());
                let _ = sock.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
            }
        });
        (base, rx)
    }

    #[tokio::test]
    async fn every_request_is_a_get_of_one_of_the_four_paths() {
        let (base, mut asked) = serve_and_note(r#"{"ok":true,"busy":false,"on":true,"state":"idle"}"#).await;
        let prover = create_http_prover(create_http_client(), &format!("{base}/"));

        let read = (prover.health().await.is_ok(), prover.mining().await.is_ok(), prover.helpdesk().await.is_ok(), prover.ceremony().await.is_ok());

        assert_eq!(read, (true, true, true, true));
        let mut lines = Vec::new();
        while let Ok(l) = asked.try_recv() {
            lines.push(l);
        }
        assert_eq!(lines, ["GET /health HTTP/1.1", "GET /mine HTTP/1.1", "GET /helpdesk HTTP/1.1", "GET /ceremony HTTP/1.1"]);
    }

    #[tokio::test]
    async fn the_pool_is_asked_one_path_with_nothing_of_the_operators_in_it() {
        let (base, mut asked) = serve_and_note(r#"{"queued":4,"leased":2,"doneToday":9,"minersToday":3}"#).await;

        let read = create_http_pool(create_http_client(), &base).state().await;

        assert_eq!(read.ok().map(|p| (p.queued, p.miners_today)), Some((4, 3)));
        assert_eq!(asked.try_recv().ok().as_deref(), Some("GET /prover/pool HTTP/1.1"));
    }

    #[tokio::test]
    async fn a_failed_status_and_an_answer_without_its_word_are_failed_reads() {
        let well = r#"{"ok":true,"busy":false,"queued":0}"#;
        let (failing, wordless) = (serve_once("503 Service Unavailable".into(), well).await, serve_once("200 OK".into(), r#"{"queued":0}"#).await);

        let (failed, silent) =
            (create_http_prover(create_http_client(), &failing).health().await, create_http_prover(create_http_client(), &wordless).health().await);

        assert!(failed.is_err() && silent.is_err());
    }

    #[tokio::test]
    async fn a_redirect_is_never_followed_or_read_as_an_answer() {
        let elsewhere = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let head = format!("307 Temporary Redirect\r\nLocation: http://{}/mine", elsewhere.local_addr().expect("an address"));
        let moved = serve_once(head, r#"{"on":true}"#).await;

        let read = create_http_prover(create_http_client(), &moved).mining().await;

        assert!(read.is_err());
        assert!(timeout(Duration::from_millis(200), elsewhere.accept()).await.is_err(), "the redirect target was contacted");
    }
}
