use std::{
    env,
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
    process::ExitCode,
};

use crabmon_update::{Manifest, decode_hex, key_id};
use ed25519_dalek::{Signer, SigningKey, VerifyingKey};

fn sign() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let source = PathBuf::from(args.next().ok_or("Expected manifest path.")?);
    let output = PathBuf::from(args.next().ok_or("Expected signature path.")?);
    if args.next().is_some() {
        return Err("Unexpected argument.".into());
    }
    let secret =
        env::var("CRABMON_UPDATE_SIGNING_SEED").map_err(|_| "Signing seed is unavailable.")?;
    let signing =
        SigningKey::from_bytes(&decode_hex(&secret).ok_or("Expected a 32-byte hex signing seed.")?);
    let public =
        env::var("CRABMON_UPDATE_PUBLIC_KEY").map_err(|_| "Expected public key is unavailable.")?;
    let public = VerifyingKey::from_bytes(
        &decode_hex(&public).ok_or("Expected a 32-byte hex public key.")?,
    )?;
    if signing.verifying_key() != public {
        return Err("The signing seed and configured public key do not match.".into());
    }
    if fs::metadata(&source)?.len() > 32 * 1024 {
        return Err("Manifest is too large.".into());
    }
    let bytes = fs::read(source)?;
    let manifest: Manifest = serde_json::from_slice(&bytes)?;
    if manifest.key_id != key_id(&public) {
        return Err("The manifest key ID does not match.".into());
    }
    let signature = signing.sign(&bytes);
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)?;
    out.write_all(&signature.to_bytes())?;
    out.sync_all()?;
    Ok(())
}

fn main() -> ExitCode {
    match sign() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
