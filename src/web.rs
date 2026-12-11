// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The local web server: the page, its assets, and the JSON API.
//!
//! It listens on 127.0.0.1 only. Every request must carry the right `Host` (against DNS
//! rebinding); every change also needs the right `Origin` and the session token that
//! only the served page knows (against cross-site requests).

mod api;

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;

use axum::Router;
use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use rust_embed::Embed;
use tokio::net::TcpListener;
use tokio::sync::Notify;
use uuid::Uuid;

use crate::app::App;
use crate::error::Result;

/// Largest request body.
const BODY_LIMIT: usize = 2 * 1024 * 1024;
const TOKEN_HEADER: &str = "x-session-token";

#[derive(Embed)]
#[folder = "src/web/assets/"]
struct Assets;

#[derive(Clone)]
pub struct Server {
    pub app: Arc<App>,
    /// New at every start; given only to the page.
    token: Arc<str>,
    port: u16,
    /// Told when the owner presses Quit.
    pub quit: Arc<Notify>,
}

/// A server bound to a loopback port, not yet serving.
pub struct Bound {
    pub server: Server,
    listener: TcpListener,
}

/// Binds 127.0.0.1; port 0 picks a free one.
pub async fn bind(app: Arc<App>, port: u16) -> Result<Bound> {
    let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port))).await?;
    let port = listener.local_addr()?.port();
    let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    Ok(Bound {
        server: Server {
            app,
            token: token.into(),
            port,
            quit: Arc::new(Notify::new()),
        },
        listener,
    })
}

impl Bound {
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.server.port)
    }

    pub fn address(&self) -> Result<SocketAddr> {
        Ok(self.listener.local_addr()?)
    }

    /// Serves until Quit is pressed or `stop` completes.
    pub async fn serve(self, stop: impl Future<Output = ()> + Send + 'static) -> Result<()> {
        let quit = self.server.quit.clone();
        axum::serve(self.listener, router(self.server))
            .with_graceful_shutdown(async move {
                tokio::select! {
                    () = quit.notified() => {}
                    () = stop => {}
                }
            })
            .await?;
        Ok(())
    }
}

fn router(server: Server) -> Router {
    Router::new()
        .route("/", get(page))
        .route("/assets/{name}", get(asset))
        .nest("/api", api::routes())
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn_with_state(server.clone(), guard))
        .with_state(server)
}

fn header_is(headers: &HeaderMap, name: impl header::AsHeaderName, allowed: &[String]) -> bool {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| allowed.iter().any(|a| a == v))
}

async fn guard(State(server): State<Server>, request: Request, next: Next) -> Response {
    let hosts = [
        format!("127.0.0.1:{}", server.port),
        format!("localhost:{}", server.port),
    ];
    if !header_is(request.headers(), header::HOST, &hosts) {
        return (StatusCode::FORBIDDEN, "wrong host").into_response();
    }
    if !matches!(*request.method(), Method::GET | Method::HEAD) {
        let origins = hosts.map(|h| format!("http://{h}"));
        if !header_is(request.headers(), header::ORIGIN, &origins) {
            return (StatusCode::FORBIDDEN, "wrong origin").into_response();
        }
        if !header_is(request.headers(), TOKEN_HEADER, &[server.token.to_string()]) {
            return (StatusCode::FORBIDDEN, "reload the page").into_response();
        }
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        // The editor adds its own style elements.
        HeaderValue::from_static(
            "default-src 'self'; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'; \
             base-uri 'none'; form-action 'none'",
        ),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn page(State(server): State<Server>) -> Response {
    match Assets::get("index.html") {
        Some(file) => {
            let html = String::from_utf8_lossy(&file.data).replace("{{TOKEN}}", &server.token);
            ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn asset(Path(name): Path<String>) -> Response {
    let kind = match name.rsplit_once('.').map(|(_, e)| e) {
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        _ => "text/plain; charset=utf-8",
    };
    match Assets::get(&name) {
        Some(file) if name != "index.html" => {
            ([(header::CONTENT_TYPE, kind)], file.data.into_owned()).into_response()
        }
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

#[cfg(test)]
mod tests;
