use super::check::check_from_candidates_with_key;
use super::*;
use ed25519_dalek::{Signer, SigningKey};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

const TEST_SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn test_key() -> SigningKey {
    SigningKey::from_bytes(&[7u8; 32])
}

fn test_pubkey_hex() -> String {
    encode_hex(&test_key().verifying_key().to_bytes())
}

fn manifest_json(version: &str, tamper_signature: bool) -> String {
    let key = test_key();
    let mut signature = key.sign(payload_text(version, TEST_SHA).as_bytes()).to_bytes();
    if tamper_signature {
        signature[0] ^= 0xff;
    }
    serde_json::json!({
        "version": version,
        "pub_date": "2026-12-30T00:00:00Z",
        "notes": "测试版本说明",
        "url": "https://github.com/bd-dxg/bili-music-core/releases/download/v0.2.0/bili-music-core-v0.2.0-win-x64.exe",
        "sha256": TEST_SHA,
        "signature": encode_hex(&signature),
    })
    .to_string()
}

/// 启动只响应一次的本地 HTTP 服务，返回清单地址。
fn serve_json(body: String) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("绑定本地端口");
    let addr = listener.local_addr().expect("本地地址");
    thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let bytes = body.as_bytes();
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                bytes.len()
            );
            let _ = stream.write_all(header.as_bytes());
            let _ = stream.write_all(bytes);
            let _ = stream.flush();
        }
    });
    format!("http://127.0.0.1:{}/latest.json", addr.port())
}

fn current() -> Version {
    Version::parse("0.1.0").expect("当前版本")
}

#[test]
fn newer_signed_manifest_is_available() {
    let url = serve_json(manifest_json("0.2.0", false));
    let checked = check_from_candidates_with_key(&[url], &current(), &test_pubkey_hex())
        .expect("应能检查成功");
    match checked {
        UpdateCheck::Available { manifest, version } => {
            assert_eq!(version, Version::parse("0.2.0").unwrap());
            assert_eq!(manifest.version, "0.2.0");
            assert_eq!(manifest.notes, "测试版本说明");
        }
        UpdateCheck::UpToDate => panic!("应发现新版本"),
    }
}

#[test]
fn same_or_older_signed_manifest_is_up_to_date() {
    for version in ["0.1.0", "0.0.9"] {
        let url = serve_json(manifest_json(version, false));
        let checked = check_from_candidates_with_key(&[url], &current(), &test_pubkey_hex())
            .expect("应能检查成功");
        assert_eq!(checked, UpdateCheck::UpToDate, "{version} 不应提示更新");
    }
}

#[test]
fn tampered_candidate_falls_back_to_next_mirror() {
    let bad = serve_json(manifest_json("0.3.0", true));
    let good = serve_json(manifest_json("0.2.0", false));
    let checked = check_from_candidates_with_key(&[bad, good], &current(), &test_pubkey_hex())
        .expect("第二个候选应成功");
    match checked {
        UpdateCheck::Available { version, .. } => {
            assert_eq!(version, Version::parse("0.2.0").unwrap());
        }
        UpdateCheck::UpToDate => panic!("应发现新版本"),
    }
}

#[test]
fn all_tampered_candidates_fail_verification() {
    let bad = serve_json(manifest_json("0.2.0", true));
    let err = check_from_candidates_with_key(&[bad], &current(), &test_pubkey_hex())
        .expect_err("篡改清单必须失败");
    assert_eq!(err, UpdateError::VerificationFailed);
}

#[test]
fn wrong_public_key_rejects_signed_manifest() {
    let url = serve_json(manifest_json("0.2.0", false));
    let other_key = SigningKey::from_bytes(&[9u8; 32]);
    let other_pub = encode_hex(&other_key.verifying_key().to_bytes());
    let err = check_from_candidates_with_key(&[url], &current(), &other_pub)
        .expect_err("公钥不匹配必须失败");
    assert_eq!(err, UpdateError::VerificationFailed);
}
