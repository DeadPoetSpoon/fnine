use crate::{config::Config, db::members::valid_pin, error::AppError, state::AppState};
use std::{error::Error, ffi::OsStr, io};

const USAGE: &str = "Usage: fnine [reset-pin]
  No arguments   Start the server
  reset-pin      Set the owner PIN interactively after stopping FNine.
                 Use the server's FNINE_DATA_DIR (default ./data).";

pub async fn run(command: &OsStr, extra_args: usize) -> Result<(), Box<dyn Error>> {
    match (command.to_str(), extra_args) {
        (Some("reset-pin"), 0) => {
            let state = AppState::new(Config::from_env()?);
            reset_pin(&state, |prompt| rpassword::prompt_password(prompt)).await
        }
        (Some("-h" | "--help"), 0) => {
            println!("{USAGE}");
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

pub async fn reset_pin(
    state: &AppState,
    mut prompt: impl FnMut(&str) -> io::Result<String>,
) -> Result<(), Box<dyn Error>> {
    // Avoid server initialization, which can create a new library or run migrations.
    let dir = &state.config.data_dir;
    eprintln!(
        "FNine data directory: {}",
        std::path::absolute(dir)?.display()
    );
    if !dir.join("members.toml").try_exists()? {
        return Err("No members.toml found. Check FNINE_DATA_DIR.".into());
    }
    let _lock = state.lock_data_dir().await?;
    let mut data = state.members.load().await.map_err(|err| match err {
        // TOML diagnostics may contain member data, including PIN hashes.
        AppError::TomlDeserialize(_) => AppError::BadRequest("Invalid members.toml".into()),
        other => other,
    })?;
    let mut owners = data
        .members
        .iter_mut()
        .filter(|m| m.id == "owner" || m.is_owner());
    let Some(owner) = owners.next() else {
        return Err("Owner not found. Check FNINE_DATA_DIR.".into());
    };
    if owner.id != "owner" || !owner.is_owner() || owners.next().is_some() {
        return Err("Inconsistent owner records in members.toml.".into());
    }
    if !owner.requires_pin() {
        return Err("Owner setup is incomplete. Set the first PIN on the login page.".into());
    }
    let pin = prompt("New owner PIN (4-32 digits): ")?;
    if !valid_pin(&pin) {
        return Err("Use 4-32 digits (0-9).".into());
    }
    if pin != prompt("Confirm new owner PIN: ")? {
        return Err("PINs do not match. No changes saved.".into());
    }
    owner.set_pin(pin).await?;
    state.members.save(&data).await?;
    println!("Owner PIN reset. Restart FNine. All users must sign in again.");
    Ok(())
}
