use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::signature::Ed25519KeyPair;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const TOKEN_LIFETIME: u64 = 600;
const TOKEN_SUBJECT: &str = "local";
const WEB_INDEX: &str = "web/dist/index.html";
pub(crate) const SDK_OUTPUT: &str = "web/dist/sdk/main";
const ISSUER_KEY: &str = ".dev-issuer.jwk";

#[derive(Deserialize, Serialize)]
struct IssuerKey {
    kty: String,
    crv: String,
    x: String,
    d: String,
}

pub(crate) fn is_local(directory: &Path) -> bool {
    directory
        .join(ISSUER_KEY)
        .symlink_metadata()
        .is_ok_and(|meta| meta.is_file())
        && directory.join(WEB_INDEX).is_file()
}

pub(crate) fn announce_sign_in(directory: &Path, origin: &str, arguments: &[String]) {
    if !arguments
        .windows(2)
        .any(|pair| pair[0] == "--origin" && pair[1] == origin)
    {
        return;
    }
    match dev_token(directory) {
        Ok(Some(token)) => println!("Sign in {origin}/#dev-token={token}"),
        Ok(None) => {}
        Err(error) => eprintln!("hirsel dev: could not mint a local sign-in: {error}"),
    }
}

fn dev_token(directory: &Path) -> io::Result<Option<String>> {
    match fs::symlink_metadata(directory.join(ISSUER_KEY)) {
        Ok(meta) if meta.is_file() => {
            mint_token(directory, TOKEN_SUBJECT, TOKEN_LIFETIME).map(Some)
        }
        Ok(_) => Ok(None),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn mint_token(directory: &Path, subject: &str, lifetime: u64) -> io::Result<String> {
    let path = directory.join(ISSUER_KEY);
    let key_file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)
        .map_err(|error| io::Error::new(error.kind(), format!("{}: {error}", path.display())))?;
    let metadata = key_file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a local dev issuer file",
        ));
    }
    // SAFETY: geteuid reads process credentials and takes no pointer arguments.
    let uid = unsafe { libc::geteuid() };
    if metadata.uid() != uid || metadata.mode() & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "{} must be owned by the effective user with no group or other permissions. Set owner-only permissions with chmod 600.",
                path.display(),
            ),
        ));
    }
    let invalid_key = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} is not a valid Ed25519 private JWK", path.display()),
        )
    };
    let key: IssuerKey = serde_json::from_reader(key_file).map_err(|_| invalid_key())?;
    if key.kty != "OKP" || key.crv != "Ed25519" {
        return Err(invalid_key());
    }
    let seed = URL_SAFE_NO_PAD.decode(key.d).map_err(|_| invalid_key())?;
    let public_key = URL_SAFE_NO_PAD.decode(key.x).map_err(|_| invalid_key())?;
    let pair =
        Ed25519KeyPair::from_seed_and_public_key(&seed, &public_key).map_err(|_| invalid_key())?;
    let expiry = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_secs()
        + lifetime;
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"EdDSA","kid":"local"}"#);
    let claims = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&serde_json::json!({
        "iss": "https://place.local.invalid",
        "aud": "place-starter",
        "sub": subject,
        "exp": expiry,
    }))?);
    let message = format!("{header}.{claims}");
    let signature = URL_SAFE_NO_PAD.encode(pair.sign(message.as_bytes()).as_ref());
    Ok(format!("{message}.{signature}"))
}
