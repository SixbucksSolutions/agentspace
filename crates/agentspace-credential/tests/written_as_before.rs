//! What ssh-key writes from the same inputs MUST stay the same, whatever its version (#0673, D251): a
//! private key's file, its public line, the CA's fingerprint and a user certificate. The digest is of what
//! ssh-key 0.6.7 wrote on 2026-12-29. A new version that writes otherwise fails here, and is then read for
//! what changed before anything is signed with it.
//!
//! The keys come from fixed seeds and the certificate has a fixed nonce, so nothing here is a secret.

use sha2::{Digest, Sha256};
use ssh_key::certificate::{Builder, CertType};
use ssh_key::private::{Ed25519Keypair, KeypairData};
use ssh_key::{HashAlg, LineEnding, PrivateKey, PublicKey};

const WRITTEN_BY_0_6_7: &str = "7404207eeb51498cb5b5410d3a6064cb6fd30390adba1df7452ad05d2b136416";

fn key(seed: u8, comment: &str) -> PrivateKey {
    let pair = Ed25519Keypair::from_seed(&[seed; 32]);
    PrivateKey::new(KeypairData::Ed25519(pair), comment).unwrap()
}

#[test]
fn keys_and_certificates_are_written_as_ssh_key_0_6_7_wrote_them() {
    let mut written = Sha256::new();
    for seed in [0, 1, 7, 100, 254] {
        let ca = key(seed, "agentspace CA");
        let lease = key(seed + 1, "agentspace lease 0a1b2c3d");
        let private = lease.to_openssh(LineEnding::LF).unwrap();
        let public = lease.public_key().to_openssh().unwrap();
        // Read back as our programs read them, and written again.
        let read = PrivateKey::from_openssh(private.as_bytes()).unwrap();
        assert_eq!(*read.to_openssh(LineEnding::LF).unwrap(), *private);
        let read = PublicKey::from_openssh(&public).unwrap();

        let from = u64::from(seed) * 17_000_000;
        let nonce = vec![seed; 16];
        let mut certificate =
            Builder::new(nonce, read.key_data().clone(), from, from + 28_800).unwrap();
        certificate.serial(0).unwrap();
        certificate.cert_type(CertType::User).unwrap();
        certificate.key_id("0a1b2c3d").unwrap();
        certificate.valid_principal("ubuntu").unwrap();
        certificate.extension("permit-port-forwarding", "").unwrap();
        certificate.extension("permit-pty", "").unwrap();
        certificate.comment("agentspace lease 0a1b2c3d").unwrap();
        let certificate = certificate.sign(&ca).unwrap();

        let trusted = ca.public_key().fingerprint(HashAlg::Sha256);
        certificate.validate_at(from + 5, &[trusted]).unwrap();
        for text in [
            &*private,
            &public,
            &ca.public_key().to_openssh().unwrap(),
            &trusted.to_string(),
            &certificate.to_openssh().unwrap(),
        ] {
            written.update(text);
            written.update("\n");
        }
    }
    let written: String = written
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(written, WRITTEN_BY_0_6_7);
}
