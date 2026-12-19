use super::*;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;

fn v(s: &str) -> Version {
    Version::parse(s).unwrap_or_else(|| panic!("{s}"))
}

#[test]
fn versions_compare_as_semver() {
    assert!(v("0.2.0") > v("0.1.9"));
    assert!(v("v0.10.0") > v("0.9.3"), "numeric, not text");
    assert!(v("1.0.0") > v("1.0.0-rc.1"), "a release is newer than its prerelease");
    assert!(v("1.0.0-rc.2") > v("1.0.0-rc.1"));
    assert_eq!(v("v1.2.3").to_string(), "1.2.3");
    assert_eq!(v("1.2.3-rc.1").to_string(), "1.2.3-rc.1");
    for bad in ["", "1.2", "1.2.3.4", "a.b.c", "latest"] {
        assert_eq!(Version::parse(bad), None, "{bad}");
    }
    assert_eq!(current().to_string(), env!("CARGO_PKG_VERSION"));
}

#[test]
fn checksums_are_found_by_asset_name() {
    let sums = "AB12  push4-x86_64-apple-darwin.tar.gz\ncd34 *push4-aarch64-apple-darwin.tar.gz\n";
    assert_eq!(expected_sha256(sums, "push4-x86_64-apple-darwin.tar.gz").as_deref(), Some("ab12"));
    assert_eq!(expected_sha256(sums, "push4-aarch64-apple-darwin.tar.gz").as_deref(), Some("cd34"));
    assert_eq!(expected_sha256(sums, "push4.tar.gz"), None);
    assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}

#[test]
fn checks_once_a_day_and_only_for_people() {
    let day = CHECK_EVERY.as_secs();
    assert!(due(None, 1000));
    assert!(!due(Some(1000), 1000 + day - 1));
    assert!(due(Some(1000), 1000 + day));
    assert!(due(Some(5000), 1000), "a clock that went back checks again");

    let env = |vars: &'static [(&'static str, &'static str)]| {
        move |k: &str| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
    };
    assert!(allowed(env(&[]), true));
    assert!(!allowed(env(&[]), false), "output is piped or redirected");
    assert!(!allowed(env(&[("CI", "true")]), true));
    assert!(allowed(env(&[("CI", "false")]), true));
    assert!(!allowed(env(&[("PUSH4_NO_UPDATE_CHECK", "1")]), true));
}

#[test]
fn notice_names_both_versions_and_the_command() {
    let text = notice(&v("0.1.0"), &v("0.2.0")).unwrap();
    assert!(text.contains("push4 0.2.0 is available (you have 0.1.0)"), "{text}");
    assert!(text.contains("push4 update"));
    assert!(text.ends_with("/releases/tag/v0.2.0"));
    assert_eq!(notice(&v("0.2.0"), &v("0.2.0")), None);
    assert_eq!(notice(&v("0.3.0"), &v("0.2.0")), None);
}

#[test]
fn every_release_platform_has_an_asset() {
    if cfg!(any(target_os = "macos", all(target_os = "linux", target_env = "gnu"), target_os = "windows")) {
        assert!(asset_name().is_some_and(|a| a.starts_with("push4-")));
    }
}

// ---- against a release server ----------------------------------------------------------

/// Path, status, headers, body.
type Route = (String, u16, Vec<(&'static str, String)>, Vec<u8>);

/// A one-thread HTTP server that answers from a fixed table, like a release host.
fn serve(routes: Vec<Route>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let root = format!("http://{}/releases", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let path = line.split_whitespace().nth(1).unwrap_or("").to_string();
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).unwrap() == 0 || h == "\r\n" {
                    break;
                }
            }
            let (status, headers, body) = routes
                .iter()
                .find(|(p, ..)| *p == path)
                .map(|(_, s, h, b)| (*s, h.clone(), b.clone()))
                .unwrap_or((404, vec![], b"not found".to_vec()));
            let mut head = format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
            for (k, v) in headers {
                head += &format!("{k}: {v}\r\n");
            }
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(b"\r\n").unwrap();
            stream.write_all(&body).unwrap();
        }
    });
    root
}

fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
    for (name, data) in files {
        let mut h = tar::Header::new_gnu();
        h.set_size(data.len() as u64);
        h.set_mode(0o755);
        h.set_cksum();
        tar.append_data(&mut h, name, *data).unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap()
}

const ASSET: &str = "push4-test.tar.gz";

fn release(sums_for: &[u8], archive: Vec<u8>) -> String {
    let sums = format!("{}  {ASSET}\n0000  push4-other.zip\n", sha256_hex(sums_for));
    serve(vec![
        (
            "/releases/latest".into(),
            302,
            vec![("Location", "https://example.invalid/r/releases/tag/v9.1.0".into())],
            vec![],
        ),
        ("/releases/download/v9.1.0/SHA256SUMS".into(), 200, vec![], sums.into_bytes()),
        // GitHub sends assets through a redirect to its CDN.
        ("/releases/download/v9.1.0/push4-test.tar.gz".into(), 302, vec![("Location", "/cdn/asset".into())], vec![]),
        ("/cdn/asset".into(), 200, vec![], archive),
    ])
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("push4-update-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn update_installs_a_verified_release_beside_push4() {
    let tgz = archive(&[("push4", b"new push4"), ("p4-lsp", b"new lsp"), ("README", b"skip me")]);
    let root = release(&tgz, tgz.clone());
    let latest = latest(&root, Duration::from_secs(5)).unwrap();
    assert_eq!(latest, v("9.1.0"));

    let fetched = fetch(&root, &latest, ASSET).unwrap();
    let mut names: Vec<_> = fetched.files.iter().map(|(n, _)| n.as_str()).collect();
    names.sort();
    assert_eq!(names, ["p4-lsp", "push4"], "only the two programs");

    let dir = temp_dir("ok");
    std::fs::write(dir.join("push4"), "old push4").unwrap();
    std::fs::write(dir.join("p4-lsp"), "old lsp").unwrap();
    // `exe` is not this test binary, so push4 is replaced by rename, not self_replace.
    install(&fetched, &dir, &dir.join("someone-else")).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("push4")).unwrap(), "new push4");
    assert_eq!(std::fs::read_to_string(dir.join("p4-lsp")).unwrap(), "new lsp");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(dir.join("push4")).unwrap().permissions().mode() & 0o777, 0o755);
    }
    let left: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left.len(), 2, "no staged files left: {left:?}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn update_refuses_an_archive_that_fails_its_checksum() {
    let good = archive(&[("push4", b"new push4")]);
    let evil = archive(&[("push4", b"something else")]);
    let root = release(&good, evil);
    let err = fetch(&root, &v("9.1.0"), ASSET).err().expect("must refuse").to_string();
    assert!(err.starts_with("checksum mismatch for push4-test.tar.gz"), "{err}");
    assert!(err.ends_with("Nothing was installed."));
}

#[test]
fn update_explains_what_it_could_not_reach() {
    let root = serve(vec![("/releases/latest".into(), 200, vec![], b"<html>".to_vec())]);
    let err = latest(&root, Duration::from_secs(5)).unwrap_err().to_string();
    assert!(err.contains("did not redirect to a release (HTTP 200)"), "{err}");
    let err = fetch(&root, &v("9.1.0"), ASSET).err().unwrap();
    assert!(format!("{err:#}").contains("/releases/download/v9.1.0/SHA256SUMS"), "{err:#}");
    let archive_without_push4 = archive(&[("p4-lsp", b"lsp")]);
    let root = release(&archive_without_push4, archive_without_push4.clone());
    let err = fetch(&root, &v("9.1.0"), ASSET).err().unwrap().to_string();
    assert_eq!(err, "push4-test.tar.gz has no push4 in it");
}
