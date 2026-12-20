//! Embedded dashboard and latest-only server-sent events.

use std::{
    convert::Infallible,
    net::SocketAddr,
    sync::Arc,
    time::{Duration, Instant},
};

use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{
        IntoResponse, Response, Sse,
        sse::{Event, KeepAlive},
    },
    routing::get,
};
use futures_util::{
    future::{Either, select},
    stream,
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};

use crate::input::Latest;

// Bound concurrent feeds. A stalled client can keep a response in flight,
// but it never queues samples or holds back the stdin reader.
const MAX_FEEDS: usize = 16;
const CONTENT_POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; \
     connect-src 'self'; img-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";

#[derive(Clone)]
struct Dashboard {
    latest: watch::Receiver<Latest>,
    stale_after: Duration,
    permits: Arc<Semaphore>,
}

pub(crate) fn router(
    address: SocketAddr,
    stale_after: Duration,
    latest: watch::Receiver<Latest>,
) -> Router {
    Router::new()
        .route(
            "/",
            get(|| async {
                asset(
                    "text/html; charset=utf-8",
                    include_str!("../assets/index.html"),
                )
            }),
        )
        .route(
            "/app.js",
            get(|| async {
                asset(
                    "text/javascript; charset=utf-8",
                    include_str!("../assets/app.js"),
                )
            }),
        )
        .route(
            "/style.css",
            get(|| async {
                asset(
                    "text/css; charset=utf-8",
                    include_str!("../assets/style.css"),
                )
            }),
        )
        .route(
            "/icon.svg",
            get(|| async { asset("image/svg+xml", include_str!("../assets/icon.svg")) }),
        )
        .route("/api/v1/samples", get(samples))
        .with_state(Dashboard {
            latest,
            stale_after,
            permits: Arc::new(Semaphore::new(MAX_FEEDS)),
        })
        .layer(middleware::from_fn_with_state(address, response_policy))
}

fn asset(content_type: &'static str, text: &'static str) -> impl IntoResponse {
    ([(header::CONTENT_TYPE, content_type)], text)
}

async fn response_policy(
    State(address): State<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    // On loopback, only answer under the literal listen address or localhost,
    // not arbitrary hostnames that could resolve to the private listener.
    if address.ip().is_loopback() {
        let host = request
            .headers()
            .get(header::HOST)
            .and_then(|host| host.to_str().ok());
        if !host.is_some_and(|host| local_host(host, address)) {
            return (StatusCode::FORBIDDEN, "Use the local dashboard address\n").into_response();
        }
    }

    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(CONTENT_POLICY),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

fn local_host(host: &str, address: SocketAddr) -> bool {
    host.parse::<SocketAddr>().is_ok_and(|host| host == address)
        || host.eq_ignore_ascii_case(&format!("localhost:{}", address.port()))
        || (address.port() == 80
            && (host.eq_ignore_ascii_case("localhost")
                || host.eq_ignore_ascii_case(&match address {
                    SocketAddr::V4(address) => address.ip().to_string(),
                    SocketAddr::V6(address) => format!("[{}]", address.ip()),
                })))
}

async fn samples(State(dashboard): State<Dashboard>) -> Response {
    let Ok(permit) = dashboard.permits.try_acquire_owned() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "Too many active dashboard feeds\n",
        )
            .into_response();
    };
    let mut feed = Feed {
        latest: dashboard.latest,
        stale_after: dashboard.stale_after,
        received: None,
        _permit: permit,
    };
    let first = feed.snapshot();
    let events = stream::unfold((feed, Some(first)), |(mut feed, first)| async move {
        let event = match first {
            Some(event) => event,
            None => feed.next().await?,
        };
        Some((Ok::<_, Infallible>(event), (feed, None)))
    });
    Sse::new(events)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(5)))
        .into_response()
}

struct Feed {
    latest: watch::Receiver<Latest>,
    stale_after: Duration,
    // Only the pending stale notification needs this timestamp. The watch
    // channel retains the current payload; the reader has no history or queue.
    received: Option<Instant>,
    _permit: OwnedSemaphorePermit,
}

impl Feed {
    fn snapshot(&mut self) -> Event {
        let latest = self.latest.borrow_and_update().clone();
        match latest {
            Some(snapshot) => {
                self.received = Some(snapshot.received);
                Event::default()
                    .event("sample")
                    .id(&snapshot.id)
                    .data(&snapshot.json)
            }
            None => status("waiting"),
        }
    }

    async fn next(&mut self) -> Option<Event> {
        if let Some(received) = self.received {
            let remaining = self.stale_after.saturating_sub(received.elapsed());
            // Prefer a new sample to a stale notification if both are ready.
            match select(
                Box::pin(self.latest.changed()),
                Box::pin(tokio::time::sleep(remaining)),
            )
            .await
            {
                Either::Left((result, _)) => result.ok()?,
                Either::Right(_) => {
                    self.received = None;
                    return Some(status("stale"));
                }
            }
        } else {
            self.latest.changed().await.ok()?;
        }
        Some(self.snapshot())
    }
}

fn status(name: &'static str) -> Event {
    Event::default().event(name).data("{}")
}
