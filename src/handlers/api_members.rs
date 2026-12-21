use askama::Template;
use axum::Json;
use axum::extract::{Extension, Form, Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::db::members::{CurrentMember, Member, MemberRole};
use crate::error::AppError;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct LoginForm {
    pub member_id: String,
    #[serde(default)]
    pub pin: String,
    #[serde(default)]
    pub next: String,
}

#[derive(Debug, Serialize)]
pub struct MemberOutput {
    pub id: String,
    pub display_name: String,
    pub role: MemberRole,
    pub requires_pin: bool,
}

#[derive(Debug, Serialize)]
pub struct SessionOutput {
    pub authenticated: bool,
    pub member: MemberOutput,
}

#[derive(Debug, Deserialize)]
pub struct CreateMemberInput {
    pub display_name: String,
    pub role: MemberRole,
    #[serde(default)]
    pub pin: String,
}

struct LoginMember {
    id: String,
    name: String,
    requires_pin: bool,
    is_child: bool,
}

#[derive(Template)]
#[template(path = "login.html")]
struct LoginTemplate<'a> {
    members: Vec<LoginMember>,
    error: Option<String>,
    t: &'a crate::i18n::translations::Translations,
    theme: &'a str,
}

pub async fn login_page(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<axum::response::Html<String>, AppError> {
    let lang = query.get("lang").map(String::as_str).unwrap_or("zh");
    let theme = query.get("theme").map(String::as_str).unwrap_or("light");
    let t = crate::i18n::translations::Translations::load(lang);
    let members = state
        .members
        .load()
        .await?
        .members
        .into_iter()
        .map(|member| {
            let requires_pin = member.requires_pin();
            LoginMember {
                id: member.id,
                name: member.display_name,
                requires_pin,
                is_child: matches!(member.role, MemberRole::Child),
            }
        })
        .collect();
    LoginTemplate {
        members,
        error: None,
        t: &t,
        theme,
    }
    .render()
    .map(axum::response::Html)
    .map_err(|error| AppError::Internal(error.to_string()))
}

impl From<crate::db::members::Member> for MemberOutput {
    fn from(member: crate::db::members::Member) -> Self {
        let requires_pin = member.requires_pin();
        Self {
            id: member.id,
            display_name: member.display_name,
            role: member.role,
            requires_pin,
        }
    }
}

pub async fn members(State(state): State<AppState>) -> Result<Json<Vec<MemberOutput>>, AppError> {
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
    Json(input): Json<CreateMemberInput>,
) -> Result<(StatusCode, Json<MemberOutput>), AppError> {
    if !matches!(current.member.role, MemberRole::Owner) {
        return Err(AppError::NotFound("Member management unavailable".into()));
    }
    let display_name = input.display_name.trim();
    if display_name.is_empty() || display_name.chars().count() > 80 {
        return Err(AppError::BadRequest("Invalid member display name".into()));
    }
    if input.pin.chars().count() > 32 {
        return Err(AppError::BadRequest("Member PIN is too long".into()));
    }
    let mut member = Member {
        id: uuid::Uuid::new_v4().to_string(),
        display_name: display_name.to_string(),
        role: input.role,
        pin_hash: None,
        created_at: chrono::Utc::now(),
    };
    if !input.pin.is_empty() {
        member.set_pin(&input.pin);
    }
    let mut data = state.members.load().await?;
    data.members.push(member.clone());
    state.members.save(&data).await?;
    Ok((StatusCode::CREATED, Json(member.into())))
}

pub async fn delete_member(
    State(state): State<AppState>,
    Extension(current): Extension<CurrentMember>,
    Path(id): Path<String>,
) -> Result<StatusCode, AppError> {
    if !matches!(current.member.role, MemberRole::Owner) || id == current.member.id || id == "owner"
    {
        return Err(AppError::NotFound("Member cannot be deleted".into()));
    }
    let mut data = state.members.load().await?;
    let original = data.members.len();
    data.members.retain(|member| member.id != id);
    if data.members.len() == original {
        return Err(AppError::NotFound("Member not found".into()));
    }
    state.members.save(&data).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn session(Extension(current): Extension<CurrentMember>) -> Json<SessionOutput> {
    Json(SessionOutput {
        authenticated: current.authenticated,
        member: current.member.into(),
    })
}

pub async fn login(
    State(state): State<AppState>,
    Form(form): Form<LoginForm>,
) -> Result<Response, AppError> {
    let member = state.member(&form.member_id).await?;
    if !member.verify_pin(&form.pin) {
        return Err(AppError::BadRequest("Invalid member PIN".into()));
    }
    let token = state.start_session(&member.id).await?;
    let cookie = format!("fnine_session={token}; Path=/; HttpOnly; SameSite=Lax");
    let next = if form.next.starts_with('/') && !form.next.starts_with("//") {
        form.next
    } else {
        "/".into()
    };
    let mut response = Redirect::to(&next).into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&cookie)
            .map_err(|error| AppError::Internal(format!("Invalid session cookie: {error}")))?,
    );
    Ok(response)
}

pub async fn logout(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<StatusCode, AppError> {
    if let Some(token) = headers
        .get(header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|cookie| {
            cookie.split(';').find_map(|part| {
                let (name, value) = part.trim().split_once('=')?;
                (name == "fnine_session").then_some(value)
            })
        })
    {
        state.end_session(token).await;
    }
    Ok(StatusCode::NO_CONTENT)
}
