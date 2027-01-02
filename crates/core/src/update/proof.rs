//! Solo se admite el flujo que publica desde main. Una etiqueta no basta.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde_json::Value;
use sigstore_trust_root::{SigstoreInstance, TrustedRoot};
use sigstore_types::{Bundle, Sha256Hash};
use sigstore_verify::{VerificationPolicy, Verifier};

const WORKFLOW: &str = "https://github.com/ErvingMiranda/Maestro-Toolbox/.github/workflows/release.yml@refs/heads/main";
const ISSUER: &str = "https://token.actions.githubusercontent.com";

#[derive(Deserialize)]
struct Statement {
    #[serde(rename = "_type")]
    kind: String,
    #[serde(rename = "predicateType")]
    predicate: String,
    subject: Vec<Subject>,
}
#[derive(Deserialize)]
struct Subject {
    name: String,
    digest: Digest,
}
#[derive(Deserialize)]
struct Digest {
    sha256: String,
}

fn matches_subject(payload: &[u8], name: &str, digest: &str) -> bool {
    let Ok(statement) = serde_json::from_slice::<Statement>(payload) else { return false };
    let mut same = statement.subject.iter().filter(|s| s.name == name);
    statement.kind == "https://in-toto.io/Statement/v1"
        && statement.predicate == "https://slsa.dev/provenance/v1"
        && same.next().is_some_and(|s| s.digest.sha256 == digest)
        && same.next().is_none()
}

fn valid(verifier: &Verifier, value: &Value, name: &str, digest: &str, commit: &str) -> Option<()> {
    let envelope = &value["dsseEnvelope"];
    if envelope["payloadType"] != "application/vnd.in-toto+json" {
        return None;
    }
    let payload = STANDARD.decode(envelope["payload"].as_str()?).ok()?;
    if !matches_subject(&payload, name, digest) {
        return None;
    }
    let bundle = Bundle::from_json(&value.to_string()).ok()?;
    let hash = Sha256Hash::from_hex(digest).ok()?;
    let proof = verifier.verify(hash, &bundle, &VerificationPolicy::new(WORKFLOW, ISSUER)).ok()?;
    let claims = &proof.certificate()?.ci_claims;
    (proof.certificate_verified()
        && proof.sct_verified()
        && proof.tlog_verified()
        && proof.identity_policy_checked()
        && claims.source_repository_identifier.as_deref() == Some("1510867366")
        && claims.source_repository_owner_identifier.as_deref() == Some("193028319")
        && claims.runner_environment.as_deref() == Some("github-hosted")
        && claims.build_trigger.as_deref() == Some("push")
        && claims.source_repository_digest.as_deref() == Some(commit))
    .then_some(())
}

pub(super) fn accepts(response: &Value, name: &str, digest: &str, commit: &str) -> bool {
    let Some(list) = response["attestations"].as_array() else { return false };
    let Ok(root) = TrustedRoot::from_embedded(SigstoreInstance::PublicGood) else { return false };
    let Ok(verifier) = Verifier::new(&root) else { return false };
    list.iter().take(20).any(|item| valid(&verifier, &item["bundle"], name, digest, commit).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn exact_subject() {
        let item = json!({"name":"Maestro_2.0.0_x64-setup.exe","digest":{"sha256":"abc"}});
        let mut signed = json!({"_type":"https://in-toto.io/Statement/v1","predicateType":"https://slsa.dev/provenance/v1",
            "subject":[item, {"name":"otro","digest":{"sha256":"def"}}]});
        let ok = |s: &Value, d| matches_subject(s.to_string().as_bytes(), "Maestro_2.0.0_x64-setup.exe", d);
        assert!(ok(&signed, "abc"));
        assert!(!ok(&signed, "def"));
        assert!(!matches_subject(signed.to_string().as_bytes(), "Maestro_2.1.0_x64-setup.exe", "abc"));
        signed["subject"][1] = item;
        assert!(!ok(&signed, "abc"));
        signed["subject"].as_array_mut().unwrap().pop();
        signed["predicateType"] = json!("otro");
        assert!(!ok(&signed, "abc"));
    }

    #[test]
    fn no_unsigned_fallback() {
        for response in [json!({}), json!({"attestations":[{"bundle":null},{"bundle":{"dsseEnvelope":{}}}]})] {
            assert!(!accepts(&response, "archivo", &"0".repeat(64), &"0".repeat(40)));
        }
    }
}
