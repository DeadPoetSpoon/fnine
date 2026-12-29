use crate::state::AppState;
use axum::{
    extract::{Request, State},
    http::{Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};

pub async fn coordinate(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    let api = request.uri().path() == "/api/v1" || request.uri().path().starts_with("/api/v1/");
    let mcp = request.uri().path() == "/mcp";
    let path = request.uri().path();
    let no_cache = !path.starts_with("/static/");
    if !matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    ) || mcp
    {
        let origin = request
            .headers()
            .get("origin")
            .and_then(|value| value.to_str().ok());
        let host = request
            .headers()
            .get("host")
            .and_then(|value| value.to_str().ok())
            .or_else(|| {
                request
                    .uri()
                    .authority()
                    .map(|authority| authority.as_str())
            });
        let scheme = request
            .uri()
            .scheme_str()
            .or_else(|| {
                request
                    .headers()
                    .get("x-forwarded-proto")
                    .and_then(|value| value.to_str().ok())
            })
            .unwrap_or("http");
        if request
            .headers()
            .get("sec-fetch-site")
            .is_some_and(|site| site == "cross-site")
            || origin.is_some_and(|origin| {
                origin.parse::<axum::http::Uri>().map_or(true, |uri| {
                    !matches!(uri.scheme_str(), Some("http" | "https"))
                        || uri.scheme_str() != Some(scheme)
                        || uri.authority().map(|value| value.as_str()) != host
                        || uri.path() != "/"
                        || uri.query().is_some()
                })
            })
        {
            return json_error(
                api,
                (StatusCode::FORBIDDEN, "Cross-origin mutation rejected").into_response(),
            )
            .await;
        }
    }
    if path.starts_with("/static/")
        || matches!(path, "/health" | "/sw.js" | "/manifest.webmanifest")
    {
        return response_headers(next.run(request).await, no_cache);
    }
    // MCP tools acquire the coordinator themselves.
    let _guard = if mcp {
        None
    } else {
        Some(state.coordinator.lock().await)
    };
    let token = crate::handlers::api_members::session_token(request.headers());
    let current = match state.current_member(token).await {
        Ok(user) => user,
        Err(error) => return json_error(api, error.into_response()).await,
    };
    let settings = if let Some(current) = current {
        let user = &current.member;
        if (mcp && user.id != "owner")
            || (path == "/upload" && !user.can_upload())
            || (matches!(path, "/settings/fonts" | "/settings/fonts/delete") && !user.is_owner())
        {
            return response_headers(
                json_error(true, StatusCode::FORBIDDEN.into_response()).await,
                true,
            );
        }
        let settings = match state.preferences(user).await {
            Ok(settings) => settings,
            Err(error) => return json_error(api, error.into_response()).await,
        };
        request.extensions_mut().insert(current);
        if mcp || api {
            return response_headers(json_error(api, next.run(request).await).await, true);
        }
        settings
    } else if matches!(path, "/login" | "/logout") {
        crate::db::settings::Settings::default()
    } else {
        let response = if path.starts_with("/api/") || mcp || *request.method() != Method::GET {
            json_error(true, StatusCode::UNAUTHORIZED.into_response()).await
        } else {
            let next = percent_encoding::utf8_percent_encode(
                request.uri().path_and_query().map_or("/", |p| p.as_str()),
                percent_encoding::NON_ALPHANUMERIC,
            );
            axum::response::Redirect::to(&format!("/login?next={next}")).into_response()
        };
        return response_headers(response, true);
    };
    let query = request.uri().query().unwrap_or("");
    let params = query
        .split('&')
        .filter_map(|part| part.split_once('='))
        .collect::<std::collections::HashMap<_, _>>();
    for (name, allowed) in [
        ("lang", &["en", "zh"][..]),
        ("theme", &["light", "dark", "sepia"][..]),
    ] {
        if params
            .get(name)
            .is_some_and(|value| !allowed.contains(value))
        {
            return json_error(
                api,
                (StatusCode::BAD_REQUEST, "Unsupported language or theme").into_response(),
            )
            .await;
        }
    }
    let mut suffix = query.to_string();
    if !params.contains_key("lang") {
        suffix.push_str(&format!(
            "&lang={}",
            if settings.language == "en" {
                "en"
            } else {
                "zh"
            }
        ));
    }
    if !params.contains_key("theme") {
        suffix.push_str(&format!(
            "&theme={}",
            if ["light", "dark", "sepia"].contains(&settings.theme.as_str()) {
                settings.theme.as_str()
            } else {
                "light"
            }
        ));
    }
    let uri = format!(
        "{}?{}",
        request.uri().path(),
        suffix.trim_start_matches('&')
    );
    match uri.parse() {
        Ok(uri) => *request.uri_mut() = uri,
        Err(_) => return json_error(api, StatusCode::BAD_REQUEST.into_response()).await,
    }
    let members_api = request.uri().path().starts_with("/api/members");
    response_headers(
        json_error(members_api, next.run(request).await).await,
        no_cache,
    )
}

fn response_headers(mut response: Response, no_cache: bool) -> Response {
    if matches!(response.headers().get("content-type").and_then(|value| value.to_str().ok()), Some(value) if value.starts_with("text/html"))
        || no_cache
    {
        response.headers_mut().insert(
            "cache-control",
            axum::http::HeaderValue::from_static("no-store"),
        );
    }
    response.headers_mut().insert(
        "x-content-type-options",
        axum::http::HeaderValue::from_static("nosniff"),
    );
    response.headers_mut().insert(
        "referrer-policy",
        axum::http::HeaderValue::from_static("same-origin"),
    );
    response
}

async fn json_error(api: bool, response: Response) -> Response {
    if !api || !response.status().is_client_error() && !response.status().is_server_error() {
        return response;
    }
    if response
        .headers()
        .get("content-type")
        .is_some_and(|value| value == "application/json")
    {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    let bytes = axum::body::to_bytes(body, 64 * 1024)
        .await
        .unwrap_or_default();
    let message = String::from_utf8_lossy(&bytes);
    let error = if message.is_empty() {
        parts.status.canonical_reason().unwrap_or("Request failed")
    } else {
        &message
    };
    let body = axum::body::Body::from(serde_json::json!({"error": error}).to_string());
    parts.headers.remove("content-length");
    parts.headers.insert(
        "content-type",
        axum::http::HeaderValue::from_static("application/json"),
    );
    Response::from_parts(parts, body)
}
