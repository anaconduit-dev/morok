//! Serves the admin SPA embedded into the binary (`frontend/dist`, see build.rs).
//!
//! * a path that names an embedded file is served as that file;
//! * the client-side routes of the SPA (`SPA_ROUTES`, keep in sync with `frontend/src/App.tsx`) get
//!   `index.html`;
//! * anything else is a JSON 404 (subscription links are answered before this, see `routes::sub`).

use super::error::ApiError;
use crate::app::SharedState;
use axum::{
    extract::State,
    http::{header, HeaderMap, HeaderValue, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "../../frontend/dist/"]
struct Assets;

/// First path segment of every route of the admin SPA.
const SPA_ROUTES: &[&str] = &[
    "login",
    "nodes",
    "groups",
    "users",
    "subscription",
    "settings",
    "audit",
];

#[derive(Debug, PartialEq, Eq)]
pub enum Resolved {
    File(String),
    Index,
    NotFound,
}

/// Pure routing decision; `exists` tells whether an embedded file exists.
pub fn resolve_with(path: &str, exists: impl Fn(&str) -> bool) -> Resolved {
    let path = path.trim_start_matches('/');
    if path.contains("..") || path.contains('\\') || path.contains('\0') {
        return Resolved::NotFound;
    }
    if path.is_empty() {
        return if exists("index.html") {
            Resolved::Index
        } else {
            Resolved::NotFound
        };
    }
    if path == "api" || path.starts_with("api/") {
        return Resolved::NotFound;
    }
    if exists(path) {
        return Resolved::File(path.to_owned());
    }
    let first = path.split('/').next().unwrap_or(path);
    if SPA_ROUTES.contains(&first) && exists("index.html") {
        Resolved::Index
    } else {
        Resolved::NotFound
    }
}

pub fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "txt" => "text/plain; charset=utf-8",
        "webmanifest" => "application/manifest+json",
        _ => "application/octet-stream",
    }
}

/// Serves the admin SPA (router fallback). In hidden mode this runs below the secret prefix, where
/// `uri` has the prefix already stripped.
pub async fn serve(
    State(st): State<SharedState>,
    method: Method,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    if method != Method::GET && method != Method::HEAD {
        return ApiError::not_found("route").into_response();
    }
    let base = st.cfg.admin_base();
    match resolve_with(uri.path(), |p| Assets::get(p).is_some()) {
        Resolved::File(path) => respond(&path, &headers, None),
        Resolved::Index => respond("index.html", &headers, Some(&base)),
        Resolved::NotFound => ApiError::not_found("route").into_response(),
    }
}

/// The SPA is built with relative asset URLs and a `<base href="/">` in its `index.html`; the page
/// is served with the base set to where the admin UI actually lives (`/` or `/<admin path>/`), so
/// assets, API calls and the client-side router all follow the prefix.
pub fn index_with_base(raw: &[u8], base_path: &str) -> Vec<u8> {
    let html = String::from_utf8_lossy(raw);
    let tag = format!("<base href=\"{base_path}/\" />");
    let out = match html.find("<base ") {
        Some(start) => match html[start..].find('>') {
            Some(len) => format!("{}{}{}", &html[..start], tag, &html[start + len + 1..]),
            None => html.into_owned(),
        },
        // no base tag in the page: add one right after <head>
        None => match html.find("<head>") {
            Some(i) => format!("{}{}{}", &html[..i + 6], tag, &html[i + 6..]),
            None => html.into_owned(),
        },
    };
    out.into_bytes()
}

fn respond(path: &str, request: &HeaderMap, index_base: Option<&str>) -> Response {
    let Some(file) = Assets::get(path) else {
        return ApiError::not_found("route").into_response();
    };
    let (body, etag) = match index_base {
        Some(base) => {
            let body = index_with_base(&file.data, base);
            let etag = format!("\"{}\"", xray_common::hashing::sha256_hex(&body));
            (body, etag)
        }
        None => (
            file.data.into_owned(),
            format!("\"{}\"", hex::encode(file.metadata.sha256_hash())),
        ),
    };
    // Vite fingerprints everything under /assets, so it can be cached forever; the entry page
    // must always be revalidated to pick up a new build.
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };

    let mut out = HeaderMap::new();
    out.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(content_type(path)),
    );
    out.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    out.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if let Ok(v) = HeaderValue::from_str(&etag) {
        out.insert(header::ETAG, v);
    }
    if index_base.is_some() {
        // `base-uri 'self'`: the page sets its own <base> (same origin) and nothing else may.
        out.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(
                "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; \
                 base-uri 'self'; form-action 'self'; frame-ancestors 'none'",
            ),
        );
        out.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
        out.insert(
            header::REFERRER_POLICY,
            HeaderValue::from_static("same-origin"),
        );
    }

    let not_modified = request
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        == Some(etag.as_str());
    if not_modified {
        return (StatusCode::NOT_MODIFIED, out).into_response();
    }
    (StatusCode::OK, out, body).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(list: &'static [&'static str]) -> impl Fn(&str) -> bool {
        move |p| list.iter().copied().any(|f| f == p)
    }

    #[test]
    fn files_and_spa_routes() {
        let exists = files(&["index.html", "assets/app-1a2b.js", "favicon.svg"]);
        assert_eq!(resolve_with("/", &exists), Resolved::Index);
        assert_eq!(
            resolve_with("/assets/app-1a2b.js", &exists),
            Resolved::File("assets/app-1a2b.js".into())
        );
        assert_eq!(
            resolve_with("/favicon.svg", &exists),
            Resolved::File("favicon.svg".into())
        );
        // client-side routes
        for p in [
            "/nodes",
            "/nodes/6f1c0c1e-0000-4000-8000-000000000000",
            "/login",
            "/settings",
            "/users",
            "/audit",
        ] {
            assert_eq!(resolve_with(p, &exists), Resolved::Index, "{p}");
        }
        // a missing file is a 404, not the SPA
        assert_eq!(
            resolve_with("/assets/missing.js", &exists),
            Resolved::NotFound
        );
        // unknown paths (an old subscription path, scanners) are 404s, not the admin page
        for p in [
            "/api/v1/unknown",
            "/api",
            "/s/abc",
            "/install/x",
            "/wp-login",
            "/random/path",
        ] {
            assert_eq!(resolve_with(p, &exists), Resolved::NotFound, "{p}");
        }
    }

    #[test]
    fn rejects_traversal_and_missing_index() {
        let exists = files(&["index.html"]);
        for p in [
            "/../secret",
            "/a/../b",
            "/a\\b",
            "/%00",
            "/nodes/../../etc/passwd",
        ] {
            assert_eq!(resolve_with(p, &exists), Resolved::NotFound, "{p}");
        }
        assert_eq!(resolve_with("/../etc/passwd", &exists), Resolved::NotFound);
        let none = files(&[]);
        assert_eq!(resolve_with("/", &none), Resolved::NotFound);
        assert_eq!(resolve_with("/nodes", &none), Resolved::NotFound);
    }

    #[test]
    fn content_types() {
        assert_eq!(content_type("index.html"), "text/html; charset=utf-8");
        assert_eq!(
            content_type("assets/a.js"),
            "text/javascript; charset=utf-8"
        );
        assert_eq!(content_type("assets/a.css"), "text/css; charset=utf-8");
        assert_eq!(content_type("x.svg"), "image/svg+xml");
        assert_eq!(content_type("x.unknown"), "application/octet-stream");
    }

    #[test]
    fn an_index_page_is_always_embedded() {
        // build.rs writes a placeholder when frontend/dist is missing, so this holds in every build.
        assert!(Assets::get("index.html").is_some());
    }

    #[test]
    fn base_tag_is_rewritten_whatever_its_formatting() {
        let page = |tag: &str| {
            format!("<html><head><meta charset=\"utf-8\">{tag}<title>x</title></head></html>")
        };
        for authored in [
            "<base href=\"/\" />",
            "<base href=\"/\">",
            "<base href='/'/>",
        ] {
            let out = String::from_utf8(index_with_base(
                page(authored).as_bytes(),
                "/k3j9x0q7w2m5t8r1ab",
            ))
            .unwrap();
            assert!(
                out.contains("<base href=\"/k3j9x0q7w2m5t8r1ab/\" />"),
                "{out}"
            );
            assert_eq!(out.matches("<base ").count(), 1);
            assert!(out.contains("<title>x</title>"));
        }
        // plain mode: base "/"
        let out =
            String::from_utf8(index_with_base(page("<base href=\"/\" />").as_bytes(), "")).unwrap();
        assert!(out.contains("<base href=\"/\" />"));
        // a page without a base tag gets one right after <head>
        let out = String::from_utf8(index_with_base(
            b"<html><head><title>x</title></head></html>",
            "/p",
        ))
        .unwrap();
        assert!(out.starts_with("<html><head><base href=\"/p/\" />"));
    }
}
