//! Checks that a download was made by this project's release workflow, and not only that it arrived undamaged.
//!
//! The workflow signs each release with a key that exists for that one run. Sigstore gives the key a certificate that names
//! the workflow and its branch, after GitHub has vouched for both. See `actions/attest` in `.github/workflows/release.yml`.

use base64::{Engine, prelude::BASE64_STANDARD as BASE64};
use pki_types::{CertificateDer, UnixTime};
use serde::Deserialize;
use std::time::Duration;
use webpki::{EndEntityCert, Error, KeyUsage, anchor_from_trusted_cert, aws_lc_rs::ECDSA_P256_SHA256, aws_lc_rs::ECDSA_P384_SHA384};

/// The only signer of releases: the release workflow, run from main.
pub const SIGNER: &str = "https://github.com/Sinoffate/POE2-AutoBuild/.github/workflows/release.yml@refs/heads/main";

/// What Sigstore signs the certificates with, until October 2031. From `trusted_root.json` in github.com/sigstore/root-signing.
/// If Sigstore changes it earlier, a release has to bring the new one before the old one is out of use.
const SIGSTORE: &[u8] = include_bytes!("../data/sigstore-intermediate.der");
/// The use "code signing", 1.3.6.1.5.5.7.3.3.
const CODE_SIGNING: KeyUsage = KeyUsage::required(&[0x2b, 6, 1, 5, 5, 7, 3, 3]);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Bundle {
    verification_material: Material,
    dsse_envelope: Envelope,
}
#[derive(Deserialize)]
struct Material {
    certificate: Certificate,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Certificate {
    raw_bytes: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Envelope {
    payload: String,
    payload_type: String,
    signatures: Vec<Signature>,
}
#[derive(Deserialize)]
struct Signature {
    sig: String,
}
#[derive(Deserialize)]
struct Statement {
    subject: Vec<Subject>,
}
#[derive(Deserialize)]
struct Subject {
    name: String,
    digest: Digest,
}
#[derive(Deserialize)]
struct Digest {
    #[serde(default)]
    sha256: String,
}

/// Whether `proof` shows that `signer` made the file with this name and SHA-256. The name holds the version, so an old
/// release cannot be passed off as a new one.
pub fn shows(proof: &[u8], signer: &str, file: &str, sha256: &str) -> bool {
    signed_by(proof, signer).is_some_and(|s| s.subject.iter().any(|f| f.name == file && f.digest.sha256 == sha256))
}

/// What was signed, if `signer` did.
fn signed_by(proof: &[u8], signer: &str) -> Option<Statement> {
    let b: Bundle = serde_json::from_slice(proof).ok()?;
    let der = CertificateDer::from(BASE64.decode(b.verification_material.certificate.raw_bytes).ok()?);
    let cert = EndEntityCert::try_from(&der).ok()?;
    let sigstore = CertificateDer::from(SIGSTORE);
    let trusted = [anchor_from_trusted_cert(&sigstore).ok()?];
    let check = |at| cert.verify_for_usage(&[ECDSA_P384_SHA384], &trusted, &[], at, CODE_SIGNING, None, None).map(|_| ());
    // The certificate is for the ten minutes of the signing, so today's date says nothing about it. The error tells its own.
    let Err(Error::CertNotValidYet { not_before, .. }) = check(UnixTime::since_unix_epoch(Duration::ZERO)) else { return None };
    check(not_before).ok()?;
    if !cert.valid_uri_names().eq([signer]) {
        return None;
    }
    let e = b.dsse_envelope;
    let payload = BASE64.decode(e.payload).ok()?;
    let mut signed = format!("DSSEv1 {} {} {} ", e.payload_type.len(), e.payload_type, payload.len()).into_bytes();
    signed.extend(&payload);
    let [s] = e.signatures.as_slice() else { return None };
    cert.verify_signature(ECDSA_P256_SHA256, &signed, &BASE64.decode(&s.sig).ok()?).ok()?;
    (e.payload_type == "application/vnd.in-toto+json").then(|| serde_json::from_slice(&payload).ok())?
}
