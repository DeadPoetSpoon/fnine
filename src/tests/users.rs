use super::*;
use serde_json::{Value, json};

async fn send(state: &AppState, cookie: &str, method: &str, path: &str, input: &str) -> Response {
    let content = if input.starts_with('{') {
        "application/json"
    } else {
        "application/x-www-form-urlencoded"
    };
    crate::router(state.clone())
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("cookie", cookie)
                .header("content-type", content)
                .body(Body::from(input.to_owned()))
                .unwrap(),
        )
        .await
        .unwrap()
}

fn cookie(response: &Response) -> &str {
    response.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
}

async fn json_body(response: Response) -> Value {
    assert!(response.status().is_success());
    serde_json::from_str(&body(response).await).unwrap()
}

#[tokio::test]
async fn setup_login_and_account_changes_require_user_credentials() {
    let (_dir, state, _lock, _id) = setup().await;
    for path in [
        "/api/session",
        "/api/members",
        "/api/v1/books",
        "/api/recent",
        "/mcp",
    ] {
        assert_eq!(
            send(&state, "fnine_session=expired", "GET", path, "")
                .await
                .status(),
            StatusCode::UNAUTHORIZED
        );
    }
    let settings = send(&state, "", "GET", "/settings", "").await;
    assert_eq!(settings.status(), StatusCode::SEE_OTHER);
    assert!(
        settings.headers()["location"]
            .to_str()
            .unwrap()
            .starts_with("/login?next=")
    );
    for input in [
        "member_id=owner",
        "display_name=Lee&pin=12&confirm_pin=12",
        "display_name=Lee&pin=1234&confirm_pin=4567",
    ] {
        assert_eq!(
            send(&state, "", "POST", "/login", input).await.status(),
            StatusCode::BAD_REQUEST
        );
    }
    let login = send(
        &state,
        "",
        "POST",
        "/login",
        "display_name=Lee&pin=1234&confirm_pin=1234&next=%2Fsettings",
    )
    .await;
    assert_eq!(login.headers()["location"], "/settings");
    let active = cookie(&login);
    let users = body(send(&state, active, "GET", "/api/members", "").await).await;
    assert!(users.contains("Lee") && !users.contains("pin_hash") && !users.contains("1234"));
    let picker = body(send(&state, "", "GET", "/login?lang=en", "").await).await;
    assert!(picker.contains("Lee") && !picker.contains(">Adult<") && !picker.contains(">Owner<"));
    assert_eq!(
        send(&state, "", "POST", "/login", "member_id=owner&pin=9999")
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    let another = send(&state, "", "POST", "/login", "member_id=owner&pin=1234").await;
    let other = cookie(&another);
    let update = |pin| json!({"display_name":"Lin", "pin":"4321","current_pin":pin}).to_string();
    assert_eq!(
        send(
            &state,
            active,
            "PATCH",
            "/api/members/owner",
            &update("wrong")
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        send(
            &state,
            active,
            "PATCH",
            "/api/members/owner",
            &update("1234")
        )
        .await
        .status(),
        StatusCode::OK
    );
    assert_eq!(
        send(&state, other, "GET", "/api/session", "")
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let session = json_body(send(&state, active, "GET", "/api/session", "").await).await;
    assert_eq!(session["member"]["display_name"], "Lin");
    assert_eq!(session["member"]["role"], "owner");
    let logout = send(&state, active, "POST", "/logout", "").await;
    assert_eq!(logout.headers()["location"], "/login");
    assert!(
        logout.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
    );
    assert_eq!(
        send(&state, active, "GET", "/api/session", "")
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn offline_pin_reset_only_changes_owner_pin() {
    let (dir, state, lock, id) = setup().await;
    let setup_response = send(
        &state,
        "",
        "POST",
        "/login",
        "display_name=Lee&pin=1234&confirm_pin=1234",
    )
    .await;
    let old_cookie = cookie(&setup_response);
    let progress = format!("/api/v1/books/{id}/progress");
    let saved = json_body(
        send(
            &state,
            old_cookie,
            "PUT",
            &progress,
            r#"{"chapter":0,"position":0.55}"#,
        )
        .await,
    )
    .await;
    let mut members = state.members.load().await.unwrap();
    members.members[0].finished.insert(id.clone());
    members.members[0].preferences = Some(Default::default());
    let mut child = members.members[0].clone();
    child.id = "kit".into();
    child.display_name = "Kit".into();
    child.role = crate::db::members::MemberRole::Child;
    members.members.insert(0, child);
    state.members.save(&members).await.unwrap();
    let config = state.config.clone();
    drop(state);
    drop(lock);

    let mut inputs = ["012345", "012345"].into_iter();
    crate::cli::reset_pin(&AppState::new(config.clone()), |_| {
        Ok(inputs.next().unwrap().into())
    })
    .await
    .unwrap();

    let state = AppState::new(config);
    let _lock = state.initialize().await.unwrap();
    let mut after = state.members.load().await.unwrap();
    let hash = after.members[1]
        .pin_hash
        .replace(members.members[1].pin_hash.clone().unwrap())
        .unwrap();
    assert!(hash.starts_with("$argon2"));
    assert_eq!(
        toml::to_string(&after).unwrap(),
        toml::to_string(&members).unwrap()
    );
    assert_eq!(
        send(&state, old_cookie, "GET", "/api/session", "")
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        send(&state, "", "POST", "/login", "member_id=owner&pin=1234")
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    let login = send(&state, "", "POST", "/login", "member_id=owner&pin=012345").await;
    assert_eq!(
        json_body(send(&state, cookie(&login), "GET", &progress, "").await).await,
        saved
    );
    assert!(
        dir.path()
            .join("books")
            .join(format!("{id}.epub"))
            .is_file()
    );
}

#[tokio::test]
async fn offline_pin_reset_fails_without_writing_or_initializing_a_library() {
    use crate::cli::reset_pin;
    let (dir, state, lock, _) = setup().await;
    let path = dir.path().join("members.toml");
    let no_prompt = |_: &str| panic!("unexpected PIN prompt");
    assert!(
        reset_pin(&state, no_prompt)
            .await
            .unwrap_err()
            .to_string()
            .contains("locked")
    );
    drop(lock);
    assert!(reset_pin(&state, no_prompt).await.is_err());
    let mut members = state.members.load().await.unwrap();
    members.members[0].pin_hash = Some("existing".into());
    state.members.save(&members).await.unwrap();
    let original = std::fs::read(&path).unwrap();
    for input in [
        "",
        "123",
        "abcd",
        "123456789012345678901234567890123",
        "1234",
    ] {
        let mut inputs = [input, "5678"].into_iter();
        assert!(
            reset_pin(&state, |_| Ok(inputs.next().unwrap().into()))
                .await
                .is_err()
        );
    }
    assert!(
        reset_pin(&state, |_| Err(std::io::ErrorKind::Interrupted.into()))
            .await
            .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), original);
    std::fs::remove_file(&path).unwrap();
    assert!(reset_pin(&state, no_prompt).await.is_err());
    assert!(!path.exists());
}

#[tokio::test]
async fn roles_limit_management_and_users_keep_separate_reading_data() {
    let (_dir, state, _lock, id) = setup().await;
    let setup_response = send(
        &state,
        "",
        "POST",
        "/login",
        "display_name=Lee&pin=1234&confirm_pin=1234",
    )
    .await;
    assert_eq!(setup_response.status(), StatusCode::SEE_OTHER);
    let owner = cookie(&setup_response).to_owned();
    let create = |name, role| json!({"display_name":name, "role":role}).to_string();
    assert_eq!(
        send(
            &state,
            &owner,
            "POST",
            "/api/members",
            &create("A", "owner")
        )
        .await
        .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(
            &state,
            &owner,
            "POST",
            "/api/members",
            &create("A", "adult")
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );
    let child = json_body(
        send(
            &state,
            &owner,
            "POST",
            "/api/members",
            &create("Kit", "child"),
        )
        .await,
    )
    .await;
    let uid = child["id"].as_str().unwrap();
    let user_path = format!("/api/members/{uid}");
    assert_eq!(
        send(
            &state,
            &owner,
            "POST",
            "/api/members",
            &create(" kit ", "child")
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );
    let login = send(&state, "", "POST", "/login", &format!("member_id={uid}")).await;
    assert_eq!(login.status(), StatusCode::SEE_OTHER);
    let kit = cookie(&login);
    for (method, path) in [
        ("GET", "/api/members"),
        ("POST", "/api/members"),
        ("PATCH", &user_path),
        ("PATCH", "/api/members/owner"),
        ("GET", "/upload"),
        ("POST", "/settings/fonts/delete"),
        ("GET", "/mcp"),
    ] {
        assert_eq!(
            send(&state, kit, method, path, &create("Kit", "owner"))
                .await
                .status(),
            StatusCode::FORBIDDEN,
            "{path}"
        );
    }
    assert_eq!(
        send(&state, &owner, "PATCH", &user_path, &create("Kit", "adult"))
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    let api = format!("/api/v1/books/{id}");
    assert_eq!(
        json_body(send(&state, kit, "GET", "/api/v1/books", "").await).await["total"],
        0
    );
    assert_eq!(
        send(&state, kit, "GET", &api, "").await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(&state, kit, "GET", "/api/recent", "").await.status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(
            &state,
            &owner,
            "PATCH",
            &format!("/api/book/{id}/audience"),
            r#"{"audience":"family"}"#
        )
        .await
        .status(),
        StatusCode::OK
    );
    let progress = format!("{api}/progress");
    let saved = json_body(
        send(
            &state,
            kit,
            "PUT",
            &progress,
            r#"{"chapter":0,"position":0.55}"#,
        )
        .await,
    )
    .await;
    assert_eq!(saved["position"], 0.55);
    assert!(
        json_body(send(&state, &owner, "GET", &progress, "").await)
            .await
            .is_null()
    );
    assert!(
        json_body(send(&state, &owner, "GET", "/api/recent", "").await).await["progress"].is_null()
    );
    assert_eq!(
        send(
            &state,
            kit,
            "PATCH",
            &format!("{api}/status"),
            r#"{"finished":true}"#
        )
        .await
        .status(),
        StatusCode::OK
    );
    assert_eq!(
        json_body(send(&state, kit, "GET", &api, "").await).await["finished"],
        true
    );
    assert_eq!(
        json_body(send(&state, &owner, "GET", &api, "").await).await["finished"],
        false
    );
    assert_eq!(
        send(&state, &owner, "DELETE", &user_path, "")
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
}
