use askama::Template;
use axum::Json;
use axum::extract::{Extension, Form, Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{Html, IntoResponse, Redirect, Response};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::db::members::{CurrentMember, Member, MemberRole, MembersData};
use crate::error::AppError;
use crate::i18n::translations::Translations;
use crate::state::AppState;

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct LoginForm {
    member_id: String,
    pin: String,
    display_name: String,
    confirm_pin: String,
    next: String,
}

#[derive(Serialize)]
pub struct MemberOutput {
    id: String,
    display_name: String,
    role: MemberRole,
    requires_pin: bool,
}

impl From<Member> for MemberOutput {
    fn from(member: Member) -> Self {
        Self {
            requires_pin: member.requires_pin(),
            id: member.id,
            display_name: member.display_name,
            role: member.role,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemberInput {
    display_name: String,
    role: Option<MemberRole>,
    #[serde(default)]
    pin: String,
    #[serde(default)]
    current_pin: String,
}

fn valid_pin(pin: &str) -> bool {
    (4..=32).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

fn valid_name(data: &MembersData, name: &str, id: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= 80
        && !name.chars().any(char::is_control)
        && !data
            .members
            .iter()
            .any(|m| m.id != id && m.display_name.to_lowercase() == name.to_lowercase())
}

#[derive(Template)]
#[template(path = "login.html")]
struct LoginTemplate<'a> {
    members: &'a [Member],
    setup: Option<&'a Member>,
    next_url: String,
    selected: &'a str,
    next: &'a str,
    error: Option<&'a str>,
    t: &'a Translations,
    theme: &'a str,
}

fn setup_user(data: &MembersData) -> Option<&Member> {
    data.members
        .iter()
        .find(|m| m.id == "owner" && m.is_owner() && !m.requires_pin())
}

fn login_view(
    data: &MembersData,
    query: &HashMap<String, String>,
    next: &str,
    selected: &str,
    error: Option<&str>,
) -> Result<Response, AppError> {
    let t = Translations::load(query.get("lang").map(String::as_str).unwrap_or("zh"));
    let html = LoginTemplate {
        members: &data.members,
        setup: setup_user(data),
        selected,
        next,
        error,
        next_url: percent_encoding::utf8_percent_encode(next, percent_encoding::NON_ALPHANUMERIC)
            .to_string(),
        t: &t,
        theme: query.get("theme").map(String::as_str).unwrap_or("light"),
    }
    .render()
    .map_err(|e| AppError::Internal(e.to_string()))?;
    let status = if error.is_some() {
        StatusCode::BAD_REQUEST
    } else {
        StatusCode::OK
    };
    Ok((status, Html(html)).into_response())
}

pub async fn login_page(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Response, AppError> {
    login_view(
        &state.members.load().await?,
        &query,
        query.get("next").map(String::as_str).unwrap_or("/"),
        "",
        None,
    )
}

pub async fn members(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
) -> Result<Json<Vec<MemberOutput>>, AppError> {
    if !current.member.is_owner() {
        return Err(AppError::Forbidden);
    }
    Ok(Json(
        state
            .members
            .load()
            .await?
            .members
            .into_iter()
            .map(Into::into)
            .collect(),
    ))
}

pub async fn create_member(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Json(input): Json<MemberInput>,
) -> Result<(StatusCode, Json<MemberOutput>), AppError> {
    if !current.member.is_owner() {
        return Err(AppError::Forbidden);
    }
    let role = input
        .role
        .ok_or_else(|| AppError::BadRequest("role".into()))?;
    if role == MemberRole::Owner {
        return Err(AppError::Forbidden);
    }
    let mut data = state.members.load().await?;
    let name = input.display_name.trim();
    if !valid_name(&data, name, "") {
        return Err(AppError::BadRequest("name".into()));
    }
    let mut member = Member {
        id: uuid::Uuid::new_v4().to_string(),
        display_name: name.to_owned(),
        role,
        pin_hash: None,
        preferences: None,
        finished: Default::default(),
        created_at: chrono::Utc::now(),
    };
    if !input.pin.is_empty() || role != MemberRole::Child {
        if !valid_pin(&input.pin) {
            return Err(AppError::BadRequest("pin".into()));
        }
        member.set_pin(input.pin).await?;
    }
    data.members.push(member.clone());
    state.members.save(&data).await?;
    Ok((StatusCode::CREATED, Json(member.into())))
}

pub async fn update_member(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(input): Json<MemberInput>,
) -> Result<Json<MemberOutput>, AppError> {
    let own = current.member.id == id;
    if !own && !current.member.is_owner() || own && input.role.is_some() {
        return Err(AppError::Forbidden);
    }
    let mut data = state.members.load().await?;
    let name = input.display_name.trim();
    if !valid_name(&data, name, &id) {
        return Err(AppError::BadRequest("name".into()));
    }
    let user = data
        .members
        .iter_mut()
        .find(|m| m.id == id)
        .ok_or_else(|| AppError::NotFound("User".into()))?;
    if !own && user.is_owner() || input.role == Some(MemberRole::Owner) {
        return Err(AppError::Forbidden);
    }
    let role = input.role.unwrap_or(user.role);
    let changed = role != user.role || !input.pin.is_empty();
    if !input.pin.is_empty() {
        if !valid_pin(&input.pin) {
            return Err(AppError::BadRequest("pin".into()));
        }
        if own && !user.verify_pin(&input.current_pin).await {
            return Err(AppError::BadRequest("current_pin".into()));
        }
        user.set_pin(input.pin).await?;
    }
    if role != MemberRole::Child && !user.requires_pin() {
        return Err(AppError::BadRequest("pin".into()));
    }
    user.display_name = name.to_owned();
    user.role = role;
    let output = user.clone().into();
    state.members.save(&data).await?;
    if changed {
        state.revoke_sessions(&id, session_token(&headers)).await;
    }
    Ok(Json(output))
}

pub async fn delete_member(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    if !current.member.is_owner() || id == current.member.id || id == "owner" {
        return Err(AppError::Forbidden);
    }
    let mut data = state.members.load().await?;
    let user = data
        .members
        .iter()
        .find(|m| m.id == id)
        .ok_or_else(|| AppError::NotFound("User".into()))?;
    if user.is_owner() {
        return Err(AppError::Forbidden);
    }
    // Avoid orphaning personal data until ownership transfer is supported.
    let access = state.access.load().await?;
    if !user.finished.is_empty()
        || !state.load_member_progress(&id).await?.entries.is_empty()
        || access
            .books
            .values()
            .chain(access.annotations.values())
            .chain(access.bookmarks.values())
            .any(|p| p.owner_id == id)
    {
        return Err(AppError::BadRequest("has_data".into()));
    }
    data.members.retain(|m| m.id != id);
    state.members.save(&data).await?;
    state.revoke_sessions(&id, None).await;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn session(Extension(current): Extension<CurrentMember>) -> Json<serde_json::Value> {
    Json(serde_json::json!({"authenticated": true, "member": MemberOutput::from(current.member)}))
}

pub fn session_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .find_map(|part| {
            let (name, value) = part.trim().split_once('=')?;
            (name == "fnine_session").then_some(value)
        })
}

pub async fn login(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
    Form(form): Form<LoginForm>,
) -> Result<Response, AppError> {
    let mut data = state.members.load().await?;
    let error = |key| login_view(&data, &query, &form.next, &form.member_id, Some(key));
    let id = if setup_user(&data).is_some() {
        let name = form.display_name.trim();
        if !valid_name(&data, name, "owner") {
            return error("member.name_error");
        }
        if !valid_pin(&form.pin) || form.pin != form.confirm_pin {
            return error("member.setup_error");
        }
        let user = data.members.iter_mut().find(|m| m.id == "owner").unwrap();
        user.display_name = name.to_owned();
        user.set_pin(form.pin).await?;
        state.members.save(&data).await?;
        "owner".to_string()
    } else {
        let Some(index) = data.members.iter().position(|m| m.id == form.member_id) else {
            return error("member.invalid");
        };
        let user = &data.members[index];
        if form.pin.chars().count() > 32 || !user.verify_pin(&form.pin).await {
            return error("member.invalid");
        }
        if user
            .pin_hash
            .as_ref()
            .is_some_and(|value| !value.starts_with("$argon2"))
        {
            data.members[index].set_pin(form.pin).await?;
            state.members.save(&data).await?;
        }
        form.member_id
    };
    if let Some(old) = session_token(&headers) {
        state.end_session(old).await;
    }
    let token = state.start_session(&id).await?;
    let cookie = format!("fnine_session={token}; Path=/; HttpOnly; SameSite=Lax");
    let next = if form.next.starts_with('/')
        && !form.next.starts_with("//")
        && !form.next.contains('\\')
        && form.next.parse::<axum::http::Uri>().is_ok()
    {
        &form.next
    } else {
        "/"
    };
    let mut response = Redirect::to(next).into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&cookie).map_err(|e| AppError::Internal(e.to_string()))?,
    );
    Ok(response)
}

pub async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(token) = session_token(&headers) {
        state.end_session(token).await;
    }
    let mut response = Redirect::to("/login").into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_static("fnine_session=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax"),
    );
    response
}
