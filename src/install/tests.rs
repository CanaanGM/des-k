use super::*;

const NAME: &str = "des-k-v0.4.2-setup.exe";
const H: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

#[test]
fn the_checksum_comes_from_the_one_exact_line_since_it_decides_whether_an_admin_des_k_runs_a_download() {
    let sums = format!("\u{FEFF}{}  des-k-v0.4.2.zip\r\n{H}  {NAME}\r\n{}  des-k-v0.4.2-setup.exe.bak\r\n", "0".repeat(64), "1".repeat(64));
    assert_eq!(hex(&sums_line(&sums, NAME).unwrap()), H);
    let upper = format!("{}  {NAME}\n", H.to_uppercase());
    assert_eq!(hex(&sums_line(&upper, NAME).unwrap()), H);
    for bad in [
        format!("{H}  des-k-v0.4.1-setup.exe\n"),
        format!("{H}  {NAME}.bak\n"),
        format!("{}  {NAME}\n", &H[1..]),
        format!("{H}0  {NAME}\n"),
        format!("{H} {NAME}\n"),
        format!("{}g  {NAME}\n", &H[1..]),
        format!("{H}  {NAME}\n{H}  {NAME}\n"),
        format!("{H}\n"),
        String::new(),
    ] {
        assert_eq!(sums_line(&bad, NAME), Err(InstallFail::NoLine), "{bad:?}");
    }
}

const MSG: &[u8] = b"des-k test\n";
const THROWAWAY_TEST_KEY: &str = "RWST8dK4CSKTJN0pzkI+3nVrnE7QHr63VxH25F0Lh6bxWPPPmetC2qdX";
const TEST_KEY_SIGNED_0_0_1: &str = "untrusted comment: signature from minisign secret key
RUST8dK4CSKTJDOxTW8COwx2LhH9vcvlFTyxDwBYlta0JvOUUFWj8MVsXae4/aP3zU71rjCwGqxQXUOcNuU5nrZte2pLtqmjqAA=
trusted comment: des-k 0.0.1
+PieHYA2bE3g4JMnuu5X3KabBTRJ4AF1zk2C247JuGP8I3QycgQjj+AYQR+mvbLZ1t/VrfrSRjiH5B9wIYOxAw==
";
const TEST_KEY_SIGNED_0_0_2: &str = "untrusted comment: signature from minisign secret key
RUST8dK4CSKTJDOxTW8COwx2LhH9vcvlFTyxDwBYlta0JvOUUFWj8MVsXae4/aP3zU71rjCwGqxQXUOcNuU5nrZte2pLtqmjqAA=
trusted comment: des-k 0.0.2
R8YxXXl9FkRVTJ76XS6lwu/nPH2S8Tvb4lZvGCpE+5fgxOf+X6UFRuvsQpUZPn5LfzTS4Y0DmGBf+ZM7037gAw==
";
const TEST_KEY_SIGNED_THE_LEGACY_WAY: &str = "untrusted comment: signature from minisign secret key
RWST8dK4CSKTJP9JjghzkXiJP1X4bmGjpF+odPTdwaDyI92UjDcDzHrjDs1PcvnHLhvcPoAm4YrMxwVGTyYM2XfsOawiCMPWDAk=
trusted comment: des-k 0.0.1
oTNTondAyVNsh81X+uiYeWX2uRioH7albLoQk9RgAtfErELON3q3epizUw/tl5UX18omQOlmwOHT0pqkxGW2Dw==
";
const MAIN_KEY_SIGNED: &str = "untrusted comment: signature from minisign secret key
RUThunwqMhrF8RGuxI+LesW2Zr0AiwFNX+N/T7yLzoNLZERxgREWVOmh53E4qNC+obFXyfDVJQLsyfg2GCszGWjP8lZzjM3+2AI=
trusted comment: des-k 0.0.1
GlTWa97e6z0yTvm49ZmdLhGEX49K+twx5MiGlOmkAHeDNNtdUUQlnh6bgQwQAz+3VXLQ4nxM4ADba7huy9niCg==
";
const BACKUP_KEY_SIGNED: &str = "untrusted comment: signature from minisign secret key
RUTZ2ng2Y7g+ON7YgtzOeFozn6liy8Z5DFENdyscSpejzNDzqtycPD9bL2A9PDGhm7VRtxJUUxYr96VaaS1UJnmDNq9fsE+tvAo=
trusted comment: des-k 0.0.1
efDS0QSvmV8vGxpsgsWjyF+sMwzXr/UHEDfqaSzq7ApsyYS+TwJ2rmYl8IbuWjcTKHGDCoWk/l3o8VKJUJeYBg==
";
const V001: Version = Version(0, 0, 1);

#[test]
fn only_a_signature_by_our_key_for_this_version_passes_since_it_alone_stands_between_the_release_and_an_admin_des_k() {
    let test = [("test", THROWAWAY_TEST_KEY)];
    assert_eq!(key_among_that_signed(&test, MSG, TEST_KEY_SIGNED_0_0_1.as_bytes(), V001), Ok("test"));
    assert_eq!(
        key_among_that_signed(&test, MSG, TEST_KEY_SIGNED_0_0_1.replace('\n', "\r\n").as_bytes(), V001),
        Ok("test"),
        "CRLF, as a Windows editor or download might leave it"
    );
    let bad = |keys: &[(&'static str, &str)], sums: &[u8], signature: &[u8], v, why: &str| assert_eq!(key_among_that_signed(keys, sums, signature, v), Err(InstallFail::BadSignature), "{why}");
    bad(&test, b"des-k tesT\n", TEST_KEY_SIGNED_0_0_1.as_bytes(), V001, "one changed checksum byte");
    bad(&SIGNING_PUBLIC_KEYS, MSG, TEST_KEY_SIGNED_0_0_1.as_bytes(), V001, "a key des-k does not have");
    bad(&test, MSG, TEST_KEY_SIGNED_0_0_2.as_bytes(), V001, "signed for another version");
    bad(&test, MSG, TEST_KEY_SIGNED_0_0_1.as_bytes(), Version(0, 0, 2), "an old release passed off as new");
    bad(&test, MSG, TEST_KEY_SIGNED_THE_LEGACY_WAY.as_bytes(), V001, "the old non prehashed algorithm");
    bad(&test, MSG, TEST_KEY_SIGNED_0_0_1.replace("des-k 0.0.1", "des-k 0.0.1 ").as_bytes(), V001, "comment changed after signing");
    bad(&test, MSG, b"not a signature", V001, "garbled");
    bad(&test, MSG, &[0xFF, 0xFE, 0x00], V001, "not UTF-8");
    bad(&test, MSG, b"", V001, "empty");
}

#[test]
fn both_built_in_keys_work_since_a_typo_would_refuse_every_release_until_a_reinstall_by_hand() {
    assert_eq!(key_that_signed(MSG, MAIN_KEY_SIGNED.as_bytes(), V001), Ok("main"));
    assert_eq!(key_that_signed(MSG, BACKUP_KEY_SIGNED.as_bytes(), V001), Ok("backup"));
}

#[test]
fn a_missing_or_huge_signature_is_refused_but_a_network_failure_never_shows_as_an_attack() {
    assert_eq!(signature_download_fail(InstallFail::Missing), InstallFail::Unsigned);
    assert_eq!(signature_download_fail(InstallFail::TooBig), InstallFail::BadSignature);
    assert_eq!(signature_download_fail(InstallFail::Net(Fail::Timeout)), InstallFail::Net(Fail::Timeout));
    for f in [InstallFail::Unsigned, InstallFail::BadSignature, InstallFail::Mismatch] {
        assert!(f.failed_the_publishers_proof(), "{f:?}");
    }
    for f in [InstallFail::Net(Fail::Timeout), InstallFail::Missing, InstallFail::NoLine, InstallFail::TooBig, InstallFail::Folder, InstallFail::Task, InstallFail::SetupStopped, InstallFail::Slow, InstallFail::Crashed] {
        assert!(!f.failed_the_publishers_proof(), "{f:?}");
    }
}

#[test]
fn the_refused_release_is_remembered_with_its_kind_so_no_click_installs_it_again_this_run() {
    assert_eq!(unpack_refused(0), None);
    for f in [InstallFail::Unsigned, InstallFail::BadSignature, InstallFail::Mismatch] {
        for v in [Version(65535, 65535, 65535), V001, Version(0, 0, 0)] {
            assert_eq!(unpack_refused(pack_refused(v, f)), Some((v, f)));
        }
    }
}

#[test]
fn sha256_is_the_standard_one_or_it_would_refuse_good_setups_or_pass_bad_ones() {
    assert_eq!(hex(&sha256(b"abc").unwrap()), H);
}

#[test]
fn downloads_are_built_from_the_numbers_so_the_answer_never_names_what_des_k_runs() {
    let v = Version(0, 4, 2);
    assert_eq!(release_path(v, &setup_name(v)), "/CanaanGM/des-k/releases/download/v0.4.2/des-k-v0.4.2-setup.exe");
    assert_eq!(release_path(v, "SHA256SUMS.txt"), "/CanaanGM/des-k/releases/download/v0.4.2/SHA256SUMS.txt");
}

#[test]
fn the_task_runs_the_setup_then_des_k_in_plain_ascii_with_no_time_limit_so_des_k_always_comes_back() {
    let xml = task_xml("S-1-5-21-1-2-3-1001", Path::new(r"C:\Program Files\des-k\update\des-k-v0.4.2-setup.exe"), Path::new(r"C:\Program Files\des-k\update\setup.log"), Path::new(r"C:\WINDOWS\system32\schtasks.exe"));
    assert!(xml.is_ascii() && !xml.contains("<?xml"), "schtasks rejects UTF-8 and an <?xml?> line");
    assert!(xml.contains(r#"/LOG="C:\Program Files\des-k\update\setup.log""#));
    assert!(xml.contains(r"<UserId>S-1-5-21-1-2-3-1001</UserId>") && xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
    assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>") && !xml.contains("<Triggers>"), "a time limit would end the second action too, leaving des-k down");
    let setup = xml.find(r"<Command>C:\Program Files\des-k\update\des-k-v0.4.2-setup.exe</Command>").expect("setup action");
    let again = xml.find(r"<Command>C:\WINDOWS\system32\schtasks.exe</Command><Arguments>/run /tn des-k</Arguments>").expect("restart action");
    assert!(setup < again && xml.matches("<Exec>").count() == 2);
    assert!(task_xml("é&", Path::new("a"), Path::new("b"), Path::new("c")).contains("<UserId>&#233;&amp;</UserId>"));
}

#[test]
fn the_outcome_compares_versions_only_never_the_setups_exit_code_and_a_shown_or_partial_setup_is_none() {
    let ours = Version(0, 4, 2);
    assert_eq!(outcome_of(Some(Version(0, 4, 2)), ours), Outcome::Updated(ours));
    assert_eq!(outcome_of(Some(Version(0, 5, 0)), ours), Outcome::NotUpdated(Version(0, 5, 0)));
    assert_eq!(outcome_of(Some(Version(0, 4, 1)), ours), Outcome::Nothing);
    assert_eq!(outcome_of(None, ours), Outcome::Nothing);
    assert_eq!(setup_version(NAME), Some(ours));
    assert_eq!(setup_version("des-k-v0.4.2-setup.exe.done"), None, "a shown outcome is renamed so it shows once");
    assert_eq!(setup_version("des-k-v0.4.2-setup.exe.part"), None, "a download in flight is no outcome");
}

#[test]
#[ignore]
fn live_release_matches_its_checksum() {
    let v = Version(0, 4, 1);
    let (sums, _) = download_into_memory(&release_path(v, "SHA256SUMS.txt"), SUMS_MAX_BYTES).expect("SHA256SUMS.txt");
    let want = sums_line(std::str::from_utf8(&sums).unwrap(), &setup_name(v)).expect("its line");
    let mut hash = Sha256::new().unwrap();
    let len = download(&release_path(v, &setup_name(v)), SETUP_MAX_BYTES, |chunk| hash.add(chunk)).expect("the setup");
    let got = hash.finish().unwrap();
    println!("{len} bytes, {} vs {}", hex(&got), hex(&want));
    assert_eq!(got, want);
    assert_eq!(download(&release_path(v, "nope.exe"), SUMS_MAX_BYTES, |_| Ok(())), Err(InstallFail::Missing));
}

#[test]
#[ignore]
fn live_release_is_signed_or_every_update_would_be_refused_with_no_page_link() {
    let v = update::newest().expect("the newest release");
    let get = |file: &str, cap: u64| download_into_memory(&release_path(v, file), cap).expect(file).0;
    let sums = get("SHA256SUMS.txt", SUMS_MAX_BYTES);
    let signature = get("SHA256SUMS.txt.minisig", SIGNATURE_MAX_BYTES);
    let key = key_that_signed(&sums, &signature, v);
    println!("des-k {v}: {key:?}");
    assert!(key.is_ok());
    assert!(sums_line(std::str::from_utf8(&sums).unwrap(), &setup_name(v)).is_ok());
}

#[test]
fn every_install_message_survives_since_it_crosses_threads_only_in_wparam_and_lparam() {
    let big = Version(65535, 65535, 65535);
    let mut all = vec![Msg::Started];
    for f in [
        InstallFail::Net(Fail::NoConnection),
        InstallFail::Net(Fail::Timeout),
        InstallFail::Net(Fail::Certificate),
        InstallFail::Net(Fail::ProxyLogin),
        InstallFail::Net(Fail::Status(65535)),
        InstallFail::Missing,
        InstallFail::NoLine,
        InstallFail::TooBig,
        InstallFail::Mismatch,
        InstallFail::Folder,
        InstallFail::Task,
        InstallFail::SetupStopped,
        InstallFail::Slow,
        InstallFail::Crashed,
        InstallFail::Unsigned,
        InstallFail::BadSignature,
    ] {
        all.push(Msg::Failed(f));
    }
    for m in all {
        for v in [big, Version(0, 4, 2), Version(0, 0, 0)] {
            let (wp, lp) = pack(m, v);
            assert_eq!(unpack(wp, lp), Some((m, v)), "{m:?} {v}");
        }
    }
    for p in [Phase::Idle, Phase::Downloading(big), Phase::Installing(big), Phase::Downloading(Version(0, 0, 1))] {
        assert_eq!(unpack_phase(pack_phase(p)), p);
    }
}
