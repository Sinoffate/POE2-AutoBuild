//! Checks the proof of who made a release, with a real one: that of PyPI's sample project, which is made the same way.
//! From https://pypi.org/integrity/sampleproject/4.0.0/sampleproject-4.0.0.tar.gz/provenance, in the shape GitHub gives it.

use autobuild_core::proof::{SIGNER, shows};
use base64::{Engine, prelude::BASE64_STANDARD as BASE64};
use serde_json::Value;

const PROOF: &str = include_str!("proof.json");
const THEIRS: &str = "https://github.com/pypa/sampleproject/.github/workflows/release.yml@refs/heads/main";
const FILE: &str = "sampleproject-4.0.0.tar.gz";
const HASH: &str = "0ace7980f82c5815ede4cd7bf9f6693684cec2ae47b9b7ade9add533b8627c6b";

/// Whether it still counts after one value in it was changed.
fn after(place: &str, change: impl Fn(&str) -> String) -> bool {
    let mut v: Value = serde_json::from_str(PROOF).unwrap();
    let at = v.pointer_mut(place).unwrap();
    *at = change(at.as_str().unwrap()).into();
    shows(v.to_string().as_bytes(), THEIRS, FILE, HASH)
}
fn flip(byte: usize) -> impl Fn(&str) -> String {
    move |s| {
        let mut b = BASE64.decode(s).unwrap();
        let at = byte.min(b.len() - 1);
        b[at] ^= 1;
        BASE64.encode(b)
    }
}

#[test]
fn a_real_proof_counts_for_its_file_and_signer_only() {
    assert!(shows(PROOF.as_bytes(), THEIRS, FILE, HASH));
    assert!(!shows(PROOF.as_bytes(), SIGNER, FILE, HASH));
    assert!(!shows(PROOF.as_bytes(), &THEIRS.replace("main", "other"), FILE, HASH));
    assert!(!shows(PROOF.as_bytes(), THEIRS, "sampleproject-4.0.1.tar.gz", HASH));
    assert!(!shows(PROOF.as_bytes(), THEIRS, FILE, &HASH.replace('0', "1")));
    assert!(!shows(PROOF.as_bytes(), THEIRS, FILE, ""));
}

/// The first signed release of this project. Were this to fail, installed apps would refuse every update.
#[test]
fn a_release_of_this_project_counts() {
    let proof = include_bytes!("proof-1.1.0.json");
    for (file, hash) in [
        ("poe2-autobuild-v1.1.0-linux-x64.zip", "1ed9c888c071d5e4f1332f10af5d79cc5f1f64ffc30b30260cc4e44e0e356545"),
        ("poe2-autobuild-v1.1.0-windows-x64.zip", "43f4a3067c3f6638a8222ae3d3462e17673a584e806194a902ff5809c6cd17e4"),
    ] {
        assert!(shows(proof, SIGNER, file, hash));
        assert!(!shows(proof, THEIRS, file, hash));
        assert!(!shows(proof, SIGNER, &file.replace("1.1.0", "1.2.0"), hash));
        // Such as that of the party server, which has a valid proof too, but under its own name.
        assert!(!shows(proof, SIGNER, &file.replace("poe2-autobuild", "party-server"), hash));
    }
}

#[test]
fn a_changed_proof_does_not_count() {
    let (cert, text, signature) = ("/verificationMaterial/certificate/rawBytes", "/dsseEnvelope/payload", "/dsseEnvelope/signatures/0/sig");
    assert!(after(text, str::to_owned));
    // Another name in the signed text, with everything else as it was.
    assert!(!after(text, |s| BASE64.encode(String::from_utf8(BASE64.decode(s).unwrap()).unwrap().replace("predicate\":null", "predicate\":true"))));
    assert!(!after("/dsseEnvelope/payloadType", |_| "text/plain".into()));
    for byte in [0, 9, 40, 9999] {
        assert!(!after(signature, flip(byte)), "signature, byte {byte}");
    }
    for byte in (0..9999).step_by(7).take_while(|b| *b < BASE64.decode(serde_json::from_str::<Value>(PROOF).unwrap().pointer(cert).unwrap().as_str().unwrap()).unwrap().len()) {
        assert!(!after(cert, flip(byte)), "certificate, byte {byte}");
    }
    for bad in ["", "{}", "[]", "not json"] {
        assert!(!shows(bad.as_bytes(), THEIRS, FILE, HASH));
    }
}

/// A certificate that says all the right things, but that Sigstore did not sign.
#[test]
fn a_certificate_from_somebody_else_does_not_count() {
    let made = include_str!("proof-by-somebody-else.json");
    assert!(!shows(made.as_bytes(), THEIRS, FILE, HASH));
}
