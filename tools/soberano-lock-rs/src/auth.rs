//! PAM authentication worker. Runs on a dedicated thread so a slow module
//! (LDAP, fingerprint, etc.) never stalls the Wayland event loop.

use pam::PamReturnCode;

#[derive(Debug, Clone)]
pub enum AuthOutcome {
    Authenticated,
    /// Wrong password / unknown user / account policy. The UI shows a generic message.
    Denied(String),
    /// PAM service missing, module error, etc. Never unlocks.
    ServiceError(String),
}

/// Authenticates `username` against `/etc/pam.d/<service>`.
/// `Client::authenticate` performs `pam_authenticate` + `pam_acct_mgmt`.
pub fn authenticate(username: &str, password: &str, service: &str) -> AuthOutcome {
    let mut client = match pam::Client::with_password(service) {
        Ok(c) => c,
        Err(e) => return AuthOutcome::ServiceError(format!("PAM start ({service}): {e}")),
    };
    client.conversation_mut().set_credentials(username, password);
    match client.authenticate() {
        Ok(()) => AuthOutcome::Authenticated,
        Err(pam::PamError(code)) => match code {
            PamReturnCode::Auth_Err
            | PamReturnCode::User_Unknown
            | PamReturnCode::Cred_Insufficient
            | PamReturnCode::Cred_Unavail
            | PamReturnCode::Cred_Expired
            | PamReturnCode::Acct_Expired
            | PamReturnCode::New_Authtok_Reqd
            | PamReturnCode::MaxTries
            | PamReturnCode::Perm_Denied
            | PamReturnCode::Authinfo_Unavail => AuthOutcome::Denied(code.to_string()),
            other => AuthOutcome::ServiceError(format!("PAM {other}")),
        },
    }
}
