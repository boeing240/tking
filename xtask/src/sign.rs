//! Authenticode signing for release artifacts.
//!
//! `signtool.exe` is used when it can be found; otherwise PowerShell signs
//! through `Set-AuthenticodeSignature` (works with a certificate in the
//! current user's store, which is how the local self-signed check runs).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const TIMESTAMP: &str = "http://timestamp.digicert.com";

enum Identity {
    Pfx {
        path: PathBuf,
        password: Option<String>,
    },
    Thumbprint(String),
    Subject(String),
}

pub fn sign(root: &Path, args: &[String]) -> Result<(), String> {
    let strict = args.iter().any(|arg| arg == "--strict");
    let files: Vec<PathBuf> = args
        .iter()
        .filter(|arg| !arg.starts_with("--"))
        .map(PathBuf::from)
        .collect();
    if files.is_empty() {
        return Err("usage: cargo xtask sign [--strict] <file>...".to_owned());
    }

    let Some(identity) = identity() else {
        let message = "signing skipped: set TKING_PFX + TKING_PFX_PASSWORD, \
                       TKING_CERT_SHA1 or TKING_CERT_SUBJECT";
        if strict {
            return Err(message.to_owned());
        }
        println!("{message}");
        return Ok(());
    };

    match find_signtool() {
        Some(tool) => sign_with_signtool(root, &tool, &identity, &files),
        None => sign_with_powershell(root, &identity, &files),
    }
}

fn identity() -> Option<Identity> {
    if let Some(path) = env::var_os("TKING_PFX") {
        return Some(Identity::Pfx {
            path: PathBuf::from(path),
            password: env::var("TKING_PFX_PASSWORD").ok(),
        });
    }
    if let Ok(sha1) = env::var("TKING_CERT_SHA1")
        && !sha1.is_empty()
    {
        return Some(Identity::Thumbprint(sha1));
    }
    if let Ok(subject) = env::var("TKING_CERT_SUBJECT")
        && !subject.is_empty()
    {
        return Some(Identity::Subject(subject));
    }
    None
}

fn find_signtool() -> Option<PathBuf> {
    if let Some(path) = env::var_os("TKING_SIGNTOOL") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    if let Some(path) = find_on_path("signtool.exe") {
        return Some(path);
    }
    for base in ["ProgramFiles(x86)", "ProgramFiles"] {
        let Some(base) = env::var_os(base) else {
            continue;
        };
        let kits = PathBuf::from(base)
            .join("Windows Kits")
            .join("10")
            .join("bin");
        let Ok(entries) = fs::read_dir(&kits) else {
            continue;
        };
        let mut candidates: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path().join("x64").join("signtool.exe"))
            .filter(|path| path.is_file())
            .collect();
        candidates.sort();
        if let Some(path) = candidates.pop() {
            return Some(path);
        }
    }
    None
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
}

fn sign_with_signtool(
    root: &Path,
    tool: &Path,
    identity: &Identity,
    files: &[PathBuf],
) -> Result<(), String> {
    let mut command = Command::new(tool);
    command.args(["sign", "/fd", "SHA256", "/tr", TIMESTAMP, "/td", "SHA256"]);
    match identity {
        Identity::Pfx { path, password } => {
            command.arg("/f").arg(path);
            if let Some(password) = password {
                command.arg("/p").arg(password);
            }
        }
        Identity::Thumbprint(sha1) => {
            command.arg("/sha1").arg(sha1);
        }
        Identity::Subject(subject) => {
            command.arg("/n").arg(subject);
        }
    }
    command.args(files).current_dir(root);
    let status = command
        .status()
        .map_err(|err| format!("cannot run {}: {err}", tool.display()))?;
    if !status.success() {
        return Err(format!("signtool failed with {status}"));
    }
    println!("sign: {} file(s) signed with signtool", files.len());
    Ok(())
}

fn sign_with_powershell(root: &Path, identity: &Identity, files: &[PathBuf]) -> Result<(), String> {
    let mut script = String::from("$ErrorActionPreference='Stop'\n");
    match identity {
        Identity::Pfx { path, password } => {
            let password = password.clone().unwrap_or_default();
            script.push_str(&format!(
                "$pw = ConvertTo-SecureString {} -AsPlainText -Force; $cert = Import-PfxCertificate -FilePath {} -CertStoreLocation Cert:\\CurrentUser\\My -Password $pw\n",
                quote(&password),
                quote(&path.to_string_lossy())
            ));
        }
        Identity::Thumbprint(sha1) => {
            script.push_str(&format!(
                "$cert = Get-ChildItem Cert:\\CurrentUser\\My\\{}\n",
                quote(sha1)
            ));
        }
        Identity::Subject(subject) => {
            script.push_str(&format!(
                "$cert = Get-ChildItem Cert:\\CurrentUser\\My | Where-Object {{ $_.Subject -like {} }} | Select-Object -First 1\n",
                quote(&format!("*{subject}*"))
            ));
        }
    }
    script.push_str("if (-not $cert) { throw 'certificate not found' }\n");
    for file in files {
        script.push_str(&format!(
            "$r = Set-AuthenticodeSignature -FilePath {} -Certificate $cert -TimestampServer {}; \
             if ($r.Status -eq 'NotSigned') {{ throw 'signing failed' }}; \
             Write-Output \"$($r.Status) $($r.Path)\"\n",
            quote(&file.to_string_lossy()),
            quote(TIMESTAMP)
        ));
    }

    let status = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .current_dir(root)
        .status()
        .map_err(|err| format!("cannot run PowerShell: {err}"))?;
    if !status.success() {
        return Err(format!("PowerShell signing failed with {status}"));
    }
    println!("sign: {} file(s) signed with PowerShell", files.len());
    Ok(())
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}
