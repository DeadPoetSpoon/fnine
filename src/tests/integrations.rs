use super::*;
use serde_json::{Value, json};
use std::time::Duration;

async fn json_request(
    state: &AppState,
    method: &str,
    path: &str,
    input: Value,
    expected: StatusCode,
) -> Value {
    let response = request(state, method, path, input).await;
    assert_eq!(response.status(), expected, "{method} {path}");
    if expected == StatusCode::NO_CONTENT {
        assert!(body(response).await.is_empty());
        return Value::Null;
    }
    assert_eq!(response.headers()["content-type"], "application/json");
    serde_json::from_str(&body(response).await).unwrap()
}

#[tokio::test]
async fn versioned_api_reads_filters_paginates_and_returns_json_errors() {
    let (_directory, state, _lock, id) = setup().await;
    let base = format!("/api/v1/books/{id}");
    let list = json_request(
        &state,
        "GET",
        "/api/v1/books?sort=title&status=unread",
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(list["total"], 1);
    assert_eq!(list["page_size"], 10);
    assert_eq!(list["items"][0]["id"], id);
    assert!(list["items"][0].get("normalization_version").is_none());
    let book = json_request(&state, "GET", &base, Value::Null, StatusCode::OK).await;
    assert_eq!(book["title"], "Fixture Book");
    let recent = json_request(&state, "GET", "/api/v1/recent", Value::Null, StatusCode::OK).await;
    assert_eq!(recent["reader_url"], format!("/book/{id}/read"));
    assert!(
        json_request(
            &state,
            "GET",
            &format!("{base}/progress"),
            Value::Null,
            StatusCode::OK
        )
        .await
        .is_null()
    );
    let toc = json_request(
        &state,
        "GET",
        &format!("{base}/toc?lang=en"),
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(toc[0]["index"], 0);
    let chapter = json_request(
        &state,
        "GET",
        &format!("{base}/chapters/0?lang=en"),
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(chapter["text"], state.chapter(&id, 0).await.unwrap().text());
    assert!(
        chapter["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|note| note["text"].as_str().unwrap().contains("actual endnote"))
    );
    for path in [
        "/api/v1/books?page=0",
        "/api/v1/books?page=bad",
        "/api/v1/books?sort=unknown",
        "/api/v1/books?status=bad",
    ] {
        assert!(
            json_request(&state, "GET", path, Value::Null, StatusCode::BAD_REQUEST).await["error"]
                .is_string()
        );
    }
    for suffix in [
        "/chapters/99",
        "/bookmarks/00000000-0000-4000-8000-000000000000",
    ] {
        let method = if suffix.starts_with("/bookmarks") {
            "DELETE"
        } else {
            "GET"
        };
        json_request(
            &state,
            method,
            &format!("{base}{suffix}"),
            Value::Null,
            StatusCode::NOT_FOUND,
        )
        .await;
    }
    json_request(
        &state,
        "GET",
        &format!("{base}/chapters/not-a-number"),
        Value::Null,
        StatusCode::BAD_REQUEST,
    )
    .await;
    json_request(
        &state,
        "PUT",
        &format!("{base}/progress"),
        json!({"chapter":0,"position":2}),
        StatusCode::BAD_REQUEST,
    )
    .await;
    json_request(
        &state,
        "PUT",
        &format!("{base}/progress"),
        json!({"chapter":99,"position":0}),
        StatusCode::BAD_REQUEST,
    )
    .await;
    json_request(
        &state,
        "POST",
        &format!("{base}/bookmarks"),
        json!({}),
        StatusCode::UNPROCESSABLE_ENTITY,
    )
    .await;
    json_request(
        &state,
        "GET",
        "/api/v1/missing",
        Value::Null,
        StatusCode::NOT_FOUND,
    )
    .await;
    json_request(
        &state,
        "DELETE",
        &base,
        Value::Null,
        StatusCode::METHOD_NOT_ALLOWED,
    )
    .await;
    let oversized = json_request(
        &state,
        "PUT",
        &format!("{base}/progress"),
        json!({"large":"x".repeat(256*1024)}),
        StatusCode::PAYLOAD_TOO_LARGE,
    )
    .await;
    assert!(oversized["error"].is_string());
    let mut data = state.books.load().await.unwrap();
    let fixture_book = data.books[0].clone();
    for index in 0..11 {
        let mut book = fixture_book.clone();
        book.id = uuid::Uuid::new_v4().to_string();
        book.title = format!("Other {index:02}");
        data.books.push(book);
    }
    state.books.save(&data).await.unwrap();
    state.invalidate_books_cache();
    let list = json_request(
        &state,
        "GET",
        "/api/v1/books?page=99&sort=title",
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(list["page"], 2);
    assert_eq!(list["total"], 12);
    assert_eq!(list["items"].as_array().unwrap().len(), 2);
    state
        .books
        .save(&crate::db::books::BooksData::default())
        .await
        .unwrap();
    state.invalidate_books_cache();
    assert_eq!(
        json_request(&state, "GET", "/api/v1/books", Value::Null, StatusCode::OK).await["total"],
        0
    );
    json_request(
        &state,
        "GET",
        "/api/v1/recent",
        Value::Null,
        StatusCode::NOT_FOUND,
    )
    .await;
}

#[tokio::test]
async fn versioned_api_writes_share_state_with_web_routes() {
    let (_directory, state, _lock, id) = setup().await;
    let base = format!("/api/v1/books/{id}");
    let progress = json_request(
        &state,
        "PUT",
        &format!("{base}/progress"),
        json!({"chapter":0,"position":0.42}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(progress["position"], 0.42);
    assert_eq!(
        state.load_progress().await.unwrap().entries[&id].position,
        0.42
    );
    json_request(
        &state,
        "PATCH",
        &format!("{base}/status"),
        json!({"finished":true}),
        StatusCode::OK,
    )
    .await;
    assert!(state.book(&id).await.unwrap().finished);
    assert_eq!(
        state.load_progress().await.unwrap().entries[&id].position,
        0.42
    );
    let filtered = json_request(
        &state,
        "GET",
        "/api/v1/books?status=finished",
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(filtered["total"], 1);
    for index in 0..11 {
        json_request(
            &state,
            "POST",
            &format!("{base}/bookmarks?lang=en"),
            json!({"chapter":0,"position":0.2,"name":format!("Mark {index}")}),
            StatusCode::CREATED,
        )
        .await;
    }
    let bookmarks = json_request(
        &state,
        "GET",
        &format!("{base}/bookmarks?page=2"),
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(bookmarks["items"].as_array().unwrap().len(), 1);
    let bid = bookmarks["items"][0]["id"].as_str().unwrap();
    let renamed = json_request(
        &state,
        "PATCH",
        &format!("{base}/bookmarks/{bid}"),
        json!({"name":"Renamed"}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(renamed["name"], "Renamed");
    let web = json_request(
        &state,
        "GET",
        &format!("/api/book/{id}/bookmarks?page=2"),
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(web["items"][0]["name"], "Renamed");
    json_request(
        &state,
        "DELETE",
        &format!("{base}/bookmarks/{bid}"),
        Value::Null,
        StatusCode::NO_CONTENT,
    )
    .await;
    let bookmarks = json_request(
        &state,
        "GET",
        &format!("{base}/bookmarks?page=2"),
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(bookmarks["page"], 1);
    let canonical = state.chapter(&id, 0).await.unwrap().text();
    for _index in 0..11 {
        let created = json_request(&state, "POST", &format!("{base}/annotations"), json!({"chapter":0,"selected_text":"First A","position_start":0,"position_end":7.0/canonical.encode_utf16().count() as f64}), StatusCode::CREATED).await;
        assert_eq!(created["needs_review"], false);
    }
    let annotations = json_request(
        &state,
        "GET",
        &format!("{base}/annotations?page=2&chapter=0"),
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(annotations["total"], 11);
    assert_eq!(annotations["items"].as_array().unwrap().len(), 1);
    let aid = annotations["items"][0]["id"].as_str().unwrap();
    let edited = json_request(
        &state,
        "PATCH",
        &format!("{base}/annotations/{aid}"),
        json!({"note":"Updated","color":"#a8e6a3"}),
        StatusCode::OK,
    )
    .await;
    assert_eq!(edited["note"], "Updated");
    json_request(
        &state,
        "DELETE",
        &format!("{base}/annotations/{aid}"),
        Value::Null,
        StatusCode::NO_CONTENT,
    )
    .await;
    let annotations = json_request(
        &state,
        "GET",
        &format!("{base}/annotations?page=2"),
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(annotations["page"], 1);
    json_request(
        &state,
        "DELETE",
        &format!("{base}/annotations/{aid}"),
        Value::Null,
        StatusCode::NOT_FOUND,
    )
    .await;
    json_request(
        &state,
        "GET",
        &format!("{base}/annotations?chapter=99"),
        Value::Null,
        StatusCode::BAD_REQUEST,
    )
    .await;
}

fn check_schema_refs(value: &Value, document: &Value) {
    match value {
        Value::Object(object) => {
            if let Some(reference) = object.get("$ref").and_then(Value::as_str) {
                assert!(
                    document
                        .pointer(reference.strip_prefix('#').unwrap())
                        .is_some(),
                    "Unresolved schema {reference}"
                );
            }
            for value in object.values() {
                check_schema_refs(value, document);
            }
        }
        Value::Array(array) => {
            for value in array {
                check_schema_refs(value, document);
            }
        }
        _ => {}
    }
}

#[tokio::test]
async fn serves_complete_openapi_local_docs_and_pwa_assets() {
    let (_directory, state, _lock, _id) = setup().await;
    let document = json_request(&state, "GET", "/openapi.json", Value::Null, StatusCode::OK).await;
    let parsed: utoipa::openapi::OpenApi = serde_json::from_value(document.clone()).unwrap();
    assert_eq!(parsed.info.title, "FNine API");
    let operations = document["paths"]
        .as_object()
        .unwrap()
        .values()
        .map(|path| path.as_object().unwrap().len())
        .sum::<usize>();
    assert_eq!(operations, 16);
    check_schema_refs(&document, &document);
    for path in [
        "/docs/",
        "/docs/swagger-ui.css",
        "/docs/swagger-ui-bundle.js",
        "/docs/swagger-ui-standalone-preset.js",
        "/docs/swagger-initializer.js",
        "/sw.js",
        "/static/offline.html",
        "/static/icons/icon-192.png",
        "/static/icons/icon-512.png",
        "/static/icons/fnine.svg",
        "/static/icons/fnine-monochrome.svg",
        "/static/icons/icon-192-maskable.png",
        "/static/icons/icon-512-maskable.png",
    ] {
        let response = request(&state, "GET", path, Value::Null).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert!(
            !response
                .into_body()
                .collect()
                .await
                .unwrap()
                .to_bytes()
                .is_empty()
        );
    }
    let response = request(&state, "GET", "/manifest.webmanifest", Value::Null).await;
    assert_eq!(response.headers()["cache-control"], "no-store");
    let manifest: Value = serde_json::from_str(&body(response).await).unwrap();
    assert_eq!(manifest["display"], "standalone");
    assert_eq!(manifest["scope"], "/");
    assert_eq!(manifest["name"], "FNine");
    assert_eq!(manifest["id"], "/");
    assert_eq!(manifest["theme_color"], "#244B43");
    assert_eq!(manifest["icons"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn allows_tailscale_https_writes_and_rejects_cross_origin() {
    let (_directory, state, _lock, id) = setup().await;
    for (origin, forwarded, expected) in [
        (
            "https://reader.example.ts.net",
            Some("https"),
            StatusCode::OK,
        ),
        ("http://reader.example.ts.net", None, StatusCode::OK),
        (
            "https://other.example.ts.net",
            Some("https"),
            StatusCode::FORBIDDEN,
        ),
        ("https://reader.example.ts.net", None, StatusCode::FORBIDDEN),
    ] {
        for path in [
            format!("/api/v1/books/{id}/progress"),
            "/api/progress".into(),
        ] {
            let mut builder = Request::builder()
                .header("cookie", owner_cookie(&state).await)
                .method(if path.starts_with("/api/v1") {
                    "PUT"
                } else {
                    "POST"
                })
                .uri(&path)
                .header("host", "reader.example.ts.net")
                .header("origin", origin)
                .header("content-type", "application/json");
            if let Some(proto) = forwarded {
                builder = builder.header("x-forwarded-proto", proto);
            }
            let response = crate::router(state.clone())
                .oneshot(
                    builder
                        .body(Body::from(
                            json!({"book_id":id,"chapter":0,"position":0.5}).to_string(),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), expected, "{path} {origin}");
        }
    }
    let response = crate::router(state.clone())
        .oneshot(
            Request::builder()
                .method("GET")
                .uri("/mcp")
                .header("host", "reader.example.ts.net")
                .header("origin", "https://other.invalid")
                .header("x-forwarded-proto", "https")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

async fn mcp_call(
    client: &rmcp::service::RunningService<rmcp::RoleClient, ()>,
    name: &'static str,
    arguments: Value,
) -> rmcp::model::CallToolResult {
    tokio::time::timeout(
        Duration::from_secs(5),
        client.call_tool(
            rmcp::model::CallToolRequestParams::new(name)
                .with_arguments(arguments.as_object().unwrap().clone()),
        ),
    )
    .await
    .unwrap()
    .unwrap()
}

#[tokio::test]
async fn mcp_sdk_discovers_tools_reads_writes_and_coexists_with_http() {
    use rmcp::{ServiceExt, transport::StreamableHttpClientTransport};
    let (_directory, state, _lock, id) = setup().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = crate::router(state.clone());
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let client = tokio::time::timeout(
        Duration::from_secs(5),
        ().serve(StreamableHttpClientTransport::from_config(
            rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig::with_uri(
                format!("http://{address}/mcp"),
            )
            .custom_headers(
                [(
                    axum::http::header::COOKIE,
                    owner_cookie(&state).await.parse().unwrap(),
                )]
                .into(),
            ),
        )),
    )
    .await
    .unwrap()
    .unwrap();
    let guard = state.coordinator.lock().await;
    let tools = tokio::time::timeout(Duration::from_secs(5), client.list_all_tools())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(tools.len(), 16);
    for tool in &tools {
        let annotations = tool.annotations.as_ref().unwrap();
        assert_eq!(
            annotations.read_only_hint,
            Some(tool.name.starts_with("get_") || tool.name.starts_with("list_"))
        );
        assert_eq!(
            annotations.destructive_hint,
            Some(tool.name.starts_with("delete_"))
        );
        assert_eq!(
            tool.input_schema.get("type").and_then(Value::as_str),
            Some("object")
        );
    }
    drop(guard);
    let books = mcp_call(&client, "list_books", json!({})).await;
    assert_eq!(books.structured_content.unwrap()["total"], 1);
    let chapter = mcp_call(
        &client,
        "get_chapter",
        json!({"book_id":id,"chapter":0,"lang":"en"}),
    )
    .await;
    assert_eq!(chapter.is_error, Some(false));
    assert_eq!(
        chapter.structured_content.unwrap()["text"],
        state.chapter(&id, 0).await.unwrap().text()
    );
    for (name, args) in [
        ("get_book", json!({"book_id":id})),
        ("get_recent", json!({})),
        ("get_toc", json!({"book_id":id})),
        ("get_progress", json!({"book_id":id})),
        ("list_bookmarks", json!({"book_id":id})),
        ("list_annotations", json!({"book_id":id})),
    ] {
        assert_eq!(
            mcp_call(&client, name, args).await.is_error,
            Some(false),
            "{name}"
        );
    }
    let saved = mcp_call(
        &client,
        "save_progress",
        json!({"book_id":id,"input":{"chapter":0,"position":0.7}}),
    )
    .await;
    assert_eq!(saved.structured_content.unwrap()["position"], 0.7);
    let reader_path = format!("/book/{id}/read/0");
    let (web, discovery) = tokio::join!(
        tokio::time::timeout(
            Duration::from_secs(5),
            request(&state, "GET", &reader_path, Value::Null)
        ),
        client.list_all_tools()
    );
    assert_eq!(web.unwrap().status(), StatusCode::OK);
    assert_eq!(discovery.unwrap().len(), 16);
    let progress = json_request(
        &state,
        "GET",
        &format!("/api/v1/books/{id}/progress"),
        Value::Null,
        StatusCode::OK,
    )
    .await;
    assert_eq!(progress["position"], 0.7);
    assert_eq!(
        mcp_call(
            &client,
            "set_status",
            json!({"book_id":id,"input":{"finished":true}})
        )
        .await
        .is_error,
        Some(false)
    );
    let created = mcp_call(
        &client,
        "create_bookmark",
        json!({"book_id":id,"lang":"en","input":{"chapter":0,"position":0.1,"name":"MCP mark"}}),
    )
    .await;
    let bid = created.structured_content.unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let renamed = mcp_call(
        &client,
        "rename_bookmark",
        json!({"book_id":id,"bookmark_id":bid,"input":{"name":"Renamed"}}),
    )
    .await;
    assert_eq!(renamed.structured_content.unwrap()["name"], "Renamed");
    assert_eq!(
        mcp_call(
            &client,
            "delete_bookmark",
            json!({"book_id":id,"bookmark_id":bid})
        )
        .await
        .is_error,
        Some(false)
    );
    let canonical = state.chapter(&id, 0).await.unwrap().text();
    let created = mcp_call(&client, "create_annotation", json!({"book_id":id,"input":{"chapter":0,"selected_text":"First A","position_start":0,"position_end":7.0/canonical.encode_utf16().count() as f64}})).await;
    let aid = created.structured_content.unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        mcp_call(
            &client,
            "edit_annotation",
            json!({"book_id":id,"annotation_id":aid,"input":{"note":"MCP note","color":"#ffee77"}})
        )
        .await
        .is_error,
        Some(false)
    );
    assert_eq!(
        mcp_call(
            &client,
            "delete_annotation",
            json!({"book_id":id,"annotation_id":aid})
        )
        .await
        .is_error,
        Some(false)
    );
    assert_eq!(
        mcp_call(
            &client,
            "delete_annotation",
            json!({"book_id":id,"annotation_id":aid})
        )
        .await
        .is_error,
        Some(true)
    );
    assert_eq!(
        mcp_call(
            &client,
            "save_progress",
            json!({"book_id":id,"input":{"chapter":99,"position":0}})
        )
        .await
        .is_error,
        Some(true)
    );
    assert_eq!(
        mcp_call(
            &client,
            "get_book",
            json!({"book_id":uuid::Uuid::new_v4().to_string()})
        )
        .await
        .is_error,
        Some(true)
    );
    client.cancel().await.unwrap();
    server.abort();
    let _ = server.await;
}
