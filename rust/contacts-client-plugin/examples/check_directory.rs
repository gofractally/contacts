//! Real service check for a disposable local playtest. Creates one new test
//! account and publishes two successive pairs of public directory keys.
use contacts_client_api::directory::{chain_id, keys};
use psibase::AccountNumber;
use serde_json::json;
use std::io::{Read, Write};
use std::process::{Command, Stdio};

fn pipe(command: &mut Command, body: &[u8]) -> Vec<u8> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(body).unwrap();
    let response = child.wait_with_output().unwrap();
    assert!(
        response.status.success(),
        "{}",
        String::from_utf8_lossy(&response.stdout)
    );
    response.stdout
}

fn local_host(host: &str) -> bool {
    host.strip_suffix(".localhost").is_some_and(|name| {
        (1..=63).contains(&name.len())
            && !name.starts_with('-')
            && !name.ends_with('-')
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [mode, socket, expected, psibase] = &args[..] else {
        panic!("Expected --disposable-playtest SOCKET CHAIN_ID PSIBASE");
    };
    assert_eq!(mode, "--disposable-playtest");
    let expected = chain_id(expected).expect("expected chain ID");
    let host = std::env::var("PSINET_HOST").unwrap_or_else(|_| "playtest.localhost".into());
    assert!(
        local_host(&host),
        "PSINET_HOST must be a single host under .localhost"
    );
    let api = format!("http://{host}/");
    let query = |path: &str, kind: &str, body: &[u8]| {
        let mut cmd = Command::new("curl");
        cmd.args([
            "-q",
            "--noproxy",
            "*",
            "--max-time",
            "20",
            "--fail-with-body",
            "-sS",
            "--unix-socket",
            socket,
        ]);
        if !kind.is_empty() {
            cmd.args([
                "-H",
                &format!("Content-Type: {kind}"),
                "--data-binary",
                "@-",
            ]);
        }
        pipe(cmd.arg(format!("http://contacts.{host}/{path}")), body)
    };
    let check_chain = || {
        let id: String = serde_json::from_slice(&query("common/chainid", "", &[])).unwrap();
        assert_eq!(chain_id(&id), Some(expected), "different chain");
    };
    check_chain();
    let mut entropy = std::fs::File::open("/dev/urandom").unwrap();
    let mut nonce = [0u8; 4];
    entropy.read_exact(&mut nonce).unwrap();
    let name = format!(
        "ct{}",
        nonce
            .map(|b| char::from(b'a' + b % 26))
            .iter()
            .collect::<String>()
    );
    let account = AccountNumber::from_exact(&name).unwrap();
    let app = psibase::account!("oply");
    let push = |actions: serde_json::Value| {
        check_chain();
        pipe(
            Command::new(psibase).args([
                "push",
                "-",
                "--api",
                &api,
                "--proxy",
                &format!("unix:{socket}"),
            ]),
            &serde_json::to_vec(&actions).unwrap(),
        );
    };
    let mut publish = |old: u32| {
        let mut seed = [0u8; 32];
        entropy.read_exact(&mut seed).unwrap();
        let enc = keys::root_private(&seed, &expected, account.value, keys::KIND_ENC).unwrap();
        let sig = keys::root_private(&seed, &expected, account.value, keys::KIND_SIG).unwrap();
        let public = |root: &keys::Xprv| psio::hex::to_hex_lower(&root.public().unwrap().encode());
        push(
            json!([{"sender":name,"service":"contacts","method":"set","data":{
                "expectVersion":old,"suite":keys::SUITE,"encRoot":public(&enc),"sigRoot":public(&sig)
            }}]),
        );
        let context = b"contacts.directory.test.v1".to_vec();
        let digest = keys::sha256(b"directory check");
        let scope = keys::Scope {
            chain_id: expected,
            account: account.value,
            app: app.value,
        };
        let key = keys::app_private(&sig, app.value).unwrap();
        let proof = keys::sign_for(&key, &scope, &context, &digest).unwrap();
        (account, app, old + 1, context, digest, proof.to_vec())
    };
    eprintln!("Creating disposable account {name}");
    push(
        json!([{"sender":"accounts","service":"accounts","method":"newAccount","data":{
            "name":name,"authService":"auth-any","mode":"requireNew"
        }}]),
    );
    let verify = |statement: &[u8], status: u8| {
        let result = query("verify-app", "application/x-psibase-verify-app", statement);
        assert_eq!(psio::from_pssz::<u8>(&result).unwrap(), status);
    };
    let first = publish(0);
    verify(&psio::to_pssz(&first), 1);
    let mut changed = first.clone();
    changed.4 = keys::sha256(b"unrelated message");
    verify(&psio::to_pssz(&changed), 0);
    let second = publish(1);
    verify(&psio::to_pssz(&first), 2);
    verify(&psio::to_pssz(&second), 1);
    let request = psio::to_pssz(&vec![(account.value, app.value, 1u32)]);
    let reply = query(
        "signing-keys",
        "application/x-psibase-signing-keys",
        &request,
    );
    type KeyReply = (u64, u64, u32, Vec<u8>, u32, Vec<u8>);
    let rows = psio::from_pssz::<Vec<KeyReply>>(&reply).unwrap();
    assert_eq!(rows.len(), 1);
    let keys = &rows[0];
    assert_eq!(
        (keys.0, keys.1, keys.2, keys.3.len(), keys.4, keys.5.len()),
        (account.value, app.value, 2, 33, 1, 33)
    );
    println!("Verified current and historical signatures, digest binding and key versions.");
}

#[test]
fn accepts_only_local_network_names() {
    for host in [
        "playtest.localhost",
        "pgstage.localhost",
        "playground.localhost",
    ] {
        assert!(local_host(host));
    }
    for host in [
        "localhost",
        ".localhost",
        "x.localhost.invalid",
        "x.invalid",
        "x/a.localhost",
        "http://x.localhost",
        "x@a.localhost",
    ] {
        assert!(!local_host(host));
    }
}
